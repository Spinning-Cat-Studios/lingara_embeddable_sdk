//! The goodbye at the limit (ADR 23.12.26d): a run that reaches `max_beats`,
//! or has taken its `max_turns`, moves to `limit_close` when its spec names an
//! `on_limit` ending, or to `limit_farewell` where it has no wind-down (ADR
//! 24.12.26b, whose own tests are `limit_farewell_tests`). The judged tea
//! stall of `goal_edge_tests`, with a third ending, `parted`, for the limits
//! alone, so a stall's `walked_off` is told from them. Spoken by the `boy`, who
//! allows detours.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use lingara_dialogue_ir::FactValue;
use lingara_dialogue_ir::procedural::Beat;
use serde_json::{Value, json};

use crate::api::TurnFrame;
use crate::dialogue::graph::procedural::goal_edge::GOAL_CLOSE;
use crate::error::ErrorKind;
use crate::tests::adaptive_fixture::{adaptive, adaptive_of, bearing, crossing_bearing, drives};
use crate::tests::fake_api::FakeApi;
use crate::tests::goal_edge_tests::{boy, ended, goodbye, judged, onto_close, reasons, say, shift_plans, trace};
use crate::tests::procedural_fixture::*;
use crate::tests::{config, unpaused};
use crate::types::{EmbedConfig, EmbedEvent, GraphSession, LogLevel, PlanKeptReason, ShiftPlan};

pub(super) type Turns = Vec<Vec<TurnFrame>>;

pub(super) const LIMIT_CLOSE: &str = "limit_close";
pub(super) const LIMIT_FAREWELL: &str = "limit_farewell";

/// The tea stall, its goal still read from `paid`, that stalls after 3 turns
/// on `walked_off` and ends on `parted` at either limit.
pub(super) fn by_predicate(max_turns: u16, max_beats: u16) -> Value {
    let mut doc = tea_stall_ending(json!({
        "max_turns": max_turns, "max_beats": max_beats,
        "success": { "goal": "paid_up", "ending": "sold" },
        "stall": { "turns": 3, "ending": "walked_off" }, "on_limit": "parted"
    }));
    doc["endings"].as_array_mut().unwrap().push(json!({ "id": "parted" }));
    doc
}

/// [`by_predicate`], its goal the judge's alone.
pub(super) fn stall(max_turns: u16, max_beats: u16) -> Value {
    judged(by_predicate(max_turns, max_beats))
}

pub(super) fn adaptive_stall(max_turns: u16, max_beats: u16) -> Value {
    adaptive_of(stall(max_turns, max_beats), drives(), json!({ "threshold": 3, "budget": 1 }))
}

/// `doc` with no `on_limit`, so its limits end on the default `abandoned`.
pub(super) fn unnamed(mut doc: Value) -> Value {
    doc["procedural"]["termination"].as_object_mut().unwrap().remove("on_limit");
    doc
}

/// `doc` with an ending that takes goodbye beat `id`'s name.
pub(super) fn taken(mut doc: Value, id: &str) -> Value {
    doc["endings"].as_array_mut().unwrap().push(json!({ "id": id }));
    doc
}

/// The boy's run of `doc` on `first_plan`; every later plan is kept.
pub(super) fn run_of(doc: &Value, turns: Turns) -> Scripted {
    scripted(doc, boy(), vec![planned(first_plan())], turns)
}

/// An Open that leads straight to a planned Close on `walked_off`.
fn onto_a_planned_close() -> Value {
    fragment("p1_0", vec![to(beat("p1_0", "open", 0), "p1_1"), ending(beat("p1_1", "close", 1), "walked_off")])
}

/// The judge's crossings along `first_plan`, the first `n` of them.
pub(super) fn walk(n: usize) -> Turns {
    (0..n).map(|k| crossing(&format!("p1_{k}_x0"), &format!("p1_{}", k + 1))).collect()
}

pub(super) fn then(mut turns: Turns, more: Turns) -> Turns {
    turns.extend(more);
    turns
}

/// The player says goodbye on the wind-down.
pub(super) fn leaves() -> Vec<TurnFrame> {
    crossing("limit_close_end", "parted")
}

/// Every crossing among `events`, as `edge → checkpoint, via`.
pub(super) fn crossed(events: &[EmbedEvent]) -> Vec<String> {
    events.iter().filter_map(|e| match e {
        EmbedEvent::CheckpointReached { checkpoint, edge: Some(edge), via, .. } => Some(format!("{edge} → {checkpoint}, {via:?}")),
        _ => None,
    }).collect()
}

