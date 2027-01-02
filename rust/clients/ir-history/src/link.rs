//! One selected loopback appliance. The address and public test key never
//! come from the monitor. No discovery, plaintext or external fallback.
use esphome_client::{API_VERSION, EspHomeClient, types::*};

pub const ADDRESS: &str = "127.0.0.1:6053";
pub const NAME: &str = "ir-test-only";
pub const MAC: &str = "02:00:00:00:00:01";
// Public fixture only. Both endpoints use the same 32 zero bytes.
const KEY: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkError {
    Rejected,
    Unavailable,
}

pub async fn enumerate() -> Result<EspHomeClient, LinkError> {
    enumerate_port(6053).await
}
pub(crate) async fn enumerate_port(port: u16) -> Result<EspHomeClient, LinkError> {
    let mut client = EspHomeClient::builder()
        .address(&format!("127.0.0.1:{port}"))
        .key(KEY)
        .without_connection_setup()
        .connect()
        .await
        .map_err(|_| LinkError::Unavailable)?;
    client
        .try_write(HelloRequest {
            client_info: "P4 loopback".into(),
            api_version_major: API_VERSION.0,
            api_version_minor: API_VERSION.1,
        })
        .await
        .map_err(|_| LinkError::Unavailable)?;
    let EspHomeMessage::HelloResponse(hello) = client
        .try_read()
        .await
        .map_err(|_| LinkError::Unavailable)?
    else {
        return Err(LinkError::Rejected);
    };
    if hello.name != NAME || (hello.api_version_major, hello.api_version_minor) != API_VERSION {
        return Err(LinkError::Rejected);
    }
    client
        .try_write(DeviceInfoRequest {})
        .await
        .map_err(|_| LinkError::Unavailable)?;
    let EspHomeMessage::DeviceInfoResponse(device) = client
        .try_read()
        .await
        .map_err(|_| LinkError::Unavailable)?
    else {
        return Err(LinkError::Rejected);
    };
    if device.name != NAME || device.mac_address != MAC {
        return Err(LinkError::Rejected);
    }
    client
        .try_write(ListEntitiesRequest {})
        .await
        .map_err(|_| LinkError::Unavailable)?;
    Ok(client)
}
