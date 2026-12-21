//! The beats a game is told (ADR 21.12.26j): an accepted plan's
//! `DialoguePlanned` carries the fragment's beats, every procedural
//! `CheckpointReached` carries the beat it is on, and a kept plan and a static
//! graph serialise exactly as they did before.

use std::sync::Arc;

use lingara_dialogue_ir::procedural::Beat;
use serde_json::{Value, json};

use crate::api::TurnFrame;
use crate::tests::fake_api::FakeApi;
use crate::tests::procedural_fixture::*;
use crate::tests::{config, unpaused};
use crate::types::{EmbedEvent, GraphSession, PlanOutcome};

/// A run like `scripted`'s, but the start reach and what came before it are
/// returned rather than dropped.
fn started_run(doc: &Value, session: GraphSession, plans: Vec<PlanScript>, turns: Vec<Vec<TurnFrame>>) -> (Scripted, EmbedEvent, Vec<EmbedEvent>) {
    let api = Arc::new(FakeApi::default());
    *api.plan_answers.lock().unwrap() = plans.into();
    *api.turn_scripts.lock().unwrap() = turns.into();
    let embed = unpaused(config("http://127.0.0.1:9"), &api);
    let d = embed.dialogue_load(source(doc), session).unwrap();
    let run = Scripted { api, embed, d };
    let (start, before) = run.wait(|e| matches!(e, EmbedEvent::CheckpointReached { .. }));
    (run, start, before)
}

fn beats_of(fragment: &Value) -> Vec<Beat> {
    serde_json::from_value(fragment["beats"].clone()).unwrap()
}

/// Every `CheckpointReached` among `events`, as `(checkpoint, beat)`.
fn reaches(events: &[EmbedEvent]) -> Vec<(String, Option<Beat>)> {
    events.iter().filter_map(|e| match e {
        EmbedEvent::CheckpointReached { checkpoint, beat, .. } => Some((checkpoint.clone(), beat.clone())),
        _ => None,
    }).collect()
}

fn beat_id(reach: &(String, Option<Beat>)) -> Option<&str> {
    reach.1.as_ref().map(|b| b.id.as_str())
}

// 21.12.26j AC1
#[test]
fn an_accepted_plan_carries_its_beats() {
    let (_run, _, before) = started_run(&tea_stall(), session(), vec![planned(first_plan())], vec![]);
    let beats = before.iter().find_map(|e| match e {
        EmbedEvent::DialoguePlanned { outcome: PlanOutcome::Accepted, beats, .. } => Some(beats.clone()),
        _ => None,
    }).expect("an accepted plan");
    assert_eq!(beats, beats_of(&first_plan()), "the checked fragment's beats, in fragment order");
    assert_eq!(beats[0].id, "p1_0", "anchor first");
    assert_eq!((beats[1].topic.as_deref(), beats[1].exits[0].to.as_str()), (Some("tea"), "p1_2"));
    assert!(beats[3].sketch, "a sketch beat says so");
    let angled = fragment("p1_0", vec![to(with_angle(beat("p1_0", "open", 0), "greet warmly"), "p1_1"), ending(beat("p1_1", "close", 1), "sold")]);
    let (_run, _, before) = started_run(&tea_stall(), session(), vec![planned(angled)], vec![]);
    let angle = before.iter().find_map(|e| match e {
        EmbedEvent::DialoguePlanned { beats, .. } => beats.first().and_then(|b| b.angle.clone()),
        _ => None,
    });
    assert_eq!(angle.as_deref(), Some("greet warmly"), "with each beat's angle");
}

fn with_angle(mut beat: Value, angle: &str) -> Value {
    beat["angle"] = json!(angle);
    beat
}

