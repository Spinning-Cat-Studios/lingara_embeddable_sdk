//! The adaptive mode of a procedural run (ADR 18.12.26d D1–D7). A run of an
//! adaptive document is a `ProceduralRun` holding one more part, `Adapting`:
//! the NPC's model, the count of shift plans it has asked, and the goals it
//! has already observed as met. The model steps once per finished turn over
//! the crate's pure `step` (A0 §7), the run asks a `shift` plan when the
//! agenda moved past the threshold with budget left, and every plan body
//! carries the agenda. Everything here is the core's: nothing is per kit and
//! nothing is on the server (project D1).

use std::sync::Arc;

use lingara_dialogue_ir::AdaptiveDialogue;
use lingara_dialogue_ir::adaptive::{NpcModel, goal_crossed, step, turn_observations};
use lingara_dialogue_ir::floor::ParticipantId;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::adapt_check::checked;
use super::goal_edge::GOAL_CLOSE;
use super::{ProceduralRun, Slot};
use crate::dialogue::graph::{GraphState, Step};
use crate::error::EmbedError;
use crate::types::ShiftPlan;

/// The plan reason a shift asks with; A1 requires `current` and `frontier` on it.
pub(super) const SHIFT: &str = "shift";

pub(crate) struct Adapting {
    /// The whole document: `start`, `turn_observations` and the canonical
    /// text take `&AdaptiveDialogue`. The run's own `doc` is its base.
    doc: Arc<AdaptiveDialogue>,
    /// A0's model; its own `carried` is the agenda the last plan request carried.
    model: NpcModel,
    /// Shift plans asked, never reset; compared with the budget.
    shifts: u8,
    /// Goals already observed as met, in `procedural.goals` order: `step`
    /// relaxes once per observation, so a met goal is observed once per run.
    met: Vec<String>,
    /// Set by this settle point's step, cleared at its end: never queued.
    shifted: bool,
}

/// What a snapshot's `progress.adaptive` holds, as JSON text (D2).
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct AdaptiveProgress {
    model: NpcModel,
    shifts: u8,
    met: Vec<String>,
}

/// How a shift would be served, judged as (5) began (D7).
pub(super) struct Judged {
    off: bool,
    in_flight: bool,
    spent: bool,
}

impl Judged {
    /// The first row of D7's table that applies, given the reason (5) asked.
    fn plan(&self, asked: Option<&str>) -> ShiftPlan {
        match asked {
            _ if self.off => ShiftPlan::Off,
            _ if self.in_flight => ShiftPlan::InFlight,
            Some(reason) if reason != SHIFT => ShiftPlan::Carried,
            _ if self.spent => ShiftPlan::Spent,
            _ => ShiftPlan::Asked,
        }
    }
}

impl Adapting {
    /// A fresh run: A0's starting model (`carried` empty until the `start`
    /// ask marks it), no shift asked, no goal observed.
    pub(crate) fn fresh(doc: Arc<AdaptiveDialogue>) -> Self {
        let model = NpcModel::start(&doc);
        Self { doc, model, shifts: 0, met: Vec::new(), shifted: false }
    }

    /// A restore from a snapshot's `progress.adaptive` text, checked (D2):
    /// every refusal is `InvalidInput`, so no restore can refill the budget.
    pub(crate) fn restored(doc: Arc<AdaptiveDialogue>, text: &str) -> Result<Self, EmbedError> {
        let refuse = |why: String| EmbedError::invalid(format!("the saved adaptive progress is refused: {why}"));
        let saved: AdaptiveProgress = serde_json::from_str(text).map_err(|e| refuse(format!("it does not read: {e}")))?;
        checked(&doc, &saved.model, saved.shifts, &saved.met).map_err(refuse)?;
        let AdaptiveProgress { model, shifts, met } = saved;
        Ok(Self { doc, model, shifts, met, shifted: false })
    }

    /// The text a snapshot saves as `progress.adaptive`.
    pub(crate) fn progress(&self) -> String {
        let saved = AdaptiveProgress { model: self.model.clone(), shifts: self.shifts, met: self.met.clone() };
        serde_json::to_string(&saved).unwrap_or_default()
    }

    /// The plan body's `document`: the whole adaptive text, drives included (D1).
    pub(crate) fn document(&self) -> Value {
        serde_json::from_str(&self.doc.to_canonical_json()).unwrap_or(Value::Null)
    }

    fn budget(&self) -> u8 {
        self.doc.adaptive.adapt.budget(self.doc.base.procedural.termination.max_beats)
    }

    /// D4's third rank: this settle point's step shifted, and budget is left.
    pub(super) fn may_shift(&self) -> bool {
        self.shifted && self.shifts < self.budget()
    }

