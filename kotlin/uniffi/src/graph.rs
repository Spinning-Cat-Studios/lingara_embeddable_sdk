//! The mirrors of K1's graph dialogue records (ADR 28.10.26f D6, D8), under
//! `types.rs`'s rules. The graph's three methods are `dialogue.rs`'s.
//!
//! K1's `FactValue` is untagged (a JSON boolean, number or string), which a
//! UniFFI enum cannot say, so the mirror is a three-arm enum with a
//! hand-written serde that writes and reads the bare JSON value. A whole
//! number crosses as an integer, so `0` reaches K1 as `0`, not `0.0`; a NaN
//! or an infinity writes `null`, which K1 refuses as `invalid_input`.

use std::collections::HashMap;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use crate::types::{EmbedException, WindowEntry};

/// A fact's value: what the game sets, and what a snapshot holds.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum FactValue {
    Boolean { value: bool },
    Number { value: f64 },
    Text { value: String },
}

impl Serialize for FactValue {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            FactValue::Boolean { value } => serializer.serialize_bool(*value),
            FactValue::Number { value } if value.fract() == 0.0 && value.abs() < 9.0e15 => serializer.serialize_i64(*value as i64),
            FactValue::Number { value } => serializer.serialize_f64(*value),
            FactValue::Text { value } => serializer.serialize_str(value),
        }
    }
}

impl<'de> Deserialize<'de> for FactValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match Value::deserialize(deserializer)? {
            Value::Bool(value) => Ok(FactValue::Boolean { value }),
            Value::Number(n) => n.as_f64().map(|value| FactValue::Number { value }).ok_or_else(|| D::Error::custom(format!("{n} is not a finite number"))),
            Value::String(value) => Ok(FactValue::Text { value }),
            other => Err(D::Error::custom(format!("a fact is a boolean, a number or a string, not {other}"))),
        }
    }
}

macro_rules! word {
    ($($item:item)*) => { $(
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
        #[serde(rename_all = "snake_case")]
        $item
    )* };
}

word! {
    /// What became of a procedural run's plan (ADR 3.11.26j D9).
    pub enum PlanOutcome { Accepted, Kept }

    /// Why a run kept its frontier.
    pub enum PlanKeptReason { Stale, Rejected, Unavailable, Timeout, Unparseable }

    /// What an adaptive run's planner was doing when its agenda moved
    /// (ADR 18.12.26d D7): the first that holds.
    pub enum ShiftPlan { Off, InFlight, Carried, Spent, Asked }

    /// The five beat templates a procedural dialogue composes.
    pub enum AtomKind { Open, Elicit, Reveal, Practise, Close }

    /// What a load found of its dialogue's `knowledge` file (ADR 18.12.26h §6):
    /// read and checked, or why the run goes on without it.
    pub enum KnowledgeOutcome { Loaded, NoDirectory, Missing, Invalid, Unsupported }
}

/// A dialogue document of either kind in the crate's canonical form (ADR
/// 3.11.26j D8): the bytes `DialogueLoad` sends. The Kotlin DSL writes plain
/// JSON and canonicalises it here, so the JVM has no canonical writer of its own.
#[uniffi::export]
pub fn canonical_dialogue(ir_json: String) -> Result<String, EmbedException> {
    let value: Value = serde_json::from_str(&ir_json).map_err(|e| crate::convert::invalid("ir_json", e))?;
    // The third kind, adaptive (ADR 18.12.26e §7): read by its own walk, which
    // reads and does not validate, as `document_from_value` does for the other
    // two; `dialogueValidate` owns every rule. The doc line above stays as it
    // is, because editing it would move this export's checksum.
    if value.get("kind").and_then(Value::as_str) == Some("adaptive") {
        let doc = lingara_embed::dialogue_ir::adaptive_from_value(&value).map_err(|e| crate::convert::invalid("ir_json", e))?;
        return Ok(doc.to_canonical_json());
    }
    let doc = lingara_embed::dialogue_ir::document_from_value(&value).map_err(|e| crate::convert::invalid("ir_json", e))?;
    Ok(doc.to_canonical_json())
}

