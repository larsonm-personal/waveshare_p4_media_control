use super::{abi::*, transfer::Transfer};
use puck_policy::{
    bindings::{self, Action, Device},
    regions::MAX_REGIONS,
};

pub(super) fn review(t: &Transfer<'_>) -> Result<PkReply, u32> {
    t.bare()?;
    let invalid = PK_STATUS_INVALID;
    if t.batch.output.bytes != 0 {
        return Err(invalid);
    }
    // SAFETY: the native adapter owns the entire record and all UTF-8 spans
    // until this call returns. All bit patterns of the fixed records are valid.
    let p = unsafe { t.input::<PkHandset>() }?;
    let family = match p.device {
        PK_FAMILY_RECEIVER => Device::Receiver,
        PK_FAMILY_TV => Device::Tv,
        PK_FAMILY_DISC => Device::Disc,
        PK_FAMILY_SHIELD => Device::Shield,
        _ => return Err(invalid),
    };
    if !bindings::selected(
        family,
        t.text(p.role, 8)?,
        t.text(p.id, 64)?,
        p.revision,
        t.text(p.expected, 64)?,
        p.wanted,
    ) {
        return Err(invalid);
    }
    let rows = unsafe { t.slice::<PkAssignment>(p.bindings, MAX_REGIONS) }?;
    if rows.is_empty() || rows.len() != p.count as usize {
        return Err(invalid);
    }
    for (i, row) in rows.iter().enumerate() {
        let action = match row.action {
            PK_ASSIGNMENT_KEY => Action::Key,
            PK_ASSIGNMENT_UNAVAILABLE => Action::Unavailable,
            PK_ASSIGNMENT_TVINPUT => Action::TvInput,
            PK_ASSIGNMENT_RECEIVERINPUT => Action::ReceiverInput,
            PK_ASSIGNMENT_RECEIVERVOLUME => Action::ReceiverVolume,
            PK_ASSIGNMENT_RECEIVERCOMPRESSION => Action::ReceiverCompression,
            PK_ASSIGNMENT_INFRARED => Action::Infrared,
            _ => return Err(invalid),
        };
        let id = t.text(row.id, 64)?;
        if row.slot as usize != i + 1
            || !bindings::valid(
                family,
                action,
                id,
                t.text(row.label, 160)?,
                t.text(row.value, 160)?,
            )
        {
            return Err(invalid);
        }
        for previous in &rows[..i] {
            if previous.id.bytes == id.len() && t.text(previous.id, 64)? == id {
                return Err(invalid);
            }
        }
    }
    Ok(PkReply::default())
}