    /// D5: the agenda every plan body carries, then `mark_carried`, whatever
    /// the reason and the answer. A `shift` ask spends one of the budget
    /// before the call (D4).
    pub(super) fn carry(&mut self, reason: &str) -> Vec<String> {
        if reason == SHIFT {
            self.shifts = self.shifts.saturating_add(1);
        }
        self.model = self.model.clone().mark_carried();
        self.model.agenda.clone()
    }

    /// The open topics a turn that offers edges sends as `{id, about}`, in
    /// spec order (D3); the document's bounds keep them inside A1's.
    pub(crate) fn topics(&self, open: &[String]) -> Vec<(String, String)> {
        let topics = self.doc.base.procedural.topics.iter().filter(|t| open.contains(&t.id));
        topics.map(|t| (t.id.clone(), t.about.clone())).collect()
    }

    /// D3: one turn's observations, stepped in the crate's order; the turn's
    /// shift is the last step's, all of them measured against one `carried`.
    fn step_turn(&mut self, reached: &[String], topic: Option<&str>) {
        let declared = self.doc.base.procedural.goals.iter().map(|g| g.id.as_str());
        let newly: Vec<&str> = declared.filter(|id| reached.iter().any(|r| r == id) && !self.met.iter().any(|m| m == id)).collect();
        let observations = turn_observations(&self.doc, &ParticipantId::player(), &newly, topic);
        let mut shifted = false;
        for observation in &observations {
            let (model, shift) = step(&self.doc.adaptive, self.model.clone(), observation);
            (self.model, shifted) = (model, shift.over(&self.doc.adaptive));
        }
        self.met = self.doc.base.procedural.goals.iter().map(|g| g.id.clone()).filter(|id| self.met.contains(id) || newly.contains(&id.as_str())).collect();
        self.shifted = shifted;
    }
}

impl ProceduralRun {
    /// (3a): on a finished turn of an adaptive run, the goals now met (by
    /// predicate, by a crossed Practise done edge through `goal_crossed` over
    /// the frontier the crossing was made under, or by the reach of
    /// `goal_close`, which no fragment holds) and the judge's topic step the
    /// model. Before (4), which may replace the frontier.
    pub(super) fn step_model(&mut self, graph: &GraphState, steps: &[Step], topic: Option<&str>) {
        if self.adaptive.is_none() {
            return;
        }
        let mut reached: Vec<String> = self.doc.procedural.goals.iter().filter(|g| self.goal_holds(graph, &g.id)).map(|g| g.id.clone()).collect();
        for step in steps {
            if let Step::Reached { checkpoint, edge: Some(edge), .. } = step {
                reached.extend(goal_crossed(&self.frontier, edge).map(str::to_owned));
                let success = self.doc.procedural.termination.success.as_ref().filter(|_| checkpoint == GOAL_CLOSE);
                reached.extend(success.map(|s| s.goal.clone()));
            }
        }
        if let Some(adapting) = self.adaptive.as_mut() {
            adapting.step_turn(&reached, topic);
        }
    }

    /// How a shift set by this settle point would be served, judged before (5):
    /// `off` on `goal_close` and at the limit, where no plan is asked (ADR
    /// 22.12.26n §3, 23.12.26d §5).
    pub(super) fn judge_shift(&self, graph: &GraphState) -> Option<Judged> {
        let adapting = self.adaptive.as_ref().filter(|a| a.shifted)?;
        let off = self.plans_off || self.past_planning(graph);
        Some(Judged { off, in_flight: !matches!(self.slot, Slot::Idle), spent: adapting.shifts >= adapting.budget() })
    }

    /// (6): `DialogueShifted` after (5), unless the run ended here; then the
    /// shift is cleared, never queued (D4).
    pub(super) fn shifted(&mut self, judged: Option<Judged>, asked: Option<&str>, ended: bool, steps: &mut Vec<Step>) {
        let Some(adapting) = self.adaptive.as_mut() else { return };
        adapting.shifted = false;
        if let Some(judged) = judged.filter(|_| !ended) {
            steps.push(Step::Shifted { agenda: adapting.model.agenda.clone(), plan: judged.plan(asked) });
        }
    }
}

#[cfg(test)]
impl crate::dialogue::Dialogues {
    /// A run's once-per-beat state, `(asked_here, crossed)`: a test's proof
    /// that a `shift` ask leaves both as they were (ADR 18.12.26d AC7). Here,
    /// a descendant of `dialogue`, so it reaches the private map unwidened.
    pub(crate) fn once_per_beat(&self, id: crate::types::DialogueId) -> Option<(bool, bool)> {
        let map = crate::sync::lock(&self.map);
        map.get(&id)?.procedural.as_ref().map(|run| (run.asked_here, run.crossed))
    }
}
