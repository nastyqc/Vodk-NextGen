//! Development-only probe, compiled only in an explicitly enabled test build.
use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
use windows::Win32::Graphics::Direct3D12::{D3D12CreateDevice, ID3D12Device};
use windows::core::Interface;

#[repr(C)]
#[derive(Default, Debug)]
struct ProbeResult {
    factory: i32,
    gdeflate: i32,
    zstd: i32,
    gdeflate_support: u32,
    zstd_support: u32,
    gdeflate_gpu: u32,
    zstd_gpu: u32,
}

unsafe extern "C" {
    fn nextgen_probe_dstorage(device: *mut c_void, dll_path: *const u16, result: *mut ProbeResult) -> i32;
}

#[test]
#[ignore = "requires a local DirectStorage 1.4 runtime and D3D12 adapter"]
fn native_storage_capabilities() {
    let path = PathBuf::from(std::env::var_os("NEXTGEN_DSTORAGE_DLL")
        .expect("NEXTGEN_DSTORAGE_DLL must identify the existing DirectStorage DLL"));
    assert!(path.is_absolute() && path.is_file(), "invalid runtime path");
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    assert!(!wide.contains(&0));
    wide.push(0);
    let mut device: Option<ID3D12Device> = None;
    // SAFETY: valid output pointer, default D3D12 adapter.
    unsafe { D3D12CreateDevice(None, D3D_FEATURE_LEVEL_12_0, &mut device) }
        .expect("D3D12 device creation failed");
    let device = device.expect("missing device");
    let mut result = ProbeResult::default();
    // SAFETY: live device, terminated absolute path and writable result.
    let hr = unsafe { nextgen_probe_dstorage(device.as_raw(), wide.as_ptr(), &mut result) };
    println!("R30_NATIVE hr={hr:#010x} result={result:?}");
    assert!(hr >= 0, "DirectStorage factory unavailable: {hr:#010x}");
    println!("R30_GPU_GDEFLATE={} R30_GPU_ZSTD={}", result.gdeflate >= 0 && result.gdeflate_gpu != 0,
        result.zstd >= 0 && result.zstd_gpu != 0);
    // Capability report only, not a file transfer or a decompression test.
}

unsafe extern "C" {
    fn nextgen_transfer_test(device: *mut c_void, dll: *const u16, file: *const u16,
        expected: *const u8, raw_size: u32, stored_size: u32, codec: u32, support: *mut u32) -> i32;
}

#[test]
#[ignore = "isolated DirectStorage buffer roundtrip"]
fn native_storage_roundtrip_r31() {
    let root = PathBuf::from(std::env::var_os("NEXTGEN_R31_FIXTURES").expect("fixture directory"));
    let dll = PathBuf::from(std::env::var_os("NEXTGEN_DSTORAGE_DLL").expect("runtime"));
    let wide = |p: &std::path::Path| -> Vec<u16> { p.as_os_str().encode_wide().chain(std::iter::once(0)).collect() };
    let dll = wide(&dll);
    let expected = std::fs::read(root.join("raw.bin")).expect("reference bytes");
    assert_eq!(expected.len(), 262144);
    let mut device: Option<ID3D12Device> = None;
    unsafe { D3D12CreateDevice(None, D3D_FEATURE_LEVEL_12_0, &mut device) }.expect("device");
    let device = device.expect("device");
    for (name, codec) in [("raw.bin", 0), ("zstd.bin", 2)] {
        let path = root.join(name);
        let size = std::fs::metadata(&path).expect("fixture").len();
        let mut support = 0;
        let hr = unsafe { nextgen_transfer_test(device.as_raw(), dll.as_ptr(), wide(&path).as_ptr(), expected.as_ptr(), expected.len() as u32, size as u32, codec, &mut support) };
        println!("R31_ROUNDTRIP file={name} bytes={} stored={size} support={support} hr={hr:#010x}", expected.len());
        assert!(hr >= 0, "roundtrip failed: {name} {hr:#010x}");
    }
}


unsafe extern "C" {
    fn nextgen_texture_test(device: *mut c_void, dll: *const u16, file: *const u16,
        expected: *const u8, raw_size: u32, stored_size: u32, codec: u32, support: *mut u32) -> i32;
    fn nextgen_make_gdeflate(dll: *const u16, output: *const u16, raw: *const u8, raw_size: u32) -> i32;
}

#[test]
#[ignore = "isolated DirectStorage texture roundtrip"]
fn native_storage_texture_r32() {
    let root = PathBuf::from(std::env::var_os("NEXTGEN_R31_FIXTURES").expect("fixture directory"));
    let dll = PathBuf::from(std::env::var_os("NEXTGEN_DSTORAGE_DLL").expect("runtime"));
    let wide = |p: &std::path::Path| -> Vec<u16> { p.as_os_str().encode_wide().chain(std::iter::once(0)).collect() };
    let dll = wide(&dll);
    let expected = std::fs::read(root.join("raw.bin")).expect("reference bytes");
    assert_eq!(expected.len(), 262144);
    let hr = unsafe { nextgen_make_gdeflate(dll.as_ptr(), wide(&root.join("gdeflate.bin")).as_ptr(), expected.as_ptr(), expected.len() as u32) };
    println!("R32_GDEFLATE_CREATE hr={hr:#010x}");
    assert_eq!(hr, 0);
    let mut device: Option<ID3D12Device> = None;
    unsafe { D3D12CreateDevice(None, D3D_FEATURE_LEVEL_12_0, &mut device) }.expect("device");
    let device = device.expect("device");
    for (name, codec) in [("raw.bin", 0), ("zstd.bin", 2), ("gdeflate.bin", 1)] {
        let path = root.join(name);
        let size = u32::try_from(std::fs::metadata(&path).expect("fixture").len()).expect("fixture size");
        let mut support = 0;
        let hr = unsafe { nextgen_texture_test(device.as_raw(), dll.as_ptr(), wide(&path).as_ptr(), expected.as_ptr(), expected.len() as u32, size, codec, &mut support) };
        println!("R32_TEXTURE file={name} bytes={} stored={size} support={support} hr={hr:#010x}", expected.len());
        assert_eq!(hr, 0, "texture roundtrip failed: {name}");
    }
}
