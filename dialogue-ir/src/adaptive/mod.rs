//! The adaptive kind (ADR 18.12.26b): a procedural document whose NPC weighs
//! declared drives, and a pure [`step`] that advances a typed [`NpcModel`] by
//! one [`Observation`] and says how far its agenda moved ([`Shift`]).
//!
//! It is read only as `dialogue.v3`. The procedural half is an unchanged
//! [`ProceduralDialogue`] (`base`), so every function over one takes
//! `&doc.base`; the adaptive half sits beside it, never inside. An adaptive
//! document is not a [`crate::Document`]: [`crate::load_document`] refuses it
//! by name, and [`load_adaptive`] reads it.

mod model;
mod observe;
mod spec_rules;
mod spec_shape;
mod step;

use serde::{Deserialize, Serialize};
use serde_json::{Number, Value};

use crate::document::typed;
use crate::ir::SCHEMA_V3;
use crate::limits::MAX_SHIFT_BUDGET;
use crate::procedural::ProceduralDialogue;
use crate::validate::{Strictness, at_strictness};
use crate::validate_bounds::size;
use crate::{IrError, Rule, Warning, parse_json, validate_v2};

pub use model::{DriveState, NpcModel, TopicMark, TopicState};
pub use observe::{Observation, Signal, goal_crossed, turn_observations};
pub use step::{BUMP, EXHAUSTED_AFTER, RELAX_DIVISOR, Shift, step};

/// An adaptive dialogue: the procedural document, and its drives. Its text
/// form is [`AdaptiveDialogue::to_canonical_json`] and [`adaptive_from_value`]
/// (the wire carries the two halves at one level, with `kind`), so it derives
/// no serde of its own.
#[derive(Debug, Clone, PartialEq)]
pub struct AdaptiveDialogue {
    pub base: ProceduralDialogue,
    pub adaptive: AdaptiveSpec,
}

impl AdaptiveDialogue {
    /// The canonical text: always `dialogue.v3`, `kind: adaptive` (§3).
    pub fn to_canonical_json(&self) -> String {
        crate::canonical::to_string(&crate::canonical::adaptive_normal_form(self))
    }
}

/// The top-level `adaptive` member (§2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct AdaptiveSpec {
    /// What the NPC wants, 1 to [`crate::limits::MAX_DRIVES`].
    pub drives: Vec<DriveDecl>,
    /// Absent and `{}` are one canonical form: neither is written.
    #[serde(default, skip_serializing_if = "AdaptBounds::is_unset")]
    pub adapt: AdaptBounds,
}

/// One weighted drive: exactly one of `goal` and `topic`, naming an id of the
/// same document (O1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct DriveDecl {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topic: Option<String>,
    /// 0..=1, held as the `Number` written, like a `Disposition`; mapped onto
    /// integers once, by [`NpcModel::start`].
    pub weight: Number,
}

impl DriveDecl {
    /// The goal or topic id the drive names (the goal, if it names both).
    pub fn id(&self) -> &str {
        self.goal.as_deref().or(self.topic.as_deref()).unwrap_or_default()
    }
}

/// When a shift re-plans, and how many times a run may: both optional, read
/// through [`AdaptBounds::threshold`] and [`AdaptBounds::budget`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct AdaptBounds {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threshold: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget: Option<u8>,
}

impl AdaptBounds {
    /// Agenda positions a shift must move: as written, else `min(2, drives)`.
    pub fn threshold(&self, drives: usize) -> u8 {
        self.threshold.unwrap_or(drives.min(2) as u8)
    }

    /// Plans a run may ask on a shift: as written, else `max(1, max_beats / 4)` (O2).
    pub fn budget(&self, max_beats: u16) -> u8 {
        self.budget.unwrap_or_else(|| (max_beats / 4).clamp(1, u16::from(u8::MAX)) as u8)
    }

    fn is_unset(&self) -> bool {
        self.threshold.is_none() && self.budget.is_none()
    }
}

/// The most `adapt.budget` may be for a document of `max_beats`:
/// `min(max_beats, MAX_SHIFT_BUDGET)` (O2, §4 rule 9).
pub fn budget_cap(max_beats: u16) -> u8 {
    max_beats.min(u16::from(MAX_SHIFT_BUDGET)) as u8
}

/// Reads an adaptive document from a parsed value, **without** validating it:
/// the v3 adaptive root's walk (§4 rules 1–2), then the types. A document that
/// breaks a procedural rule or §4 rules 3–9 reads; [`validate_adaptive`]
/// refuses it.
pub fn adaptive_from_value(value: &Value) -> Result<AdaptiveDialogue, IrError> {
    spec_shape::walk(value)?;
    // `kind` is not a field, and `adaptive` is the other half.
    let mut body = value.clone();
    let adaptive = body.as_object_mut().and_then(|map| {
        map.remove("kind");
        map.remove("adaptive")
    });
    Ok(AdaptiveDialogue { base: typed(body)?, adaptive: typed(adaptive.unwrap_or_default())? })
}

/// The adaptive twin of [`crate::validate_with`]: the schema, the procedural
/// rules on `base`, §4 rules 3–9, then the canonical size of the whole
/// adaptive text, `adaptive` block included.
pub fn validate_adaptive(doc: &AdaptiveDialogue, strictness: Strictness) -> Result<Vec<Warning>, IrError> {
    if doc.base.schema != SCHEMA_V3 {
        return Err(IrError::new(Rule::KindMismatch, "schema", format!("an adaptive dialogue is always \"{SCHEMA_V3}\"")));
    }
    let warnings = validate_v2::procedural_body(&doc.base)?;
    spec_rules::check(doc)?;
    size(doc.to_canonical_json().len())?;
    at_strictness(warnings, strictness)
}

/// Parses, reads and validates at load strictness: an adaptive document ready
/// to run, and its warnings.
pub fn load_adaptive(text: &str) -> Result<(AdaptiveDialogue, Vec<Warning>), IrError> {
    let doc = adaptive_from_value(&parse_json(text)?)?;
    let warnings = validate_adaptive(&doc, Strictness::Load)?;
    Ok((doc, warnings))
}
