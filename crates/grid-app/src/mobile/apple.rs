//! G502. Reduce scheduler contention on four-performance-core Macs.
//! See docs/GRAPHICS_ARCHITECTURE.md for the System Trace and paired drives.

pub(super) fn performance_cores() -> Option<u32> {
    let mut count = 0_u32;
    let mut len = size_of_val(&count);
    // SAFETY: NUL-terminated key, writable integer with its exact byte
    // capacity and a writable length. A null new value makes this read-only.
    let result = unsafe {
        libc::sysctlbyname(
            c"hw.perflevel0.physicalcpu".as_ptr(),
            std::ptr::from_mut(&mut count).cast(),
            &mut len,
            std::ptr::null_mut(),
            0,
        )
    };
    (result == 0 && len == size_of_val(&count)).then_some(count)
}

// From the macOS SDK's sys/qos.h and pthread/qos.h. The pool is shared
// with the main schedule. Avoid the UI thread's User Interactive class.
const DEFAULT: u32 = 0x15;
const USER_INITIATED: u32 = 0x19;

unsafe extern "C" {
    fn qos_class_self() -> u32;
    fn pthread_set_qos_class_self_np(class: u32, relative_priority: i32) -> i32;
}

/// Called once on entry to each compute worker and dedicated render thread.
/// Preserve explicit classes, including higher priorities, and never pin cores.
pub(super) fn frame_thread() {
    // SAFETY: Both calls affect only the caller. Zero is a valid relative
    // priority for the public User Initiated class.
    unsafe {
        if qos_class_self() == DEFAULT {
            let error = pthread_set_qos_class_self_np(USER_INITIATED, 0);
            if error != 0 {
                eprintln!("DRIG: frame thread QoS request failed ({error})");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_qos_only_changes_default_workers() {
        std::thread::spawn(|| {
            for class in [DEFAULT, 0x11 /* Utility */, 0x21 /* User Interactive */] {
                // SAFETY: Only this disposable thread is changed, with a
                // documented class and a valid relative priority.
                assert_eq!(unsafe { pthread_set_qos_class_self_np(class, 0) }, 0);
                frame_thread();
                let expected = if class == DEFAULT { USER_INITIATED } else { class };
                // SAFETY: Reads the calling thread's current class.
                assert_eq!(unsafe { qos_class_self() }, expected);
            }
        })
        .join()
        .unwrap();
    }
}
