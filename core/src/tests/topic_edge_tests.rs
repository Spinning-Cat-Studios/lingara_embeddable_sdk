//! The topic that answers the beat (ADR 23.12.26a): a finished turn that names
//! a topic and no edge crosses the exit that topic answers. The adaptive tea
//! stall over `fake_api`'s scripted turns; a plan with a detour is walked by
//! the `boy`, since the keeper is Railroad and is allowed none.

use std::sync::Arc;

use lingara_dialogue_ir::FactValue;
use serde_json::{Value, json};

use crate::api::TurnFrame;
use crate::tests::adaptive_fixture::*;
use crate::tests::adaptive_run_tests::{reasons, shifts};
use crate::tests::fake_api::FakeApi;
use crate::tests::goal_edge_tests::{adaptive_judged, boy};
use crate::tests::procedural_fixture::*;
use crate::tests::{config, unpaused};
use crate::types::{CrossedVia, DialoguePhase, EmbedConfig, EmbedEvent, GraphSession, LogLevel, ShiftPlan};

type Turns = Vec<Vec<TurnFrame>>;

/// Open `p1_0` → `second`, whose id is `p1_1`: its done exit leads to the Close
/// `p1_2`, and its detours onto `detours` to the Elicits `p1_3` and `p1_4`.
fn through(second: Value, detours: &[&str]) -> Value {
    let mut exits = vec![json!({ "to": "p1_2" })];
    let mut beats = vec![to(beat("p1_0", "open", 0), "p1_1"), second, ending(beat("p1_2", "close", 2), "sold")];
    for (k, topic) in detours.iter().enumerate() {
        let (onto, after) = (format!("p1_{}", k + 3), format!("p1_{}", k + 5));
        exits.push(json!({ "to": onto, "detour": topic }));
        beats.push(to(on(beat(&onto, "elicit", 2), topic), &after));
        beats.push(ending(sketch(beat(&after, "close", 3)), "sold"));
    }
    beats[1]["exits"] = json!(exits);
    fragment("p1_0", beats)
}

fn elicit(topic: &str) -> Value {
    on(beat("p1_1", "elicit", 1), topic)
}

fn reveal_river() -> Value {
    on(beat("p1_1", "reveal", 1), "river")
}

fn practise_tea() -> Value {
    goal(on(beat("p1_1", "practise", 1), "tea"), "paid_up")
}

/// An Open on whose done exit is an Elicit on `tea`, with a detour onto `river`.
fn open_with_a_detour() -> Value {
    let mut open = beat("p1_0", "open", 0);
    open["exits"] = json!([{ "to": "p1_1" }, { "to": "p1_2", "detour": "river" }]);
    fragment("p1_0", vec![
        open,
        to(elicit("tea"), "p1_3"),
        to(on(beat("p1_2", "elicit", 1), "river"), "p1_4"),
        ending(beat("p1_3", "close", 2), "sold"),
        ending(beat("p1_4", "close", 2), "sold"),
    ])
}

/// A planned Open that leads straight to the goodbye, as the seed's does.
fn open_onto_a_close() -> Value {
    fragment("p1_0", vec![to(beat("p1_0", "open", 0), "p1_1"), ending(beat("p1_1", "close", 1), "sold")])
}

/// Onto `p1_1`, by the judge.
fn onto_second() -> Vec<TurnFrame> {
    crossing("p1_0_x0", "p1_1")
}

/// The boy's run of the adaptive stall on `plan`; every later plan is kept.
fn boy_run(plan: Value, turns: Turns) -> Scripted {
    scripted(&adaptive_stall(Some(2)), boy(), vec![planned(plan)], turns)
}

/// [`boy_run`] for `session`, on a handle that emits `Info` lines as events.
fn logged(session: GraphSession, plan: Value, turns: Turns) -> Scripted {
    let api = Arc::new(FakeApi::default());
    *api.plan_answers.lock().unwrap() = vec![planned(plan)].into();
    *api.turn_scripts.lock().unwrap() = turns.into();
    let embed = unpaused(EmbedConfig { log_level: LogLevel::Info, ..config("http://127.0.0.1:9") }, &api);
    let d = embed.dialogue_load(source(&adaptive_stall(Some(2))), session).unwrap();
    let run = Scripted { api, embed, d };
    run.wait(|e| matches!(e, EmbedEvent::CheckpointReached { .. }));
    run
}

