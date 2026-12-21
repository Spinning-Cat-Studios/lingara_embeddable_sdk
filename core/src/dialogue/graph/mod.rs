//! A dialogue that walks a developer's `dialogue.v1` or `dialogue.v2` graph (ADR 28.10.26f, 3.11.26g).
//! It rides the free-form session (`dialogue/mod.rs`): the same turn task,
//! the same window, one more piece of state. `runner` is the pure story,
//! `facts` what goes in and out of it, `session` the three commands,
//! `stored` a graph loaded by its store id (ADR 28.10.26i), and [`Step`]
//! what the runner answers.

mod facts;
pub(crate) mod knowledge;
pub(crate) mod procedural;
pub(crate) mod runner;
mod session;
mod stored;

pub(crate) use facts::turn_fields;
pub(crate) use procedural::ProceduralRun;
pub(crate) use runner::GraphState;
pub(crate) use stored::{DialogueCache, Pending};

use lingara_dialogue_ir::knowledge::KnowledgeScope;
use lingara_dialogue_ir::procedural::Beat;
use lingara_dialogue_ir::{AdaptiveDialogue, Document, Warning, load_adaptive};
use serde::Deserialize;

use crate::knowledge::KnowledgeSource;
use crate::shared::Shared;
use crate::types::{CrossedVia, DialogueId, EmbedEvent, KnowledgeOutcome, LogLevel, PlanKeptReason, PlanOutcome, ShiftPlan, TracedBeat};

/// The target every graph log line carries.
pub(crate) const TARGET: &str = "lingara_embed::dialogue";

/// What one move of the story tells the game, in order.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Step {
    /// `beat` is a procedural run's current beat (ADR 21.12.26j §2); `None` on a static graph.
    Reached { checkpoint: String, edge: Option<String>, via: CrossedVia, beat: Option<Beat> },
    /// `checkpoint` is the one the story left; a procedural run adds its trace.
    Ended { outcome: String, checkpoint: String, edge: Option<String>, trace: Option<Vec<TracedBeat>> },
    /// A procedural run's plan landed (ADR 3.11.26j D9).
    Planned { outcome: PlanOutcome, checkpoints: Vec<String>, reason: Option<PlanKeptReason>, beats: Vec<Beat> },
    /// What the load read of the dialogue's `knowledge` file (ADR 18.12.26h §6): first among a load's steps.
    Knowledge { database: String, outcome: KnowledgeOutcome, skipped: u32, detail: Option<String> },
    /// An adaptive run's agenda moved past its threshold (ADR 18.12.26d D7).
    Shifted { agenda: Vec<String>, plan: ShiftPlan },
    Log { level: LogLevel, message: String },
}

pub(crate) fn log(level: LogLevel, message: String) -> Step {
    Step::Log { level, message }
}

/// Queues `steps` in order: the two events, and each log line through the
/// core's diagnostics.
pub(crate) fn emit(shared: &Shared, dialogue: DialogueId, steps: Vec<Step>) {
    for step in steps {
        match step {
            Step::Reached { checkpoint, edge, via, beat } => shared.outbox.push_later(EmbedEvent::CheckpointReached { dialogue, checkpoint, edge, via, beat }),
            Step::Ended { outcome, checkpoint, edge, trace } => shared.outbox.push_later(EmbedEvent::DialogueEnded { dialogue, outcome, checkpoint, edge, trace }),
            Step::Planned { outcome, checkpoints, reason, beats } => shared.outbox.push_later(EmbedEvent::DialoguePlanned { dialogue, outcome, checkpoints, reason, beats }),
            Step::Knowledge { database, outcome, skipped, detail } => {
                shared.outbox.push_later(EmbedEvent::DialogueKnowledge { dialogue, database, outcome, skipped, detail })
            }
            Step::Shifted { agenda, plan } => shared.outbox.push_later(EmbedEvent::DialogueShifted { dialogue, agenda, plan }),
            Step::Log { level, message } => shared.diag.emit(level, TARGET, message),
        }
    }
}

/// Every document the core opens: the crate's `Document` (static or
/// procedural), or an adaptive one, which the crate keeps out of `Document`
/// (ADR 18.12.26b §3) and this kit runs as a procedural run with a model
/// (ADR 18.12.26d D1).
pub(crate) enum AnyDocument {
    Document(Document),
    Adaptive(AdaptiveDialogue),
}

impl AnyDocument {
    /// Reads the document's `knowledge` file, if it names one (ADR
    /// 18.12.26h §3): an adaptive document reads through its base.
    pub(crate) fn read_knowledge(&self, source: &dyn KnowledgeSource) -> knowledge::Read {
        match self {
            AnyDocument::Document(doc) => knowledge::open(source, doc),
            AnyDocument::Adaptive(doc) => {
                let base = &doc.base;
                base.knowledge.as_ref().map(|k| knowledge::read(source, k, KnowledgeScope::from(base))).unwrap_or_default()
            }
        }
    }
}

/// Only the `kind` member, read once to choose the loader.
#[derive(Deserialize)]
struct Kind {
    kind: Option<String>,
}

/// K1's `load` for the core, over every kind (ADR 3.11.26g §1): a static
/// graph of either schema, a procedural document (ADR 3.11.26j), or an
/// adaptive one (ADR 18.12.26d D1), which goes to `load_adaptive`. A text
/// whose `kind` does not read goes to `load_document`, whose error is today's.
pub(crate) fn load_ir(ir_json: &str) -> Result<(AnyDocument, Vec<Warning>), String> {
    let adaptive = serde_json::from_str::<Kind>(ir_json).is_ok_and(|k| k.kind.as_deref() == Some("adaptive"));
    if adaptive {
        return load_adaptive(ir_json).map(|(doc, warnings)| (AnyDocument::Adaptive(doc), warnings)).map_err(|e| e.to_string());
    }
    lingara_dialogue_ir::load_document(ir_json).map(|(doc, warnings)| (AnyDocument::Document(doc), warnings)).map_err(|e| e.to_string())
}
