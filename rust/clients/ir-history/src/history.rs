//! Read-only subset of the closet node's history actions. Never use the
//! unnumbered raw event to infer that two presses are independent.
use crate::link;
use crate::receive::Stop;
use bounded_json::{Kind, Options, Slot, Value, parse};
use esphome_client::{EspHomeClient, types::*};
use ir_records::{CaptureId, MAX_TIMINGS, MIN_TIMINGS};

const ACTIONS: [(&str, &[&str]); 3] = [
    ("ir_history", &["limit"]),
    ("ir_since", &["after_id"]),
    ("ir_get", &["capture_id", "offset"]),
];

pub struct History {
    client: EspHomeClient,
    keys: [u32; 3],
    call: u32,
}

fn number(row: Value<'_>, field: &str) -> Result<u32, Stop> {
    row.get(field)
        .and_then(|v| v.integer())
        .and_then(|v| u32::try_from(v).ok())
        .ok_or(Stop::Invalid)
}

fn size(row: Value<'_>) -> Result<usize, Stop> {
    let n = number(row, "length")? as usize;
    if !(MIN_TIMINGS..=MAX_TIMINGS).contains(&n) {
        return Err(Stop::Invalid);
    }
    Ok(n)
}

fn fresh(row: Value<'_>) -> Result<(), Stop> {
    match row.get("similar").and_then(|v| v.as_bool()) {
        Some(false) => Ok(()),
        Some(true) => Err(Stop::Repeat),
        None => Err(Stop::Invalid),
    }
}

