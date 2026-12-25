//! Allocator memory trimming for background sessions.
//!
//! We keep the system allocator and only ask the C library to release free
//! pages back to the OS after suspend has dropped the large caches. On glibc
//! this is `malloc_trim(0)`; every other supported target keeps its allocator
//! untouched and treats trimming as a no-op. This never replaces the global
//! allocator.

#[cfg(all(target_os = "linux", target_env = "gnu"))]
mod platform {
    #[link(name = "c")]
    unsafe extern "C" {
        fn malloc_trim(pad: usize) -> i32;
    }

    pub(super) fn trim() -> bool {
        // SAFETY: malloc_trim only asks glibc to release free heap pages; it is
        // safe to call from any thread and does not invalidate live memory.
        unsafe { malloc_trim(0) != 0 }
    }
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
mod platform {
    pub(super) fn trim() -> bool {
        false
    }
}

/// Asks the allocator to return free pages to the operating system. Safe to
/// call from a blocking worker; on unsupported targets this is a no-op.
pub(crate) fn trim_allocator() {
    let _ = platform::trim();
}

/// Whether this build has a real allocator trim implementation.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn trim_supported() -> bool {
    cfg!(all(target_os = "linux", target_env = "gnu"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trim_allocator_is_callable_on_every_target() {
        // Allocate and release a chunk so there is something free to trim.
        let mut block: Vec<u8> = vec![7u8; 64 * 1024];
        block.clear();
        drop(block);
        trim_allocator();
    }

    #[test]
    fn trim_support_matches_platform_cfg() {
        #[cfg(all(target_os = "linux", target_env = "gnu"))]
        assert!(trim_supported());
        #[cfg(not(all(target_os = "linux", target_env = "gnu")))]
        assert!(!trim_supported());
    }
}
