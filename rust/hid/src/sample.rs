//! Synthetic input reports shared by the desktop and ESP32 test peers.
pub const CLICKER_ID: u8 = 7;
pub const BITMAP_ID: u8 = 3;
pub const VOLUME: u8 = 1;
pub const NEXT: u8 = 2;
pub const PLAY_PAUSE: u8 = 4;
pub const PREVIOUS: u8 = 8;
pub const CLICKER: &[u8] = &[
    0x05, 0x0c, 0x09, 1, 0xa1, 1, 0x85, 7, 0x15, 0, 0x25, 1, 0x09, 0xe9, 0x09, 0xb5, 0x09, 0xcd,
    0x09, 0xb6, 0x75, 1, 0x95, 4, 0x81, 2, 0x75, 4, 0x95, 1, 0x81, 3, 0xc0, 0x05, 1, 0x09, 6, 0xa1,
    1, 0x85, 2, 0x05, 7, 0x19, 0, 0x29, 0x65, 0x25, 0x65, 0x75, 8, 0x95, 1, 0x81, 0, 0xc0,
];
pub const KEYBOARD: &[u8] = &[
    0x05, 1, 0x09, 6, 0xa1, 1, 0x05, 7, 0x19, 0xe0, 0x29, 0xe7, 0x15, 0, 0x25, 1, 0x75, 1, 0x95, 8,
    0x81, 2, 0x95, 1, 0x75, 8, 0x81, 1, 0x95, 6, 0x19, 0, 0x29, 101, 0x25, 101, 0x81, 0, 0xc0,
];
/// Keyboard with separate modifier (1) and key array (2) notifications.
/// Report 3 is a consumer control and cannot establish keyboard state.
pub const SPLIT_KEYBOARD: &[u8] = &[
    0x05, 1, 0x09, 6, 0xa1, 1, 0x05, 7, 0x85, 1, 0x19, 0xe0, 0x29, 0xe7, 0x15, 0, 0x25, 1, 0x75, 1,
    0x95, 8, 0x81, 2, 0x85, 2, 0x19, 0, 0x29, 101, 0x25, 101, 0x75, 8, 0x95, 1, 0x81, 0, 0xc0,
    0x05, 0x0c, 0x09, 1, 0xa1, 1, 0x85, 3, 0x09, 0xcd, 0x25, 1, 0x81, 2, 0xc0,
];
pub const BITMAP: &[u8] = &[
    0x05, 1, 0x09, 6, 0xa1, 1, 0x85, 3, 0x05, 7, 0x19, 0xe0, 0x29, 0xe7, 0x15, 0, 0x25, 1, 0x75, 1,
    0x95, 8, 0x81, 2, 0x19, 0, 0x29, 103, 0x95, 104, 0x81, 2, 0xc0, 0x05, 0x0c, 0x09, 1, 0xa1, 1,
    0x85, 7, 0x09, 0xcd, 0x75, 1, 0x95, 1, 0x81, 2, 0x95, 7, 0x81, 1, 0xc0,
];

/// Report metadata for the offline inspector. This reads no keystrokes.
#[derive(Debug, PartialEq, Eq)]
pub struct Input {
    pub id: u8,
    pub bytes: usize,
    pub application: Option<u32>,
    pub usages: Vec<u32>,
}

pub fn inputs(data: &[u8]) -> Option<Vec<Input>> {
    use hidparser::ReportField;
    let reports = super::descriptor::reports(data)?;
    let mut result = Vec::new();
    for report in reports {
        let mut application = None;
        let mut usages = Vec::new();
        for field in &report.fields {
            let collection = match field {
                ReportField::Variable(value) => {
                    usages.push(u32::from(value.usage));
                    value.application_collection()
                }
                ReportField::Array(value) => value.application_collection(),
                _ => continue,
            };
            if let Some(c) = collection {
                application = Some(u32::from(c.usage));
            }
        }
        result.push(Input {
            id: u8::try_from(report.report_id.map_or(0, u32::from)).ok()?,
            bytes: report.size_in_bits.div_ceil(8),
            application,
            usages,
        });
    }
    Some(result)
}