/// The edge ids the last turn offered the judge.
pub(super) fn offered(run: &Scripted) -> Vec<String> {
    let bodies = run.api.turn_bodies.lock().unwrap();
    bodies.last().unwrap()["edges"].as_array().unwrap().iter().map(|e| e["id"].as_str().unwrap().to_owned()).collect()
}

pub(super) fn traced(run: &Scripted) -> Vec<String> {
    trace(run).into_iter().map(|entry| entry.id).collect()
}

pub(super) fn set(run: &Scripted, fact: &str) {
    run.embed.dialogue_set_fact(run.d, fact, FactValue::Boolean(true)).unwrap();
}

/// Why each kept plan among `events` was.
fn kept_as(events: &[EmbedEvent]) -> Vec<PlanKeptReason> {
    events.iter().filter_map(|e| if let EmbedEvent::DialoguePlanned { reason, .. } = e { *reason } else { None }).collect()
}

/// Says a line that streams while `during` runs, answering what follows.
fn say_while(run: &Scripted, during: impl Fn()) -> Vec<EmbedEvent> {
    run.api.hold_turns.store(true, Ordering::SeqCst);
    run.embed.dialogue_say(run.d, "你好").unwrap();
    run.quiet();
    during();
    run.quiet();
    run.api.hold_turns.store(false, Ordering::SeqCst);
    run.api.release_turns.notify_one();
    run.quiet()
}

/// A run of `doc` that emits `Info` lines as events.
fn logged(doc: &Value, turns: Turns) -> Scripted {
    let api = Arc::new(FakeApi::default());
    *api.plan_answers.lock().unwrap() = vec![planned(first_plan())].into();
    *api.turn_scripts.lock().unwrap() = turns.into();
    let embed = unpaused(EmbedConfig { log_level: LogLevel::Info, ..config("http://127.0.0.1:9") }, &api);
    let d = embed.dialogue_load(source(doc), boy()).unwrap();
    let run = Scripted { api, embed, d };
    run.wait(|e| matches!(e, EmbedEvent::CheckpointReached { .. }));
    run
}

// 23.12.26d AC1
#[test]
fn the_beat_limit_leads_to_a_goodbye() {
    let run = run_of(&stall(20, 2), then(walk(2), vec![leaves()]));
    run.say();
    let events = run.say();
    assert_eq!(crossed(&events), ["p1_1_x0 → limit_close, Judge"], "over the crossing's own edge");
    assert_eq!((ended(&events), run.here().as_str()), (None, LIMIT_CLOSE));
    assert_eq!((run.procedural().progress.beats, traced(&run)), (2, vec!["p1_0".into(), "p1_1".into(), LIMIT_CLOSE.into()]), "one crossing");
    assert_eq!(trace(&run)[1].left_by_edge.as_deref(), Some("p1_1_x0"));
    assert_eq!(ended(&run.say()), Some(("parted", Some("limit_close_end"))));
    let sent = run.api.turn_bodies.lock().unwrap()[2].clone();
    assert_eq!(sent["checkpoint"]["goal"], "Answer the player and settle anything still open. Tell them you will have to end the conversation soon, but do not say goodbye unless they do");
    assert_eq!(sent["edges"][1]["when"], "The player says goodbye or turns to leave.");

    // Crossed on a topic: the same landing, and its log line stays.
    let run = logged(&adaptive_stall(20, 1), vec![bearing("river"), bearing("river")]);
    let events = run.say();
    assert_eq!(crossed(&events), ["p1_0_x0 → limit_close, Judge"]);
    assert!(events.iter().any(|e| matches!(e, EmbedEvent::Log { message, .. } if message.contains("on the topic `river`"))), "{events:?}");
    assert_eq!((crossed(&run.say()), run.here().as_str()), (vec![], LIMIT_CLOSE), "a topic crosses nothing off it");
}

