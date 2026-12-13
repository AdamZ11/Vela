//! Vékony réteg a Linux `usbfs` ioctl-jaihoz (Androidon az `UsbDeviceConnection` fájlleíróján).
//! Az izokron átvitelt a Java API nem tudja, ezért közvetlenül a kernelnek adjuk az URB-ket.

use std::alloc::{Layout, alloc_zeroed, dealloc};
use std::ffi::c_void;
use std::io;
use std::os::fd::RawFd;
use std::ptr::NonNull;

use super::pace::Speed;

const fn ioc(dir: u32, nr: u32, size: usize) -> u32 {
    (dir << 30) | ((size as u32) << 16) | ((b'U' as u32) << 8) | nr
}
const NONE: u32 = 0;
const WRITE: u32 = 1;
const READ: u32 = 2;

#[repr(C)]
struct CtrlTransfer {
    request_type: u8,
    request: u8,
    value: u16,
    index: u16,
    length: u16,
    timeout: u32,
    data: *mut c_void,
}

#[repr(C)]
struct SetInterface {
    interface: u32,
    alt: u32,
}

/// `struct usbdevfs_urb` (utána a csomagleírók tömbje).
#[repr(C)]
pub struct UrbHeader {
    typ: u8,
    endpoint: u8,
    pub status: i32,
    flags: u32,
    buffer: *mut c_void,
    buffer_length: i32,
    pub actual_length: i32,
    start_frame: i32,
    number_of_packets: i32,
    error_count: i32,
    signr: u32,
    usercontext: *mut c_void,
}

/// `struct usbdevfs_iso_packet_desc`
#[repr(C)]
#[derive(Clone, Copy)]
pub struct IsoPacket {
    pub length: u32,
    pub actual_length: u32,
    pub status: u32,
}

const CONTROL: u32 = ioc(READ | WRITE, 0, size_of::<CtrlTransfer>());
const SETINTERFACE: u32 = ioc(READ, 4, size_of::<SetInterface>());
const SUBMITURB: u32 = ioc(READ, 10, size_of::<UrbHeader>());
const DISCARDURB: u32 = ioc(NONE, 11, 0);
const REAPURB: u32 = ioc(WRITE, 12, size_of::<*mut c_void>());
const GET_SPEED: u32 = ioc(NONE, 31, 0);
const URB_TYPE_ISO: u8 = 0;
const URB_ISO_ASAP: u32 = 0x02;

fn check(r: libc::c_int) -> io::Result<libc::c_int> {
    if r < 0 { Err(io::Error::last_os_error()) } else { Ok(r) }
}

fn ioctl(fd: RawFd, request: u32, arg: *mut c_void) -> io::Result<libc::c_int> {
    // Az Android (bionic) `int`, a glibc `unsigned long` kérést vár.
    check(unsafe { libc::ioctl(fd, request as _, arg) })
}

/// Vezérlő átvitel. Bemenő kérésnél (`request_type` 0x80-as bitje) a `data`-ba olvas.
pub fn control(fd: RawFd, request_type: u8, request: u8, value: u16, index: u16, data: &mut [u8]) -> io::Result<usize> {
    let mut t = CtrlTransfer {
        request_type,
        request,
        value,
        index,
        length: data.len() as u16,
        timeout: 1000,
        data: data.as_mut_ptr().cast(),
    };
    ioctl(fd, CONTROL, (&raw mut t).cast()).map(|n| n as usize)
}

pub fn set_interface(fd: RawFd, interface: u8, alt: u8) -> io::Result<()> {
    let mut s = SetInterface { interface: u32::from(interface), alt: u32::from(alt) };
    ioctl(fd, SETINTERFACE, (&raw mut s).cast()).map(|_| ())
}

/// A busz sebessége (a kernel `USB_SPEED_*` értékei: 2 teljes, 3 nagy, 5–6 super).
pub fn speed(fd: RawFd) -> Speed {
    match ioctl(fd, GET_SPEED, std::ptr::null_mut()) {
        Ok(2) | Ok(1) => Speed::Full,
        _ => Speed::High,
    }
}

/// Egy izokron URB a saját pufferével. A kernel a címét adja vissza a begyűjtéskor.
pub struct Urb {
    header: NonNull<UrbHeader>,
    layout: Layout,
    packets: usize,
    pub buf: Vec<u8>,
    /// Ennyi hangkeret van benne (a késleltetés számolásához).
    pub frames: usize,
}

// A kernel csak a beküldéstől a begyűjtésig használja; addig csak egy szál nyúl hozzá.
unsafe impl Send for Urb {}

impl Urb {
    pub fn new(endpoint: u8, packets: usize, packet_bytes: usize) -> Self {
        let size = size_of::<UrbHeader>() + packets * size_of::<IsoPacket>();
        let layout = Layout::from_size_align(size, align_of::<UrbHeader>()).expect("URB méret");
        let header = NonNull::new(unsafe { alloc_zeroed(layout) }.cast::<UrbHeader>()).expect("memória");
        let mut urb = Self { header, layout, packets, buf: vec![0; packets * packet_bytes], frames: 0 };
        let h = urb.header_mut();
        h.typ = URB_TYPE_ISO;
        h.endpoint = endpoint;
        h.flags = URB_ISO_ASAP;
        h.number_of_packets = packets as i32;
        urb
    }

    pub fn ptr(&self) -> *mut UrbHeader {
        self.header.as_ptr()
    }

    pub fn header(&self) -> &UrbHeader {
        unsafe { self.header.as_ref() }
    }

    fn header_mut(&mut self) -> &mut UrbHeader {
        unsafe { self.header.as_mut() }
    }

    pub fn packets_mut(&mut self) -> &mut [IsoPacket] {
        unsafe {
            let first = self.header.as_ptr().add(1).cast::<IsoPacket>();
            std::slice::from_raw_parts_mut(first, self.packets)
        }
    }

    pub fn packets(&self) -> &[IsoPacket] {
        unsafe {
            let first = self.header.as_ptr().add(1).cast::<IsoPacket>();
            std::slice::from_raw_parts(first, self.packets)
        }
    }

    /// Beküldés: a csomagok hossza már be van állítva, a puffer elején egymás után az adat.
    pub fn submit(&mut self, fd: RawFd) -> io::Result<()> {
        let total: u32 = self.packets().iter().map(|p| p.length).sum();
        let buffer = self.buf.as_mut_ptr().cast();
        let h = self.header_mut();
        h.buffer = buffer;
        h.buffer_length = total as i32;
        h.actual_length = 0;
        h.status = 0;
        h.error_count = 0;
        ioctl(fd, SUBMITURB, self.ptr().cast()).map(|_| ())
    }

    pub fn discard(&self, fd: RawFd) {
        let _ = ioctl(fd, DISCARDURB, self.ptr().cast());
    }
}

impl Drop for Urb {
    fn drop(&mut self) {
        unsafe { dealloc(self.header.as_ptr().cast(), self.layout) };
    }
}

/// Egy kész URB begyűjtése (vár, amíg van). A visszaadott cím az egyik beküldött URB-é.
pub fn reap(fd: RawFd) -> io::Result<*mut UrbHeader> {
    let mut out: *mut c_void = std::ptr::null_mut();
    ioctl(fd, REAPURB, (&raw mut out).cast())?;
    Ok(out.cast())
}
