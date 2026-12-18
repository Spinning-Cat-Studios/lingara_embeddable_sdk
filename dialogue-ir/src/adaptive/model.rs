//! The NPC's model (ADR 18.12.26b §5): what it wants, how hard, and which
//! topics the player has raised. Every number is an integer, so the same
//! inputs give the same model on every platform. A run keeps it in its
//! snapshot beside the frontier; at most 8 drives and 16 topics.

use serde::{Deserialize, Serialize};

use super::AdaptiveDialogue;
use crate::limits::{MAX_AGENDA, SCORE_SCALE};

/// One run's model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct NpcModel {
    /// One per declared drive, in declaration order.
    pub drives: Vec<DriveState>,
    /// One per procedural topic, in spec order.
    pub topics: Vec<TopicMark>,
    /// Drive ids, best first, at most `MAX_AGENDA`.
    pub agenda: Vec<String>,
    /// The agenda the last plan request carried: what a shift is measured against.
    pub carried: Vec<String>,
}

/// A drive's standing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct DriveState {
    /// The goal or topic id the drive names.
    pub id: String,
    /// The weight on `0..=SCORE_SCALE`, mapped once.
    pub base: u16,
    pub score: u16,
    /// Its goal met or its topic exhausted: scores 0, never returns.
    pub settled: bool,
}

/// What the player has made of one topic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct TopicMark {
    pub id: String,
    pub state: TopicState,
    /// How many of the player's lines bore on it.
    pub raised: u8,
}

/// `Open` until the player raises it, `Exhausted` after `EXHAUSTED_AFTER` raises.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum TopicState {
    Open,
    Raised,
    Exhausted,
}

impl NpcModel {
    /// Each weight mapped once onto `0..=SCORE_SCALE`, half away from zero and
    /// clamped, as `Seat::npc` maps an initiative; every topic `Open`; the
    /// agenda computed; nothing carried yet.
    pub fn start(doc: &AdaptiveDialogue) -> NpcModel {
        let drives: Vec<DriveState> = doc
            .adaptive
            .drives
            .iter()
            .map(|drive| {
                let x = drive.weight.as_f64().unwrap_or(0.0);
                let base = (x * f64::from(SCORE_SCALE)).round().clamp(0.0, f64::from(SCORE_SCALE)) as u16;
                DriveState { id: drive.id().to_string(), base, score: base, settled: false }
            })
            .collect();
        let topics = doc.base.procedural.topics.iter().map(|t| TopicMark { id: t.id.clone(), state: TopicState::Open, raised: 0 });
        let agenda = agenda(&drives);
        NpcModel { drives, topics: topics.collect(), agenda, carried: Vec::new() }
    }

    /// The agenda a plan request is about to carry becomes the base a shift
    /// is measured against. Called on every plan request, whatever its reason.
    pub fn mark_carried(mut self) -> NpcModel {
        self.carried = self.agenda.clone();
        self
    }
}

/// The unsettled drives above 0, highest score first, ties in declaration
/// order (a stable sort), cut to `MAX_AGENDA`.
pub(super) fn agenda(drives: &[DriveState]) -> Vec<String> {
    let mut live: Vec<&DriveState> = drives.iter().filter(|d| !d.settled && d.score > 0).collect();
    live.sort_by_key(|d| std::cmp::Reverse(d.score));
    live.into_iter().take(MAX_AGENDA).map(|d| d.id.clone()).collect()
}
