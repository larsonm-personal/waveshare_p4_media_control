//! Device services, maintenance screens and hardware interfaces.
#[cfg(all(target_os = "espidf", feature = "panel-stats", feature = "emulator"))]
compile_error!("The PPA and DMA probes require a physical panel");
#[cfg(any(test, all(target_os = "espidf", feature = "emulator")))]
pub(crate) mod emulator;
#[cfg(any(test, all(target_os = "espidf", feature = "panel-stats")))]
mod graphics;
pub mod maintenance;
pub mod timing;
#[cfg(target_os = "espidf")]
pub mod update;
pub mod usb;
