//! ESP-IDF Webmin adapter and the signed probe's response reader.
#[cfg(any(test, all(target_os = "espidf", feature = "ota")))]
pub(crate) mod response;

#[cfg(any(
    test,
    all(
        target_os = "espidf",
        any(feature = "ota", feature = "board", feature = "live")
    )
))]
pub(crate) mod certificate;
#[cfg(all(
    target_os = "espidf",
    any(feature = "board", feature = "network-trial")
))]
pub(crate) mod phone;
#[cfg(target_os = "espidf")]
pub mod sdk;
#[cfg(all(target_os = "espidf", any(feature = "board", feature = "live")))]
pub mod web;
