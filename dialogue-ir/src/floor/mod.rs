//! Who speaks next when a conversation has more than two members (ADR
//! 2.12.26k). Each member computes how much it wants the floor from its own
//! view ([`view_for`], [`bid`]); one pure function picks a speaker
//! ([`arbitrate`]); and [`record`] advances the floor once that line has
//! finished. It counts lines, never seconds: timing is the caller's.

mod arbitrate;
mod bid;

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::NpcProfile;
use crate::limits::MAX_SEATS;

pub use arbitrate::arbitrate;
pub use bid::{Bid, bid};

/// A conversation's member. NPC ids are `NpcProfile::id`; the player is one reserved id.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ParticipantId(String);

impl ParticipantId {
    /// The one id a player seat holds, and no NPC seat may.
    pub const PLAYER: &'static str = "player";

    pub fn new(id: impl Into<String>) -> Self {
        ParticipantId(id.into())
    }

    pub fn player() -> Self {
        ParticipantId(Self::PLAYER.to_string())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Whether a seat is the person at the keyboard or an NPC.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Player,
    Npc,
}

/// One member's place at the table.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Seat {
    pub id: ParticipantId,
    pub role: Role,
    /// 0..=100, mapped from `Disposition::initiative` once ([`Seat::npc`]).
    pub initiative: u8,
    /// The turn number its last line was recorded at.
    pub last_spoke: Option<u32>,
    /// The turn number it joined at; [`join`] sets it.
    pub joined: u32,
}

impl Seat {
    /// An NPC's seat, its initiative mapped once onto 0..=100: half away from
    /// zero, clamped, an absent or unreadable member read as
    /// [`crate::disposition::ABSENT`].
    pub fn npc(profile: &NpcProfile) -> Seat {
        let x = profile
            .disposition
            .as_ref()
            .and_then(|d| d.initiative.as_f64())
            .unwrap_or(crate::disposition::ABSENT);
        let initiative = (x * 100.0).round().clamp(0.0, 100.0) as u8;
        Seat { id: ParticipantId::new(profile.id.clone()), role: Role::Npc, initiative, last_spoke: None, joined: 0 }
    }

    /// The player's seat. Its initiative is 0: the player's bid never reads it.
    pub fn player() -> Seat {
        Seat { id: ParticipantId::player(), role: Role::Player, initiative: 0, last_spoke: None, joined: 0 }
    }
}

/// The conversation as the floor sees it. An empty table is `Floor::default()`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Floor {
    /// At most [`MAX_SEATS`].
    pub seats: Vec<Seat>,
    /// Lines recorded so far.
    pub turn: u32,
    pub last: Option<ParticipantId>,
    /// The last line's addressee only.
    pub addressed: Option<ParticipantId>,
}

impl Floor {
    pub(crate) fn seat(&self, id: &ParticipantId) -> Option<&Seat> {
        self.seats.iter().find(|s| &s.id == id)
    }
}

/// What one member knows when deciding whether to speak.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeatView {
    pub role: Role,
    pub initiative: u8,
    pub addressed_me: bool,
    pub spoke_last: bool,
    /// Lines recorded by others since its last line, or since it joined.
    pub turns_since_spoke: u32,
    /// Seated members other than itself.
    pub others: u8,
}

/// One finished line: who said it, and to whom (the caller decides that).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Utterance {
    pub speaker: ParticipantId,
    pub addressed: Option<ParticipantId>,
}

/// Why a change to the floor was refused. The caller's floor is unchanged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FloorError {
    /// `record` named a speaker with no seat.
    UnseatedSpeaker(ParticipantId),
    /// `join` named an id already seated.
    DuplicateSeat(ParticipantId),
    /// `join` would seat more than [`MAX_SEATS`].
    TableFull,
    /// An NPC seat may not take the reserved player id.
    ReservedId,
    /// A player seat must take the reserved player id.
    PlayerIdRequired(ParticipantId),
}