/// Says `n` lines, answering the events of the last.
fn say(run: &Scripted, n: usize) -> Vec<EmbedEvent> {
    (0..n).fold(Vec::new(), |_, _| run.say())
}

/// Every crossing among `events`, as `edge → checkpoint`, each the judge's.
fn crossed(events: &[EmbedEvent]) -> Vec<String> {
    events.iter().filter_map(|e| match e {
        EmbedEvent::CheckpointReached { checkpoint, edge: Some(edge), via, .. } => {
            assert_eq!(*via, CrossedVia::Judge, "over `{edge}`");
            Some(format!("{edge} → {checkpoint}"))
        }
        _ => None,
    }).collect()
}

/// The log lines a topic's crossing wrote.
fn topic_lines(events: &[EmbedEvent]) -> Vec<String> {
    events.iter().filter_map(|e| match e {
        EmbedEvent::Log { level: LogLevel::Info, message, .. } if message.contains("on the topic") => Some(message.clone()),
        _ => None,
    }).collect()
}

/// The edge ids the last turn offered the judge.
fn offered(run: &Scripted) -> Vec<String> {
    let bodies = run.api.turn_bodies.lock().unwrap();
    bodies.last().unwrap()["edges"].as_array().unwrap().iter().map(|e| e["id"].as_str().unwrap().to_owned()).collect()
}

// 23.12.26a AC1
#[test]
fn the_beats_own_topic_crosses_its_done_exit() {
    let run = logged(session(), first_plan(), vec![onto_second(), bearing("tea")]);
    assert!(topic_lines(&run.say()).is_empty(), "the judge's own crossing writes no such line");
    let events = run.say();
    assert_eq!(crossed(&events), ["p1_1_x0 → p1_2"]);
    let lines = topic_lines(&events);
    assert!(lines.len() == 1 && lines[0].contains("`p1_1_x0`") && lines[0].contains("`tea`"), "{lines:?}");
}

// 23.12.26a AC2
#[test]
fn walk_eights_verdicts_do_not_stall() {
    let run = scripted(&adaptive_stall(None), session(), vec![planned(first_plan())], vec![onto_second(), vec![], bearing("tea"), vec![]]);
    let events = say(&run, 4);
    assert!(!events.iter().any(|e| matches!(e, EmbedEvent::DialogueEnded { .. })), "{events:?}");
    assert_eq!((run.here().as_str(), run.snapshot().phase), ("p1_2", DialoguePhase::Idle));
}

// 23.12.26a AC3
#[test]
fn a_topic_takes_its_detour() {
    let mut following = adaptive_stall(Some(2));
    following["npcs"][1]["disposition"] = json!({ "suggestibility": 0.9, "initiative": 0.5 });
    let plain = adaptive_stall(Some(2));
    let cases = [
        ("an Open", &plain, open_with_a_detour(), 0, "river", "p1_0_x1 → p1_2"),
        ("an Elicit", &plain, through(elicit("tea"), &["river"]), 1, "river", "p1_1_x1 → p1_3"),
        ("a Reveal", &plain, through(reveal_river(), &["tea"]), 1, "tea", "p1_1_x1 → p1_3"),
        ("a Practise", &plain, through(practise_tea(), &["river"]), 1, "river", "p1_1_x1 → p1_3"),
        ("two onto the topic", &following, through(elicit("tea"), &["river", "river"]), 1, "river", "p1_1_x1 → p1_3"),
        ("the second of two", &following, through(elicit("tea"), &["river", "errands"]), 1, "errands", "p1_1_x2 → p1_4"),
        ("an Elicit with a detour onto its own topic", &plain, through(elicit("tea"), &["tea"]), 1, "tea", "p1_1_x0 → p1_2"),
    ];
    for (name, doc, plan, lead, topic, want) in cases {
        let mut turns = vec![onto_second(); lead];
        turns.push(bearing(topic));
        let run = scripted(doc, boy(), vec![planned(plan.clone())], turns);
        assert_eq!(run.frontier(), plan, "{name}: the plan was accepted");
        assert_eq!(crossed(&say(&run, lead + 1)), [want], "{name}");
    }
}

