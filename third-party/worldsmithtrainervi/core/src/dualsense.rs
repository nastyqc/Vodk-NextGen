// worldsmith by worldsmithh and the worldsmith contributors (GPL-3.0-or-later). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "worldsmith by worldsmithh": see NOTICE.md.


use crate::hotkey::*;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_Interface_List_SizeW, CM_Get_Device_Interface_ListW, CR_SUCCESS,
};
use windows_sys::Win32::Devices::HumanInterfaceDevice::{HIDD_ATTRIBUTES, HidD_GetAttributes};
use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_IO_PENDING, GENERIC_READ, GetLastError, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, ReadFile,
};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

const SONY: u16 = 0x054c;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Model {
    DualSense,
    DualShock4,
}

fn model(pid: u16) -> Option<Model> {
    match pid {
        0x0ce6 | 0x0df2 => Some(Model::DualSense),
        0x05c4 | 0x09cc | 0x0ba0 => Some(Model::DualShock4),
        _ => None,
    }
}

const BT_HID: &str = "00001124-0000-1000-8000-00805f9b34fb";

static STATE: AtomicU64 = AtomicU64::new(0);
const CONNECTED: u32 = 1 << 31;
static THREAD: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Pad {
    buttons: u32,
    lx: u8,
    ly: u8,
    l2: u8,
    r2: u8,
}

impl Pad {
    fn pack(self) -> u64 {
        u64::from(self.buttons | CONNECTED)
            | u64::from(self.lx) << 32
            | u64::from(self.ly) << 40
            | u64::from(self.l2) << 48
            | u64::from(self.r2) << 56
    }

    fn unpack(v: u64) -> Option<Pad> {
        (v as u32 & CONNECTED != 0).then(|| Pad {
            buttons: v as u32 & !CONNECTED,
            lx: (v >> 32) as u8,
            ly: (v >> 40) as u8,
            l2: (v >> 48) as u8,
            r2: (v >> 56) as u8,
        })
    }
}

fn buttons(b0: u8, b1: u8, l2: u8, r2: u8) -> u32 {
    let mut out = match b0 & 0x0f {
        0 => PAD_DPAD_UP,
        1 => PAD_DPAD_UP | PAD_DPAD_RIGHT,
        2 => PAD_DPAD_RIGHT,
        3 => PAD_DPAD_DOWN | PAD_DPAD_RIGHT,
        4 => PAD_DPAD_DOWN,
        5 => PAD_DPAD_DOWN | PAD_DPAD_LEFT,
        6 => PAD_DPAD_LEFT,
        7 => PAD_DPAD_UP | PAD_DPAD_LEFT,
        _ => 0,
    };
    let bits = [
        (b0, 0x10, PAD_X),
        (b0, 0x20, PAD_A),
        (b0, 0x40, PAD_B),
        (b0, 0x80, PAD_Y),
        (b1, 0x01, PAD_LB),
        (b1, 0x02, PAD_RB),
        (b1, 0x10, PAD_BACK),
        (b1, 0x20, PAD_START),
        (b1, 0x40, PAD_L3),
        (b1, 0x80, PAD_R3),
    ];
    for (byte, mask, bit) in bits {
        if byte & mask != 0 {
            out |= bit;
        }
    }
    if l2 > TRIGGER_ON {
        out |= PAD_LT;
    }
    if r2 > TRIGGER_ON {
        out |= PAD_RT;
    }
    out
}

fn parse(model: Model, bluetooth: bool, r: &[u8]) -> Option<Pad> {
    let (s, b, t) = match (model, r.first()?, bluetooth) {
        (Model::DualSense, 0x01, false) => (1, 8, 5),
        (Model::DualSense, 0x31, true) => (2, 9, 6),
        (Model::DualSense, 0x01, true) | (Model::DualShock4, 0x01, _) => (1, 5, 8),
        (Model::DualShock4, 0x11, true) => (3, 7, 10),
        _ => return None,
    };
    let at = |i: usize| r.get(i).copied();
    let (lx, ly, l2, r2) = (at(s)?, at(s + 1)?, at(t)?, at(t + 1)?);
    Some(Pad { buttons: buttons(at(b)?, at(b + 1)?, l2, r2), lx, ly, l2, r2 })
}

pub fn buttons_held() -> u32 {
    Pad::unpack(STATE.load(Ordering::Relaxed)).map_or(0, |p| p.buttons)
}

