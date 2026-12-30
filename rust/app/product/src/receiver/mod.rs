//! Synthetic Denon replies and the P4 loopback server for display trials.
#[cfg(any(
    all(not(target_os = "espidf"), feature = "graphics", feature = "fixtures"),
    feature = "loopback",
    feature = "ram-receiver"
))]
pub(crate) mod fixture;
#[cfg(all(
    target_os = "espidf",
    any(feature = "loopback", feature = "step", feature = "ram-receiver")
))]
pub(crate) mod loopback;
