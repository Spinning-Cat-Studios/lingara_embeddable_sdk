//! The goal met from anywhere (ADR 22.12.26n): every planned beat offers a
//! judged-only success goal, and meeting it moves the run to the standing
//! Close, `goal_close`. The tea stall with its goal's predicate removed, spoken
//! by the `boy`, who has no disposition and so plans as Medium: one detour. The
//! keeper is Railroad, so his runs show the stall as it was.

use std::sync::Arc;

use lingara_dialogue_ir::procedural::{Beat, PlanFragment, ProceduralDialogue, expand};
use lingara_dialogue_ir::{Checkpoint, DialogueIr, Document, document_from_value, limits, validate};
use serde_json::{Value, json};

use crate::api::TurnFrame;
use crate::dialogue::graph::procedural::goal_edge::{GOAL_CLOSE, expand_run};
use crate::tests::adaptive_fixture::{adaptive, adaptive_of, crossing_bearing, drives, raised, relaxed, scores};
use crate::tests::fake_api::FakeApi;
use crate::tests::procedural_fixture::*;
use crate::tests::{config, unpaused};
use crate::types::{EmbedEvent, GraphSession, PlanKeptReason, PlanOutcome, ShiftPlan, TracedBeat};

/// `doc` with a success goal only the judge decides.
pub(super) fn judged(mut doc: Value) -> Value {
    doc["procedural"]["goals"][0].as_object_mut().unwrap().remove("predicate");
    doc
}

/// The judged stall within `max_turns` and `max_beats`; it stalls after 3
/// turns. Every rule but success ends on `walked_off`.
fn bounded(max_turns: u16, max_beats: u16) -> Value {
    judged(tea_stall_ending(json!({
        "max_turns": max_turns, "max_beats": max_beats,
        "success": { "goal": "paid_up", "ending": "sold" },
        "stall": { "turns": 3, "ending": "walked_off" }, "on_limit": "walked_off"
    })))
}

pub(super) fn adaptive_judged() -> Value {
    adaptive_of(judged(tea_stall()), drives(), json!({ "threshold": 3, "budget": 2 }))
}

pub(super) fn boy() -> GraphSession {
    GraphSession { npc: Some("boy".into()), ..session() }
}

/// The boy's run of `doc` on `first_plan`; every later plan is kept.
fn run_of(doc: &Value, turns: Vec<Vec<TurnFrame>>) -> Scripted {
    scripted(doc, boy(), vec![planned(first_plan())], turns)
}

pub(super) fn onto_close(from: &str) -> Vec<TurnFrame> {
    crossing(&format!("{from}_goal"), GOAL_CLOSE)
}

pub(super) fn goodbye() -> Vec<TurnFrame> {
    crossing("goal_close_end", "sold")
}

/// Says `n` lines, answering the events of the last.
pub(super) fn say(run: &Scripted, n: usize) -> Vec<EmbedEvent> {
    (0..n).fold(Vec::new(), |_, _| run.say())
}

pub(super) fn ended(events: &[EmbedEvent]) -> Option<(&str, Option<&str>)> {
    events.iter().find_map(|e| match e {
        EmbedEvent::DialogueEnded { outcome, edge, .. } => Some((outcome.as_str(), edge.as_deref())),
        _ => None,
    })
}

pub(super) fn reasons(run: &Scripted) -> Vec<String> {
    run.plans().iter().map(|b| b["reason"].as_str().unwrap_or_default().to_owned()).collect()
}

pub(super) fn trace(run: &Scripted) -> Vec<TracedBeat> {
    run.procedural().progress.trace
}

fn close_beat() -> Beat {
    serde_json::from_value(ending(beat(GOAL_CLOSE, "close", 0), "sold")).unwrap()
}

fn is_the_close(entry: &TracedBeat) -> bool {
    let beat = close_beat();
    (&entry.id, entry.atom, &entry.ending, &entry.topic, &entry.goal) == (&beat.id, Some(beat.atom), &beat.ending, &None, &None)
}

fn document(doc: &Value) -> ProceduralDialogue {
    let Ok(Document::Procedural(doc)) = document_from_value(doc) else { panic!("a procedural document") };
    doc
}

