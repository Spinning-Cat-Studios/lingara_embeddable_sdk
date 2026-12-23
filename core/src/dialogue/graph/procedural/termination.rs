//! D6: the spec's `termination`, enforced here because the core holds the
//! counts and the server holds nothing. The runner already ends a run on an
//! ending edge; these are the rules after it, in the table's order.

use lingara_dialogue_ir::predicate;

use super::limit_close::LIMIT_CLOSE;
use super::{Moved, ProceduralRun};
use crate::dialogue::graph::GraphState;

impl ProceduralRun {
    /// After a crossing, or any idle change: the success goal, then
    /// `max_beats`. A goal with only a `when` has no predicate to read; the
    /// judge meets it over an edge instead, and the crossing onto `goal_close`
    /// never ends the run on `on_limit` (ADR 22.12.26n §3). Nor does one onto
    /// `limit_close`, or a planned Close when the spec names an `on_limit`
    /// ending: the run says its goodbye there (ADR 23.12.26d §2, §4).
    pub(super) fn after_crossing(&self, graph: &GraphState, moved: &Moved) -> Option<String> {
        if graph.ended() {
            return None;
        }
        let termination = &self.doc.procedural.termination;
        if let Some(ending) = self.succeeded(graph) {
            return Some(ending.to_owned());
        }
        let goodbye = self.closing(graph).is_some() || self.parting(graph);
        let limited = moved.crossed && self.progress.beats >= termination.max_beats && !goodbye;
        limited.then(|| termination.on_limit.clone())
    }

    /// After a finished turn: `max_turns`, then the stall rule (turns since
    /// the last crossing or accepted replan). On `goal_close` the goal was
    /// met, so both end on the success ending (ADR 22.12.26n §3); on
    /// `limit_close` a stall ends on `on_limit` too (ADR 23.12.26d §5).
    pub(super) fn after_turn(&self, graph: &GraphState) -> Option<String> {
        let termination = &self.doc.procedural.termination;
        let met = self.closing(graph);
        if self.progress.turns >= termination.max_turns {
            return Some(met.unwrap_or(&termination.on_limit).to_owned());
        }
        let stalled = self.progress.since_crossing >= u16::from(termination.stall.turns);
        let stall = if graph.current().id == LIMIT_CLOSE { &termination.on_limit } else { &termination.stall.ending };
        stalled.then(|| met.unwrap_or(stall).to_owned())
    }

    /// The success ending, once its goal's predicate holds.
    pub(super) fn succeeded(&self, graph: &GraphState) -> Option<&str> {
        let success = self.doc.procedural.termination.success.as_ref()?;
        self.goal_holds(graph, &success.goal).then_some(success.ending.as_str())
    }

    /// Whether goal `id` has a predicate that holds over the run's facts.
    pub(super) fn goal_holds(&self, graph: &GraphState, id: &str) -> bool {
        let goal = self.doc.procedural.goals.iter().find(|g| g.id == id);
        goal.and_then(|g| g.predicate.as_deref()).is_some_and(|text| holds(graph, text))
    }
}

/// A K1 predicate over the facts the game set and their defaults; one that
/// does not parse, which validation refused, is false.
pub(super) fn holds(graph: &GraphState, text: &str) -> bool {
    let Ok(parsed) = predicate::parse(text) else { return false };
    let lookup = |key: &str| predicate::value(graph.set_facts(), &graph.ir().facts, key);
    predicate::eval(&parsed, &lookup)
}
