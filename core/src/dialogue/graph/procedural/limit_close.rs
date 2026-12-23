//! The goodbye at the limit (ADR 23.12.26d, 24.12.26b). A run whose spec names
//! an `on_limit` ending is not cut off at `max_beats` or `max_turns`: it winds
//! down on a second standing Close of the core's own, `limit_close`, where the
//! character says it will have to stop and the player can still answer, meet
//! the goal or say goodbye. If the player does none of these, a third Close,
//! `limit_farewell`, ends it after one reply. Three moves lead to the two: the
//! crossing that reaches `max_beats` lands on the wind-down instead of its
//! planned beat, a run still open after `max_turns` moves there on its own, and
//! one whose wind-down is spent moves on to the farewell. Like `goal_close`,
//! neither is in a `PlanFragment` or a plan request, or in
//! `lingara-dialogue-ir`, whose expansion the server and the tutor share.

use std::sync::Arc;

use lingara_dialogue_ir::procedural::{AtomKind, Beat, ProceduralDialogue};
use lingara_dialogue_ir::{Checkpoint, DialogueIr};

use super::goal_edge::{GOAL_CLOSE, edge, judged_goal};
use super::{ProceduralRun, beat_of};
use crate::dialogue::graph::{GraphState, Step};
use crate::types::{ABANDONED, CrossedVia};

/// The wind-down. No planned id can be it: W9 makes each start `pN_`.
pub(crate) const LIMIT_CLOSE: &str = "limit_close";

/// The forced close, for a player who did not leave during the wind-down.
pub(crate) const LIMIT_FAREWELL: &str = "limit_farewell";

/// Names the move no judge chose: `‹checkpoint›_limit`, an edge in no graph.
const LIMIT: &str = "_limit";

/// The most turns a wind-down lasts (§2).
const WIND_DOWN_MAX: u16 = 2;

/// The character must not say goodbye first: the judge reads its reply too, and
/// would cross the goodbye edge on it, before the player has answered.
const WIND_DOWN_GOAL: &str = "Answer the player and settle anything still open. Tell them you will have to end the conversation soon, but do not say goodbye unless they do";

const FAREWELL_GOAL: &str = "Answer the player briefly, tell them you have to go, and say goodbye";

/// Not `GAME_WORDING.close.done_when`: "the conversation has come to a natural
/// end" could be met by the character's own farewell, before the player answers.
const GOODBYE: &str = "The player says goodbye or turns to leave.";

/// Whether `checkpoint` is one of the two goodbye beats.
pub(super) fn is_goodbye(checkpoint: &str) -> bool {
    checkpoint == LIMIT_CLOSE || checkpoint == LIMIT_FAREWELL
}

/// The ending the goodbye leads to, or `None` where the limit ends the run at
/// once: the default `on_limit` names no ending to say goodbye on, and an
/// ending named as a goodbye beat takes the checkpoint's id.
fn goodbye_ending(doc: &ProceduralDialogue) -> Option<&str> {
    let ending = doc.procedural.termination.on_limit.as_str();
    let taken = doc.is_ending(LIMIT_CLOSE) || doc.is_ending(LIMIT_FAREWELL);
    (ending != ABANDONED && !taken).then_some(ending)
}

/// §2's `W`: the turns a wind-down lasts, none in a run too short for one.
fn wind_down(doc: &ProceduralDialogue) -> u16 {
    (doc.procedural.termination.max_turns / 4).min(WIND_DOWN_MAX)
}

/// The turn that ends any run: `max_turns`, the last ordinary one, and where
/// the spec has a goodbye its grace, the wind-down and one farewell (§2).
pub(super) fn hard_stop(doc: &ProceduralDialogue) -> u16 {
    let grace = goodbye_ending(doc).map_or(0, |_| wind_down(doc) + 1);
    doc.procedural.termination.max_turns.saturating_add(grace)
}

/// Adds the goodbye beat `id` to `ir`, a graph `expand_run` made for `npc`;
/// nothing where the spec has none. Only a run that stands there has it.
pub(super) fn add_limit_close(doc: &ProceduralDialogue, npc: &str, id: &str, ir: &mut DialogueIr) {
    let Some(ending) = goodbye_ending(doc) else { return };
    let farewell = id == LIMIT_FAREWELL;
    // First, as on a planned beat, so the judge answers it over a goodbye. The
    // farewell has just said goodbye, so its goal edge ends the run itself.
    let goal = judged_goal(doc, npc).map(|goal| edge(format!("{id}_goal"), if farewell { goal.ending } else { GOAL_CLOSE }, goal.when));
    // The farewell ends after one turn whatever is said, so it needs no edge out.
    let end = (!farewell).then(|| edge(format!("{id}_end"), ending, GOODBYE));
    ir.checkpoints.push(Checkpoint {
        id: id.into(),
        goal: if farewell { FAREWELL_GOAL } else { WIND_DOWN_GOAL }.into(),
        may_disclose: Vec::new(),
        edges: goal.into_iter().chain(end).collect(),
        steer_to: None,
        label: None,
    });
}