/// `beats` as the core walks them for `npc`, and as the crate expands them.
fn expansions(doc: &Value, npc: &str, beats: &Value) -> (DialogueIr, DialogueIr) {
    let (doc, fragment): (_, PlanFragment) = (document(doc), serde_json::from_value(beats.clone()).unwrap());
    (expand_run(&doc, npc, &fragment).unwrap(), expand(&doc, npc, &fragment).unwrap())
}

fn checkpoint<'a>(ir: &'a DialogueIr, id: &str) -> &'a Checkpoint {
    ir.checkpoints.iter().find(|c| c.id == id).unwrap()
}

/// Every atom, planned: a Practise with the longest beat id and a detour, and
/// a Close on each ending; then a sketch.
fn every_atom(practise: &str) -> Value {
    let mut practised = goal(on(beat(practise, "practise", 2), "tea"), "paid_up");
    practised["exits"] = json!([{ "to": "p1_3" }, { "to": "p1_4", "detour": "river" }]);
    fragment("p1_0", vec![
        to(beat("p1_0", "open", 0), "p1_1"),
        to(on(beat("p1_1", "elicit", 1), "tea"), practise),
        practised,
        to(on(beat("p1_3", "reveal", 2), "river"), "p1_5"),
        ending(beat("p1_4", "close", 2), "walked_off"),
        ending(beat("p1_5", "close", 2), "sold"),
        on(sketch(beat("p1_6", "elicit", 3)), "tea"),
    ])
}

// 22.12.26n AC1
#[test]
fn every_planned_beat_offers_the_goal() {
    let practise = format!("p1_{}", "a".repeat(limits::MAX_BEAT_ID_CHARS - 3));
    let mut doc = judged(tea_stall());
    doc["procedural"]["goals"][0]["describe"] = json!("x".repeat(limits::MAX_DESCRIBE_CHARS));
    let mut medium = doc.clone();
    medium["npcs"][1]["disposition"] = json!({ "suggestibility": 0.5, "initiative": 0.5 });
    for doc in [doc, medium] {
        let (ir, plain) = expansions(&doc, "boy", &every_atom(&practise));
        let again = format!("{practise}_again");
        for id in ["p1_0", "p1_1", &practise, &again, "p1_3", "p1_4"] {
            let (offered, before) = (checkpoint(&ir, id), checkpoint(&plain, id));
            let first = &offered.edges[0];
            assert_eq!((first.id.as_str(), first.to.as_str()), (format!("{id}_goal").as_str(), GOAL_CLOSE), "first on `{id}`");
            assert_eq!((first.when.as_deref(), first.predicate.as_deref()), (Some("The player pays."), None), "the goal's `when`, as written");
            assert_eq!((&offered.edges[1..], &offered.steer_to), (&before.edges[..], &before.steer_to), "the rest as it was");
        }
        let close = checkpoint(&ir, GOAL_CLOSE);
        assert_eq!(close.goal, format!("Settle this with the player: {}. Then wrap up and say goodbye", "x".repeat(limits::MAX_DESCRIBE_CHARS)));
        assert_eq!((close.edges.len(), close.edges[0].id.as_str(), close.edges[0].to.as_str()), (1, "goal_close_end", "sold"));
        validate(&ir).expect("inside every bound a turn is checked against");
    }
}

// 22.12.26n AC2
#[test]
fn beats_that_need_no_goal_edge_have_none() {
    let (ir, plain) = expansions(&judged(tea_stall()), "boy", &every_atom("p1_2"));
    for id in ["p1_5", "p1_6"] {
        assert_eq!(checkpoint(&ir, id), checkpoint(&plain, id), "a Close on the success ending, and a sketch");
    }
    assert!(checkpoint(&ir, "p1_6").edges.is_empty(), "so a sketch's turn still runs no judge");
}