impl fmt::Display for FloorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FloorError::UnseatedSpeaker(id) => write!(f, "{} has no seat", id.as_str()),
            FloorError::DuplicateSeat(id) => write!(f, "{} is already seated", id.as_str()),
            FloorError::TableFull => write!(f, "the table holds at most {MAX_SEATS} seats"),
            FloorError::ReservedId => write!(f, "an NPC seat may not be \"{}\"", ParticipantId::PLAYER),
            FloorError::PlayerIdRequired(id) => {
                write!(f, "a player seat must be \"{}\", not {}", ParticipantId::PLAYER, id.as_str())
            }
        }
    }
}

impl std::error::Error for FloorError {}

/// Lines recorded since this seat's own line, or since it joined.
pub(crate) fn turns_since_spoke(floor: &Floor, seat: &Seat) -> u32 {
    match seat.last_spoke {
        Some(at) => floor.turn.saturating_sub(at).saturating_sub(1),
        None => floor.turn.saturating_sub(seat.joined),
    }
}

/// One member's view of the floor; `None` for an id with no seat.
pub fn view_for(floor: &Floor, id: &ParticipantId) -> Option<SeatView> {
    let seat = floor.seat(id)?;
    Some(SeatView {
        role: seat.role,
        initiative: seat.initiative,
        addressed_me: floor.addressed.as_ref() == Some(id),
        spoke_last: floor.last.as_ref() == Some(id),
        turns_since_spoke: turns_since_spoke(floor, seat),
        others: floor.seats.len().saturating_sub(1).min(u8::MAX as usize) as u8,
    })
}

/// The floor after `line` has finished: the speaker's `last_spoke` is the
/// current turn, the turn advances, and `addressed` is **replaced** (an
/// unseated or self addressee is dropped). An unseated speaker is refused.
pub fn record(floor: &Floor, line: &Utterance) -> Result<Floor, FloorError> {
    if floor.seat(&line.speaker).is_none() {
        return Err(FloorError::UnseatedSpeaker(line.speaker.clone()));
    }
    let mut next = floor.clone();
    let turn = floor.turn;
    for seat in next.seats.iter_mut().filter(|s| s.id == line.speaker) {
        seat.last_spoke = Some(turn);
    }
    next.turn = turn.saturating_add(1);
    next.last = Some(line.speaker.clone());
    next.addressed = line.addressed.clone().filter(|a| a != &line.speaker && floor.seat(a).is_some());
    Ok(next)
}

/// The floor with `seat` added: `joined` is the current turn and `last_spoke`
/// is cleared. Refuses a duplicate id, a seat past [`MAX_SEATS`], an NPC seat
/// with the reserved id, and a player seat without it.
pub fn join(floor: &Floor, seat: Seat) -> Result<Floor, FloorError> {
    let is_player_id = seat.id.as_str() == ParticipantId::PLAYER;
    match seat.role {
        Role::Npc if is_player_id => return Err(FloorError::ReservedId),
        Role::Player if !is_player_id => return Err(FloorError::PlayerIdRequired(seat.id)),
        _ => {}
    }
    if floor.seat(&seat.id).is_some() {
        return Err(FloorError::DuplicateSeat(seat.id));
    }
    if floor.seats.len() >= MAX_SEATS {
        return Err(FloorError::TableFull);
    }
    let mut next = floor.clone();
    next.seats.push(Seat { joined: floor.turn, last_spoke: None, ..seat });
    Ok(next)
}

/// The floor without `id`'s seat, cleared from `last` and `addressed`. An
/// absent id changes nothing.
pub fn leave(floor: &Floor, id: &ParticipantId) -> Floor {
    let mut next = floor.clone();
    next.seats.retain(|s| &s.id != id);
    if next.last.as_ref() == Some(id) {
        next.last = None;
    }
    if next.addressed.as_ref() == Some(id) {
        next.addressed = None;
    }
    next
}
