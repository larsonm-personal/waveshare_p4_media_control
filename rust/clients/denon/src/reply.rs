use super::*;
use crate::xml::{Document, Node};

#[derive(Clone, Copy)]
pub struct Query {
    pub path: &'static str,
    pub body: Option<&'static str>,
}
pub const IDENTITY: Query = Query {
    path: "/goform/Deviceinfo.xml",
    body: None,
};
pub const MAIN_ZONE: Query = Query {
    path: "/goform/AppCommand.xml",
    body: Some(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n<tx><cmd id=\"1\">GetAllZonePowerStatus</cmd><cmd id=\"1\">GetAllZoneSource</cmd><cmd id=\"1\">GetAllZoneVolume</cmd><cmd id=\"1\">GetAllZoneMuteStatus</cmd><cmd id=\"1\">GetSurroundModeStatus</cmd></tx>\r\n",
    ),
};
pub const INPUT_SETTINGS: Query = Query {
    path: "/goform/AppCommand.xml",
    body: Some(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n<tx><cmd id=\"1\">GetRenameSource</cmd><cmd id=\"1\">GetDeletedSource</cmd></tx>\r\n",
    ),
};
pub const SOURCE_NAMES: Query = Query {
    path: "/ajax/inputs/get_config?type=3",
    body: None,
};
pub const INPUT_ASSIGN: Query = Query {
    path: "/ajax/inputs/get_config?type=2",
    body: None,
};
pub const DIAGNOSTICS: Query = Query {
    path: "/goform/AppCommand0300.xml",
    body: Some(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n<tx><cmd id=\"3\"><name>GetAudioInfo</name><list><param name=\"signal\"></param><param name=\"fs\"></param></list></cmd><cmd id=\"3\"><name>GetVideoInfo</name><list><param name=\"hdmisigin\"></param><param name=\"hdmisigout\"></param></list></cmd><cmd id=\"3\"><name>GetSurroundParameter</name><list><param name=\"dyncomp\"></param><param name=\"loudness\"></param></list></cmd><cmd id=\"3\"><name>GetAudyssey</name><list><param name=\"dynamicvol\"></param><param name=\"dynamiceq\"></param></list></cmd><cmd id=\"3\"><name>GetInputSignal</name><list><param name=\"inputsigall\"></param></list></cmd></tx>\r\n",
    ),
};

fn parse(data: &[u8]) -> Option<Document<'_>> {
    (data.len() <= MAX_REPLY)
        .then(|| Document::parse(data))
        .flatten()
}
fn value(n: Option<Node<'_>>) -> &str {
    let Some(n) = n else { return "" };
    let s = n.text().trim_matches([' ', '\t', '\r', '\n']);
    if s.len() > 160 || s.contains(['\r', '\n', '\t']) {
        ""
    } else {
        s
    }
}
fn parameter(list: Node<'_>, key: &str) -> String {
    for p in list.named("param") {
        if p.attr("name") != Some(key) {
            continue;
        }
        if p.attr("control") == Some("0") {
            break;
        }
        let text = value(Some(p));
        if !text.bytes().all(|c| c == b'-') {
            return text.to_owned();
        }
        break;
    }
    String::new()
}
fn channels(list: Node<'_>) -> Vec<String> {
    let mut labels = Vec::new();
    for p in list.named("param") {
        if p.attr("control") != Some("2") {
            continue;
        }
        let Some(name) = p.attr("name") else { continue };
        if !matches!(
            name.as_bytes().strip_prefix(b"inputsig"),
            Some([b'a'..=b'e', b'1'..=b'4'])
        ) {
            continue;
        }
        let label = value(Some(p));
        if !(1..=5).contains(&label.len())
            || !label
                .bytes()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        {
            return Vec::new();
        }
        if !labels.iter().any(|s| s == label) {
            labels.push(label.to_owned());
        }
    }
    labels
}
pub fn model(data: &[u8]) -> Option<String> {
    let doc = parse(data)?;
    let text = value(doc.root("Device_Info")?.child("ModelName"));
    (!text.is_empty()).then(|| text.to_owned())
}
/// A private field from Deviceinfo for an operator's in-memory comparison.
/// Equality only. It cannot prove which receiver answered an HTTP request.
#[derive(PartialEq, Eq)]
pub struct InterfaceSample(u64);

pub(crate) fn interface(data: &[u8]) -> Option<InterfaceSample> {
    let doc = parse(data)?;
    let text = value(doc.root("Device_Info")?.child("MacAddress"));
    if text.len() != 12 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let address = u64::from_str_radix(text, 16).ok()?;
    let group_bit = 1 << 40; // Low bit of the first octet.
    (address != 0 && address & group_bit == 0).then_some(InterfaceSample(address))
}

