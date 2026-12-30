//! Encode each public drawing once. The only cached bytes are the array
//! produced from the frame. Session state, controls and labels come from
//! the current response, even when two viewers share a picture.
use super::{ViewerFrame, commands::Commands};
use crate::prelude::*;
use puck_policy::room::View;

pub struct EncodedCommands(Box<[u8]>);

pub struct DialBody {
    pub serial: u64,
    pub bytes: Vec<u8>,
}

impl EncodedCommands {
    pub fn new(frame: &ViewerFrame) -> Self {
        let drawing = serde_json::to_vec(&Commands::Snapshot(frame)).expect("checked drawing");
        Self(drawing.into_boxed_slice())
    }

    /// A conditional dial request can borrow both shared snapshots. The
    /// version, serial and pairing permission always belong to this request.
    pub fn dial(
        &self,
        controls: &Json,
        view: View,
        handsets: &impl Serialize,
        pairing: bool,
    ) -> Result<DialBody> {
        if ["version", "serial", "paint", "handsets"]
            .iter()
            .any(|key| controls.contains(key))
        {
            return Err("Duplicate dial metadata.".into());
        }
        let mut bytes = self.begin(controls)?;
        field(&mut bytes, "version", &format_args!("{}", view.controls))?;
        field(&mut bytes, "serial", &view.serial)?;
        field(&mut bytes, "paint", &view.picture)?;
        field(&mut bytes, "handsets", handsets)?;
        bytes.push(b'}');
        field(&mut bytes, "pairing", &pairing)?;
        bytes.push(b'}');
        Ok(DialBody {
            serial: view.serial,
            bytes,
        })
    }

    /// The full dashboard can include other fields and setup forms.
    pub fn response(&self, data: Json) -> Result<DialBody> {
        let header = &data["dial"];
        let serial = header["serial"].as_u64().ok_or("No current dial")?;
        let mut bytes = self.begin(header)?;
        bytes.push(b'}');
        for (name, value) in data.fields() {
            if name != "dial" {
                field(&mut bytes, name, value)?;
            }
        }
        bytes.push(b'}');
        Ok(DialBody { serial, bytes })
    }

    /// Only object boundaries and the already serialized commands are
    /// written directly. Serde escapes and formats all variable fields.
    fn begin(&self, header: &Json) -> Result<Vec<u8>> {
        if header.contains("commands") {
            return Err("Duplicate drawing commands.".into());
        }

        let mut bytes = Vec::with_capacity(self.0.len() + 512);
        bytes.extend_from_slice(br#"{"dial":{"commands":"#);
        bytes.extend_from_slice(&self.0);
        for (name, value) in header.fields() {
            field(&mut bytes, name, value)?;
        }
        Ok(bytes)
    }
}

// In both objects the first field is already present.
const ENCODE_ERROR: &str = "Unable to encode the dial.";
fn key(bytes: &mut Vec<u8>, name: &str) -> Result<()> {
    bytes.push(b',');
    serde_json::to_writer(&mut *bytes, name).map_err(|_| ENCODE_ERROR)?;
    bytes.push(b':');
    Ok(())
}

fn field(bytes: &mut Vec<u8>, name: &str, value: &impl Serialize) -> Result<()> {
    key(bytes, name)?;
    serde_json::to_writer(bytes, value).map_err(|_| ENCODE_ERROR.into())
}
