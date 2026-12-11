//! Opt-in native mip cache, first correctness-oriented stage of the C66 adaptation.
//! Raw D3D12 footprints only. A single worker verifies the data through the
//! R31 readback path before making a buffer available. The caller never waits
//! for a worker or a cache file; the historical upload remains the fallback.
use std::collections::VecDeque;
use std::ffi::c_void;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::windows::{ffi::OsStrExt, fs::OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;
use windows::Win32::Graphics::Direct3D12::*;
use windows::core::Interface;

pub(super) const MAX_ENTRY: usize = 4 * 1024 * 1024;
const MIN_ENTRY: usize = 64 * 1024;
const LIVE_CAP: u64 = 16 * 1024 * 1024;
const DISK_SLOTS: u8 = 64;
#[cfg(test)]
const MIB: u64 = 1024 * 1024;

// Only the optional native cache is throttled. Required texture uploads
// remain on the existing path. A zero budget disables admission.
use nextgen_core::memory::cap_for_headroom;
pub(super) type Key = [u8; 32];
pub(super) type Part = (u32, u32, u32, D3D12_PLACED_SUBRESOURCE_FOOTPRINT, u32, u64);

unsafe extern "C" {
    fn nextgen_cache_read_raw(device: *mut c_void, dll: *const u16, file: *const u16,
        expected: *const u8, size: u32, ready: *mut *mut c_void) -> i32;
    fn nextgen_cache_live_bytes() -> u64;
    fn nextgen_cache_read_compressed(device: *mut c_void, dll: *const u16, file: *const u16,
        expected: *const u8, size: u32, stored: u32, ready: *mut *mut c_void) -> i32;
    fn nextgen_make_gdeflate(dll: *const u16, output: *const u16, raw: *const u8, size: u32) -> i32;
}

pub(super) fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("NEXTGEN_NATIVE_CACHE").is_ok_and(|v| v.trim() == "1"))
}

pub(super) fn eligible_size(n: usize) -> bool { (MIN_ENTRY..=MAX_ENTRY).contains(&n) }

// The key covers the exact source, full public layout geometry and all copy
// footprints, not a texture address. A new detiler/cache schema must bump v1.
pub(super) fn key(source: &[u8], layout: &larp_formats::texture::Layout,
    desc: &D3D12_RESOURCE_DESC, new: (u32,u32), offset: u64, total: u64,
    parts: &[Part]) -> Key {
    let mut h = blake3::Hasher::new_derive_key("Vodk NextGen R33 raw footprints v1");
    h.update(&(source.len() as u64).to_le_bytes());
    h.update(source);
    h.update(format!("{:?}", (layout.desc, layout.block, layout.thick, layout.slices,
        layout.slice_size, layout.size, layout.alignment, layout.first_tail_mip,
        &layout.mips)).as_bytes());
    h.update(format!("{:?}", (desc.Dimension.0, desc.Width, desc.Height,
        desc.DepthOrArraySize, desc.MipLevels, desc.Format.0,
        desc.SampleDesc.Count, desc.SampleDesc.Quality, desc.Layout.0,
        desc.Flags.0, desc.Alignment)).as_bytes());
    for v in [new.0 as u64, new.1 as u64, offset, total, parts.len() as u64] {
        h.update(&v.to_le_bytes());
    }
    for &(level, slice, sub, f, rows, row_bytes) in parts {
        for v in [level as u64, slice as u64, sub as u64, f.Offset,
            f.Footprint.Format.0 as u64, f.Footprint.Width as u64,
            f.Footprint.Height as u64, f.Footprint.Depth as u64,
            f.Footprint.RowPitch as u64, rows as u64, row_bytes] {
            h.update(&v.to_le_bytes());
        }
    }
    *h.finalize().as_bytes()
}