macro_rules! record {
    ($($item:item)*) => { $(
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
        $item
    )* };
}

record! {
    /// One of an NPC's languages: levels 1–9.
    pub struct NpcLanguage {
        pub code: String,
        pub speaking: i32,
        pub comprehension: i32,
    }

    /// One run of a graph: the cast member, the learner's settings, and
    /// what a saved story resumes with.
    pub struct GraphSession {
        #[serde(default)]
        pub npc: Option<String>,
        pub source_lang: String,
        pub target_lang: String,
        pub level: i32,
        #[serde(default)]
        pub scene: Option<String>,
        #[serde(default)]
        pub facts: HashMap<String, FactValue>,
        #[serde(default)]
        pub checkpoint: Option<String>,
        #[serde(default)]
        pub window: Vec<WindowEntry>,
        /// A procedural run's saved frontier, a `PlanFragment` as JSON text
        /// (ADR 3.11.26j D9); `checkpoint` is required with it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[uniffi(default)]
        pub frontier: Option<String>,
        /// The saved run's counters and trace; only with `frontier`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[uniffi(default)]
        pub progress: Option<ProceduralProgress>,
    }

    /// A beat a procedural run crossed, as the planner reads it.
    pub struct VisitedBeat {
        pub atom: AtomKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub topic: Option<String>,
    }

    /// One beat of a procedural run's whole path (ADR 3.11.26j D13): ids and
    /// counters, never text.
    pub struct TracedBeat {
        pub id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub atom: Option<AtomKind>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub topic: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub goal: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub ending: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub left_by_edge: Option<String>,
        pub via: crate::types::CrossedVia,
        pub entered_turn: i32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub left_turn: Option<i32>,
        pub plan_seq: i32,
    }

    /// One beat of a procedural plan, the IR's `Beat` (ADR 21.12.26k §1):
    /// what `DialoguePlanned.beats` and `CheckpointReached.beat` carry.
    /// `depth` widens the IR's `u8` to an `i32`, as `TracedBeat`'s counters are.
    pub struct PlannedBeat {
        pub id: String,
        pub atom: AtomKind,
        pub depth: i32,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        #[uniffi(default = false)]
        pub sketch: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[uniffi(default = None)]
        pub topic: Option<String>,
        /// Practise only.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[uniffi(default = None)]
        pub goal: Option<String>,
        /// Close only.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[uniffi(default = None)]
        pub ending: Option<String>,
        /// The planner's only free text.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[uniffi(default = None)]
        pub angle: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        #[uniffi(default = [])]
        pub exits: Vec<PlannedExit>,
    }

    /// A way out of a beat, one level deeper: no `detour` is the done exit,
    /// a topic id a player-led branch on that topic.
    pub struct PlannedExit {
        pub to: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[uniffi(default = None)]
        pub detour: Option<String>,
    }

    /// A procedural run's counters and trace, saved beside its frontier.
    pub struct ProceduralProgress {
        #[serde(default)]
        pub visited: Vec<VisitedBeat>,
        #[serde(default)]
        pub trace: Vec<TracedBeat>,
        #[serde(default)]
        pub plans: i32,
        #[serde(default)]
        pub next_prefix: i32,
        #[serde(default)]
        pub frontier_seq: i32,
        #[serde(default)]
        pub beats: i32,
        #[serde(default)]
        pub turns: i32,
        #[serde(default)]
        pub since_crossing: i32,
        /// An adaptive run's model, shifts and met topics (ADR 18.12.26d D9):
        /// opaque text, restored as written.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[uniffi(default = None)]
        pub adaptive: Option<String>,
    }

    /// A procedural run's half of a snapshot: `GraphSession`'s `frontier` and
    /// `progress`, to restore it.
    pub struct ProceduralSnapshot {
        pub frontier: String,
        pub progress: ProceduralProgress,
    }

    /// A graph dialogue's story: only the facts the game set.
    pub struct GraphSnapshot {
        pub id: String,
        pub npc: String,
        pub checkpoint: String,
        pub facts: HashMap<String, FactValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        // The ending's id, or `abandoned` (ADR 3.11.26g §11.3).
        pub outcome: Option<String>,
    }
}