// 22.12.26n AC3
#[test]
fn other_specs_expand_as_before() {
    let mut no_success = judged(tea_stall());
    no_success["procedural"]["termination"].as_object_mut().unwrap().remove("success");
    let mut low = judged(tea_stall());
    low["npcs"][1]["disposition"] = json!({ "suggestibility": 0.1, "initiative": 0.5 });
    let mut taken = judged(tea_stall());
    taken["endings"].as_array_mut().unwrap().push(json!({ "id": GOAL_CLOSE }));
    let cases = [
        ("no success rule", no_success, "boy"),
        ("a goal with a predicate", tea_stall(), "boy"),
        ("a Low-following NPC", low, "boy"),
        ("a Railroad NPC", judged(tea_stall()), "keeper"),
        ("an ending named `goal_close`", taken, "boy"),
    ];
    for (name, doc, npc) in cases {
        let (ir, plain) = expansions(&doc, npc, &every_atom("p1_2"));
        assert_eq!(ir, plain, "{name}");
    }
}

// 22.12.26n AC4
#[test]
fn a_goal_met_early_ends_on_success() {
    let mut plan = first_plan();
    plan["beats"][1]["topic"] = json!("river");
    let turns = vec![crossing("p1_0_x0", "p1_1"), onto_close("p1_1"), vec![], vec![], goodbye()];
    let run = scripted(&judged(tea_stall()), boy(), vec![planned(plan)], turns);
    say(&run, 2);
    assert_eq!(run.here(), GOAL_CLOSE, "bought while the story stood on the river");
    assert_eq!(ended(&say(&run, 2)), None, "the player can still ask the price and pay");
    assert_eq!(ended(&say(&run, 1)), Some(("sold", Some("goal_close_end"))));
    let sent = run.api.turn_bodies.lock().unwrap().clone();
    assert_eq!(sent[1]["edges"][0], json!({ "id": "p1_1_goal", "to": GOAL_CLOSE, "when": "The player pays." }), "judged first");
    assert_eq!(sent[2]["checkpoint"]["goal"], "Settle this with the player: the tea is paid for. Then wrap up and say goodbye");
}

// 22.12.26n AC5
#[test]
fn the_beat_limit_does_not_undo_the_goal() {
    let walk = || vec![crossing("p1_0_x0", "p1_1"), crossing("p1_1_x0", "p1_2")];
    let from_elicit = vec![crossing("p1_0_x0", "p1_1"), onto_close("p1_1"), goodbye()];
    let from_practise = [walk(), vec![onto_close("p1_2"), goodbye()]].concat();
    for (max_beats, turns) in [(2, from_elicit), (3, from_practise)] {
        let run = run_of(&bounded(20, max_beats), turns);
        assert_eq!(ended(&say(&run, usize::from(max_beats))), None, "the crossing is beat {max_beats}, and ends nothing");
        assert_eq!((run.here().as_str(), run.procedural().progress.beats), (GOAL_CLOSE, max_beats));
        assert_eq!(trace(&run).len(), usize::from(max_beats) + 1);
        assert_eq!(ended(&say(&run, 1)), Some(("sold", Some("goal_close_end"))));
    }
    // Any other crossing that reaches the limit leads to the goodbye (ADR 23.12.26d).
    let run = run_of(&bounded(20, 2), walk());
    assert_eq!((ended(&say(&run, 2)), run.here().as_str()), (None, "limit_close"));
}

// 22.12.26n AC6
#[test]
fn the_close_ends_on_success() {
    let run = run_of(&bounded(20, 6), vec![onto_close("p1_0")]);
    assert_eq!(ended(&say(&run, 3)), None);
    assert_eq!(ended(&say(&run, 1)), Some(("sold", None)), "stalled after three turns on the Close");

    // The hard stop is one turn past these `max_turns` (ADR 24.12.26b §2).
    let run = run_of(&bounded(3, 6), vec![vec![], onto_close("p1_0")]);
    assert_eq!(ended(&say(&run, 3)), None);
    assert_eq!(ended(&say(&run, 1)), Some(("sold", None)), "the hard stop on the Close");

    let run = run_of(&bounded(1, 6), vec![onto_close("p1_0")]);
    assert_eq!(ended(&say(&run, 1)), None, "met on the last ordinary turn, the goal still gets its goodbye");
    assert_eq!(ended(&say(&run, 1)), Some(("sold", None)));

    // Off the Close, both rules end where the spec says.
    for doc in [bounded(20, 6), bounded(2, 6)] {
        assert_eq!(ended(&say(&run_of(&doc, vec![]), 3)), Some(("walked_off", None)));
    }
}