pub fn axes() -> Option<(f32, f32, f32, f32)> {
    let p = Pad::unpack(STATE.load(Ordering::Relaxed))?;
    let axis = |v: u8, flip: bool| {
        let v = (f32::from(v) - 127.5) / 127.5;
        let v = if flip { -v } else { v };
        if v.abs() < 0.24 { 0.0 } else { v.clamp(-1.0, 1.0) }
    };
    Some((axis(p.lx, false), axis(p.ly, true), f32::from(p.l2) / 255.0, f32::from(p.r2) / 255.0))
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn open(path: &[u16], access: u32, flags: u32) -> Option<HANDLE> {
    let h = unsafe {
        CreateFileW(path.as_ptr(), access, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, flags, std::ptr::null_mut())
    };
    (h != INVALID_HANDLE_VALUE).then_some(h)
}

const HID_GUID: GUID = GUID::from_u128(0x4d1e55b2_f16f_11cf_88cb_001111000030);

fn hid_paths() -> Vec<String> {
    let mut len = 0u32;
    if unsafe { CM_Get_Device_Interface_List_SizeW(&mut len, &HID_GUID, std::ptr::null(), CM_GET_DEVICE_INTERFACE_LIST_PRESENT) } != CR_SUCCESS {
        return Vec::new();
    }
    let mut buf = vec![0u16; len as usize];
    if unsafe { CM_Get_Device_Interface_ListW(&HID_GUID, std::ptr::null(), buf.as_mut_ptr(), len, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) } != CR_SUCCESS {
        return Vec::new();
    }
    buf.split(|&c| c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
}

struct Found {
    handle: HANDLE,
    model: Model,
    bluetooth: bool,
}

static SEEN: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn find() -> Option<Found> {
    let paths = hid_paths();
    if *SEEN.lock().unwrap() == paths {
        return None;
    }
    for path in &paths {
        let w = wide(path);
        let Some(q) = open(&w, 0, 0) else { continue };
        let mut a = HIDD_ATTRIBUTES { Size: size_of::<HIDD_ATTRIBUTES>() as u32, VendorID: 0, ProductID: 0, VersionNumber: 0 };
        let ok = unsafe { HidD_GetAttributes(q, &mut a) };
        unsafe { CloseHandle(q) };
        let Some(model) = (ok && a.VendorID == SONY).then(|| model(a.ProductID)).flatten() else { continue };
        let Some(handle) = open(&w, GENERIC_READ, FILE_FLAG_OVERLAPPED) else { continue };
        let bluetooth = path.to_ascii_lowercase().contains(BT_HID);
        crate::log!("pad: {model:?} found over {}", if bluetooth { "Bluetooth" } else { "USB" });
        return Some(Found { handle, model, bluetooth });
    }
    *SEEN.lock().unwrap() = paths;
    None
}

fn stopping() -> bool {
    crate::STOP.load(Ordering::Relaxed)
}

fn read(f: &Found) {
    let event = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
    if event.is_null() {
        return;
    }
    let mut buf = vec![0u8; 1024];
    let mut ov = OVERLAPPED { hEvent: event, ..Default::default() };
    'reports: while !stopping() {
        let mut n = 0u32;
        let started = unsafe { ReadFile(f.handle, buf.as_mut_ptr(), buf.len() as u32, std::ptr::null_mut(), &mut ov) } != 0;
        if !started && unsafe { GetLastError() } != ERROR_IO_PENDING {
            break;
        }
        loop {
            match unsafe { WaitForSingleObject(event, 100) } {
                WAIT_OBJECT_0 => break,
                WAIT_TIMEOUT if !stopping() => continue,
                _ => {
                    unsafe {
                        CancelIoEx(f.handle, &ov);
                        GetOverlappedResult(f.handle, &ov, &mut n, 1);
                    }
                    break 'reports;
                }
            }
        }
        if unsafe { GetOverlappedResult(f.handle, &ov, &mut n, 0) } == 0 {
            break;
        }
        if let Some(p) = parse(f.model, f.bluetooth, &buf[..n as usize]) {
            STATE.store(p.pack(), Ordering::Relaxed);
        }
    }
    unsafe { CloseHandle(event) };
}

fn run() {
    loop {
        if let Some(f) = find() {
            read(&f);
            unsafe { CloseHandle(f.handle) };
            STATE.store(0, Ordering::Relaxed);
            if !stopping() {
                crate::log!("pad: {:?} gone", f.model);
            }
        }
        if !crate::nap(Duration::from_secs(2)) {
            return;
        }
    }
}

pub fn start() {
    *THREAD.lock().unwrap() = Some(std::thread::spawn(run));
}

pub fn stop() {
    if let Some(t) = THREAD.lock().unwrap().take() {
        let _ = t.join();
    }
    STATE.store(0, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(id: u8, len: usize, at: &[(usize, u8)]) -> Vec<u8> {
        let mut r = vec![0u8; len];
        r[0] = id;
        for &(i, v) in at {
            r[i] = v;
        }
        r
    }

    #[test]
    fn dualsense_usb() {
        let r = report(0x01, 64, &[(1, 128), (2, 0), (5, 0), (6, 255), (8, 0x26), (9, 0x02)]);
        let p = parse(Model::DualSense, false, &r).unwrap();
        assert_eq!(p.buttons, PAD_A | PAD_DPAD_LEFT | PAD_RB | PAD_RT);
        assert_eq!(p.ly, 0);
    }

    #[test]
    fn dualsense_bluetooth_full_and_simple() {
        let full = report(0x31, 78, &[(9, 0x08 | 0x40), (10, 0x01)]);
        assert_eq!(parse(Model::DualSense, true, &full).unwrap().buttons, PAD_B | PAD_LB);
        let simple = report(0x01, 10, &[(5, 0x08 | 0x80), (6, 0x20)]);
        assert_eq!(parse(Model::DualSense, true, &simple).unwrap().buttons, PAD_Y | PAD_START);
    }

    #[test]
    fn dualshock4() {
        let usb = report(0x01, 64, &[(5, 0x08 | 0x10), (6, 0x40), (8, 200)]);
        assert_eq!(parse(Model::DualShock4, false, &usb).unwrap().buttons, PAD_X | PAD_L3 | PAD_LT);
        let bt = report(0x11, 78, &[(7, 0x04), (8, 0x80)]);
        assert_eq!(parse(Model::DualShock4, true, &bt).unwrap().buttons, PAD_DPAD_DOWN | PAD_R3);
    }

    #[test]
    fn unknown_reports_and_pack() {
        assert_eq!(parse(Model::DualSense, false, &[0x05, 0, 0]), None);
        assert_eq!(parse(Model::DualSense, false, &[0x01, 0]), None);
        let p = Pad { buttons: PAD_A | PAD_RT, lx: 1, ly: 2, l2: 3, r2: 255 };
        assert_eq!(Pad::unpack(p.pack()), Some(p));
        assert_eq!(Pad::unpack(0), None);
        assert_eq!(Pad::unpack(Pad::default().pack()), Some(Pad::default()));
    }
}
