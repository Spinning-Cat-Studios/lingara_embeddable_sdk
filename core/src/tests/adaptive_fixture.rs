//! An adaptive tea stall and the turns the tests script over it (ADR
//! 18.12.26d). It is `procedural_fixture`'s tea stall as `dialogue.v3`, `kind:
//! adaptive`, with three drives: `paid_up` (0.5 → 500), `tea` (0.45 → 450)
//! and `river` (0.35 → 350), so the starting agenda is `[paid_up, tea, river]`.
//! With the threshold at 3, A0's step (`BUMP` 250, relax a quarter of the way
//! back) gives the tests two levers:
//!
//! - a line on `river` lifts it to 600, the agenda becomes `[river, paid_up,
//!   tea]`, every position moves, and the turn shifts;
//! - a line on `tea` lifts it to 700, the agenda becomes `[tea, paid_up,
//!   river]`, two positions move, and the turn does not shift.
//!
//! A raised `river` relaxes 600 → 538 → 491 → 456 → 430: four plain turns
//! before it falls under `tea` and the agenda moves three positions again.

use lingara_dialogue_ir::adaptive::{BUMP, RELAX_DIVISOR};
use serde_json::{Value, json};

use crate::api::TurnFrame;
use crate::tests::procedural_fixture::{Scripted, tea_stall, tea_stall_ending};

/// The three drives, as the document declares them.
pub fn drives() -> Value {
    json!([
        { "goal": "paid_up", "weight": 0.5 },
        { "topic": "tea", "weight": 0.45 },
        { "topic": "river", "weight": 0.35 }
    ])
}

/// `doc`, a `dialogue.v2` procedural document, as an adaptive one with
/// `drives` and `adapt`.
pub fn adaptive_of(mut doc: Value, drives: Value, adapt: Value) -> Value {
    doc["schema"] = json!("dialogue.v3");
    doc["kind"] = json!("adaptive");
    doc["adaptive"] = json!({ "drives": drives, "adapt": adapt });
    doc
}

/// The adaptive tea stall, threshold 3, with `budget` shift plans (`None`:
/// A0's default, `max(1, max_beats / 4)` = 1 for its six beats).
pub fn adaptive_stall(budget: Option<u8>) -> Value {
    let adapt = match budget {
        Some(budget) => json!({ "threshold": 3, "budget": budget }),
        None => json!({ "threshold": 3 }),
    };
    adaptive_of(tea_stall(), drives(), adapt)
}

/// The tea stall with no success rule and a long stall, so meeting `paid_up`
/// ends nothing, and one drive on it: once it is met every drive is settled.
pub fn one_drive_stall() -> Value {
    let doc = tea_stall_ending(json!({ "max_turns": 20, "max_beats": 6, "stall": { "turns": 6, "ending": "walked_off" }, "on_limit": "walked_off" }));
    adaptive_of(doc, json!([{ "goal": "paid_up", "weight": 0.5 }]), json!({}))
}

/// A turn whose judge names `topic` and crosses nothing.
pub fn bearing(topic: &str) -> Vec<TurnFrame> {
    vec![TurnFrame::Delta("好".into()), TurnFrame::Topic { id: topic.into() }]
}

/// A turn whose judge names `topic` and crosses `edge` to `to`.
pub fn crossing_bearing(edge: &str, to: &str, topic: &str) -> Vec<TurnFrame> {
    vec![TurnFrame::Delta("好".into()), TurnFrame::Topic { id: topic.into() }, TurnFrame::Transition { edge: edge.into(), to: to.into() }]
}

/// A plan body's `agenda`, `None` when it has none.
pub fn agenda(body: &Value) -> Option<Vec<String>> {
    body.get("agenda").map(|a| serde_json::from_value(a.clone()).unwrap())
}

/// The run's saved `progress.adaptive`, parsed.
pub fn adaptive(run: &Scripted) -> Value {
    serde_json::from_str(run.procedural().progress.adaptive.as_deref().expect("an adaptive run saves its model")).unwrap()
}

/// Each drive's score, in declaration order.
pub fn scores(run: &Scripted) -> Vec<u64> {
    adaptive(run)["model"]["drives"].as_array().unwrap().iter().map(|d| d["score"].as_u64().unwrap()).collect()
}

/// A0's relax, `n` times: `score += (base − score) / RELAX_DIVISOR`, truncating.
pub fn relaxed(mut score: i32, base: i32, n: usize) -> u64 {
    for _ in 0..n {
        score += (base - score) / RELAX_DIVISOR;
    }
    score as u64
}

/// A raised drive's score: its base plus one `BUMP`.
pub fn raised(base: u16) -> u64 {
    u64::from(base + BUMP)
}
