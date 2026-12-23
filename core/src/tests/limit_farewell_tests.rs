//! The goodbye that warms up (ADR 24.12.26b): at its limit a run winds down on
//! `limit_close` for up to two turns, then `limit_farewell` ends it after one
//! reply, in a grace past `max_turns`. The judged tea stall of
//! `limit_close_tests`, spoken by the `boy`, who allows detours.

use serde_json::{Value, json};

use crate::dialogue::graph::procedural::goal_edge::GOAL_CLOSE;
use crate::tests::adaptive_fixture::crossing_bearing;
use crate::tests::goal_edge_tests::{ended, onto_close, reasons, say, shift_plans, trace};
use crate::tests::limit_close_tests::*;
use crate::tests::procedural_fixture::*;
use crate::types::{GraphSession, ShiftPlan};

/// `stall`, which ends on `walked_off` after `turns` turns with no crossing.
fn stalling(turns: u8, max_turns: u16, max_beats: u16) -> Value {
    let mut doc = stall(max_turns, max_beats);
    doc["procedural"]["termination"]["stall"]["turns"] = json!(turns);
    doc
}

/// Says `n` lines, answering where the run stands after each, or how it ended.
fn stands(run: &Scripted, n: usize) -> Vec<String> {
    (0..n).map(|_| ended(&run.say()).map_or_else(|| run.here(), |(outcome, _)| format!("ended {outcome}"))).collect()
}

/// Whether the last turn sent any `edges`.
fn sent_edges(run: &Scripted) -> bool {
    run.api.turn_bodies.lock().unwrap().last().unwrap().get("edges").is_some()
}

// 24.12.26b AC1
#[test]
fn a_talk_that_goes_on_is_closed() {
    let run = run_of(&stall(20, 2), walk(2));
    say(&run, 2);
    assert_eq!((crossed(&run.say()), run.here().as_str()), (vec![], LIMIT_CLOSE), "the first wind-down turn");
    let events = run.say();
    assert_eq!((crossed(&events), ended(&events)), (vec!["limit_close_limit → limit_farewell, Auto".to_owned()], None));
    assert_eq!(ended(&run.say()), Some(("parted", None)), "whatever is said");
}

// 24.12.26b AC2
#[test]
fn a_goodbye_ends_the_wind_down() {
    for waited in [0, 1] {
        let run = run_of(&stall(20, 2), then(walk(2), then(vec![vec![]; waited], vec![leaves()])));
        assert_eq!(ended(&say(&run, 2 + waited)), None);
        assert_eq!(ended(&run.say()), Some(("parted", Some("limit_close_end"))), "after {waited} more turns");
    }

    let run = run_of(&stall(20, 2), walk(2));
    say(&run, 5);
    let sent = run.api.turn_bodies.lock().unwrap().clone();
    let goal = |turn: usize| sent[turn]["checkpoint"]["goal"].as_str().unwrap();
    let winding_down = "Answer the player and settle anything still open. Tell them you will have to end the conversation soon, but do not say goodbye unless they do";
    assert_eq!((goal(2), goal(3)), (winding_down, winding_down));
    assert_eq!(goal(4), "Answer the player briefly, tell them you have to go, and say goodbye");
}

// 24.12.26b AC3
#[test]
fn the_goal_can_be_met_on_either_beat() {
    let run = run_of(&stall(20, 2), then(walk(2), vec![vec![], onto_close(LIMIT_CLOSE)]));
    assert_eq!(crossed(&say(&run, 4)), ["limit_close_goal → goal_close, Judge"], "on the last wind-down turn");

    let paid = crossing("limit_farewell_goal", "sold");
    let run = run_of(&stall(20, 2), then(walk(2), vec![vec![], vec![], paid]));
    assert_eq!(ended(&say(&run, 5)), Some(("sold", Some("limit_farewell_goal"))), "on the farewell, with no second goodbye");
    assert_eq!(offered(&run), ["limit_farewell_goal"], "the one edge there");

    // With no judged goal the farewell offers nothing, so its turn runs no judge.
    let keeper = scripted(&stall(20, 2), session(), vec![planned(first_plan())], walk(2));
    for (name, run) in [("a goal with a predicate", run_of(&by_predicate(20, 2), walk(2))), ("a Railroad NPC", keeper)] {
        assert_eq!(ended(&say(&run, 5)), Some(("parted", None)), "{name}");
        assert!(!sent_edges(&run), "{name}");
    }

    let run = run_of(&by_predicate(20, 2), walk(2));
    say(&run, 4);
    set(&run, "paid");
    assert_eq!(ended(&run.quiet()), Some(("sold", None)), "a predicate that comes to hold on the farewell");
}

/// One row of §2's table: a silent run of `max_turns`, then one whose goal is
/// met on the last wind-down turn, where there is one.
fn the_grace_is(max_turns: u16, wind_down: usize) {
    let (doc, ordinary) = (stalling(20, max_turns, 6), usize::from(max_turns));
    let after = |beats: Vec<&str>| -> Vec<String> { vec!["p1_0"; ordinary - 1].into_iter().chain(beats).map(str::to_owned).collect() };

    let run = run_of(&doc, vec![]);
    let closes = [vec![LIMIT_CLOSE; wind_down], vec![LIMIT_FAREWELL, "ended parted"]].concat();
    assert_eq!(stands(&run, ordinary + wind_down + 1), after(closes), "max_turns {max_turns}");

    if wind_down > 0 {
        let run = run_of(&doc, then(vec![vec![]; ordinary + wind_down - 1], vec![onto_close(LIMIT_CLOSE)]));
        let bought = [vec![LIMIT_CLOSE; wind_down], vec![GOAL_CLOSE, "ended sold"]].concat();
        assert_eq!(stands(&run, ordinary + wind_down + 1), after(bought), "max_turns {max_turns}, the goal met");
    }
}

