//! What a step observes (ADR 18.12.26b §6). The set is closed: a goal met, and
//! which topic a line bore on. `goal_crossed` and `turn_observations` are the
//! crate's so every producer orders and dedupes one turn the same way.

use serde::{Deserialize, Serialize};

use super::AdaptiveDialogue;
use crate::floor::ParticipantId;
use crate::procedural::{AGAIN, AtomKind, EXIT, OK, PlanFragment};

/// One thing that happened on a turn, and who it came from. The speaker is
/// the player today; the type admits a cast member so a multi-NPC producer
/// adds no schema.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Observation {
    pub speaker: ParticipantId,
    pub signal: Signal,
}

/// What was observed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Signal {
    /// A goal was met on this turn, by its predicate or a judged Practise exit.
    GoalMet { goal: String },
    /// The declared topic the line bore on, or none: the turn judge's answer,
    /// `None` when no judge ran (no edges offered) or its verdict is missing.
    BearsOn {
        #[serde(default)]
        topic: Option<String>,
    },
}

/// The goal a crossing of `edge_id` meets: a Practise beat's done edge,
/// `<beat>_x0`, `<beat>_ok`, `<beat>_again_x0` or `<beat>_again_ok`. Whole ids
/// built from each Practise beat's own id are compared, never a suffix, so a
/// beat whose id ends in `_ok` cannot be misread. `None` for every other edge,
/// a `_try`, a `_retry` and a Practise detour.
pub fn goal_crossed<'a>(fragment: &'a PlanFragment, edge_id: &str) -> Option<&'a str> {
    fragment.beats.iter().filter(|beat| beat.atom == AtomKind::Practise).find_map(|beat| {
        let goal = beat.goal.as_deref()?;
        let again = format!("{}{AGAIN}", beat.id);
        let done = [format!("{}{EXIT}0", beat.id), format!("{}{OK}", beat.id), format!("{again}{EXIT}0"), format!("{again}{OK}")];
        done.iter().any(|id| id == edge_id).then_some(goal)
    })
}

/// One turn's observations, in one order: a `GoalMet` per distinct goal of
/// `met` the document declares, in `procedural.goals` order, then exactly one
/// `BearsOn`, its topic dropped to `None` when it names no declared topic.
/// `met` may hold repeats and goals met both ways.
pub fn turn_observations(doc: &AdaptiveDialogue, speaker: &ParticipantId, met: &[&str], topic: Option<&str>) -> Vec<Observation> {
    let observe = |signal| Observation { speaker: speaker.clone(), signal };
    let goals = doc.base.procedural.goals.iter().filter(|goal| met.contains(&goal.id.as_str()));
    let mut out: Vec<Observation> = goals.map(|goal| observe(Signal::GoalMet { goal: goal.id.clone() })).collect();
    let topic = topic.filter(|t| doc.base.topic(t).is_some()).map(str::to_string);
    out.push(observe(Signal::BearsOn { topic }));
    out
}