// 23.12.26d AC2
#[test]
fn the_goal_can_still_be_met_at_the_limit() {
    let run = run_of(&stall(20, 2), then(walk(2), vec![onto_close(LIMIT_CLOSE), goodbye()]));
    assert_eq!(crossed(&say(&run, 3)), ["limit_close_goal → goal_close, Judge"], "the player says they'll take it");
    assert_eq!(offered(&run), ["limit_close_goal", "limit_close_end"], "the goal is judged first");
    assert_eq!(ended(&run.say()), Some(("sold", Some("goal_close_end"))));

    let keeper = scripted(&stall(20, 2), session(), vec![planned(first_plan())], walk(2));
    for (name, run) in [("a goal with a predicate", run_of(&by_predicate(20, 2), walk(2))), ("a Railroad NPC", keeper)] {
        say(&run, 3);
        assert_eq!((run.here().as_str(), offered(&run)), (LIMIT_CLOSE, vec!["limit_close_end".to_owned()]), "{name}");
    }
}

// 23.12.26d AC3
#[test]
fn the_last_turn_is_the_goodbye() {
    let run = run_of(&stall(4, 6), walk(2));
    let events = say(&run, 4);
    assert_eq!((crossed(&events), ended(&events)), (vec!["p1_2_limit → limit_close, Auto".to_owned()], None));
    let progress = run.procedural().progress;
    assert_eq!((progress.beats, progress.since_crossing), (3, 0), "it counts as a crossing and a beat");
    assert_eq!(ended(&run.say()), None);
    assert_eq!(ended(&run.say()), Some(("parted", None)), "a run takes two turns more than its four at most");

    let run = run_of(&stall(4, 6), then(walk(2), vec![vec![], vec![], onto_close(LIMIT_CLOSE)]));
    assert_eq!(ended(&say(&run, 6)), Some(("sold", None)), "the goal met on the wind-down");

    // Turn `max_turns` also crossed: both are reported, in order.
    let run = run_of(&stall(1, 6), walk(1));
    assert_eq!(crossed(&run.say()), ["p1_0_x0 → p1_1, Judge", "p1_1_limit → limit_farewell, Auto"]);
    let entry = trace(&run)[1].clone();
    assert_eq!((entry.id.as_str(), entry.entered_turn, entry.left_turn), ("p1_1", 1, Some(1)));
    assert_eq!(entry.left_by_edge.as_deref(), Some("p1_1_limit"));

    // There by the beat limit on the same turn: not moved again.
    let run = run_of(&stall(4, 2), then(vec![vec![]; 2], walk(2)));
    assert_eq!((crossed(&say(&run, 4)), run.procedural().progress.beats), (vec!["p1_1_x0 → limit_close, Judge".to_owned()], 2));

    // A stall before turn `max_turns` comes first.
    assert_eq!(ended(&say(&run_of(&stall(4, 6), vec![]), 3)), Some(("walked_off", None)));

    // With one ordinary turn in all, both limits meet on it: one move.
    let run = run_of(&stall(1, 1), walk(1));
    let events = run.say();
    assert_eq!((crossed(&events), ended(&events)), (vec!["p1_0_x0 → limit_farewell, Judge".to_owned()], None));
    assert_eq!(ended(&run.say()), Some(("parted", None)));
}

/// The crossings of a run's last turn, and the ending it reached, if any.
type Want = (&'static [&'static str], Option<&'static str>);

/// A run of §4: every turn is said, and ends as `want` says.
struct Case {
    name: &'static str,
    doc: Value,
    plan: Value,
    turns: Turns,
    want: Want,
}

fn case(name: &'static str, doc: Value, plan: Value, turns: Turns, want: Want) -> Case {
    Case { name, doc, plan, turns, want }
}

fn at_the_beat_limit() -> Vec<Case> {
    let onto_goal = || then(walk(1), vec![onto_close("p1_1")]);
    let onto_planned: &'static [&'static str] = &["p1_0_x0 → p1_1, Judge"];
    let and_ended = |edge: &str, to: &str| then(walk(1), vec![crossing(edge, to)]);
    vec![
        case("2: onto `goal_close`", stall(20, 2), first_plan(), onto_goal(), (&["p1_1_goal → goal_close, Judge"], None)),
        case("3: the default", unnamed(stall(20, 1)), first_plan(), walk(1), (onto_planned, Some("abandoned"))),
        case("3: the default, onto a planned Close", unnamed(stall(20, 1)), onto_a_planned_close(), walk(1), (onto_planned, Some("abandoned"))),
        case("4: an ending named `limit_close`", taken(stall(20, 1), LIMIT_CLOSE), first_plan(), walk(1), (onto_planned, Some("parted"))),
        case("5: a planned Close", stall(20, 1), onto_a_planned_close(), walk(1), (onto_planned, None)),
        case("5: its own edge", stall(20, 1), onto_a_planned_close(), and_ended("p1_1_end", "walked_off"), (&[], Some("walked_off"))),
        case("5: its goal edge", stall(20, 1), onto_a_planned_close(), and_ended("p1_1_goal", GOAL_CLOSE), (&["p1_1_goal → goal_close, Judge"], None)),
        case("5: a stall there", stall(20, 1), onto_a_planned_close(), then(walk(1), vec![vec![]; 3]), (&[], Some("walked_off"))),
        case("5: the hard stop there", stall(3, 1), onto_a_planned_close(), then(walk(1), vec![vec![]; 3]), (&[], Some("parted"))),
        case("a Close that is a sketch", stall(20, 3), first_plan(), walk(3), (&["p1_2_x0 → limit_close, Judge"], None)),
    ]
}

