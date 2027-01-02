//! Only the in-process test node can be addressed. No discovery, plaintext
//! path, subscription, external command file or configurable destination.
use esphome_client::{EspHomeClient, types::*};
use tokio::time::{Instant, timeout_at};

pub const FRAME: &[i32] = &[510, -70000, 510, -520, 510];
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
    let mut client = crate::link::enumerate().await.map_err(|err| match err {
        crate::link::LinkError::Rejected => Delivery::Rejected,
        crate::link::LinkError::Unavailable => Delivery::Unavailable,
    })?;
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
