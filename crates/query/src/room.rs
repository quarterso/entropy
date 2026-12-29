//! How much a question may take: a quarter of the memory of this computer, and so much of its disk for what spills.

/// The most temporary files that the questions of one lake may fill.
pub const DISK: u64 = 20 << 30;

/// The least a question may take, also on a small computer.
const LEAST: u64 = 512 << 20;

/// Taken for the memory of a computer that does not say how much it has.
const UNKNOWN: u64 = 8 << 30;

/// A quarter of the memory of this computer, in bytes.
pub fn memory() -> usize {
    usize::try_from((physical().unwrap_or(UNKNOWN) / 4).max(LEAST)).unwrap_or(usize::MAX)
}

#[cfg(target_os = "linux")]
fn physical() -> Option<u64> {
    let info = std::fs::read_to_string("/proc/meminfo").ok()?;
    let kb: u64 = info.lines().find_map(|l| l.strip_prefix("MemTotal:"))?.trim().strip_suffix("kB")?.trim().parse().ok()?;
    kb.checked_mul(1024)
}

#[cfg(target_os = "macos")]
fn physical() -> Option<u64> {
    unsafe extern "C" {
        fn sysctlbyname(name: *const std::ffi::c_char, old: *mut std::ffi::c_void, old_len: *mut usize, new: *mut std::ffi::c_void, new_len: usize) -> std::ffi::c_int;
    }
    let (mut bytes, mut len) = (0u64, std::mem::size_of::<u64>());
    // SAFETY: the name ends with a zero, and `bytes` has the `len` bytes that are said.
    let failed = unsafe { sysctlbyname(c"hw.memsize".as_ptr(), (&raw mut bytes).cast(), &mut len, std::ptr::null_mut(), 0) };
    (failed == 0 && bytes > 0).then_some(bytes)
}

#[cfg(windows)]
fn physical() -> Option<u64> {
    /// MEMORYSTATUSEX of the Windows headers.
    #[repr(C)]
    struct Status {
        length: u32,
        load: u32,
        total: u64,
        rest: [u64; 6],
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalMemoryStatusEx(status: *mut Status) -> i32;
    }
    let mut s = Status { length: std::mem::size_of::<Status>() as u32, load: 0, total: 0, rest: [0; 6] };
    // SAFETY: `s` is the structure that the call fills, and says its own length.
    let ok = unsafe { GlobalMemoryStatusEx(&mut s) };
    (ok != 0 && s.total > 0).then_some(s.total)
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn physical() -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_budget_is_a_part_of_this_computer() {
        let m = super::memory() as u64;
        assert!(m >= super::LEAST);
        if let Some(all) = super::physical() {
            assert!(all > 1 << 28 && (m == super::LEAST || m <= all / 4));
        }
    }
}