// 21.12.26j AC2
#[test]
fn a_kept_plan_carries_no_beats() {
    let (run, _, before) = started_run(&tea_stall(), session(), vec![kept("unavailable")], vec![]);
    let kept = before.iter().find(|e| matches!(e, EmbedEvent::DialoguePlanned { .. })).expect("a plan event");
    assert!(matches!(kept, EmbedEvent::DialoguePlanned { outcome: PlanOutcome::Kept, beats, .. } if beats.is_empty()));
    let want = json!({ "type": "dialogue_planned", "dialogue": run.d, "outcome": "kept", "checkpoints": [], "reason": "unavailable" });
    assert_eq!(serde_json::to_value(kept).unwrap(), want, "byte-for-byte today's shape");
}

// 21.12.26j AC3
#[test]
fn every_reach_names_its_beat() {
    let doc = tea_stall_ending(json!({ "max_turns": 20, "max_beats": 6 }));
    let turns = vec![crossing("p1_0_x0", "p1_1"), crossing("p1_1_x0", "p1_2"), crossing("p1_2_try", "p1_2_again"), crossing("p1_2_again_x0", "p1_3")];
    let plans = vec![planned(first_plan()), kept("unavailable"), kept("unavailable"), kept("unavailable"), kept("unavailable")];
    let (run, start, _) = started_run(&doc, session(), plans, turns);
    let start = reaches(&[start]).remove(0);
    assert_eq!((beat_id(&start), start.1.as_ref().map(|b| b.atom)), (Some("p1_0"), Some(beats_of(&first_plan())[0].atom)), "a planned start");
    let mut events = Vec::new();
    (0..4).for_each(|_| events.extend(run.say()));
    let crossed = reaches(&events);
    let ids: Vec<(&str, Option<&str>)> = crossed.iter().map(|r| (r.0.as_str(), beat_id(r))).collect();
    assert_eq!(ids, [("p1_1", Some("p1_1")), ("p1_2", Some("p1_2")), ("p1_2_again", Some("p1_2")), ("p1_3", Some("p1_3"))]);
    assert_eq!(crossed[1].1, crossed[2].1, "`p1_2_again` carries `p1_2`'s beat");
    assert!(crossed[3].1.as_ref().is_some_and(|b| b.sketch), "a reached sketch says so");

    let (_seeded, start, _) = started_run(&tea_stall(), session(), vec![kept("unavailable")], vec![]);
    let start = reaches(&[start]).remove(0);
    assert_eq!((beat_id(&start), start.1.as_ref().map(|b| b.atom)), (Some("p1_0"), Some(beats_of(&first_plan())[0].atom)), "a seeded start: the seed's Open anchor");

    let saved = scripted(&tea_stall(), session(), vec![planned(first_plan())], vec![crossing("p1_0_x0", "p1_1")]);
    saved.say();
    let (_restored, start, _) = started_run(&tea_stall(), restoring(&saved.snapshot()), vec![kept("unavailable")], vec![]);
    let start = reaches(&[start]).remove(0);
    assert_eq!((start.0.as_str(), beat_id(&start)), ("p1_1", Some("p1_1")), "a restored start");
}

fn hall() -> Value {
    json!({
        "schema": "dialogue.v1", "id": "hall", "pedagogy": "none",
        "npcs": [{ "id": "keeper", "name": "Mei" }],
        "start": "intro",
        "checkpoints": [
            { "id": "intro", "goal": "Greet", "edges": [{ "id": "hello", "to": "ask", "when": "the player greets her" }] },
            { "id": "ask", "goal": "Ask", "edges": [{ "id": "done", "to": "success", "when": "the player asks" }] }
        ]
    })
}

// 21.12.26j AC4
#[test]
fn a_static_reach_carries_no_beat() {
    let (run, start, _) = started_run(&hall(), session(), vec![], vec![crossing("hello", "ask")]);
    let want = json!({ "type": "checkpoint_reached", "dialogue": run.d, "checkpoint": "intro", "edge": null, "via": "start" });
    assert_eq!(serde_json::to_value(&start).unwrap(), want, "byte-for-byte today's shape");
    let crossed = reaches(&run.say());
    assert_eq!(crossed.len(), 1);
    assert_eq!(crossed[0], ("ask".to_owned(), None), "a static crossing carries no beat");
}
