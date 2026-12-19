//! Facts on the way in and on the way out (ADR 28.10.26f D5, D6), pure.
//!
//! In: a value the game sets is declared, of its declared type, finite, and,
//! for a string, text the turn would accept (N2 §2: 1–120 characters, one
//! visible line). Out: a turn sends only the current checkpoint's
//! `may_disclose` keys that have a sendable value, never a `predicate`, and
//! the offered edges in IR order.

use lingara_dialogue_ir::{DialogueIr, Edge, FactValue, knowledge, limits, predicate, text};
use serde_json::{Map, Value, json};

use crate::dialogue::graph::runner::GraphState;

/// Why `value` cannot be `key`'s, if it cannot.
pub(crate) fn check(ir: &DialogueIr, key: &str, value: &FactValue) -> Result<(), String> {
    let Some(decl) = ir.fact(key) else { return Err(format!("no fact `{key}` is declared")) };
    if value.fact_type() != decl.kind {
        return Err(format!("fact `{key}` is declared {:?}, not {:?}", decl.kind, value.fact_type()));
    }
    match value {
        FactValue::Number(n) if !n.as_f64().is_some_and(f64::is_finite) => Err(format!("fact `{key}` must be a finite number")),
        FactValue::String(s) => sendable_text(s).map_err(|why| format!("fact `{key}` {why}")),
        _ => Ok(()),
    }
}

fn sendable_text(value: &str) -> Result<(), String> {
    text::one_line(value).map_err(|fault| fault.describe().to_owned())?;
    let n = value.chars().count();
    if n > limits::MAX_FACT_STRING_CHARS {
        return Err(format!("is {n} characters, more than the turn's {}", limits::MAX_FACT_STRING_CHARS));
    }
    Ok(())
}

/// The value a turn sends for `key`: the set one, else the default; `None`
/// when unset, or when a string default would be refused on the wire.
fn sendable<'a>(state: &'a GraphState, key: &str) -> Option<&'a FactValue> {
    let value = predicate::value(state.set_facts(), &state.ir().facts, key)?;
    match value {
        FactValue::String(s) if sendable_text(s).is_err() => None,
        _ => Some(value),
    }
}

/// Adds the graph's fields to a turn's `body` (N1's `pedagogy`, N2 §2's
/// `checkpoint`, `edges` and `facts`, and for a v2 graph 3.11.26h's stance)
/// and answers the edge ids it sent.
pub(crate) fn turn_fields(state: &GraphState, body: &mut Value) -> Vec<String> {
    let checkpoint = state.current();
    body["pedagogy"] = json!(state.ir().pedagogy);
    body["checkpoint"] = json!({ "id": checkpoint.id, "goal": checkpoint.goal, "may_disclose": checkpoint.may_disclose });
    let offered = state.offered();
    stance(state, &offered, body);
    if !offered.is_empty() {
        body["edges"] = offered.iter().map(|edge| json!({ "id": edge.id, "to": edge.to, "when": edge.when })).collect();
    }
    let facts = disclosed(state);
    if !facts.is_empty() {
        body["facts"] = Value::Object(facts);
    }
    offered.iter().map(|edge| edge.id.clone()).collect()
}

/// The turn's `facts` (ADR 18.12.26h §4): each `may_disclose` key, in order,
/// sends the game's value when it set one; else, when the run holds
/// knowledge, the body of the entry the NPC knows for it, chosen by C0's
/// `select`; else nothing for a key the file governs (the NPC does not know
/// it, or `max_entries` was reached); else its sendable `default`, as before.
/// Every key comes from `may_disclose` and every body passed C0's row check,
/// so the turn's bounds hold without a new check.
fn disclosed(state: &GraphState) -> Map<String, Value> {
    let may_disclose = &state.current().may_disclose;
    let set = state.set_facts();
    let checked = state.knowledge().zip(state.ir().knowledge.as_ref());
    let filled = match checked {
        Some((checked, reference)) => {
            let keys: Vec<&str> = may_disclose.iter().map(String::as_str).filter(|key| !set.contains_key(*key)).collect();
            knowledge::select(checked, &state.npc().id, &keys, reference.max_entries, reference.order)
        }
        None => Vec::new(),
    };
    let governed = |key: &str| checked.is_some_and(|(checked, _)| checked.governed.contains(key));
    let value = |key: &String| -> Option<Value> {
        if set.contains_key(key) {
            return sendable(state, key).map(|value| json!(value));
        }
        if let Some(found) = filled.iter().find(|s| &s.key == key) {
            return Some(json!(found.body));
        }
        if governed(key) { None } else { sendable(state, key).map(|value| json!(value)) }
    };
    may_disclose.iter().filter_map(|key| value(key).map(|v| (key.clone(), v))).collect()
}

/// ADR 3.11.26j D7: the NPC's `disposition` as written, and `steer` (the
/// `when` of the checkpoint's `steer_to` edge) only while that edge is open.
/// A v1 graph has neither, so its body is unchanged.
fn stance(state: &GraphState, offered: &[&Edge], body: &mut Value) {
    if let Some(disposition) = &state.npc().disposition {
        body["npc"]["disposition"] = json!(disposition);
    }
    let steer = state.current().steer_to.as_ref().and_then(|id| offered.iter().find(|edge| &edge.id == id));
    if let Some(when) = steer.and_then(|edge| edge.when.as_ref()) {
        body["checkpoint"]["steer"] = json!(when);
    }
}
