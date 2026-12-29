//! A synchronous, read-only query. The imported function cannot enqueue
//! work, reenter the session, or keep a reference to the caller.
use super::{abi::*, transfer::Transfer};
use core::mem::size_of;

pub(super) fn validate(t: &Transfer<'_>, r: &PkReceiver) -> Result<(), u32> {
    if r.present == 0 {
        return if *r == PkReceiver::default() {
            Ok(())
        } else {
            Err(PK_STATUS_INVALID)
        };
    }
    if r.present != 1
        || r.power > 1
        || r.has_db > 1
        || r.signal > 1
        || !(-1..=1).contains(&r.muted)
        || !(-1..=1).contains(&r.dynamic_eq)
        || !(-1..=1).contains(&r.loudness)
        || (r.has_db == 0 && r.half_db != 0)
        || !(-160..=36).contains(&r.half_db)
        || (r.signal == 0
            && (r.codec.bytes != 0
                || r.compression.bytes != 0
                || r.dynamic_volume.bytes != 0
                || r.loudness != -1
                || r.dynamic_eq != -1))
    {
        return Err(PK_STATUS_INVALID);
    }
    for value in [r.input, r.mode, r.codec, r.compression, r.dynamic_volume] {
        t.text(value, PK_AVR_TOKEN as usize)?;
    }
    Ok(())
}

pub(super) fn query(t: &Transfer<'_>) -> Result<PkReply, u32> {
    t.bare()?;
    // SAFETY: the only accepted request record for this tag is PkEvaluation.
    let q = unsafe { t.input::<PkEvaluation>() }?;
    validate(t, &q.current)?;
    validate(t, &q.previous)?;
    // SAFETY: the import and host schema agree on the option record.
    let choices = unsafe { t.slice::<PkOption>(q.choices, PK_AVR_LIMIT as usize) }?;
    for item in choices {
        if !(PK_PROP_POWER..=PK_PROP_KEY).contains(&item.property) {
            return Err(PK_STATUS_INVALID);
        }
        t.text(item.token, PK_AVR_TOKEN as usize)?;
    }
    let facts =
        t.output::<PkFacts>(size_of::<PkFacts>() + choices.len() * size_of::<PkVerdict>())?;
    // SAFETY: facts and the following verdicts are one aligned, checked
    // output record. The C++ adapter commits them together after validation.
    const _: () = assert!(align_of::<PkFacts>() == align_of::<PkVerdict>());
    let status = unsafe {
        pk_avr_eval(
            &q.current,
            &q.previous,
            choices.as_ptr(),
            choices.len() as u32,
            facts,
            facts.add(1).cast(),
        )
    };
    if status != PK_STATUS_OK {
        return Err(status);
    }
    Ok(PkReply::default())
}
