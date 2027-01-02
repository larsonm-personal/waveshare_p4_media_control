//! Disposable ESP-IDF image, with no radio, NVS or physical IR output.
use std::ffi::c_void;

#[repr(C)]
struct EventConfig {
    max_fds: usize,
}

unsafe extern "C" {
    fn esp_netif_init() -> i32;
    fn esp_event_loop_create_default() -> i32;
    fn esp_vfs_eventfd_register(config: *const EventConfig) -> i32;
    fn esp_get_free_heap_size() -> u32;
    fn esp_get_minimum_free_heap_size() -> u32;
    fn uxTaskGetStackHighWaterMark(task: *mut c_void) -> u32;
}

fn memory(label: &str) {
    // SAFETY: Read-only SDK measurements. Null selects the running task.
    let (free, low, stack) = unsafe {
        (
            esp_get_free_heap_size(),
            esp_get_minimum_free_heap_size(),
            uxTaskGetStackHighWaterMark(std::ptr::null_mut()),
        )
    };
    println!("IR memory {label} free={free} low={low} stack_free={stack}");
}

#[unsafe(no_mangle)]
pub extern "C" fn app_main() {
    // SAFETY: This standalone image owns startup. The SDK copies the
    // single-field eventfd configuration before the call returns.
    unsafe {
        assert_eq!(esp_netif_init(), 0);
        assert_eq!(esp_event_loop_create_default(), 0);
        assert_eq!(esp_vfs_eventfd_register(&EventConfig { max_fds: 2 }), 0);
    }
    memory("start");
    #[cfg(feature = "matching")]
    crate::matching::run();
    #[cfg(feature = "connection")]
    {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        memory("runtime");
        #[cfg(feature = "loopback")]
        crate::check(&runtime);
        #[cfg(feature = "receive")]
        if !crate::rehearsal::run(&runtime) {
            println!("IR check cancelled");
            return;
        }
        #[cfg(all(feature = "client", not(feature = "loopback")))]
        {
            let result = runtime.block_on(crate::client::trial());
            println!("IR local result {result:?}");
            assert_eq!(result, crate::client::Delivery::Unavailable);
        }
        memory("client");
    }
    memory("finish");
    println!("IR direct check passed");
}
