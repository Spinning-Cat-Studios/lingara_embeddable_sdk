//! The topic a plan names (ADR 22.12.26p): `player_topic` is what the judge
//! read in the last finished turn, never an older one, and is absent when that
//! turn named none. The run is the adaptive tea stall over `fake_api`'s
//! scripted turns and plans; the last test sends it through the library.

use std::sync::atomic::Ordering;

use serde_json::{Value, json};

use crate::tests::adaptive_fixture::*;
use crate::tests::adaptive_run_tests::{reasons, say, topic, wire};
use crate::tests::fake_lingara::{PLAN, planned as planned_reply, transition};
use crate::tests::procedural_fixture::*;

/// Each plan body's `player_topic`, in order: `None` where the member is
/// absent, so a `null` would show.
fn named(run: &Scripted) -> Vec<Option<Value>> {
    run.plans().iter().map(|body| body.get("player_topic").cloned()).collect()
}

/// Two crossings, on `tea` then on `river`, with the first one's `crossed`
/// plan held in flight. Its answer is anchored on `p1_1`, which the second
/// crossing left, so it lands stale.
fn crossed_twice_in_flight() -> Scripted {
    let plans = vec![planned(first_plan()), planned(replan_from_elicit("p1_1", "p2")), kept("unavailable")];
    let turns = vec![crossing_bearing("p1_0_x0", "p1_1", "tea"), crossing_bearing("p1_1_x0", "p1_2", "river"), bearing("tea")];
    let run = scripted(&adaptive_stall(Some(0)), session(), plans, turns);
    run.hold_plans(true);
    run.say();
    run.say();
    assert_eq!(reasons(&run), ["start", "crossed"], "the second crossing waits for the call in flight");
    run.hold_plans(false);
    run
}

// 22.12.26p AC1
#[test]
fn a_crossed_plan_names_the_player_topic() {
    let run = scripted(&adaptive_stall(None), session(), vec![planned(first_plan())], vec![crossing_bearing("p1_0_x0", "p1_1", "tea")]);
    run.say();
    assert_eq!(reasons(&run), ["start", "crossed"]);
    assert_eq!(named(&run), [None, Some(json!("tea"))]);
}

// 22.12.26p AC2
#[test]
fn a_shift_plan_names_the_player_topic() {
    let run = scripted(&adaptive_stall(None), session(), vec![planned(first_plan())], vec![crossing("p1_0_x0", "p1_1"), bearing("river")]);
    run.say();
    run.say();
    assert_eq!(reasons(&run), ["start", "crossed", "shift"]);
    assert_eq!(named(&run), [None, None, Some(json!("river"))]);
}

// 22.12.26p AC3
#[test]
fn no_topic_sends_no_member() {
    // The turn before named `tea`; the last finished turn named nothing.
    let turns = vec![crossing_bearing("p1_0_x0", "p1_1", "tea"), crossing("p1_1_x0", "p1_2")];
    let run = scripted(&adaptive_stall(None), session(), vec![planned(first_plan())], turns);
    run.say();
    run.say();
    assert_eq!(reasons(&run), ["start", "crossed", "exhausted"]);
    assert_eq!(named(&run), [None, Some(json!("tea")), None], "neither the `start` plan nor one after a turn with no topic");

    // Saved on an exhausted beat, its last turn on `river`: the topic is not
    // in the snapshot, so the restored run's plan has none.
    let turns = vec![crossing("p1_0_x0", "p1_1"), crossing_bearing("p1_1_x0", "p1_2", "river")];
    let saved = scripted(&adaptive_stall(None), session(), vec![planned(first_plan())], turns);
    saved.say();
    saved.say();
    assert_eq!(named(&saved).last(), Some(&Some(json!("river"))), "the saved run did name it");
    let resumed = scripted(&adaptive_stall(None), restoring(&saved.snapshot()), vec![], vec![]);
    resumed.quiet();
    assert_eq!((reasons(&resumed), named(&resumed)), (vec!["exhausted".to_owned()], vec![None]));

    // A procedural run sends no topics, so one its turn names is ignored.
    let procedural = scripted(&tea_stall(), session(), vec![planned(first_plan())], vec![crossing_bearing("p1_0_x0", "p1_1", "river")]);
    procedural.say();
    assert_eq!(reasons(&procedural), ["start", "crossed"]);
    assert_eq!(named(&procedural), [None, None]);
}

// 22.12.26p AC4
#[test]
fn a_later_plan_names_the_last_finished_turns_topic() {
    let want = [None, Some(json!("tea")), Some(json!("river"))];

    // The stale answer lands between turns.
    let run = crossed_twice_in_flight();
    run.release_plan();
    run.quiet();
    assert_eq!(run.frontier(), first_plan(), "the answer was stale");
    assert_eq!(reasons(&run), ["start", "crossed", "exhausted"]);
    assert_eq!(named(&run), want);

    // It lands during a third turn, which is then cancelled.
    let run = crossed_twice_in_flight();
    run.api.hold_turns.store(true, Ordering::SeqCst);
    run.embed.dialogue_say(run.d, "你好").unwrap();
    run.quiet();
    run.release_plan();
    run.quiet();
    assert_eq!(run.plans().len(), 2, "an answer that lands mid-turn waits for the settle point");
    run.embed.dialogue_cancel(run.d).unwrap();
    run.quiet();
    assert_eq!(run.frontier(), first_plan(), "the answer was stale");
    assert_eq!(reasons(&run), ["start", "crossed", "exhausted"]);
    assert_eq!(named(&run), want, "a cancelled turn leaves the topic as it was");
}

// 22.12.26p AC5
#[test]
fn the_library_sends_the_player_topic() {
    let turns = vec![Ok(vec![topic("river"), transition("p1_0_x0", "p1_1")])];
    let (fake, embed, d) = wire(&adaptive_stall(None), vec![planned_reply(&first_plan())], turns);
    say(&embed, d);
    let bodies: Vec<Value> = fake.seen().into_iter().filter(|s| s.path == PLAN).map(|s| s.body).collect();
    let sent: Vec<_> = bodies.iter().map(|b| (b["reason"].as_str().unwrap_or_default(), b.get("player_topic").cloned())).collect();
    assert_eq!(sent, [("start", None), ("crossed", Some(json!("river")))]);
}
