//! A procedural NPC (ADR 3.11.26j D10): the same component as a graph NPC,
//! opened with `DialogueLoad` over a procedural document's canonical text.
//! An adaptive NPC (ADR 18.12.26e §6) is opened the same way, over an
//! adaptive document's; each constructor's type admits only its own kind.

use lingara_embed::dialogue_ir::Document;
use lingara_embed::dialogue_ir::adaptive::AdaptiveDialogue;
use lingara_embed::dialogue_ir::procedural::ProceduralDialogue;
use lingara_embed::{EmbedError, ErrorKind, Npc};

use super::super::bounds::check_level;
use super::{Graph, NpcDialogue};

impl NpcDialogue {
    /// The cast member `npc_id` of a [`ProceduralDialogue`], built or parsed,
    /// opened with `DialogueLoad` as [`NpcDialogue::graph`] opens a static
    /// one. The core plans its first beats before the first
    /// `CheckpointReached`, and each answer arrives as a `DialoguePlanned`
    /// Message.
    pub fn procedural(doc: &ProceduralDialogue, npc_id: impl Into<String>, target_lang: impl Into<String>, level: u8) -> Result<Self, EmbedError> {
        let ir_json = Document::Procedural(doc.clone()).to_canonical_json();
        Self::planned(doc, ir_json, npc_id.into(), target_lang.into(), level)
    }

    /// The cast member `npc_id` of an [`AdaptiveDialogue`], built or parsed:
    /// a procedural NPC whose agenda moves with its drives. Each move arrives
    /// as a `DialogueShifted` Message, beside the `DialoguePlanned` ones.
    pub fn adaptive(doc: &AdaptiveDialogue, npc_id: impl Into<String>, target_lang: impl Into<String>, level: u8) -> Result<Self, EmbedError> {
        Self::planned(&doc.base, doc.to_canonical_json(), npc_id.into(), target_lang.into(), level)
    }

    /// The shared body: the cast member's profile from `base`, and `ir_json`
    /// as the inline document `DialogueLoad` sends.
    fn planned(base: &ProceduralDialogue, ir_json: String, npc_id: String, target_lang: String, level: u8) -> Result<Self, EmbedError> {
        let Some(profile) = base.npc(&npc_id) else {
            return Err(EmbedError::new(ErrorKind::InvalidInput, format!("the dialogue's cast has no NPC \"{npc_id}\"")));
        };
        let npc = Npc { name: profile.name.clone(), persona: profile.persona.clone() };
        let graph = Some(Graph::Inline { ir_json, npc_id });
        Ok(Self { npc, scene: None, target_lang, source_lang: None, level: check_level(level)?, window: Vec::new(), graph })
    }
}