pub fn inputs(device: &[u8], settings: &[u8]) -> Option<Vec<InputInfo>> {
    let info = parse(device)?;
    let root = info.root("Device_Info")?;
    let main = root
        .named("DeviceZoneCapabilities")
        .find(|z| value(z.child("Zone").and_then(|n| n.child("No"))) == "0")?;
    let list = main.child("InputSource")?.child("List")?;
    let mut inputs: Vec<_> = list
        .named("Source")
        .filter_map(|n| {
            let source = value(n.child("FuncName"));
            (!source.is_empty()).then(|| InputInfo {
                source: source.into(),
                factory_name: value(n.child("DefaultName")).into(),
                ..Default::default()
            })
        })
        .collect();
    drop(info);
    if inputs.is_empty() {
        return None;
    }
    let doc = parse(settings)?;
    for command in doc.root("rx")?.named("cmd") {
        let names = command.child("functionrename");
        let Some(list) = names.or_else(|| command.child("functiondelete")) else {
            continue;
        };
        for row in list.named("list") {
            let id = value(row.child("name"));
            let Some(input) = inputs.iter_mut().find(|x| x.source == id) else {
                continue;
            };
            if names.is_some() {
                input.label = value(row.child("rename")).into();
            } else {
                match value(row.child("use")) {
                    "0" => input.visible = Some(false),
                    "1" => input.visible = Some(true),
                    _ => {}
                }
            }
        }
    }
    Some(inputs)
}
fn indexed<'a>(node: Node<'a>, tag: &str, id: &str) -> Option<Node<'a>> {
    if id.is_empty() {
        return None;
    }
    let mut rows = node.named(tag).filter(|n| n.attr("index") == Some(id));
    let row = rows.next()?;
    rows.next().is_none().then_some(row)
}
fn hdmi(choices: Node<'_>, row: Option<Node<'_>>) -> Option<u8> {
    let port = row?.child("HDMI")?;
    if port.attr("display") == Some("0") {
        return None;
    }
    avr_control::hdmi_port(value(indexed(choices, "Item", value(Some(port)))))
}
pub fn assign(inputs: &mut [InputInfo], names: &[u8], assignments: &[u8]) -> Option<()> {
    for input in inputs.iter_mut() {
        input.hdmi_port = None;
    }
    let name_doc = parse(names)?;
    let assign_doc = parse(assignments)?;
    let table = assign_doc.root("InputAssign")?;
    let choices = table.child("SelectionList")?.child("HDMI")?.child("List")?;
    for row in name_doc.root("SourceRename")?.named("Source") {
        let factory = value(row.child("Default"));
        let Some(index) = row.attr("index") else {
            continue;
        };
        if factory.is_empty() {
            continue;
        }
        if let Some(input) = inputs.iter_mut().find(|i| i.factory_name == factory) {
            input.hdmi_port = hdmi(choices, indexed(table, "Source", index));
        }
    }
    Some(())
}

pub fn zone(data: &[u8]) -> Option<Zone> {
    let doc = parse(data)?;
    let mut parts = doc.root("rx")?.children();
    let mut next = || parts.next().filter(|n| n.name() == "cmd");
    let power = value(next()?.child("zone1"));
    let source = value(next()?.child("zone1").and_then(|v| v.child("source")));
    let volume = value(next()?.child("zone1").and_then(|v| v.child("volume")));
    let mute = value(next()?.child("zone1"));
    let sound = value(next()?.child("surround"));
    if parts.next().is_some() {
        return None;
    }
    let z = avr_control::Zone::parse(power, source, volume, mute, sound)?;
    Some(Zone {
        power: z.power,
        input: source.into(),
        db: z.volume_db,
        muted: z.muted,
        mode: sound.into(),
    })
}
pub fn signal(data: &[u8]) -> Option<Signal> {
    let doc = parse(data)?;
    let mut result = Signal::default();
    let mut known = false;
    for command in doc.root("rx")?.named("cmd") {
        let Some(list) = command.child("list") else {
            continue;
        };
        let get = |name| parameter(list, name);
        let setting = |name, limit| avr_control::parameter(&get(name), limit);
        match value(command.child("name")) {
            "GetAudioInfo" => {
                result.codec = get("signal");
                result.sample_rate = get("fs");
            }
            "GetVideoInfo" => {
                let split = |name| {
                    let input = get(name);
                    let (v, range) = avr_control::split_range(&input);
                    (v.to_owned(), range.to_owned())
                };
                (result.hdmi_in, result.hdr_in) = split("hdmisigin");
                (result.hdmi_out, result.hdr_out) = split("hdmisigout");
            }
            "GetInputSignal" => result.channels = channels(list),
            "GetSurroundParameter" => {
                result.compression = setting("dyncomp", 4).and_then(Compression::from_index);
                result.loudness = setting("loudness", 1).map(|v| v != 0);
            }
            "GetAudyssey" => {
                result.dynamic_volume =
                    setting("dynamicvol", 3).and_then(DynamicVolume::from_index);
                result.dynamic_eq = setting("dynamiceq", 1).map(|v| v != 0);
            }
            _ => continue,
        }
        known = true;
    }
    known.then_some(result)
}
