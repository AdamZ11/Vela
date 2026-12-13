//! Android: a bit-perfect USB-lejátszás rendszeroldali része.
//!
//! A `hu.vela.vela_engine.VelaEnginePlugin` (Java) induláskor betölti ezt a könyvtárat és meghívja
//! a [`nativeInit`]-et; innen a motor a `VelaUsbAudio` statikus metódusait hívja (Android 14+
//! `AudioManager.setPreferredMixerAttributes`, bit-perfect viselkedéssel).

use jni::objects::{GlobalRef, JByteArray, JClass, JString, JValue};
use jni::{JNIEnv, JavaVM};
use vela_engine::output::aaudio::{OutputChoice, UsbBitPerfect, UsbDevice, set_usb_bit_perfect};
use vela_engine::output::usb::{HostState, UsbHost, set_host};

const CLASS: &str = "hu/vela/vela_engine/VelaUsbAudio";
const DIRECT_CLASS: &str = "hu/vela/vela_engine/VelaUsbDirect";

struct JavaUsb {
    vm: JavaVM,
    class: GlobalRef,
}

impl JavaUsb {
    fn with_env<R>(&self, f: impl FnOnce(&mut JNIEnv, &JClass) -> jni::errors::Result<R>) -> Option<R> {
        let mut env = self.vm.attach_current_thread_permanently().ok()?;
        let class = <&JClass>::from(self.class.as_obj());
        let r = f(&mut env, class);
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_describe();
            let _ = env.exception_clear();
        }
        r.ok()
    }

    /// `supports` / `apply`: az USB-eszköz azonosítója (0: nem megy).
    fn device_call(&self, method: &str, rate: u32, channels: u16, bits: u16) -> Option<UsbDevice> {
        self.with_env(|env, class| {
            let args = [JValue::Int(rate as i32), JValue::Int(i32::from(channels)), JValue::Int(i32::from(bits))];
            let id = env.call_static_method(class, method, "(III)I", &args)?.i()?;
            if id <= 0 {
                return Ok(None);
            }
            let name = env.call_static_method(class, "deviceName", "()Ljava/lang/String;", &[])?.l()?;
            let name: String = env.get_string(&JString::from(name))?.into();
            Ok(Some(UsbDevice { id, name }))
        })
        .flatten()
    }
}

impl UsbBitPerfect for JavaUsb {
    fn supports(&self, rate: u32, channels: u16, container_bits: u16) -> Option<UsbDevice> {
        self.device_call("supports", rate, channels, container_bits)
    }

    fn apply(&self, rate: u32, channels: u16, container_bits: u16) -> Option<UsbDevice> {
        self.device_call("apply", rate, channels, container_bits)
    }

    fn release(&self) {
        self.with_env(|env, class| env.call_static_method(class, "release", "()V", &[]).map(|_| ()));
    }

    fn outputs(&self) -> Vec<OutputChoice> {
        let text = self
            .with_env(|env, class| {
                let s = env.call_static_method(class, "outputs", "()Ljava/lang/String;", &[])?.l()?;
                let s: String = env.get_string(&JString::from(s))?.into();
                Ok(s)
            })
            .unwrap_or_default();
        text.lines()
            .filter_map(|line| {
                let mut parts = line.splitn(3, '\t');
                let kind = parts.next()?.to_owned();
                let name = parts.next()?.to_owned();
                let note = parts.next().unwrap_or_default().to_owned();
                Some(OutputChoice { kind, name, note })
            })
            .collect()
    }

    fn device_id(&self, kind: &str) -> Option<i32> {
        self.with_env(|env, class| {
            let kind = env.new_string(kind)?;
            env.call_static_method(class, "deviceId", "(Ljava/lang/String;)I", &[JValue::Object(&kind)])?.i()
        })
        .filter(|id| *id > 0)
    }
}

/// A saját USB-meghajtó rendszeroldali része (`VelaUsbDirect`).
struct JavaUsbDirect {
    inner: JavaUsb,
}

impl UsbHost for JavaUsbDirect {
    fn state(&self) -> HostState {
        match self.inner.with_env(|env, class| env.call_static_method(class, "state", "()I", &[])?.i()) {
            Some(2) => HostState::Ready,
            Some(1) => HostState::NeedsPermission,
            _ => HostState::None,
        }
    }

    fn name(&self) -> String {
        self.inner
            .with_env(|env, class| {
                let s = env.call_static_method(class, "name", "()Ljava/lang/String;", &[])?.l()?;
                let s: String = env.get_string(&JString::from(s))?.into();
                Ok(s)
            })
            .unwrap_or_else(|| "USB DAC".into())
    }

    fn manufacturer(&self) -> Option<String> {
        self.inner
            .with_env(|env, class| {
                let s = env.call_static_method(class, "manufacturer", "()Ljava/lang/String;", &[])?.l()?;
                if s.is_null() {
                    return Ok(None);
                }
                let s: String = env.get_string(&JString::from(s))?.into();
                Ok(Some(s))
            })
            .flatten()
    }

    fn request_permission(&self) {
        self.inner.with_env(|env, class| env.call_static_method(class, "requestPermission", "()V", &[]).map(|_| ()));
    }

    fn open(&self) -> Option<(i32, Vec<u8>)> {
        self.inner
            .with_env(|env, class| {
                let fd = env.call_static_method(class, "open", "()I", &[])?.i()?;
                if fd < 0 {
                    return Ok(None);
                }
                let arr = env.call_static_method(class, "descriptors", "()[B", &[])?.l()?;
                if arr.is_null() {
                    return Ok(None);
                }
                let raw = env.convert_byte_array(JByteArray::from(arr))?;
                Ok(Some((fd, raw)))
            })
            .flatten()
    }

    fn close(&self) {
        self.inner.with_env(|env, class| env.call_static_method(class, "close", "()V", &[]).map(|_| ()));
    }
}

/// `VelaEnginePlugin.nativeInit()`: a JavaVM és a segédosztály megjegyzése (Java-szálon fut,
/// így az app osztálybetöltője megtalálja az osztályt).
#[unsafe(no_mangle)]
pub extern "system" fn Java_hu_vela_vela_1engine_VelaEnginePlugin_nativeInit(mut env: JNIEnv, _class: JClass) {
    android_logger::init_once(
        android_logger::Config::default().with_tag("Vela").with_max_level(log::LevelFilter::Info),
    );
    let mut init = || -> jni::errors::Result<JavaUsb> {
        let vm = env.get_java_vm()?;
        let class = env.find_class(CLASS)?;
        let class = env.new_global_ref(class)?;
        Ok(JavaUsb { vm, class })
    };
    match init() {
        Ok(usb) => set_usb_bit_perfect(Box::new(usb)),
        Err(e) => {
            let _ = env.exception_clear();
            log::warn!("bit-perfect USB: {e}");
        }
    }
    let mut direct = || -> jni::errors::Result<JavaUsbDirect> {
        let vm = env.get_java_vm()?;
        let class = env.find_class(DIRECT_CLASS)?;
        let class = env.new_global_ref(class)?;
        Ok(JavaUsbDirect { inner: JavaUsb { vm, class } })
    };
    match direct() {
        Ok(host) => set_host(Box::new(host)),
        Err(e) => {
            let _ = env.exception_clear();
            log::warn!("USB-meghajtó: {e}");
        }
    }
}