fn at_the_turn_limit() -> Vec<Case> {
    vec![
        case("2: on `goal_close`", stall(3, 6), first_plan(), vec![onto_close("p1_0"), vec![], vec![]], (&[], None)),
        case("3: the default", unnamed(stall(3, 6)), first_plan(), vec![vec![]; 2], (&[], None)),
        case("3: and its last turn", unnamed(stall(2, 6)), first_plan(), vec![vec![]; 2], (&[], Some("abandoned"))),
        case("4: an ending named `limit_close`", taken(stall(2, 6), LIMIT_CLOSE), first_plan(), vec![vec![]; 2], (&[], Some("parted"))),
        case("5: on a planned Close", stall(3, 6), onto_a_planned_close(), then(walk(1), vec![vec![]; 2]), (&[], None)),
        case("a Close that is a sketch", stall(4, 6), first_plan(), then(vec![vec![]], walk(3)), (&["p1_2_x0 → p1_3, Judge", "p1_3_limit → limit_close, Auto"], None)),
    ]
}

// 23.12.26d AC4, 24.12.26b AC8
#[test]
fn other_runs_end_as_before() {
    for Case { name, doc, plan, turns, want } in at_the_beat_limit().into_iter().chain(at_the_turn_limit()) {
        let said = turns.len();
        let run = scripted(&doc, boy(), vec![planned(plan.clone())], turns);
        assert_eq!(run.frontier(), plan, "{name}: the plan was accepted");
        let events = say(&run, said);
        let end = ended(&events).map(|(outcome, _)| outcome);
        assert_eq!((crossed(&events), end), (want.0.iter().map(|c| (*c).to_owned()).collect(), want.1), "{name}");
    }

    // Row 1: the goal's predicate holds as the crossing reaches the limit, and on turn `max_turns`.
    let run = run_of(&by_predicate(20, 3), walk(2));
    say(&run, 2);
    set(&run, "paid");
    let events = run.quiet();
    assert_eq!((crossed(&events), ended(&events)), (vec!["p1_2_ok → p1_3, Auto".to_owned()], Some(("sold", None))));
    let run = run_of(&by_predicate(1, 6), vec![]);
    let events = say_while(&run, || set(&run, "paid"));
    assert_eq!((crossed(&events), ended(&events)), (vec![], Some(("sold", None))));
}

// 23.12.26d AC5
#[test]
fn a_silent_goodbye_ends_on_the_limit() {
    let run = run_of(&stall(20, 2), walk(2));
    assert_eq!(ended(&say(&run, 4)), None);
    assert_eq!(ended(&run.say()), Some(("parted", None)), "three turns with no crossing: by the farewell, not a stall on `walked_off`");
}

/// §5: the facts and the model still see a goal met at the limit.
#[test]
fn goals_are_still_met_at_the_limit() {
    let run = run_of(&by_predicate(20, 2), walk(2));
    say(&run, 2);
    set(&run, "paid");
    assert_eq!(ended(&run.quiet()), Some(("sold", None)), "the predicate comes to hold on the goodbye");

    let run = run_of(&adaptive_stall(20, 3), walk(3));
    assert_eq!(crossed(&say(&run, 3)), ["p1_2_x0 → limit_close, Judge"]);
    assert_eq!(adaptive(&run)["met"], json!(["paid_up"]), "by the Practise's done edge, whose id is kept");
}

