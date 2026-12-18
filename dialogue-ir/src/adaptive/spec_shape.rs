//! The adaptive root's shape walk (ADR 18.12.26b §4 rules 1–2): `schema` is
//! `dialogue.v3`, then the procedural root's members with `kind` as
//! `adaptive`, plus a closed `adaptive` member. Its numbers and ids are
//! `spec_rules.rs`'s.

use serde_json::Value;

use crate::ir::SCHEMA_V3;
use crate::shape::{Member, array, object, one_of, string};
use crate::shape_v2::{PROCEDURAL_ROOT_V3, each, number, small};
use crate::{IrError, Rule};

const ADAPTIVE: &[Member] = &[Member("drives", true, drives), Member("adapt", false, adapt)];
const DRIVE: &[Member] = &[Member("goal", false, string), Member("topic", false, string), Member("weight", true, number)];
const ADAPT: &[Member] = &[Member("threshold", false, small), Member("budget", false, small)];

/// Rule 1, then rule 2 through the `adaptive` member's check.
pub(crate) fn walk(root: &Value) -> Result<(), IrError> {
    let map = root.as_object().ok_or_else(|| IrError::new(Rule::Bound, "", "must be an object"))?;
    if map.get("schema").and_then(Value::as_str) != Some(SCHEMA_V3) {
        return Err(IrError::new(Rule::KindMismatch, "schema", format!("an adaptive dialogue is always \"{SCHEMA_V3}\"")));
    }
    if let Some(name) = ["start", "checkpoints"].into_iter().find(|name| map.contains_key(*name)) {
        return Err(IrError::new(Rule::KindMismatch, name, "is not a member of an adaptive dialogue"));
    }
    object(root, "", &root_table(), true).map_err(v3_words)
}

/// `PROCEDURAL_ROOT_V3`, so `knowledge` is inherited (ADR 18.12.26a §1), with
/// its `kind` check replaced (`kind_v3` there, `adaptive` alone here), plus
/// the required `adaptive`.
fn root_table() -> Vec<Member> {
    let procedural = PROCEDURAL_ROOT_V3.iter().map(|Member(name, required, check)| {
        let check = if *name == "kind" { kind } else { *check };
        Member(name, *required, check)
    });
    procedural.chain(std::iter::once(Member("adaptive", true, adaptive))).collect()
}

/// The machinery's unknown-member message names v1; this walk says v3.
fn v3_words(mut err: IrError) -> IrError {
    if err.rule == Rule::UnknownMember {
        err.message = format!("is not a member of {SCHEMA_V3}");
    }
    err
}

fn kind(value: &Value, path: &str) -> Result<(), IrError> {
    one_of(value, path, &["adaptive"])
}

fn adaptive(value: &Value, path: &str) -> Result<(), IrError> {
    object(value, path, ADAPTIVE, false)
}

fn drives(value: &Value, path: &str) -> Result<(), IrError> {
    array(value, path, each(DRIVE))
}

fn adapt(value: &Value, path: &str) -> Result<(), IrError> {
    object(value, path, ADAPT, false)
}
