// worldsmith by worldsmithh and the worldsmith contributors (GPL-3.0-or-later). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "worldsmith by worldsmithh": see NOTICE.md.

use std::sync::atomic::{AtomicUsize, Ordering};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;

include!(concat!(env!("OUT_DIR"), "/winmm_stubs.rs"));

static WINMM_SLOTS: [AtomicUsize; WINMM_COUNT] = [const { AtomicUsize::new(0) }; WINMM_COUNT];

extern "system" fn missing() -> usize {
    0
}

fn real() -> usize {
    static LIB: AtomicUsize = AtomicUsize::new(0);
    let have = LIB.load(Ordering::Acquire);
    if have != 0 {
        return have;
    }
    let mut buf = [0u16; 260];
    let n = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if n == 0 || n >= buf.len() - 11 {
        return 0;
    }
    let path: Vec<u16> = buf[..n].iter().copied().chain("\\winmm.dll\0".encode_utf16()).collect();
    let m = unsafe { LoadLibraryW(path.as_ptr()) } as usize;
    LIB.store(m, Ordering::Release);
    m
}

extern "C" fn winmm_resolve(i: u32) -> usize {
    let i = i as usize;
    let lib = real();
    let f = if lib == 0 { None } else { unsafe { GetProcAddress(lib as _, WINMM_NAMES[i].as_ptr().cast()) } };
    let f = f.map_or(missing as extern "system" fn() -> usize as usize, |f| f as usize);
    WINMM_SLOTS[i].store(f, Ordering::Release);
    f
}