// 23.12.26d AC6
#[test]
fn the_goodbye_asks_no_plan() {
    let run = run_of(&stall(20, 2), walk(2));
    say(&run, 3);
    assert_eq!(reasons(&run), ["start", "crossed"], "the second is `p1_1`'s");
    let run = run_of(&stall(4, 6), then(vec![vec![]; 2], walk(1)));
    say(&run, 4);
    assert_eq!((run.here().as_str(), reasons(&run)), (LIMIT_CLOSE, vec!["start".to_owned(), "crossed".to_owned()]), "with beats to spare");
    let close = scripted(&stall(20, 1), boy(), vec![planned(onto_a_planned_close())], walk(1));
    say(&close, 2);
    assert_eq!((close.here().as_str(), reasons(&close)), ("p1_1", vec!["start".to_owned()]), "nor on a planned Close at `max_beats`");

    // A line on `river` moves all three drives: a shift, with budget to spend.
    for (plan, at) in [(first_plan(), LIMIT_CLOSE), (onto_a_planned_close(), "p1_1")] {
        let turns = vec![crossing_bearing("p1_0_x0", "p1_1", "river")];
        let run = scripted(&adaptive_stall(20, 1), boy(), vec![planned(plan)], turns);
        assert_eq!((shift_plans(&run.say()), run.here().as_str()), (vec![ShiftPlan::Off], at));
        assert_eq!((reasons(&run), adaptive(&run)["shifts"].clone()), (vec!["start".to_owned()], json!(0)));
    }
    late_answers_are_kept();
}

/// `p1_1`'s plan, in flight over the move or held for its settle point.
fn late_answers_are_kept() {
    let replanned = |doc: &Value, turns: Turns| {
        let run = scripted(doc, boy(), vec![planned(first_plan()), planned(replan_from_elicit("p1_1", "p2"))], turns);
        run.hold_plans(true);
        run.say();
        run.hold_plans(false);
        run
    };
    let run = replanned(&stall(20, 2), walk(2));
    run.say();
    run.release_plan();
    assert_eq!(kept_as(&run.quiet()), [PlanKeptReason::Stale], "in flight over the crossing");
    assert_eq!((run.here().as_str(), run.plans().len()), (LIMIT_CLOSE, 2), "and asks nothing further");

    for (name, doc, turns, onto) in [("the beat move", stall(20, 2), walk(2), LIMIT_CLOSE), ("the turn move", stall(2, 6), walk(1), LIMIT_FAREWELL)] {
        let run = replanned(&doc, turns);
        let events = say_while(&run, || run.release_plan());
        assert_eq!(kept_as(&events), [PlanKeptReason::Stale], "{name}, held for its settle point");
        assert_eq!((run.here().as_str(), run.plans().len(), run.frontier()), (onto, 2, first_plan()), "{name}");
    }
}

// 23.12.26d AC7
#[test]
fn the_goodbye_is_named_in_events() {
    for (at, doc, turns) in [(LIMIT_CLOSE, stall(20, 2), then(walk(1), vec![crossing("p1_1_x0", "p2_1")])), (LIMIT_FAREWELL, stall(2, 6), walk(1))] {
        let goodbye_beat: Beat = serde_json::from_value(ending(beat(at, "close", 0), "parted")).unwrap();
        let run = scripted(&doc, boy(), vec![planned(first_plan()), planned(replan_from_elicit("p1_1", "p2"))], turns);
        let events: Vec<EmbedEvent> = run.say().into_iter().chain(run.say()).collect();
        let listed: Vec<String> = events.iter().filter_map(|e| if let EmbedEvent::DialoguePlanned { checkpoints, .. } = e { Some(checkpoints.clone()) } else { None }).flatten().collect();
        assert_eq!(listed, ["p1_1", "p2_1", "p2_2"], "the replan's own expansion");
        let reached = events.iter().find_map(|e| match e {
            EmbedEvent::CheckpointReached { checkpoint, beat, .. } if checkpoint == at => beat.clone(),
            _ => None,
        });
        assert_eq!(reached.as_ref(), Some(&goodbye_beat));
        let last = trace(&run).pop().unwrap();
        assert_eq!((last.id, last.atom, last.ending, last.topic, last.goal), (at.into(), Some(goodbye_beat.atom), Some("parted".into()), None, None));
        run.embed.dialogue_close(run.d).unwrap();
        let (event, _) = run.wait(|e| matches!(e, EmbedEvent::DialogueEnded { .. }));
        assert_eq!(ended(&[event]), Some(("abandoned", None)), "closed there, as anywhere");
    }
}

