//! The Rust adaptive builder (ADR 18.12.26e §2): a [`Procedural`] builder
//! plus the drives its NPC weighs and the bounds on how far it may adapt.
//! It wraps the procedural builder rather than extending it, so a procedural
//! document still cannot carry `drives`. `build()` runs the crate's
//! [`validate_adaptive`] and adds no check of its own: a built document is
//! one the core loads, and its canonical text is always `dialogue.v3`.

use serde_json::Number;

use crate::adaptive::{AdaptBounds, AdaptiveDialogue, AdaptiveSpec, DriveDecl, validate_adaptive};
use crate::ir::SCHEMA_V3;
use crate::validate::Strictness;
use crate::IrError;

use super::{Procedural, builder_number};

/// An adaptive dialogue under construction: the procedural document, and its drives.
pub struct Adaptive {
    base: Procedural,
    drives: Vec<DriveDecl>,
    adapt: AdaptBounds,
}

impl Adaptive {
    /// `base` carries everything procedural, `knowledge` included (ADR 18.12.26a).
    pub fn new(base: Procedural) -> Self {
        Adaptive { base, drives: Vec::new(), adapt: AdaptBounds::default() }
    }

    /// A drive, in author order.
    pub fn drive(mut self, drive: Drive) -> Self {
        self.drives.push(drive.0);
        self
    }

    /// The re-plan threshold and the shift budget; an unset member stays unset.
    pub fn adapt(mut self, adapt: Adapt) -> Self {
        self.adapt = adapt.0;
        self
    }

    /// The procedural defaults, then the crate's own adaptive validation
    /// (the procedural rules and A0 §4 rules 3–9), with its paths and rules.
    pub fn build(self) -> Result<AdaptiveDialogue, IrError> {
        let mut base = self.base.finish()?;
        // `validate_adaptive` checks the schema first: an assembled value never
        // passed the walk that would have required it.
        base.schema = SCHEMA_V3.into();
        let doc = AdaptiveDialogue { base, adaptive: AdaptiveSpec { drives: self.drives, adapt: self.adapt } };
        validate_adaptive(&doc, Strictness::Load)?;
        Ok(doc)
    }
}

/// One weighted drive over a goal or a topic of the same document (O1).
/// Each constructor writes exactly one member, so neither and both are unwritable.
pub struct Drive(DriveDecl);

impl Drive {
    /// A drive toward a goal, weight 0–1.
    pub fn goal(id: &str, weight: f64) -> Self {
        Drive(DriveDecl { goal: Some(id.into()), topic: None, weight: held(weight) })
    }

    /// A drive toward a topic, weight 0–1.
    pub fn topic(id: &str, weight: f64) -> Self {
        Drive(DriveDecl { goal: None, topic: Some(id.into()), weight: held(weight) })
    }
}

/// A weight outside the builder's range is held as `2`, which `number_range`
/// refuses at build with the drive's own path (as `disposition` does).
fn held(weight: f64) -> Number {
    builder_number(weight).unwrap_or_else(|| Number::from(2))
}

/// `adapt`'s two optional members. The default sets neither, and then the
/// canonical text has no `adapt` at all.
#[derive(Default)]
pub struct Adapt(AdaptBounds);

impl Adapt {
    /// Agenda positions a shift must move before it re-plans.
    pub fn threshold(mut self, threshold: u8) -> Self {
        self.0.threshold = Some(threshold);
        self
    }

    /// Plans a run may ask on a shift; 0 is valid.
    pub fn budget(mut self, budget: u8) -> Self {
        self.0.budget = Some(budget);
        self
    }
}