pub(super) fn shift_plans(events: &[EmbedEvent]) -> Vec<ShiftPlan> {
    events.iter().filter_map(|e| if let EmbedEvent::DialogueShifted { plan, .. } = e { Some(*plan) } else { None }).collect()
}

// 22.12.26n AC7
#[test]
fn the_close_asks_no_plan() {
    let run = run_of(&judged(tea_stall()), vec![onto_close("p1_0"), vec![]]);
    say(&run, 2);
    assert_eq!(reasons(&run), ["start"], "neither the crossing nor a turn after it");

    // Settling `paid_up` leaves `[tea, river]`: three positions moved, a shift.
    let run = run_of(&adaptive_judged(), vec![onto_close("p1_0"), vec![]]);
    assert_eq!(shift_plans(&run.say()), [ShiftPlan::Off], "the crossing's own: the budget is unspent, but nothing is asked");
    assert_eq!(shift_plans(&run.say()), [ShiftPlan::Off], "and one after it");
    assert_eq!((reasons(&run), adaptive(&run)["shifts"].clone()), (vec!["start".to_owned()], json!(0)));

    for (answer, reason) in [(planned(replan_from_elicit("p1_1", "p2")), PlanKeptReason::Stale), (kept("timeout"), PlanKeptReason::Timeout)] {
        let run = scripted(&judged(tea_stall()), boy(), vec![planned(first_plan()), answer], vec![crossing("p1_0_x0", "p1_1"), onto_close("p1_1")]);
        run.hold_plans(true);
        say(&run, 2);
        run.hold_plans(false);
        run.release_plan();
        let (event, _) = run.wait(|e| matches!(e, EmbedEvent::DialoguePlanned { .. }));
        assert!(matches!(event, EmbedEvent::DialoguePlanned { outcome: PlanOutcome::Kept, reason: Some(r), .. } if r == reason), "{event:?}");
        run.quiet();
        assert_eq!((run.here().as_str(), reasons(&run)), (GOAL_CLOSE, vec!["start".to_owned(), "crossed".to_owned()]), "no follow-up");
    }
}

/// The checkpoint ids of the next accepted plan.
fn accepted_ids(run: &Scripted) -> Vec<String> {
    let (event, _) = run.wait(|e| matches!(e, EmbedEvent::DialoguePlanned { outcome: PlanOutcome::Accepted, .. }));
    let EmbedEvent::DialoguePlanned { checkpoints, .. } = event else { unreachable!("matched above") };
    checkpoints
}

// 22.12.26n AC8
#[test]
fn the_close_is_named_in_events() {
    let api = Arc::new(FakeApi::default());
    *api.plan_answers.lock().unwrap() = vec![planned(first_plan()), planned(replan_from_elicit("p1_1", "p2"))].into();
    *api.turn_scripts.lock().unwrap() = vec![crossing("p1_0_x0", "p1_1"), onto_close("p1_1")].into();
    let embed = unpaused(config("http://127.0.0.1:9"), &api);
    let d = embed.dialogue_load(source(&judged(tea_stall())), boy()).unwrap();
    let run = Scripted { api, embed, d };
    assert_eq!(accepted_ids(&run), ["p1_0", "p1_1", "p1_2", "p1_2_again", "p1_3"], "the first plan's own expansion");
    run.embed.dialogue_say(run.d, "你好").unwrap();
    assert_eq!(accepted_ids(&run), ["p1_1", "p2_1", "p2_2"], "and a replan's");

    let reached = run.say().into_iter().find_map(|e| match e {
        EmbedEvent::CheckpointReached { checkpoint, edge, beat, .. } => Some((checkpoint, edge, beat)),
        _ => None,
    });
    assert_eq!(reached, Some((GOAL_CLOSE.into(), Some("p1_1_goal".into()), Some(close_beat()))), "the replan offers the goal too");
    assert!(trace(&run).last().is_some_and(is_the_close));

    // Closed before the goodbye: abandoned, and the trace says how far it got.
    run.embed.dialogue_close(run.d).unwrap();
    let (event, _) = run.wait(|e| matches!(e, EmbedEvent::DialogueEnded { .. }));
    let EmbedEvent::DialogueEnded { outcome, trace: Some(trace), .. } = event else { panic!("traced") };
    assert_eq!(outcome, "abandoned");
    assert!(trace.last().is_some_and(is_the_close));
}