/// A saved session, spoken by the boy again.
pub(super) fn for_the_boy(saved: GraphSession) -> GraphSession {
    GraphSession { npc: Some("boy".into()), ..saved }
}

/// The refusal of a load of `doc` for `session`.
pub(super) fn refusal(run: &Scripted, doc: &Value, session: GraphSession) -> String {
    let error = run.embed.dialogue_load(source(doc), session).unwrap_err();
    assert_eq!(error.kind, ErrorKind::InvalidInput, "{error:?}");
    error.message
}

// 23.12.26d AC8
#[test]
fn the_trace_holds_both_closes() {
    let doc = stall(20, 2);
    let run = run_of(&doc, then(walk(2), vec![onto_close(LIMIT_CLOSE)]));
    say(&run, 3);
    assert_eq!(traced(&run), ["p1_0", "p1_1", LIMIT_CLOSE, GOAL_CLOSE], "max_beats + 2 entries");
    let saved = for_the_boy(restoring(&run.snapshot()));
    let resumed = scripted(&doc, saved.clone(), vec![], vec![goodbye()]);
    assert_eq!((resumed.here().as_str(), trace(&resumed)), (GOAL_CLOSE, trace(&run)));
    assert_eq!(ended(&resumed.say()), Some(("sold", Some("goal_close_end"))));

    for at in ["p1_1", LIMIT_CLOSE] {
        let mut elsewhere = saved.clone();
        elsewhere.checkpoint = Some(at.into());
        elsewhere.progress.as_mut().unwrap().trace[3].id = at.into();
        assert!(refusal(&run, &doc, elsewhere).contains("longer than max_beats + 1"), "on `{at}`");
    }
    assert!(refusal(&run, &stall(20, 1), saved).contains("longer than max_beats + 2"), "and one more on `goal_close`");
}

// 24.12.26b AC9
/// A save on an ordinary beat whose game then lowered `max_beats` to its count:
/// the next crossing leads to the farewell, a Practise's own loop included. The
/// trace has no room for a wind-down before it.
#[test]
fn a_lowered_limit_leads_to_the_goodbye() {
    let run = run_of(&stall(20, 6), walk(2));
    say(&run, 2);
    for (edge, onto) in [("p1_2_x0", "p1_3"), ("p1_2_try", "p1_2_again")] {
        let resumed = scripted(&stall(20, 2), for_the_boy(restoring(&run.snapshot())), vec![], vec![crossing(edge, onto)]);
        let events = resumed.say();
        assert_eq!((crossed(&events), ended(&events)), (vec![format!("{edge} → limit_farewell, Judge")], None));
        assert_eq!(ended(&resumed.say()), Some(("parted", None)));
        assert_eq!(trace(&resumed).len(), 4, "max_beats + 2");
        assert!(resumed.plans().is_empty(), "no plan at the limit");
    }
}

/// §3: only a finished turn makes the turn move. A save restored under a
/// lowered `max_turns` stays on its planned beat, whatever is not a finished turn.
#[test]
fn only_a_finished_turn_makes_the_turn_move() {
    let run = run_of(&stall(20, 6), then(vec![vec![]; 2], walk(1)));
    say(&run, 4);
    let resumed = scripted(&stall(4, 6), for_the_boy(restoring(&run.snapshot())), vec![], vec![]);
    set(&resumed, "warm");
    resumed.api.hold_turns.store(true, Ordering::SeqCst);
    resumed.embed.dialogue_say(resumed.d, "你好").unwrap();
    resumed.embed.dialogue_cancel(resumed.d).unwrap();
    assert_eq!((crossed(&resumed.quiet()), resumed.here().as_str(), resumed.procedural().progress.turns), (vec![], "p1_1", 4));
    resumed.api.hold_turns.store(false, Ordering::SeqCst);
    assert_eq!(crossed(&resumed.say()), ["p1_1_limit → limit_close, Auto"], "and its next turn does");
}

