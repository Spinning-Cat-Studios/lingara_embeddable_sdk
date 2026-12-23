//! The goal met from anywhere (ADR 22.12.26n). A success goal the judge alone
//! decides (a `when` and no `predicate`) is offered on every planned beat, not
//! only on a Practise beat aimed at it: the core adds one edge to each planned
//! checkpoint, and the standing Close they lead to, `goal_close`, whose only
//! edge is the success ending. Both are the core's own. They are never in the
//! `PlanFragment`, so no plan request carries them and `within_spec` never
//! sees them; and they are not in `lingara-dialogue-ir`, whose expansion the
//! server and the tutor share.

use lingara_dialogue_ir::disposition::Stance;
use lingara_dialogue_ir::procedural::{AtomKind, Beat, GAME_WORDING, PlanFragment, ProceduralDialogue, expand};
use lingara_dialogue_ir::{Checkpoint, DialogueIr, Edge, IrError};

use super::limit_close::{is_goodbye, limit_beat};
use super::{ProceduralRun, beat_of};
use crate::dialogue::graph::GraphState;

/// The standing Close. No planned id can be it: W9 makes each start `pN_`.
pub(crate) const GOAL_CLOSE: &str = "goal_close";

/// The goal edge of a checkpoint: `‹checkpoint›_goal`.
const GOAL: &str = "_goal";

/// The success goal, where the run offers it on every planned beat.
pub(super) struct JudgedGoal<'a> {
    describe: &'a str,
    pub(super) when: &'a str,
    pub(super) ending: &'a str,
}

/// §1's condition, read from the document each time so the run keeps no field
/// for it: a success goal with a `when` and no `predicate` (one with a
/// predicate already ends the run from any beat), an NPC that allows detours,
/// and no ending that would take `goal_close`'s name.
pub(super) fn judged_goal<'a>(doc: &'a ProceduralDialogue, npc: &str) -> Option<JudgedGoal<'a>> {
    let success = doc.procedural.termination.success.as_ref()?;
    let goal = doc.procedural.goals.iter().find(|g| g.id == success.goal && g.predicate.is_none())?;
    let when = goal.when.as_deref()?;
    let detours = Stance::of(doc.npc(npc).and_then(|n| n.disposition.as_ref())).max_detours();
    (detours > 0 && !doc.is_ending(GOAL_CLOSE)).then_some(JudgedGoal { describe: &goal.describe, when, ending: &success.ending })
}

/// The fragment as the graph a run walks: the crate's expansion, with the goal
/// edges and the standing Close where §1's condition holds. Every expansion
/// the core walks comes from here.
pub(crate) fn expand_run(doc: &ProceduralDialogue, npc: &str, fragment: &PlanFragment) -> Result<DialogueIr, IrError> {
    let mut ir = expand(doc, npc, fragment)?;
    let Some(goal) = judged_goal(doc, npc) else { return Ok(ir) };
    for checkpoint in &mut ir.checkpoints {
        if fragment.beat(beat_of(&checkpoint.id)).is_some_and(|beat| offers(beat, &goal)) {
            // First, so the judge answers it when a line also meets another condition.
            checkpoint.edges.insert(0, edge(format!("{}{GOAL}", checkpoint.id), GOAL_CLOSE, goal.when));
        }
    }
    ir.checkpoints.push(standing_close(&goal));
    Ok(ir)
}

/// Every planned beat but a Close already on the success ending. A sketch has
/// no edges, so its turn runs no judge, and an edge would add that call.
fn offers(beat: &Beat, goal: &JudgedGoal) -> bool {
    !beat.sketch && !(beat.atom == AtomKind::Close && beat.ending.as_deref() == Some(goal.ending))
}

/// §2: the player can still settle the goal, and the run ends on the goodbye.
fn standing_close(goal: &JudgedGoal) -> Checkpoint {
    Checkpoint {
        id: GOAL_CLOSE.into(),
        goal: format!("Settle this with the player: {}. Then wrap up and say goodbye", goal.describe),
        may_disclose: Vec::new(),
        edges: vec![edge(format!("{GOAL_CLOSE}_end"), goal.ending, GAME_WORDING.close.done_when)],
        steer_to: None,
        label: None,
    }
}

pub(super) fn edge(id: String, to: &str, when: &str) -> Edge {
    Edge { id, to: to.into(), predicate: None, when: Some(when.into()) }
}

/// The beat a checkpoint belongs to: `fragment`'s, or for a standing Close,
/// which no fragment holds, a Close on the success ending, or on `on_limit`
/// for `limit_close` and `limit_farewell` (ADR 23.12.26d, 24.12.26b).
pub(super) fn beat_at(doc: &ProceduralDialogue, npc: &str, fragment: &PlanFragment, checkpoint: &str) -> Option<Beat> {
    if is_goodbye(checkpoint) {
        return limit_beat(doc, checkpoint);
    }
    if checkpoint != GOAL_CLOSE {
        return fragment.beat(beat_of(checkpoint)).cloned();
    }
    let ending = Some(judged_goal(doc, npc)?.ending.to_owned());
    Some(Beat { id: GOAL_CLOSE.into(), atom: AtomKind::Close, depth: 0, sketch: false, topic: None, goal: None, ending, angle: None, exits: Vec::new() })
}

impl ProceduralRun {
    /// [`beat_at`] over this run's frontier.
    pub(super) fn beat_here(&self, checkpoint: &str) -> Option<Beat> {
        beat_at(&self.doc, &self.npc, &self.frontier, checkpoint)
    }

    /// The success ending while the run stands on the standing Close, where
    /// the goal is met: no plan is asked and no limit undoes it (§3).
    pub(super) fn closing(&self, graph: &GraphState) -> Option<&str> {
        let success = self.doc.procedural.termination.success.as_ref()?;
        (graph.current().id == GOAL_CLOSE).then_some(success.ending.as_str())
    }
}