// 22.12.26n AC9
#[test]
fn the_model_sees_the_goal_met() {
    // `tea` is raised once, then relaxes once per observation: a count of them.
    let tea = raised(450) as i32;
    let run = run_of(&adaptive_judged(), vec![crossing_bearing("p1_0_x0", "p1_1", "tea"), onto_close("p1_1"), vec![]]);
    say(&run, 2);
    assert_eq!((adaptive(&run)["met"].clone(), adaptive(&run)["model"]["drives"][0]["settled"].clone()), (json!(["paid_up"]), json!(true)));
    assert_eq!(scores(&run)[1], relaxed(tea, 450, 2), "the goal and the topic");
    say(&run, 1);
    assert_eq!(scores(&run)[1], relaxed(tea, 450, 3), "observed once per run");

    let plan = fragment("p1_0", vec![
        to(beat("p1_0", "open", 0), "p1_1"),
        to(goal(on(beat("p1_1", "practise", 1), "tea"), "paid_up"), "p1_2"),
        to(on(beat("p1_2", "reveal", 2), "river"), "p1_3"),
        ending(sketch(beat("p1_3", "close", 3)), "sold"),
    ]);
    let turns = vec![crossing_bearing("p1_0_x0", "p1_1", "tea"), vec![], crossing("p1_1_x0", "p1_2"), onto_close("p1_2")];
    let run = scripted(&adaptive_judged(), boy(), vec![planned(plan)], turns);
    say(&run, 3);
    assert_eq!((adaptive(&run)["met"].clone(), scores(&run)[1]), (json!(["paid_up"]), relaxed(tea, 450, 3)), "met by the Practise's done edge");
    say(&run, 1);
    assert_eq!((run.here().as_str(), scores(&run)[1]), (GOAL_CLOSE, relaxed(tea, 450, 4)), "so the goal edge adds no second");
}

// 22.12.26n AC10
#[test]
fn the_close_survives_a_restore() {
    let run = run_of(&judged(tea_stall()), vec![crossing("p1_0_x0", "p1_1"), onto_close("p1_1")]);
    say(&run, 2);
    let saved = run.snapshot();
    let resume = |progress: bool| {
        let mut session = GraphSession { npc: Some("boy".into()), ..restoring(&saved) };
        session.progress = session.progress.filter(|_| progress);
        scripted(&judged(tea_stall()), session, vec![], vec![vec![], goodbye()])
    };
    for with_progress in [true, false] {
        let resumed = resume(with_progress);
        assert_eq!((resumed.here().as_str(), resumed.frontier()), (GOAL_CLOSE, first_plan()));
        let entries = trace(&resumed);
        assert!(entries.last().is_some_and(is_the_close), "{entries:?}");
        assert_eq!(entries.len(), if with_progress { 3 } else { 1 });
        assert_eq!(ended(&say(&resumed, 1)), None);
        assert_eq!(ended(&say(&resumed, 1)), Some(("sold", Some("goal_close_end"))));
        assert!(resumed.plans().is_empty(), "it asks no plan");
    }

    let adaptive_run = run_of(&adaptive_judged(), vec![onto_close("p1_0")]);
    say(&adaptive_run, 1);
    let session = GraphSession { npc: Some("boy".into()), ..restoring(&adaptive_run.snapshot()) };
    let resumed = scripted(&adaptive_judged(), session, vec![], vec![goodbye()]);
    assert_eq!(adaptive(&resumed), adaptive(&adaptive_run), "an adaptive run keeps its model there");
    assert_eq!(ended(&say(&resumed, 1)), Some(("sold", Some("goal_close_end"))));
    assert!(resumed.plans().is_empty());
}