// 23.12.26d AC9
#[test]
fn the_goodbye_survives_a_restore() {
    let run = run_of(&stall(20, 2), walk(2));
    say(&run, 2);
    let saved = for_the_boy(restoring(&run.snapshot()));
    for with_progress in [true, false] {
        let session = GraphSession { progress: saved.progress.clone().filter(|_| with_progress), ..saved.clone() };
        let resumed = scripted(&stall(20, 2), session, vec![], vec![vec![], leaves()]);
        assert_eq!((resumed.here().as_str(), resumed.frontier()), (LIMIT_CLOSE, first_plan()));
        assert_eq!(traced(&resumed).len(), if with_progress { 3 } else { 1 });
        assert_eq!(ended(&resumed.say()), None);
        assert_eq!(offered(&resumed), ["limit_close_goal", "limit_close_end"]);
        assert_eq!(ended(&resumed.say()), Some(("parted", Some("limit_close_end"))));
        assert!(resumed.plans().is_empty(), "it asks no plan");
    }
    for doc in [unnamed(stall(20, 2)), taken(stall(20, 2), LIMIT_CLOSE)] {
        assert!(refusal(&run, &doc, saved.clone()).contains("no checkpoint `limit_close`"), "a spec with no goodbye");
    }

    let run = run_of(&adaptive_stall(20, 1), vec![crossing_bearing("p1_0_x0", "p1_1", "river")]);
    run.say();
    let resumed = scripted(&adaptive_stall(20, 1), for_the_boy(restoring(&run.snapshot())), vec![], vec![leaves()]);
    assert_eq!((resumed.here().as_str(), adaptive(&resumed)), (LIMIT_CLOSE, adaptive(&run)), "an adaptive run keeps its model there");
    assert_eq!(ended(&resumed.say()), Some(("parted", Some("limit_close_end"))));
    assert!(resumed.plans().is_empty());
}

/// The stall with a second goal, `warmed`, met by the fact `warm`: a Practise
/// on it auto-crosses without ending the run on success.
fn warming(max_beats: u16) -> Value {
    let mut doc = stall(20, max_beats);
    let warmed = json!({ "id": "warmed", "describe": "the tea is warm", "predicate": "warm", "when": "The player warms the tea." });
    doc["procedural"]["goals"].as_array_mut().unwrap().push(warmed);
    doc
}

fn practise_warming(id: &str, depth: u8) -> Value {
    goal(on(beat(id, "practise", depth), "tea"), "warmed")
}

// 23.12.26d AC10
#[test]
fn an_auto_run_stops_at_the_goodbye() {
    // A fact change: `p1_1` → `p1_2` is beat 2, and `p1_2` → `p1_3` follows it.
    let plan = fragment("p1_0", vec![
        to(beat("p1_0", "open", 0), "p1_1"),
        to(practise_warming("p1_1", 1), "p1_2"),
        to(practise_warming("p1_2", 2), "p1_3"),
        on(sketch(beat("p1_3", "elicit", 3)), "tea"),
    ]);
    let run = scripted(&warming(2), boy(), vec![planned(plan)], walk(1));
    run.say();
    set(&run, "warm");
    let events = run.quiet();
    assert_eq!((crossed(&events), run.here().as_str()), (vec!["p1_1_ok → limit_close, Auto".to_owned()], LIMIT_CLOSE));
    assert_eq!((ended(&events), run.procedural().progress.beats), (None, 2), "the later crossing is dropped");

    // After a replan of the sketch `p1_3`, whose auto-run would reach the planned Close `p4_2`.
    let first = fragment("p1_0", vec![
        to(beat("p1_0", "open", 0), "p1_1"),
        to(on(beat("p1_1", "elicit", 1), "tea"), "p1_2"),
        to(on(beat("p1_2", "reveal", 2), "river"), "p1_3"),
        sketch(practise_warming("p1_3", 3)),
    ]);
    let replan = fragment("p1_3", vec![
        to(practise_warming("p1_3", 0), "p4_1"),
        to(practise_warming("p4_1", 1), "p4_2"),
        ending(beat("p4_2", "close", 2), "walked_off"),
    ]);
    let answers = vec![planned(first), kept("unavailable"), kept("unavailable"), planned(replan.clone())];
    let run = scripted(&warming(4), boy(), answers, walk(3));
    set(&run, "warm");
    let events = say(&run, 3);
    assert_eq!(crossed(&events), ["p1_2_x0 → p1_3, Judge", "p1_3_ok → limit_close, Auto"]);
    assert_eq!((run.here().as_str(), run.frontier(), run.plans().len()), (LIMIT_CLOSE, replan, 4));
    assert_eq!((ended(&events), run.procedural().progress.beats), (None, 4));
}
