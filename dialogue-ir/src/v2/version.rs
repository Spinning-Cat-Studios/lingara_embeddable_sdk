//! v1 is read as v2, and written back as v1 when v1 can say it (ADR 3.11.26g
//! §2, §11.2). The write rule lives here once; the canonical writer and
//! Backend's store both call [`write_schema`], and the C#, GDScript and
//! Kotlin builders' copies are pinned to its bytes. `dialogue.v3`'s arm is
//! ADR 18.12.26a §1's, which ADR 18.12.26b cites.

use crate::Document;
use crate::ir::{DialogueIr, Ending, SCHEMA_V1, SCHEMA_V2, SCHEMA_V3};
use crate::limits::V1_ENDINGS;
use crate::procedural::ProceduralDialogue;

/// The schema a writer emits for a document is `dialogue.v3` if and only if
/// its `kind` is `adaptive` or it has a `knowledge` member. Otherwise it is
/// today's rule: a procedural document is `dialogue.v2`, and a static document
/// is `dialogue.v1` if and only if every ending is `success` or `failure` with
/// no label, no NPC has a `disposition`, and no checkpoint has a `steer_to` or
/// a `label`; else `dialogue.v2`. The `schema` a document was read with is
/// never consulted.
pub fn write_schema(doc: &Document) -> &'static str {
    match doc {
        Document::Static(ir) => static_schema(ir),
        Document::Procedural(doc) => procedural_schema(doc),
    }
}

/// [`write_schema`] for a procedural document, without building a [`Document`].
/// An adaptive document is not one: its own writer always emits `dialogue.v3`.
pub fn procedural_schema(doc: &ProceduralDialogue) -> &'static str {
    if doc.knowledge.is_some() { SCHEMA_V3 } else { SCHEMA_V2 }
}

/// [`write_schema`] for a static graph, without building a [`Document`].
pub fn static_schema(ir: &DialogueIr) -> &'static str {
    if ir.knowledge.is_some() {
        return SCHEMA_V3;
    }
    let v1_endings = ir.endings.iter().all(|e| V1_ENDINGS.contains(&e.id.as_str()) && e.label.is_none());
    let stance = ir.npcs.iter().any(|npc| npc.disposition.is_some());
    let steer = ir.checkpoints.iter().any(|checkpoint| checkpoint.steer_to.is_some());
    let named = ir.checkpoints.iter().any(|checkpoint| checkpoint.label.is_some());
    if v1_endings && !stance && !steer && !named { SCHEMA_V1 } else { SCHEMA_V2 }
}

/// The endings every reader gives a v1 document.
pub fn v1_endings() -> Vec<Ending> {
    V1_ENDINGS.iter().map(|id| Ending::bare(id)).collect()
}

/// A freshly read v1 document, opened as v2: `[success, failure]`, nothing else.
pub(crate) fn read_v1(mut ir: DialogueIr) -> DialogueIr {
    ir.endings = v1_endings();
    ir
}
