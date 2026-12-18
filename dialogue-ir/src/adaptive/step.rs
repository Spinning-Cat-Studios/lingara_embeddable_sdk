//! The step and the shift (ADR 18.12.26b §7). `step` makes no call, reads no
//! clock and holds no state outside its arguments: relax, goal, topic, agenda,
//! in that order, on every observation. Whether to plan is the run's (A2):
//! [`Shift::over`] only says the threshold is reached.
//!
//! [`BUMP`], [`EXHAUSTED_AFTER`] and [`RELAX_DIVISOR`] are first values, not
//! the schema's; `adaptive-steps.json` pins them, so a change to one is a
//! visible vector change and a crate release.

use super::model::agenda;
use super::{AdaptiveSpec, NpcModel, Observation, Signal, TopicState};
use crate::floor::ParticipantId;
use crate::limits::{MAX_AGENDA, SCORE_SCALE};

/// What a player's line on a drive's topic adds to its score.
pub const BUMP: u16 = 250;
/// The raises after which a topic is exhausted and its drive settled.
pub const EXHAUSTED_AFTER: u8 = 3;
/// Each step, an unsettled drive moves `1 / RELAX_DIVISOR` of the way back to its base.
pub const RELAX_DIVISOR: i32 = 4;

/// How far one step left the agenda from what was carried, in positions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shift {
    pub moved: u8,
}

impl Shift {
    /// `moved` reaches the threshold: as written, else `min(2, drives)`.
    pub fn over(&self, spec: &AdaptiveSpec) -> bool {
        self.moved >= spec.adapt.threshold(spec.drives.len())
    }
}

/// Advances `model` by one observation. `model` was started from the document
/// `spec` belongs to, so its drives line up with `spec.drives`.
pub fn step(spec: &AdaptiveSpec, mut model: NpcModel, observation: &Observation) -> (NpcModel, Shift) {
    relax(&mut model);
    match &observation.signal {
        Signal::GoalMet { goal } => {
            let over = spec.drives.iter().position(|d| d.goal.as_deref() == Some(goal.as_str()));
            over.into_iter().for_each(|i| settle(&mut model, i));
        }
        Signal::BearsOn { topic: Some(topic) } if observation.speaker.as_str() == ParticipantId::PLAYER => raise(spec, &mut model, topic),
        Signal::BearsOn { .. } => {}
    }
    model.agenda = agenda(&model.drives);
    let moved = (0..MAX_AGENDA).filter(|&i| model.agenda.get(i) != model.carried.get(i)).count() as u8;
    (model, Shift { moved })
}

/// Step 1: `score += (base − score) / 4`, in `i32`, truncating toward zero.
fn relax(model: &mut NpcModel) {
    for drive in model.drives.iter_mut().filter(|d| !d.settled) {
        let (base, score) = (i32::from(drive.base), i32::from(drive.score));
        drive.score = (score + (base - score) / RELAX_DIVISOR) as u16;
    }
}

/// A met goal or an exhausted topic: score 0, settled for good.
fn settle(model: &mut NpcModel, i: usize) {
    if let Some(drive) = model.drives.get_mut(i) {
        drive.score = 0;
        drive.settled = true;
    }
}

/// Step 3: a player's line on a declared, unexhausted topic.
fn raise(spec: &AdaptiveSpec, model: &mut NpcModel, topic: &str) {
    let Some(mark) = model.topics.iter_mut().find(|m| m.id == topic && m.state != TopicState::Exhausted) else { return };
    mark.raised += 1;
    let exhausted = mark.raised >= EXHAUSTED_AFTER;
    mark.state = if exhausted { TopicState::Exhausted } else { TopicState::Raised };
    let Some(i) = spec.drives.iter().position(|d| d.topic.as_deref() == Some(topic)) else { return };
    if exhausted {
        settle(model, i);
    } else if let Some(drive) = model.drives.get_mut(i).filter(|d| !d.settled) {
        drive.score = (drive.score + BUMP).min(SCORE_SCALE);
    }
}
