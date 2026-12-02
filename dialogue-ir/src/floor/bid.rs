//! Each member's wish to speak (ADR 2.12.26k §2): a pure function of its own view.

use serde::{Deserialize, Serialize};

use super::{Role, SeatView};

/// How much a member wants the next line, 0..=100. 0 is "I will not speak";
/// only [`Bid::claim`] reaches 100.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bid {
    pub urge: u8,
}

/// An addressed NPC's urge: it answers unless the player claims.
const ADDRESSED: u8 = 99;
/// The most a silent NPC's urge grows to.
const CAP: u32 = 95;
/// What each silent line adds.
const PER_SILENT_LINE: u32 = 10;

impl Bid {
    /// The player taking the next turn: the caller replaces the player seat's
    /// bid with this while the player is typing. The only urge of 100.
    pub fn claim() -> Bid {
        Bid { urge: 100 }
    }
}

/// The member's bid, the first matching row deciding: a player seat 0; the
/// member who spoke last, with someone else present, 0; an addressed NPC 99;
/// otherwise `min(95, 1 + initiative / 2 + 10 × turns_since_spoke)`.
pub fn bid(view: &SeatView) -> Bid {
    if view.role == Role::Player || (view.spoke_last && view.others > 0) {
        return Bid { urge: 0 };
    }
    if view.addressed_me {
        return Bid { urge: ADDRESSED };
    }
    let urge = PER_SILENT_LINE
        .saturating_mul(view.turns_since_spoke)
        .saturating_add(1 + u32::from(view.initiative) / 2)
        .min(CAP);
    Bid { urge: urge as u8 }
}