// 23.12.26a AC4
#[test]
fn a_topic_leaves_the_open_but_not_for_a_close() {
    let run = boy_run(first_plan(), vec![bearing("river")]);
    assert_eq!(crossed(&run.say()), ["p1_0_x0 → p1_1"], "to a beat on another topic");

    let doc = adaptive_stall(Some(2));
    let turns = || vec![bearing("river"), onto_second()];
    let saved = scripted(&doc, session(), vec![planned(open_onto_a_close())], vec![]);
    let cases = [
        ("the seed", scripted(&doc, session(), vec![kept("unavailable")], turns())),
        ("a planned Open", scripted(&doc, session(), vec![planned(open_onto_a_close())], turns())),
        ("a restored one", scripted(&doc, restoring(&saved.snapshot()), vec![], turns())),
    ];
    for (name, run) in cases {
        assert_eq!(run.frontier()["beats"][1]["atom"], "close", "{name}");
        let events = run.say();
        assert_eq!((crossed(&events), run.here()), (vec![], "p1_0".to_owned()), "{name}: a subject is not a goodbye");
        assert_eq!(shifts(&events)[0].1, ShiftPlan::Asked, "{name}");
        let last = run.plans().pop().unwrap();
        assert_eq!((last["reason"].as_str(), last["current"].as_str()), (Some("shift"), Some("p1_0")), "{name}");
        assert_eq!(crossed(&run.say()), ["p1_0_x0 → p1_1"], "{name}: the judge's own transition still crosses");
    }
}

// 23.12.26a AC5
#[test]
fn walk_eights_second_run_leaves_its_open() {
    let run = boy_run(through(elicit("tea"), &["river"]), vec![bearing("river"), bearing("river")]);
    assert_eq!(crossed(&run.say()), ["p1_0_x0 → p1_1"], "onto the Elicit on `tea`");
    assert_eq!(crossed(&run.say()), ["p1_1_x1 → p1_3"], "then its detour onto `river`");
    assert_eq!(reasons(&run), ["start", "crossed", "exhausted"], "no `shift`");
}

// 23.12.26a AC6
#[test]
fn a_held_transition_wins() {
    let plan = || through(elicit("tea"), &["river"]);
    let run = boy_run(plan(), vec![onto_second(), crossing_bearing("p1_1_x1", "p1_3", "tea")]);
    assert_eq!(crossed(&say(&run, 2)), ["p1_1_x1 → p1_3"], "over the edge the judge chose, and no other");

    for (at, lead, topic) in [("p1_0", 0, "river"), ("p1_1", 1, "tea")] {
        let mut turns = vec![onto_second(); lead];
        turns.push(crossing_bearing("p1_9_x0", "p1_2", topic));
        let run = boy_run(plan(), turns);
        let events = say(&run, lead + 1);
        assert!(events.iter().any(|e| matches!(e, EmbedEvent::Log { message, .. } if message.contains("ignored a transition"))), "{events:?}");
        assert_eq!((crossed(&events), run.here().as_str()), (vec![], at), "a refused choice is still the judge's");
    }
}

// 23.12.26a AC7
#[test]
fn other_topics_and_beats_stay() {
    let on_tea = |detours: &[&str]| through(elicit("tea"), detours);
    let again = vec![onto_second(), crossing("p1_1_try", "p1_1_again")];
    let to_close = vec![onto_second(), crossing("p1_1_x0", "p1_2")];
    let cases = [
        ("a closed topic on an Open", first_plan(), vec![], bearing("night"), "p1_0"),
        ("a closed topic with a detour onto it", on_tea(&["night"]), vec![onto_second()], bearing("night"), "p1_1"),
        ("an Open whose turn names none", first_plan(), vec![], vec![], "p1_0"),
        ("an Elicit on another topic", on_tea(&[]), vec![onto_second()], bearing("river"), "p1_1"),
        ("a Practise's second checkpoint", through(practise_tea(), &["river"]), again, bearing("river"), "p1_1_again"),
        ("a Reveal on the topic", through(reveal_river(), &[]), vec![onto_second()], bearing("river"), "p1_1"),
        ("a Practise on the topic", through(practise_tea(), &[]), vec![onto_second()], bearing("tea"), "p1_1"),
        ("a planned Close", on_tea(&[]), to_close, bearing("tea"), "p1_2"),
    ];
    for (name, plan, mut turns, last, at) in cases {
        let lead = turns.len();
        turns.push(last);
        // `night` is open while it is planned, or W5 refuses the plan.
        let warm = GraphSession { facts: [("warm".to_owned(), FactValue::Boolean(true))].into(), ..boy() };
        let run = logged(warm, plan.clone(), turns);
        assert_eq!(run.frontier(), plan, "{name}: the plan was accepted");
        say(&run, lead);
        run.embed.dialogue_set_fact(run.d, "warm", FactValue::Boolean(false)).unwrap();
        assert_eq!(run.here(), at, "{name}");
        let events = run.say();
        assert_eq!((crossed(&events), topic_lines(&events), run.here().as_str()), (vec![], vec![], at), "{name}");
        assert!(!offered(&run).is_empty(), "{name}: the judge was asked");
    }
}

