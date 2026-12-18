//! §4 rules 3–9 (ADR 18.12.26b), run by `validate_adaptive` after the
//! procedural rules. They reuse the existing `Rule` words, so Backend's wire
//! mapping is unchanged.

use super::{AdaptiveDialogue, DriveDecl, budget_cap};
use crate::limits::{MAX_AGENDA, MAX_DRIVES};
use crate::path::{index, member};
use crate::validate_bounds::count;
use crate::{IrError, Rule};

const DRIVES: &str = "adaptive.drives";

pub(crate) fn check(doc: &AdaptiveDialogue) -> Result<(), IrError> {
    let drives = &doc.adaptive.drives;
    count(drives.len(), DRIVES, 1, MAX_DRIVES)?;
    for (i, drive) in drives.iter().enumerate() {
        let path = index(DRIVES, i);
        let target = target(drive, &path)?;
        names(doc, drive, &target)?;
        if drives[..i].iter().any(|earlier| earlier.id() == drive.id()) {
            return Err(IrError::new(Rule::DuplicateId, target, format!("repeats the drive \"{}\"", drive.id())));
        }
        weight(drive, &path)?;
    }
    bounds(doc)
}

/// Rule 4: exactly one of `goal` and `topic`; the path of the one written.
fn target(drive: &DriveDecl, path: &str) -> Result<String, IrError> {
    match (&drive.goal, &drive.topic) {
        (Some(_), None) => Ok(member(path, "goal")),
        (None, Some(_)) => Ok(member(path, "topic")),
        (None, None) => Err(IrError::new(Rule::MissingMember, path, "holds neither a `goal` nor a `topic`")),
        (Some(_), Some(_)) => Err(IrError::new(Rule::Bound, path, "holds both a `goal` and a `topic`")),
    }
}

/// Rule 5: the id names a goal (or a topic) of `procedural` (O1).
fn names(doc: &AdaptiveDialogue, drive: &DriveDecl, path: &str) -> Result<(), IrError> {
    let base = &doc.base;
    let (found, what) = match &drive.goal {
        Some(goal) => (base.goal(goal).is_some(), "goal"),
        None => (drive.topic.as_deref().is_some_and(|t| base.topic(t).is_some()), "topic"),
    };
    if found { Ok(()) } else { Err(IrError::new(Rule::UnknownTarget, path, format!("names no {what}: \"{}\"", drive.id()))) }
}

/// Rule 7: a finite number from 0 to 1.
fn weight(drive: &DriveDecl, path: &str) -> Result<(), IrError> {
    if drive.weight.as_f64().is_some_and(|x| x.is_finite() && (0.0..=1.0).contains(&x)) {
        return Ok(());
    }
    Err(IrError::new(Rule::NumberRange, member(path, "weight"), "must be a number from 0 to 1"))
}

/// Rules 8 and 9: the threshold within the agenda, the budget within O2's cap.
/// A budget of 0 is allowed: the model still steps, but no shift plans.
fn bounds(doc: &AdaptiveDialogue) -> Result<(), IrError> {
    let adapt = &doc.adaptive.adapt;
    let most_threshold = MAX_AGENDA.min(doc.adaptive.drives.len());
    if let Some(threshold) = adapt.threshold.filter(|t| !(1..=most_threshold).contains(&usize::from(*t))) {
        let message = format!("is {threshold}; it must be from 1 to {most_threshold}");
        return Err(IrError::new(Rule::NumberRange, "adaptive.adapt.threshold", message));
    }
    let cap = budget_cap(doc.base.procedural.termination.max_beats);
    match adapt.budget.filter(|b| *b > cap) {
        Some(budget) => Err(IrError::new(Rule::NumberRange, "adaptive.adapt.budget", format!("is {budget}; it must be from 0 to {cap}"))),
        None => Ok(()),
    }
}