// Copy only the initialized texel rows, not upload-heap padding or holes.
// The caller must hold the upload resource and have completed every detile.
pub(super) unsafe fn snapshot(data: *const u8, size: usize, parts: &[Part]) -> Option<Vec<u8>> {
    if data.is_null() || !eligible_size(size) { return None; }
    let mut out = vec![0u8; size];
    for &(_, _, _, f, rows, row_bytes) in parts {
        let at = usize::try_from(f.Offset).ok()?;
        let pitch = f.Footprint.RowPitch as usize;
        let width = usize::try_from(row_bytes).ok()?;
        if width == 0 || width > pitch || rows == 0 || f.Footprint.Depth != 1 { return None; }
        for row in 0..rows as usize {
            let start = at.checked_add(row.checked_mul(pitch)?)?;
            let end = start.checked_add(width)?;
            if end > size { return None; }
            // SAFETY: caller's complete detile, checked row bounds, distinct output.
            unsafe { std::ptr::copy_nonoverlapping(data.add(start), out.as_mut_ptr().add(start), width); }
        }
    }
    Some(out)
}

struct Ready { key: Key, size: usize, resource: ID3D12Resource }
struct Shared {
    allowed: AtomicBool,
    busy: AtomicBool,
    ready: Mutex<VecDeque<Ready>>,
    hits: AtomicU64,
    misses: AtomicU64,
}
// D3D12 resources/devices are free-threaded (as in mips::Op).
unsafe impl Send for Ready {}
struct Device(ID3D12Device);
unsafe impl Send for Device {}
struct Permit(Arc<Shared>);
impl Drop for Permit { fn drop(&mut self) { self.0.busy.store(false, Ordering::Release); } }
struct Job { key: Key, bytes: Vec<u8>, _permit: Permit }
struct Runtime { shared: Arc<Shared>, tx: mpsc::SyncSender<Job> }

fn wide(p: &Path) -> Option<Vec<u16>> {
    let mut s: Vec<_> = p.as_os_str().encode_wide().collect();
    if s.contains(&0) { return None; }
    s.push(0); Some(s)
}
fn budget_cap() -> u64 {
    crate::cardmem::figures().map_or(0, |f| cap_for_headroom(f.target().saturating_sub(f.used)))
}
fn runtime() -> Option<&'static Runtime> {
    if !enabled() { return None; }
    static RUNTIME: OnceLock<Option<Runtime>> = OnceLock::new();
    RUNTIME.get_or_init(|| {
        let root = PathBuf::from(std::env::var_os("NEXTGEN_NATIVE_CACHE_DIR")?);
        if !root.is_absolute() { return None; }
        let dll = std::env::current_exe().ok()?.parent()?.join("dstorage.dll");
        let device = crate::host::host()?.device.clone();
        let compressed = std::env::var("NEXTGEN_NATIVE_GDEFLATE").is_ok_and(|v| v.trim() == "1");
        let folder = if compressed { "gdeflate-footprints-v2" } else { "raw-footprints-v1" };
        Runtime::start(device, root.join(folder), dll, budget_cap, compressed)
    }).as_ref()
}

