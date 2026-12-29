//! No native identifiers or secrets. Zero issued ticket means refused.
use super::{abi::*, session::State, transfer::Transfer};
use core::mem::size_of;
use puck_policy::approval::Origin;

pub(super) fn step(state: &mut State, t: &Transfer<'_>) -> Result<PkReply, u32> {
    t.bare()?;
    // SAFETY: generated, pointer-free input with no invalid bit patterns.
    let r = unsafe { t.input::<PkReview>() }?;
    let result = t.output::<PkTicket>(size_of::<PkTicket>())?;
    let now = t.batch.now_ms;
    let review = &mut state.approvals;
    let (owner, base, op) = (r.owner, r.configuration, r.operation);
    let grant = match (r.action, r.scope, owner, base, op) {
        (PK_REVIEW_OPEN, 0, 0, 0, 0) => review.open(now),
        (PK_REVIEW_CLOSE, 0, 1.., 0, 0) => {
            review.close(owner);
            None
        }
        (PK_REVIEW_CANCEL, 0, 0, 0, 1..) => {
            review.cancel(op);
            None
        }
        (PK_REVIEW_BEGIN, _, _, 1.., 0) | (PK_REVIEW_FINISH, _, _, 1.., 1..) => {
            let origin = match (r.scope, owner) {
                (PK_SCOPE_LOCAL, 0) => Origin::Local,
                (PK_SCOPE_READ, 0) => Origin::Read,
                (PK_SCOPE_BROWSER, 1..) => Origin::Browser(owner),
                _ => return Err(PK_STATUS_INVALID),
            };
            if r.action == PK_REVIEW_BEGIN {
                review.begin(now, origin, base)
            } else {
                review.finish(now, op, origin, base)
            }
        }
        _ => return Err(PK_STATUS_INVALID),
    };
    let ticket = grant.map_or_else(PkTicket::default, |g| PkTicket {
        operation: g.id,
        deadline_ms: g.deadline,
        source: base,
    });
    // SAFETY: validated a disjoint, exact-size result before changing state.
    unsafe { result.write(ticket) };
    Ok(PkReply::default())
}
