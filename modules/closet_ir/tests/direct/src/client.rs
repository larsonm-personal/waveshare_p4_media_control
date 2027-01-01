//! Only the in-process test node can be addressed. No discovery, plaintext
//! path, subscription, external command file or configurable destination.
use esphome_client::{API_VERSION, EspHomeClient, types::*};
use tokio::time::{Instant, timeout_at};

pub const ADDRESS: &str = "127.0.0.1:6053";
pub const NAME: &str = "ir-test-only";
pub const MAC: &str = "02:00:00:00:00:01";
pub const FRAME: &[i32] = &[510, -70000, 510, -520, 510];
// Public fixture only. Both endpoints use the same 32 zero bytes.
const KEY: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    Unavailable,
    Rejected,
    Cancelled,
    Submitted,
    Uncertain,
}

struct Selected {
    client: EspHomeClient,
    key: u32,
    device: u32,
}

async fn prepare() -> Result<Selected, Delivery> {
    let mut client = EspHomeClient::builder()
        .address(ADDRESS)
        .key(KEY)
        .without_connection_setup()
        .connect()
        .await
        .map_err(|_| Delivery::Unavailable)?;
    client
        .try_write(HelloRequest {
            client_info: "P4 loopback".into(),
            api_version_major: API_VERSION.0,
            api_version_minor: API_VERSION.1,
        })
        .await
        .map_err(|_| Delivery::Unavailable)?;
    let EspHomeMessage::HelloResponse(hello) =
        client.try_read().await.map_err(|_| Delivery::Unavailable)?
    else {
        return Err(Delivery::Rejected);
    };
    if hello.name != NAME || (hello.api_version_major, hello.api_version_minor) != API_VERSION {
        return Err(Delivery::Rejected);
    }
    client
        .try_write(DeviceInfoRequest {})
        .await
        .map_err(|_| Delivery::Unavailable)?;
    let EspHomeMessage::DeviceInfoResponse(device) =
        client.try_read().await.map_err(|_| Delivery::Unavailable)?
    else {
        return Err(Delivery::Rejected);
    };
    if device.name != NAME || device.mac_address != MAC {
        return Err(Delivery::Rejected);
    }
    client
        .try_write(ListEntitiesRequest {})
        .await
        .map_err(|_| Delivery::Unavailable)?;
    let mut output = None;
    for _ in 0..64 {
        match client.try_read().await.map_err(|_| Delivery::Unavailable)? {
            EspHomeMessage::ListEntitiesInfraredResponse(ir) if ir.capabilities & 1 != 0 => {
                if ir.disabled_by_default || ir.key == 0 || output.is_some() {
                    return Err(Delivery::Rejected);
                }
                output = Some((ir.key, ir.device_id));
            }
            EspHomeMessage::ListEntitiesDoneResponse(_) => {
                let (key, device) = output.ok_or(Delivery::Rejected)?;
                return Ok(Selected {
                    client,
                    key,
                    device,
                });
            }
            EspHomeMessage::DisconnectRequest(_) => return Err(Delivery::Unavailable),
            _ => {}
        }
    }
    Err(Delivery::Rejected)
}

pub async fn send(deadline: Instant, mut current: impl FnMut() -> bool) -> Delivery {
    if !current() || Instant::now() >= deadline {
        return Delivery::Cancelled;
    }
    let selected = timeout_at(deadline, prepare()).await;
    let mut selected = match selected {
        Ok(Ok(v)) => v,
        Ok(Err(reason)) => return reason,
        Err(_) => return Delivery::Unavailable,
    };
    let command = InfraredRfTransmitRawTimingsRequest {
        device_id: selected.device,
        key: selected.key,
        carrier_frequency: 38000,
        repeat_count: 1,
        timings: FRAME.to_vec(),
        modulation: 0,
    };
    if !current() || Instant::now() >= deadline {
        return Delivery::Cancelled;
    }
    // After handing bytes to the transport, even a timeout can mean a
    // physical transmission. Neither result authorizes a repeat.
    match timeout_at(deadline, selected.client.try_write(command)).await {
        Ok(Ok(())) => Delivery::Submitted,
        _ => Delivery::Uncertain,
    }
}

#[cfg(not(feature = "loopback"))]
pub async fn trial() -> Delivery {
    send(Instant::now() + std::time::Duration::from_secs(5), || true).await
}