/// Goodbye beat `id`, for events and the trace: a Close on `on_limit`.
pub(super) fn limit_beat(doc: &ProceduralDialogue, id: &str) -> Option<Beat> {
    let ending = Some(goodbye_ending(doc)?.to_owned());
    Some(Beat { id: id.into(), atom: AtomKind::Close, depth: 0, sketch: false, topic: None, goal: None, ending, angle: None, exits: Vec::new() })
}

impl ProceduralRun {
    /// Before `observe` books `steps`: the crossing that reaches `max_beats`
    /// lands on the goodbye, still one crossing over its own edge, and an
    /// auto-run's crossings after it are dropped. A run whose success goal
    /// holds is left to end on it.
    pub(super) fn limit_beats(&self, graph: &mut GraphState, before: &str, steps: &mut Vec<Step>) {
        if graph.ended() || self.succeeded(graph).is_some() {
            return;
        }
        let Some(at) = self.limit_crossing(before, steps) else { return };
        let onto = self.first_goodbye();
        if !self.stand_on(onto, graph) {
            return;
        }
        if let Step::Reached { checkpoint, .. } = &mut steps[at] {
            *checkpoint = onto.into();
        }
        let after = steps.split_off(at + 1);
        steps.extend(after.into_iter().filter(|step| !matches!(step, Step::Reached { .. })));
    }

    /// Where in `steps` the run reaches `max_beats`, counting beats as
    /// `observe` does; `None` if it does not, or lands on a Close.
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

    /// After the ending rules of a finished turn, at most one move (§3): a run
    /// past its last ordinary turn starts its goodbye, and one whose wind-down
    /// is spent moves to the farewell. No judge chose it, so it is `via: auto`.
    pub(super) fn limit_turns(&mut self, graph: &mut GraphState, steps: &mut Vec<Step>) {
        let here = graph.current().id.clone();
        let onto = if here == LIMIT_CLOSE {
            (self.progress.since_crossing >= wind_down(&self.doc)).then_some(LIMIT_FAREWELL)
        } else {
            let spent = self.progress.turns >= self.doc.procedural.termination.max_turns;
            (spent && !self.on_a_close(&here)).then(|| self.first_goodbye())
        };
        let Some(onto) = onto.filter(|onto| self.stand_on(onto, graph)) else { return };
        let edge = Some(format!("{here}{LIMIT}"));
        let mut moved = vec![Step::Reached { checkpoint: onto.into(), edge, via: CrossedVia::Auto, beat: None }];
        self.observe(&here, &mut moved);
        steps.extend(moved);
    }

    /// The beat a goodbye starts on: the wind-down, or the farewell where there
    /// is none (§2). That is a run too short for one, and a save restored with
    /// `beats` already at a lowered `max_beats`, whose trace has room for one
    /// more entry, not two.
    fn first_goodbye(&self) -> &'static str {
        let no_room = self.progress.beats >= self.doc.procedural.termination.max_beats;
        if no_room || wind_down(&self.doc) == 0 { LIMIT_FAREWELL } else { LIMIT_CLOSE }
    }

    /// Whether `checkpoint` is already a goodbye: one of the core's own Closes
    /// or a planned one. A sketch is not: it has no edges, so no judge runs.
    fn on_a_close(&self, checkpoint: &str) -> bool {
        self.beat_here(checkpoint).is_some_and(|beat| beat.atom == AtomKind::Close && !beat.sketch)
    }

    /// Moves the run onto goodbye beat `id`, or answers `false`, changing
    /// nothing, where the spec has no goodbye.
    fn stand_on(&self, id: &str, graph: &mut GraphState) -> bool {
        let mut ir = graph.ir().clone();
        add_limit_close(&self.doc, &self.npc, id, &mut ir);
        graph.rebase(Arc::new(ir), id)
    }

    /// Whether the run says its goodbye here, so `max_beats` ends nothing.
    pub(super) fn parting(&self, graph: &GraphState) -> bool {
        goodbye_ending(&self.doc).is_some() && self.on_a_close(&graph.current().id)
    }

    /// Whether no plan is asked here: on any of the core's own Closes, which no
    /// frontier holds, or once `beats` has reached `max_beats`. A run can stand
    /// on either goodbye beat with beats to spare, so both are read.
    pub(super) fn past_planning(&self, graph: &GraphState) -> bool {
        let spent = self.progress.beats >= self.doc.procedural.termination.max_beats;
        spent || is_goodbye(&graph.current().id) || self.closing(graph).is_some()
    }
}
