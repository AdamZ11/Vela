//! Android: a bit-perfect USB-lejátszás rendszeroldali része.
//!
//! A `hu.vela.vela_engine.VelaEnginePlugin` (Java) induláskor betölti ezt a könyvtárat és meghívja
//! a [`nativeInit`]-et; innen a motor a `VelaUsbAudio` statikus metódusait hívja (Android 14+
//! `AudioManager.setPreferredMixerAttributes`, bit-perfect viselkedéssel).

use jni::objects::{GlobalRef, JClass, JString, JValue};
use jni::{JNIEnv, JavaVM};
use vela_engine::output::aaudio::{OutputChoice, UsbBitPerfect, UsbDevice, set_usb_bit_perfect};

const CLASS: &str = "hu/vela/vela_engine/VelaUsbAudio";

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

/// `VelaEnginePlugin.nativeInit()`: a JavaVM és a segédosztály megjegyzése (Java-szálon fut,
/// így az app osztálybetöltője megtalálja az osztályt).
#[unsafe(no_mangle)]
pub extern "system" fn Java_hu_vela_vela_1engine_VelaEnginePlugin_nativeInit(mut env: JNIEnv, _class: JClass) {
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
}
