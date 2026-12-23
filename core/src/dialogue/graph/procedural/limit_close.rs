//! The goodbye at the limit (ADR 23.12.26d). A run whose spec names an
//! `on_limit` ending is not cut off at `max_beats` or `max_turns`: it moves to
//! a second standing Close of the core's own, `limit_close`, where the player
//! can still answer, meet the goal and hear a farewell. Two moves lead there.
//! The crossing that reaches `max_beats` lands on it instead of its planned
//! beat, and a run still open with one turn left moves there on its own. Like
//! `goal_close`, it is in no `PlanFragment` and no plan request, and it is not
//! in `lingara-dialogue-ir`, whose expansion the server and the tutor share.

use std::sync::Arc;

use lingara_dialogue_ir::procedural::{AtomKind, Beat, ProceduralDialogue};
use lingara_dialogue_ir::{Checkpoint, DialogueIr};

use super::goal_edge::{GOAL_CLOSE, edge, judged_goal};
use super::{ProceduralRun, beat_of};
use crate::dialogue::graph::{GraphState, Step};
use crate::types::{ABANDONED, CrossedVia};

/// The goodbye beat. No planned id can be it: W9 makes each start `pN_`.
pub(crate) const LIMIT_CLOSE: &str = "limit_close";

/// Names the move no judge chose: `‹checkpoint›_limit`, an edge in no graph.
const LIMIT: &str = "_limit";

/// Not `GAME_WORDING.close.done_when`: "the conversation has come to a natural
/// end" could be met by the character's own farewell, before the player answers.
const GOODBYE: &str = "The player says goodbye or turns to leave.";

/// The ending the goodbye leads to, or `None` where the limit ends the run at
/// once (§4 rows 3 and 4): the default `on_limit` names no ending to say
/// goodbye on, and an ending named `limit_close` takes the checkpoint's id.
fn goodbye_ending(doc: &ProceduralDialogue) -> Option<&str> {
    let ending = doc.procedural.termination.on_limit.as_str();
    (ending != ABANDONED && !doc.is_ending(LIMIT_CLOSE)).then_some(ending)
}

/// Adds the goodbye to `ir`, a graph `expand_run` made for `npc`; nothing where
/// the spec has none. Only a run that stands there has it in its graph.
pub(super) fn add_limit_close(doc: &ProceduralDialogue, npc: &str, ir: &mut DialogueIr) {
    let Some(ending) = goodbye_ending(doc) else { return };
    // First, as on a planned beat, so the judge answers it over a goodbye.
    let goal = judged_goal(doc, npc).map(|goal| edge(format!("{LIMIT_CLOSE}_goal"), GOAL_CLOSE, goal.when));
    let end = edge(format!("{LIMIT_CLOSE}_end"), ending, GOODBYE);
    ir.checkpoints.push(Checkpoint {
        id: LIMIT_CLOSE.into(),
        goal: "Answer the player and settle anything still open, then wrap up and say goodbye".into(),
        may_disclose: Vec::new(),
        edges: goal.into_iter().chain([end]).collect(),
        steer_to: None,
        label: None,
    });
}

/// The goodbye as a beat, for events and the trace: a Close on `on_limit`.
pub(super) fn limit_beat(doc: &ProceduralDialogue) -> Option<Beat> {
    let ending = Some(goodbye_ending(doc)?.to_owned());
    Some(Beat { id: LIMIT_CLOSE.into(), atom: AtomKind::Close, depth: 0, sketch: false, topic: None, goal: None, ending, angle: None, exits: Vec::new() })
}

impl ProceduralRun {
    /// §2, before `observe` books `steps`: the crossing that reaches
    /// `max_beats` lands on the goodbye, still one crossing over its own edge,
    /// and an auto-run's crossings after it are dropped. A run whose success
    /// goal holds is left to end on it.
    pub(super) fn limit_beats(&self, graph: &mut GraphState, before: &str, steps: &mut Vec<Step>) {
        if graph.ended() || self.succeeded(graph).is_some() {
            return;
        }
        let Some(at) = self.limit_crossing(before, steps) else { return };
        if !self.stand_on_goodbye(graph) {
            return;
        }
        if let Step::Reached { checkpoint, .. } = &mut steps[at] {
            *checkpoint = LIMIT_CLOSE.into();
        }
        let after = steps.split_off(at + 1);
        steps.extend(after.into_iter().filter(|step| !matches!(step, Step::Reached { .. })));
    }

    /// Where in `steps` the run reaches `max_beats`, counting beats as
    /// `observe` does; `None` if it does not, or lands on a Close (§4 rows 2, 5).
    fn limit_crossing(&self, before: &str, steps: &[Step]) -> Option<usize> {
        let (mut beats, mut here) = (self.progress.beats, before);
        for (at, step) in steps.iter().enumerate() {
            let Step::Reached { checkpoint, edge: Some(_), .. } = step else { continue };
            if beat_of(checkpoint) != beat_of(here) {
                beats = beats.saturating_add(1);
            }
            if beats >= self.doc.procedural.termination.max_beats {
                return (!self.on_a_close(checkpoint)).then_some(at);
            }
            here = checkpoint;
        }
        None
    }

    /// §3, after the ending rules of a finished turn: a run still open with one
    /// turn left moves to the goodbye. No judge chose it, so it is `via: auto`.
    pub(super) fn limit_turns(&mut self, graph: &mut GraphState, steps: &mut Vec<Step>) {
        let here = graph.current().id.clone();
        let one_left = self.progress.turns.saturating_add(1) == self.doc.procedural.termination.max_turns;
        if !one_left || self.on_a_close(&here) || !self.stand_on_goodbye(graph) {
            return;
        }
        let edge = Some(format!("{here}{LIMIT}"));
        let mut moved = vec![Step::Reached { checkpoint: LIMIT_CLOSE.into(), edge, via: CrossedVia::Auto, beat: None }];
        self.observe(&here, &mut moved);
        steps.extend(moved);
    }

    /// Whether `checkpoint` is already a goodbye: `goal_close`, `limit_close`
    /// or a planned Close. A sketch is not: it has no edges, so no judge runs.
    fn on_a_close(&self, checkpoint: &str) -> bool {
        self.beat_here(checkpoint).is_some_and(|beat| beat.atom == AtomKind::Close && !beat.sketch)
    }

    /// Moves the run onto `limit_close`, or answers `false`, changing nothing,
    /// where the spec has no goodbye.
    fn stand_on_goodbye(&self, graph: &mut GraphState) -> bool {
        let mut ir = graph.ir().clone();
        add_limit_close(&self.doc, &self.npc, &mut ir);
        graph.rebase(Arc::new(ir), LIMIT_CLOSE)
    }

    /// Whether the run says its goodbye here, so `max_beats` ends nothing.
    pub(super) fn parting(&self, graph: &GraphState) -> bool {
        goodbye_ending(&self.doc).is_some() && self.on_a_close(&graph.current().id)
    }

    /// Whether no plan is asked here (§5): on either standing Close, which no
    /// frontier holds, or once `beats` has reached `max_beats`. A run can stand
    /// on `limit_close` with beats to spare, so both are read.
    pub(super) fn past_planning(&self, graph: &GraphState) -> bool {
        let spent = self.progress.beats >= self.doc.procedural.termination.max_beats;
        spent || graph.current().id == LIMIT_CLOSE || self.closing(graph).is_some()
    }
}
