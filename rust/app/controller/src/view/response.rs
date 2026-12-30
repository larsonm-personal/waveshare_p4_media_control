//! Encode each public drawing once. The only cached bytes are the array
//! produced from the frame. Session state, controls and labels come from
//! the current response, even when two viewers share a picture.
use super::{FrameView, ViewerFrame, commands::Commands};
use crate::prelude::*;
use puck_policy::room::View;

#[derive(PartialEq, Eq)]
pub struct EncodedCommands(Box<[u8]>);

pub struct DialBody {
    pub serial: u64,
    pub bytes: Vec<u8>,
}

/// Previews are already JSON when the HTTP task gets them. Keep the bytes
/// private so a caller cannot accidentally send an incomplete page.
pub struct PreviewBody(Vec<u8>);

impl PreviewBody {
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

/// Render in schedule order, then emit the same sorted object as the editor.
/// Several Settings windows share one key. Keep only their serialized form.
#[derive(Default)]
pub(super) struct PreviewPages(std::collections::BTreeMap<String, Vec<u8>>);

impl PreviewPages {
    pub fn add(&mut self, title: String, view: FrameView<'_>) -> Result<()> {
        let group = self.0.entry(title).or_default();
        if !group.is_empty() {
            group.push(b',');
        }
        serde_json::to_writer(group, &Commands(view)).map_err(|_| ENCODE_ERROR.into())
    }

    pub fn finish(self) -> Result<PreviewBody> {
        let mut capacity = 2;
        for (title, group) in &self.0 {
            capacity += title.len() + group.len() + 6;
        }
        let mut bytes = Vec::with_capacity(capacity);
        bytes.push(b'{');
        for (title, group) in self.0 {
            if bytes.len() > 1 {
                bytes.push(b',');
            }
            serde_json::to_writer(&mut bytes, &title).map_err(|_| ENCODE_ERROR)?;
            bytes.extend_from_slice(b":[");
            bytes.extend_from_slice(&group);
            bytes.push(b']');
        }
        bytes.push(b'}');
        Ok(PreviewBody(bytes))
    }
}

impl EncodedCommands {
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    pub fn new(frame: &ViewerFrame) -> Self {
        let drawing = serde_json::to_vec(&Commands(frame.commands())).expect("checked drawing");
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
