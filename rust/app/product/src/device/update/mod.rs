//! The ESP-IDF implementation of the update target. Protocols and approval
//! state are independent of the SDK in puck-update.
mod esp;
mod sdk;
pub use esp::Esp;
