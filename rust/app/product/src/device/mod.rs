//! Device persistence shared by the real flash driver and host fault tests.
#[cfg(all(target_os = "espidf", feature = "panel-stats", feature = "emulator"))]
compile_error!("The PPA and DMA probes require a physical panel");
#[cfg(any(test, all(target_os = "espidf", feature = "panel-stats")))]
mod graphics;
pub mod handsets;
pub mod maintenance;
pub mod records;
pub mod timing;
pub mod update;
pub mod usb;
pub mod wheel;