impl Runtime {
    fn start(device: ID3D12Device, root: PathBuf, dll: PathBuf, room: fn() -> u64, compressed: bool) -> Option<Self> {
        let shared = Arc::new(Shared { allowed: AtomicBool::new(false), busy: AtomicBool::new(false),
            ready: Mutex::new(VecDeque::new()), hits: AtomicU64::new(0), misses: AtomicU64::new(0) });
        let s = shared.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        let device = Device(device);
        std::thread::Builder::new().name("nextgen-native-cache".into()).spawn(move || {
            worker(device, root, dll, room, s.clone(), rx, compressed);
            s.allowed.store(false, Ordering::Release);
            let gone = std::mem::take(&mut *s.ready.lock().unwrap_or_else(|e| e.into_inner()));
            drop(gone);
        }).ok()?;
        Some(Self { shared, tx })
    }
    fn take(&self, key: &Key, size: usize) -> Option<ID3D12Resource> {
        if !self.shared.allowed.load(Ordering::Acquire) { return None; }
        let mut ready = self.shared.ready.try_lock().ok()?;
        let Some(i) = ready.iter().position(|r| &r.key == key && r.size == size) else {
            self.shared.misses.fetch_add(1, Ordering::Relaxed);
            return None;
        };
        let item = ready.remove(i)?;
        drop(ready);
        let hits = self.shared.hits.fetch_add(1, Ordering::Relaxed) + 1;
        if hits == 1 || hits % 128 == 0 {
            tracing::info!(hits, misses = self.shared.misses.load(Ordering::Relaxed), "NextGen native mip cache hits");
        }
        Some(item.resource)
    }
    fn reserve(&self) -> Option<Permit> {
        if !self.shared.allowed.load(Ordering::Acquire) { return None; }
        self.shared.busy.compare_exchange(false, true, Ordering::AcqRel, Ordering::Relaxed).ok()?;
        Some(Permit(self.shared.clone()))
    }
    fn submit(&self, permit: Permit, key: Key, bytes: Vec<u8>) {
        if eligible_size(bytes.len()) { let _ = self.tx.try_send(Job { key, bytes, _permit: permit }); }
    }
}

// Avoid hashing source bytes and formatting layout keys when there is no
// ready buffer and the sole worker cannot accept a new job. Races only
// cause an optional cache miss; the normal detiler is always available.
pub(super) fn may_probe() -> bool {
    let Some(rt) = runtime() else { return false };
    if !rt.shared.allowed.load(Ordering::Acquire) { return false; }
    if !rt.shared.busy.load(Ordering::Acquire) { return true; }
    rt.shared.ready.try_lock().is_ok_and(|ready| !ready.is_empty())
}

pub(super) fn take(key: &Key, size: usize) -> Option<ID3D12Resource> { runtime()?.take(key, size) }

pub(super) unsafe fn store(key: Key, data: *const u8, size: usize, parts: &[Part]) {
    let Some(rt) = runtime() else { return };
    let Some(permit) = rt.reserve() else { return };
    if let Ok(ready) = rt.shared.ready.try_lock() {
        if ready.iter().any(|r| r.key == key) { return; }
    } else { return; }
    // SAFETY: same contract as snapshot; only complete successful detiles call this.
    if let Some(bytes) = unsafe { snapshot(data, size, parts) } { rt.submit(permit, key, bytes); }
}

fn slot(root: &Path, key: &Key) -> PathBuf { root.join(format!("slot-{:02x}.bin", key[0] % DISK_SLOTS)) }
fn open_guard(path: &Path) -> std::io::Result<File> {
    OpenOptions::new().read(true).share_mode(1).open(path)
}
fn matches(file: &mut File, expected: &[u8]) -> std::io::Result<bool> {
    if file.metadata()?.len() != expected.len() as u64 { return Ok(false); }
    let mut scratch = [0u8; 64 * 1024];
    for chunk in expected.chunks(scratch.len()) {
        file.read_exact(&mut scratch[..chunk.len()])?;
        if scratch[..chunk.len()] != *chunk { return Ok(false); }
    }
    Ok(true)
}
// The on-disk slot is always compared to a fresh, successful CPU detile.
// No disk entry, even one from a previous process, is trusted on its own.
fn verified_file(root: &Path, key: &Key, bytes: &[u8]) -> std::io::Result<(PathBuf, File)> {
    let path = slot(root, key);
    if let Ok(mut file) = open_guard(&path) {
        if matches(&mut file, bytes).unwrap_or(false) { return Ok((path, file)); }
    }
    // One process owns the cache directory. Partial writes are harmless:
    // each reuse requires exact content verification and GPU readback.
    let mut file = OpenOptions::new().write(true).create(true).truncate(true).share_mode(0).open(&path)?;
    file.write_all(bytes)?;
    drop(file);
    let mut guard = open_guard(&path)?;
    if !matches(&mut guard, bytes)? { return Err(std::io::Error::other("native cache slot verification failed")); }
    Ok((path, guard))
}