struct Reply(Vec<u8>);
impl Reply {
    fn read<T>(&self, decode: impl FnOnce(Value<'_>) -> Result<T, Stop>) -> Result<T, Stop> {
        // One metadata list (up to eight items) or a 96-word page.
        let mut bytes = vec![0; 2048];
        let mut slots = vec![Slot::default(); 192];
        let row = parse(&self.0, &mut bytes, &mut slots, Options::default())
            .map_err(|_| Stop::Invalid)?;
        if row.get("error").is_some() {
            return Err(Stop::Invalid);
        }
        decode(row)
    }
}

pub struct Cursor {
    boot: u32,
    after: u32,
}

impl Cursor {
    pub fn accept(&mut self, id: CaptureId) {
        self.after = id.parts().1;
    }
}

pub struct Press {
    pub id: CaptureId,
    pub length: usize,
    pub age_ms: u32,
}

impl History {
    pub async fn open(port: u16) -> Result<Self, Stop> {
        let mut client = link::enumerate_port(port).await.map_err(|err| match err {
            link::LinkError::Rejected => Stop::Peer,
            link::LinkError::Unavailable => Stop::Offline,
        })?;
        let mut keys = [0; 3];
        let mut seen = Vec::new();
        for _ in 0..64 {
            match client.try_read().await.map_err(|_| Stop::Offline)? {
                EspHomeMessage::ListEntitiesServicesResponse(s) => {
                    // Reject even an unrelated service that shares a selected
                    // key. Positional integer arguments must match the YAML.
                    if s.key == 0 || seen.contains(&s.key) {
                        return Err(Stop::Peer);
                    }
                    seen.push(s.key);
                    let Some(i) = ACTIONS.iter().position(|(name, _)| *name == s.name) else {
                        continue;
                    };
                    let names = ACTIONS[i].1;
                    if keys[i] != 0
                        || s.supports_response != SupportsResponseType::SupportsResponseOnly as i32
                        || s.args.len() != names.len()
                        || !s
                            .args
                            .iter()
                            .zip(names)
                            .all(|(a, n)| a.name == *n && a.r#type == ServiceArgType::Int as i32)
                    {
                        return Err(Stop::Peer);
                    }
                    keys[i] = s.key;
                }
                EspHomeMessage::ListEntitiesDoneResponse(_) if !keys.contains(&0) => {
                    return Ok(Self {
                        client,
                        keys,
                        call: 0,
                    });
                }
                EspHomeMessage::ListEntitiesDoneResponse(_)
                | EspHomeMessage::DisconnectRequest(_) => return Err(Stop::Peer),
                _ => {}
            }
        }
        Err(Stop::Peer)
    }

    async fn request(&mut self, action: usize, args: &[i32]) -> Result<Reply, Stop> {
        self.call = self.call.checked_add(1).ok_or(Stop::Invalid)?;
        self.client
            .try_write(ExecuteServiceRequest {
                key: self.keys[action],
                args: args
                    .iter()
                    .map(|&int| ExecuteServiceArgument {
                        int,
                        ..Default::default()
                    })
                    .collect(),
                call_id: self.call,
                return_response: true,
            })
            .await
            .map_err(|_| Stop::Offline)?;
        let EspHomeMessage::ExecuteServiceResponse(reply) =
            self.client.try_read().await.map_err(|_| Stop::Offline)?
        else {
            return Err(Stop::Invalid);
        };
        if reply.call_id != self.call || !reply.success || reply.response_data.len() > 2048 {
            return Err(Stop::Invalid);
        }
        Ok(Reply(reply.response_data))
    }

    /// Discard anything already present when a prompt is armed.
    pub async fn arm(&mut self, prior: Option<&Cursor>) -> Result<Cursor, Stop> {
        self.request(0, &[1]).await?.read(|row| {
            let boot = number(row, "boot")?;
            let after = number(row, "last_id")?;
            if prior.is_some_and(|p| p.boot != boot || p.after > after) {
                return Err(Stop::Restart);
            }
            if boot > i32::MAX as u32 || after >= i32::MAX as u32 {
                return Err(Stop::Invalid);
            }
            Ok(Cursor { boot, after })
        })
    }

    pub async fn next(&mut self, cursor: &Cursor) -> Result<Option<Press>, Stop> {
        self.request(1, &[cursor.after as i32]).await?.read(|row| {
            if number(row, "boot")? != cursor.boot {
                return Err(Stop::Restart);
            }
            let items = row
                .get("items")
                .filter(|v| v.kind() == Kind::Array)
                .ok_or(Stop::Invalid)?;
            let last = number(row, "last_id")?;
            if items.count() == 0 && last == cursor.after {
                return Ok(None);
            }
            // Never pick a winner from a backlog or accept a dropped slot.
            if items.count() != 1 {
                return Err(Stop::Invalid);
            }
            let item = items.at(0).ok_or(Stop::Invalid)?;
            let seq = number(item, "id")?;
            if seq <= cursor.after {
                return Err(Stop::Duplicate);
            }
            if seq != cursor.after + 1 || seq != last {
                return Err(Stop::Invalid);
            }
            fresh(item)?;
            Ok(Some(Press {
                id: CaptureId::new(cursor.boot, seq).map_err(|_| Stop::Invalid)?,
                length: size(item)?,
                age_ms: number(item, "age_ms")?,
            }))
        })
    }

    pub async fn page(&mut self, press: &Press, raw: &mut Vec<i32>) -> Result<(), Stop> {
        let (boot, id) = press.id.parts();
        let offset = raw.len();
        self.request(2, &[id as i32, offset as i32])
            .await?
            .read(|row| {
                if number(row, "boot")? != boot {
                    return Err(Stop::Restart);
                }
                if number(row, "id")? != id || size(row)? != press.length {
                    return Err(Stop::Invalid);
                }
                fresh(row)?;
                let part = row
                    .get("timings_us")
                    .filter(|v| v.kind() == Kind::Array)
                    .ok_or(Stop::Invalid)?;
                let end = (offset + 96).min(press.length);
                let expected = if end == press.length { -1 } else { end as i64 };
                if part.count() != end - offset
                    || row.get("next_offset").and_then(|v| v.integer()) != Some(expected)
                {
                    return Err(Stop::Invalid);
                }
                for t in part.elements() {
                    raw.push(
                        t.integer()
                            .and_then(|x| i32::try_from(x).ok())
                            .ok_or(Stop::Invalid)?,
                    );
                }
                Ok(())
            })
    }
}