// 23.12.26a AC8
#[test]
fn a_topic_never_meets_the_goal() {
    let with_detour = || through(elicit("tea"), &["river"]);
    let cases = [
        ("an Open's done exit", first_plan(), 0, "river", "p1_0_x0 → p1_1"),
        ("an Open's detour", open_with_a_detour(), 0, "river", "p1_0_x1 → p1_2"),
        ("an Elicit's done exit", with_detour(), 1, "tea", "p1_1_x0 → p1_2"),
        ("an Elicit's detour", with_detour(), 1, "river", "p1_1_x1 → p1_3"),
    ];
    for (name, plan, lead, topic, want) in cases {
        let mut turns = vec![onto_second(); lead];
        turns.push(bearing(topic));
        let run = scripted(&adaptive_judged(), boy(), vec![planned(plan)], turns);
        let events = say(&run, lead + 1);
        assert_eq!(offered(&run)[0], format!("p1_{lead}_goal"), "{name}: the goal edge was offered first");
        assert_eq!(crossed(&events), [want], "{name}");
        assert_eq!(adaptive(&run)["met"], json!([]), "{name}");
    }
}

// 23.12.26a AC9
#[test]
fn the_crossing_settles_as_a_judged_one() {
    let run = scripted(&adaptive_stall(Some(2)), session(), vec![planned(first_plan())], vec![onto_second(), vec![], bearing("tea")]);
    say(&run, 2);
    assert_eq!((run.procedural().progress.since_crossing, run.plans().len()), (1, 2));
    run.say();
    let progress = run.procedural().progress;
    assert_eq!((progress.since_crossing, progress.beats), (0, 2), "the stall count is reset, and the beat counted");
    assert_eq!(reasons(&run), ["start", "crossed", "exhausted"], "one plan");
    let last = run.plans().pop().unwrap();
    assert_eq!((last["current"].as_str(), last["player_topic"].as_str()), (Some("p1_2"), Some("tea")), "from the beat entered");
    assert_eq!(scores(&run)[1], raised(450), "the model steps on the topic");

    let run = scripted(&adaptive_stall(Some(2)), session(), vec![planned(first_plan())], vec![bearing("river")]);
    let events = run.say();
    assert_eq!(reasons(&run), ["start", "crossed"]);
    let last = run.plans().pop().unwrap();
    assert_eq!((last["current"].as_str(), last["player_topic"].as_str()), (Some("p1_1"), Some("river")));
    let served: Vec<ShiftPlan> = shifts(&events).into_iter().map(|(_, plan)| plan).collect();
    assert_eq!((served, adaptive(&run)["shifts"].clone()), (vec![ShiftPlan::Carried], json!(0)), "the shift spends nothing");
}

// 23.12.26a AC10
#[test]
fn a_procedural_run_is_unchanged() {
    let run = scripted(&tea_stall(), session(), vec![planned(first_plan())], vec![bearing("river"), onto_second(), bearing("tea")]);
    assert_eq!((crossed(&run.say()), run.here().as_str()), (vec![], "p1_0"), "on its Open");
    run.say();
    assert_eq!((crossed(&run.say()), run.here().as_str()), (vec![], "p1_1"), "on an Elicit on that topic");
    assert_eq!(reasons(&run), ["start", "crossed"]);
}