// Only reuse compressed slots with the same content key and bounded size.
// The GPU readback still checks every byte against a fresh CPU detile.
fn worthwhile(raw: usize, stored: u64) -> bool {
    eligible_size(raw) && stored > 0 && stored <= (raw as u64 * 3 / 4)
}
// A damaged marker must not cause an unbounded allocation or read.
fn compressed_digest(file: &mut File, size: u64) -> std::io::Result<Key> {
    use std::io::{Seek, SeekFrom};
    if size == 0 || size > MAX_ENTRY as u64 { return Err(std::io::Error::other("compressed size invalid")); }
    file.seek(SeekFrom::Start(0))?;
    let mut h = blake3::Hasher::new();
    let mut scratch = [0u8; 64 * 1024];
    let mut left = size;
    while left != 0 {
        let n = left.min(scratch.len() as u64) as usize;
        file.read_exact(&mut scratch[..n])?;
        h.update(&scratch[..n]);
        left -= n as u64;
    }
    Ok(*h.finalize().as_bytes())
}
fn marker_matches(path: &Path, key: &Key, digest: &Key) -> bool {
    let Ok(file) = open_guard(path) else { return false };
    let mut bounded = file.take(65);
    let mut bytes = [0u8; 65];
    if bounded.read_exact(&mut bytes[..64]).is_err() { return false; }
    bytes[..32] == key[..] && bytes[32..64] == digest[..]
        && matches!(bounded.read(&mut bytes[64..]), Ok(0))
}
fn compressed_file(root: &Path, key: &Key, bytes: &[u8], dll: &[u16])
    -> std::io::Result<Option<(PathBuf, File, u32)>> {
    let path = slot(root, key);
    let marker = path.with_extension("key");
    if let Ok(mut guard) = open_guard(&path) {
        let size = guard.metadata()?.len();
        if worthwhile(bytes.len(), size) && compressed_digest(&mut guard, size).is_ok_and(|digest| marker_matches(&marker, key, &digest)) {
            return Ok(Some((path, guard, size as u32)));
        }
        // Guard must be closed before replacing the slot.
    }
    match fs::remove_file(&marker) {
        Ok(()) => {},
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {},
        Err(e) => return Err(e),
    }
    let Some(wpath) = wide(&path) else { return Ok(None) };
    // SAFETY: bounded raw input and NUL-terminated paths. Worker owns directory lock.
    let hr = unsafe { nextgen_make_gdeflate(dll.as_ptr(), wpath.as_ptr(), bytes.as_ptr(), bytes.len() as u32) };
    if hr != 0 { return Ok(None); }
    let mut guard = open_guard(&path)?;
    let size = guard.metadata()?.len();
    if !worthwhile(bytes.len(), size) { return Ok(None); }
    let digest = compressed_digest(&mut guard, size)?;
    let mut record = [0u8; 64];
    record[..32].copy_from_slice(key);
    record[32..].copy_from_slice(&digest);
    fs::write(&marker, record)?;
    Ok(Some((path, guard, size as u32)))
}