// 24.12.26b AC4
#[test]
fn the_grace_follows_the_last_ordinary_turn() {
    // Side by side: the longest run is 17 turns, in real time.
    std::thread::scope(|scope| {
        for (max_turns, wind_down) in [(1, 0), (3, 0), (4, 1), (7, 1), (8, 2), (14, 2)] {
            scope.spawn(move || the_grace_is(max_turns, wind_down));
        }
    });
}

/// A run of `spec` ends on `outcome` at either limit, with nothing after it.
fn stops_at_the_limit(name: &str, spec: impl Fn(Value) -> Value, outcome: &str) {
    let run = run_of(&spec(stalling(20, 4, 6)), vec![]);
    assert_eq!(ended(&say(&run, 3)), None, "{name}");
    assert_eq!(ended(&run.say()), Some((outcome, None)), "{name}: at `max_turns` exactly");
    let run = run_of(&spec(stalling(20, 20, 1)), walk(1));
    assert_eq!(ended(&run.say()), Some((outcome, None)), "{name}: at `max_beats` at once");
}

// 24.12.26b AC5
#[test]
fn a_run_with_no_goodbye_has_no_grace() {
    stops_at_the_limit("the default", unnamed, "abandoned");
    for id in [LIMIT_CLOSE, LIMIT_FAREWELL] {
        stops_at_the_limit(id, |doc| taken(doc, id), "parted");
    }
}

// 24.12.26b AC6
#[test]
fn a_goodbye_never_stalls() {
    let run = run_of(&stalling(2, 20, 2), walk(2));
    assert_eq!(stands(&run, 5), ["p1_1", LIMIT_CLOSE, LIMIT_CLOSE, LIMIT_FAREWELL, "ended parted"]);
    assert_eq!(ended(&say(&run_of(&stall(3, 6), vec![]), 3)), Some(("walked_off", None)), "a stall on turn `max_turns`");

    let run = run_of(&stall(2, 6), vec![]);
    say(&run, 2);
    assert_eq!((run.here().as_str(), reasons(&run)), (LIMIT_FAREWELL, vec!["start".to_owned()]), "no plan, with beats to spare");
    // A line on `river` moves all three drives: a shift, with budget to spend.
    let run = run_of(&adaptive_stall(1, 6), vec![crossing_bearing("p1_0_x0", "p1_1", "river")]);
    assert_eq!((shift_plans(&run.say()), run.here().as_str()), (vec![ShiftPlan::Off], LIMIT_FAREWELL));
    assert_eq!(reasons(&run), ["start"]);
}

// 24.12.26b AC7
#[test]
fn both_goodbyes_survive_a_restore() {
    let doc = stall(20, 2);
    let run = run_of(&doc, walk(2));
    say(&run, 2);
    let just_there = for_the_boy(restoring(&run.snapshot()));
    run.say();
    let winding_down = for_the_boy(restoring(&run.snapshot()));
    assert_eq!(winding_down.progress.as_ref().unwrap().since_crossing, 1);
    run.say();
    assert_eq!(traced(&run), ["p1_0", "p1_1", LIMIT_CLOSE, LIMIT_FAREWELL], "max_beats + 2 entries");
    let leaving = for_the_boy(restoring(&run.snapshot()));

    for progress in [leaving.progress.clone(), None] {
        let entries = if progress.is_some() { trace(&run).len() } else { 1 };
        let resumed = scripted(&doc, GraphSession { progress, ..leaving.clone() }, vec![], vec![]);
        assert_eq!((resumed.here().as_str(), trace(&resumed).len()), (LIMIT_FAREWELL, entries));
        assert_eq!(ended(&resumed.say()), Some(("parted", None)), "after one turn");
        assert!(resumed.plans().is_empty(), "it asks no plan");
    }

    // The second spec has no wind-down: a save there still has one turn of it.
    for (doc, saved) in [(doc, winding_down.clone()), (stall(3, 2), just_there)] {
        let resumed = scripted(&doc, saved, vec![], vec![]);
        assert_eq!(stands(&resumed, 2), [LIMIT_FAREWELL, "ended parted"]);
    }

    for (at, saved) in [(LIMIT_CLOSE, winding_down), (LIMIT_FAREWELL, leaving.clone())] {
        for doc in [unnamed(stall(20, 2)), taken(stall(20, 2), LIMIT_CLOSE), taken(stall(20, 2), LIMIT_FAREWELL)] {
            assert!(refusal(&run, &doc, saved.clone()).contains(&format!("no checkpoint `{at}`")), "a spec with no goodbye");
        }
    }
    assert!(refusal(&run, &stall(20, 1), leaving).contains("longer than max_beats + 2"));
}
