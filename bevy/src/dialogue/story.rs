//! A graph NPC's story events (ADR 28.10.26g D6, 28.10.26i D5, 3.11.26j
//! D10): each K1 event onto the entity's transcript and out as a typed
//! Message. `frame.rs` routes them here through `dialogue::`.

use bevy::ecs::entity::Entity;
use bevy::ecs::world::World;
use lingara_embed::{DialogueId, EmbedError, ShiftPlan, TracedBeat};

use super::NpcTranscript;
use crate::frame::Routes;
use crate::messages::{CheckpointReached, DialogueEnded, DialogueKnowledge, DialogueLoadFailed, DialogueLoaded, DialoguePlanned, DialogueShifted};

/// K1's `CheckpointReached`, onto the transcript and out as a Message.
/// `reached` builds it once the entity is known (the `on_knowledge` shape),
/// so the beat rides along without a sixth parameter (ADR 21.12.26j §4).
pub(crate) fn on_checkpoint(world: &mut World, dialogue: DialogueId, reached: impl FnOnce(Entity) -> CheckpointReached) {
    let Some(&entity) = world.resource::<Routes>().dialogues.get(&dialogue) else { return };
    let message = reached(entity);
    if let Some(mut transcript) = world.get_mut::<NpcTranscript>(entity) {
        transcript.checkpoint = Some(message.checkpoint.clone());
    }
    world.write_message(message);
}

/// K1's `DialogueEnded`: the story is over; the dialogue stays open until
/// the component goes, as a free-form one does. A procedural run's carries
/// its trace.
pub(crate) fn on_ended(world: &mut World, dialogue: DialogueId, outcome: String, checkpoint: String, trace: Option<Vec<TracedBeat>>) {
    let Some(&entity) = world.resource::<Routes>().dialogues.get(&dialogue) else { return };
    if let Some(mut transcript) = world.get_mut::<NpcTranscript>(entity) {
        transcript.checkpoint = Some(checkpoint);
    }
    world.write_message(DialogueEnded { entity, outcome, trace });
}

/// A procedural NPC's plan landed (ADR 3.11.26j D10), out as a Message
/// that `planned` builds once the entity is known (ADR 21.12.26j §4).
pub(crate) fn on_planned(world: &mut World, dialogue: DialogueId, planned: impl FnOnce(Entity) -> DialoguePlanned) {
    let Some(&entity) = world.resource::<Routes>().dialogues.get(&dialogue) else { return };
    world.write_message(planned(entity));
}

/// An adaptive NPC's agenda moved (ADR 18.12.26d D7), out as a Message on
/// its entity.
pub(crate) fn on_shifted(world: &mut World, dialogue: DialogueId, agenda: Vec<String>, plan: ShiftPlan) {
    let Some(&entity) = world.resource::<Routes>().dialogues.get(&dialogue) else { return };
    world.write_message(DialogueShifted { entity, agenda, plan });
}

/// K1's `DialogueLoaded` for a stored dialogue, out as a Message.
pub(crate) fn on_loaded(world: &mut World, dialogue: DialogueId, dialogue_id: String, rev: u64) {
    let Some(&entity) = world.resource::<Routes>().dialogues.get(&dialogue) else { return };
    world.write_message(DialogueLoaded { entity, dialogue_id, rev });
}

/// K1's `DialogueKnowledge` (ADR 18.12.26h §11), out as a Message on the
/// NPC's entity. `knowledge` builds it once the entity is known, so the
/// event's five fields pass through without five parameters.
pub(crate) fn on_knowledge(world: &mut World, dialogue: DialogueId, knowledge: impl FnOnce(Entity) -> DialogueKnowledge) {
    let Some(&entity) = world.resource::<Routes>().dialogues.get(&dialogue) else { return };
    world.write_message(knowledge(entity));
}

/// K1's `DialogueLoadFailed`: the core has dropped the id, so the route goes
/// and the transcript detaches. A later `NpcSay` is then `unknown_id` on the
/// entity, and the next Connect's `open_pending` loads it again.
pub(crate) fn on_load_failed(world: &mut World, dialogue: DialogueId, error: EmbedError) {
    let Some(entity) = world.resource_mut::<Routes>().dialogues.remove(&dialogue) else { return };
    if let Some(mut transcript) = world.get_mut::<NpcTranscript>(entity) {
        transcript.detach();
    }
    world.write_message(DialogueLoadFailed { entity, error });
}
