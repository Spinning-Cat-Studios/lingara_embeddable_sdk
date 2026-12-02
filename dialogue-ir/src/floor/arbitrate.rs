//! The one arbiter (ADR 2.12.26k §3): one speaker or none, never two.

use std::cmp::Reverse;

use super::{Bid, Floor, ParticipantId, turns_since_spoke};

/// Who speaks next: the highest urge; on a tie the member silent longest,
/// then the one who joined earliest, then the lower id. `None` when every
/// urge is 0. A bid from an unseated id is ignored, as is a second bid from
/// the same id (the first counts).
pub fn arbitrate(floor: &Floor, bids: &[(ParticipantId, Bid)]) -> Option<ParticipantId> {
    let mut seen: Vec<&ParticipantId> = Vec::with_capacity(bids.len());
    let mut best: Option<(u8, u32, Reverse<u32>, Reverse<&ParticipantId>)> = None;
    for (id, bid) in bids {
        if seen.contains(&id) {
            continue;
        }
        seen.push(id);
        let Some(seat) = floor.seat(id) else { continue };
        let key = (bid.urge, turns_since_spoke(floor, seat), Reverse(seat.joined), Reverse(id));
        if best.as_ref().is_none_or(|b| key > *b) {
            best = Some(key);
        }
    }
    best.filter(|b| b.0 > 0).map(|b| b.3.0.clone())
}