fn clear_ready(s: &Shared) {
    let gone = std::mem::take(&mut *s.ready.lock().unwrap_or_else(|e| e.into_inner()));
    drop(gone);
}
fn trim_ready_to_cap(s: &Shared, cap: u64) {
    while unsafe { nextgen_cache_live_bytes() } > cap {
        let old = s.ready.lock().unwrap_or_else(|e| e.into_inner()).pop_front();
        if old.is_none() { break; }
        drop(old);
    }
}
fn worker(device: Device, root: PathBuf, dll: PathBuf, room: fn() -> u64,
    s: Arc<Shared>, rx: mpsc::Receiver<Job>, compressed: bool) {
    if !dll.is_file() || !dll.with_file_name("dstoragecore.dll").is_file() { return; }
    let Some(dll) = wide(&dll) else { return };
    if fs::create_dir_all(&root).is_err() { return; }
    let Ok(_lock) = OpenOptions::new().read(true).write(true).create(true).truncate(false)
        .share_mode(0).open(root.join("session.lock")) else { return };
    tracing::info!(directory=?root, "NextGen R33 raw native cache worker started");
    loop {
        let cap = room().min(LIVE_CAP);
        s.allowed.store(cap != 0, Ordering::Release);
        if cap == 0 { clear_ready(&s); }
        else { trim_ready_to_cap(&s, cap); }
        let job = match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(job) => job,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        // Do not submit optional transfers once the shared device is lost.
        if unsafe { device.0.GetDeviceRemovedReason() }.is_err() {
            s.allowed.store(false, Ordering::Release);
            tracing::warn!("NextGen native cache stopped: device removed before transfer");
            break;
        }
        let cap = room().min(LIVE_CAP);
        let charged = (job.bytes.len() as u64).next_multiple_of(64 * 1024);
        // Includes buffers already handed to the main GPU queue: the C++
        // private-data tag is released only at actual COM object destruction.
        if charged > cap { continue; }
        trim_ready_to_cap(&s, cap - charged);
        if unsafe { nextgen_cache_live_bytes() } > cap - charged { continue; }
        let candidate = if compressed {
            compressed_file(&root, &job.key, &job.bytes, &dll).ok().flatten()
        } else { None };
        let (path, _guard, stored, packed) = match candidate {
            Some((path, guard, stored)) => (path, guard, stored, true),
            None => {
                let path = slot(&root, &job.key);
                // Invalidate a compressed marker before writing a raw slot.
                if compressed {
                    match fs::remove_file(path.with_extension("key")) {
                        Ok(()) => {},
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {},
                        Err(_) => continue,
                    }
                }
                let Ok((path, guard)) = verified_file(&root, &job.key, &job.bytes) else { continue };
                (path, guard, job.bytes.len() as u32, false)
            }
        };
        let Some(wpath) = wide(&path) else { continue };
        let cap = room().min(LIVE_CAP);
        if charged > cap { continue; }
        trim_ready_to_cap(&s, cap - charged);
        if unsafe { nextgen_cache_live_bytes() } > cap - charged { continue; }
        if unsafe { device.0.GetDeviceRemovedReason() }.is_err() {
            s.allowed.store(false, Ordering::Release);
            tracing::warn!("NextGen native cache stopped: device removed after disk preparation");
            break;
        }
        let mut raw = std::ptr::null_mut();
        // SAFETY: same host device, locked file, expected bytes and writable COM output.
        let hr = unsafe {
            if packed {
                nextgen_cache_read_compressed(device.0.as_raw(), dll.as_ptr(), wpath.as_ptr(),
                    job.bytes.as_ptr(), job.bytes.len() as u32, stored, &mut raw)
            } else {
                nextgen_cache_read_raw(device.0.as_raw(), dll.as_ptr(), wpath.as_ptr(),
                    job.bytes.as_ptr(), job.bytes.len() as u32, &mut raw)
            }
        };
        if packed && hr == 0 && !raw.is_null() {
            tracing::debug!(stored, raw_bytes=job.bytes.len(), "NextGen GDeflate buffer verified");
        }
        if hr != 0 || raw.is_null() {
            s.allowed.store(false, Ordering::Release);
            tracing::warn!(hr, "NextGen native cache disabled after native transfer error; CPU path retained");
            break;
        }
        // SAFETY: native function returns one owned reference after its fences complete.
        let resource = unsafe { ID3D12Resource::from_raw(raw) };
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        crate::hostmem::committed(crate::hostmem::Pool::Upload, &heap, &resource);
        if unsafe { nextgen_cache_live_bytes() } > room().min(LIVE_CAP) { continue; }
        s.ready.lock().unwrap_or_else(|e| e.into_inner()).push_back(Ready {
            key: job.key, size: job.bytes.len(), resource });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn raw_cache_size_and_slots_are_bounded() {
        assert!(!eligible_size(1)); assert!(eligible_size(MIN_ENTRY));
        assert!(eligible_size(MAX_ENTRY)); assert!(!eligible_size(MAX_ENTRY + 1));
        let names: std::collections::HashSet<_> = (0..=255u8).map(|n| slot(Path::new("x"), &[n; 32])).collect();
        assert_eq!(names.len(), DISK_SLOTS as usize);
    }
    #[test]
    fn snapshot_zeros_padding_and_rejects_out_of_bounds() {
        let data = vec![0x5a; MIN_ENTRY];
        let mut f = D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default();
        f.Offset = 512; f.Footprint.RowPitch = 256; f.Footprint.Depth = 1;
        let mut parts = [(0,0,0,f,2,4)];
        let result = unsafe { snapshot(data.as_ptr(), data.len(), &parts) }.unwrap();
        assert_eq!(&result[512..516], &[0x5a; 4]);
        assert_eq!(&result[768..772], &[0x5a; 4]);
        assert_eq!(result.iter().filter(|&&v| v != 0).count(), 8);
        parts[0].3.Offset = MIN_ENTRY as u64 - 1;
        assert!(unsafe { snapshot(data.as_ptr(), data.len(), &parts) }.is_none());
    }
    #[test]
    #[ignore = "isolated R33 native worker; runtime and fixture required"]
    fn native_worker_roundtrip_r33() {
        use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
        let root = PathBuf::from(std::env::var_os("NEXTGEN_R31_FIXTURES").unwrap());
        let dll = root.join("dstorage.dll");
        let bytes = fs::read(root.join("raw.bin")).unwrap();
        let dir = root.join("r33-worker-cache");
        let key = *blake3::hash(&bytes).as_bytes();
        let mut device: Option<ID3D12Device> = None;
        unsafe { D3D12CreateDevice(None, D3D_FEATURE_LEVEL_12_0, &mut device) }.unwrap();
        let rt = Runtime::start(device.unwrap(), dir.clone(), dll, || LIVE_CAP, false).unwrap();
        let wait = std::time::Instant::now();
        let permit = loop {
            if let Some(p) = rt.reserve() { break p; }
            assert!(wait.elapsed() < Duration::from_secs(10), "worker unavailable");
            std::thread::sleep(Duration::from_millis(10));
        };
        let size = bytes.len();
        rt.submit(permit, key, bytes.clone());
        let resource = loop {
            if let Some(r) = rt.take(&key, size) { break r; }
            assert!(wait.elapsed() < Duration::from_secs(45), "worker did not publish");
            std::thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(unsafe { resource.GetDesc() }.Width, size as u64);
        assert!(rt.take(&key, size).is_none(), "ready buffer must be one-shot");
        assert_eq!(fs::read(slot(&dir, &key)).unwrap(), bytes);
        let live = unsafe { nextgen_cache_live_bytes() };
        assert!(live >= size as u64 && live <= LIVE_CAP);
        drop(resource);
        let released = std::time::Instant::now();
        while unsafe { nextgen_cache_live_bytes() } != 0 {
            assert!(released.elapsed() < Duration::from_secs(5), "lifetime tag not released");
            std::thread::sleep(Duration::from_millis(10));
        }
        println!("R33_WORKER verified={size} live={live} released=0 one_shot=true");
    }
    #[test]
    fn adaptive_native_capacity_boundaries() {
        for (room, cap) in [(0, 0), (511, 0), (512, 4), (767, 4),
                            (768, 8), (1023, 8), (1024, 16), (4096, 16)] {
            assert_eq!(cap_for_headroom(room * MIB), cap * MIB);
        }
        assert_eq!(cap_for_headroom(u64::MAX), LIVE_CAP);
    }
    #[test]
    fn gdeflate_savings_gate() {
        assert!(worthwhile(262144, 196608));
        assert!(!worthwhile(262144, 196609));
        assert!(!worthwhile(262144, 0));
        assert!(!worthwhile(1, 1));
    }
    #[test]
    #[ignore = "isolated R34 GDeflate worker; runtime and fixture required"]
    fn native_worker_gdeflate_r34() {
        use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
        let root = PathBuf::from(std::env::var_os("NEXTGEN_R31_FIXTURES").unwrap());
        let dll = root.join("dstorage.dll");
        let bytes = fs::read(root.join("raw.bin")).unwrap();
        let dir = root.join("r34-worker-cache");
        let key = *blake3::hash(&bytes).as_bytes();
        let mut device: Option<ID3D12Device> = None;
        unsafe { D3D12CreateDevice(None, D3D_FEATURE_LEVEL_12_0, &mut device) }.unwrap();
        let rt = Runtime::start(device.unwrap(), dir.clone(), dll, || LIVE_CAP, true).unwrap();
        let wait = std::time::Instant::now();
        let permit = loop {
            if let Some(p) = rt.reserve() { break p; }
            assert!(wait.elapsed() < Duration::from_secs(10), "worker unavailable");
            std::thread::sleep(Duration::from_millis(10));
        };
        let size = bytes.len();
        rt.submit(permit, key, bytes.clone());
        let resource = loop {
            if let Some(r) = rt.take(&key, size) { break r; }
            assert!(wait.elapsed() < Duration::from_secs(45), "worker did not publish");
            std::thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(unsafe { resource.GetDesc() }.Width, size as u64);
        assert!(rt.take(&key, size).is_none(), "ready buffer must be one-shot");
        let path = slot(&dir, &key);
        let stored = fs::metadata(&path).unwrap().len();
        assert!(worthwhile(size, stored));
        assert!(marker_matches(&path.with_extension("key"), &key, &compressed_digest(&mut open_guard(&path).unwrap(), stored).unwrap()));
        // A second request exercises persistent compressed slot reuse.
        let start = std::time::Instant::now();
        let permit = loop {
            if let Some(p) = rt.reserve() { break p; }
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(10));
        };
        rt.submit(permit, key, bytes.clone());
        let second = loop {
            if let Some(r) = rt.take(&key, size) { break r; }
            assert!(start.elapsed() < Duration::from_secs(45));
            std::thread::sleep(Duration::from_millis(10));
        };
        drop(second);
        let live = unsafe { nextgen_cache_live_bytes() };
        assert!(live >= size as u64 && live <= LIVE_CAP);
        drop(resource);
        let released = std::time::Instant::now();
        while unsafe { nextgen_cache_live_bytes() } != 0 {
            assert!(released.elapsed() < Duration::from_secs(5), "lifetime tag not released");
            std::thread::sleep(Duration::from_millis(10));
        }
        println!("R34_WORKER verified={size} stored={stored} live={live} released=0 reuse=true");
    }
}

#[cfg(test)]
#[test]
fn nextgen_r53_digest_marker() {
    let dir = std::env::temp_dir().join(format!("nextgen-r53-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("data");
    let marker = dir.join("key");
    let key = [7u8;32];
    fs::write(&path, b"abc").unwrap();
    let digest = compressed_digest(&mut open_guard(&path).unwrap(), 3).unwrap();
    let mut record = [0u8;64];
    record[..32].copy_from_slice(&key);
    record[32..].copy_from_slice(&digest);
    fs::write(&marker, record).unwrap();
    assert!(marker_matches(&marker, &key, &digest));
    fs::write(&path, b"abd").unwrap();
    assert!(!marker_matches(&marker, &key, &compressed_digest(&mut open_guard(&path).unwrap(),3).unwrap()));
    fs::write(&marker, key).unwrap();
    assert!(!marker_matches(&marker, &key, &digest));
    fs::remove_dir_all(dir).unwrap();
}
