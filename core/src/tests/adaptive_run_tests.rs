//! An adaptive run end to end (ADR 18.12.26d): the model in the snapshot, one
//! step per finished turn, the `shift` trigger under budget, the agenda on
//! every plan body, the topics on the turn, and `DialogueShifted`. The state
//! machine runs over `fake_api`'s scripted turns and plans; what crosses the
//! wire (the `topic` event through the library, a refused plan's status) over
//! `fake_lingara`.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use lingara_dialogue_ir::FactValue;
use serde_json::{Value, json};

use crate::api::TurnFrame;
use crate::embed::Embed;
use crate::error::ErrorKind;
use crate::tests::adaptive_fixture::*;
use crate::tests::fake_api::FakeApi;
use crate::tests::fake_lingara::{After, FakeLingara, PLAN, Reply, frame, kept as kept_reply, planned as planned_reply, refused, transition};
use crate::tests::procedural_fixture::*;
use crate::tests::{SECS, collect, config, started, wait_for};
use crate::types::{DialogueId, DialogueSource, EmbedEvent, NpcTurnUpdate, PlanKeptReason, PlanOutcome, ShiftPlan};

/// One hand edit of a saved model's text, for the restore refusals.
type Edit = Box<dyn Fn(&mut Value)>;

const AGENDA: [&str; 3] = ["paid_up", "tea", "river"];
const RIVER_FIRST: [&str; 3] = ["river", "paid_up", "tea"];

pub(super) fn reasons(run: &Scripted) -> Vec<String> {
    run.plans().iter().map(|b| b["reason"].as_str().unwrap_or_default().to_owned()).collect()
}

/// The `DialogueShifted` events among `events`, as `(agenda, plan)`.
pub(super) fn shifts(events: &[EmbedEvent]) -> Vec<(Vec<String>, ShiftPlan)> {
    events.iter().filter_map(|e| match e {
        EmbedEvent::DialogueShifted { agenda, plan, .. } => Some((agenda.clone(), *plan)),
        _ => None,
    }).collect()
}

fn ids(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|s| (*s).to_owned()).collect()
}

fn turn_bodies(run: &Scripted) -> Vec<Value> {
    run.api.turn_bodies.lock().unwrap().clone()
}

// 18.12.26d AC1
#[test]
fn every_plan_body_carries_the_agenda() {
    let turns = vec![crossing("p1_0_x0", "p1_1"), crossing("p1_1_x0", "p1_2")];
    let run = scripted(&adaptive_stall(None), session(), vec![planned(first_plan()), kept("unavailable"), kept("unavailable")], turns);
    run.say();
    run.say();
    assert_eq!(reasons(&run), ["start", "crossed", "exhausted"]);
    for body in run.plans() {
        assert_eq!(agenda(&body), Some(ids(&AGENDA)), "drive ids in agenda order, on every reason: {body}");
    }
    let document = &run.plans()[0]["document"];
    assert_eq!((document["schema"].as_str(), document["kind"].as_str()), (Some("dialogue.v3"), Some("adaptive")), "the whole adaptive document");
    assert_eq!(document["adaptive"]["drives"].as_array().map(Vec::len), Some(3), "the drives travel inside `document`");

    // Every drive settled: the agenda is `[]`, written rather than omitted.
    let settled = scripted(&one_drive_stall(), session(), vec![planned(first_plan()), kept("unavailable")], vec![vec![]]);
    settled.embed.dialogue_set_fact(settled.d, "paid", FactValue::Boolean(true)).unwrap();
    settled.say();
    let last = settled.plans().last().cloned().unwrap();
    assert_eq!((last["reason"].as_str(), agenda(&last)), (Some("shift"), Some(vec![])), "{last}");

    // A procedural run's body has no `agenda`.
    let procedural = scripted(&tea_stall(), session(), vec![planned(first_plan())], vec![]);
    assert!(procedural.plans()[0].get("agenda").is_none());
}

// 18.12.26d AC2
#[test]
fn the_model_steps_once_per_finished_turn() {
    let turns = vec![
        crossing_bearing("p1_0_x0", "p1_1", "tea"),
        vec![],
        crossing("p1_1_x0", "p1_2"),
        crossing("p1_2_try", "p1_2_again"),
        crossing("p1_2_again_x0", "p1_3"),
        vec![],
    ];
    let plans = vec![planned(first_plan()), kept("unavailable"), kept("unavailable"), kept("unavailable")];
    let run = scripted(&adaptive_stall(None), session(), plans, turns);
    assert_eq!(scores(&run), [500, 450, 350], "A0's starting model");
    run.embed.dialogue_set_fact(run.d, "warm", FactValue::Boolean(true)).unwrap();
    run.quiet();
    assert_eq!(scores(&run), [500, 450, 350], "an idle fact change steps nothing");
    run.say();
    let tea = raised(450);
    assert_eq!(scores(&run), [500, tea, 350], "one topic observation; the crossing's plan landing steps nothing");
    run.say();
    assert_eq!(scores(&run)[1], relaxed(tea as i32, 450, 1), "a turn with no topic: one observation");
    run.say();
    assert_eq!(scores(&run)[1], relaxed(tea as i32, 450, 2));
    run.say();
    assert_eq!((scores(&run)[0], adaptive(&run)["met"].clone()), (500, json!([])), "a Practise detour meets no goal");
    run.say();
    let model = adaptive(&run);
    assert_eq!((model["met"].clone(), model["model"]["drives"][0]["settled"].clone()), (json!(["paid_up"]), json!(true)), "the done edge meets `paid_up`");
    assert_eq!(scores(&run)[1], relaxed(tea as i32, 450, 5), "the goal and the topic: two observations");
    run.say();
    assert_eq!(scores(&run)[1], relaxed(tea as i32, 450, 6), "a goal met is observed once per run");

    let before = adaptive(&run)["model"]["drives"].clone();
    let resumed = scripted(&adaptive_stall(None), restoring(&run.snapshot()), vec![kept("unavailable")], vec![]);
    assert_eq!(adaptive(&resumed)["model"]["drives"], before, "a restore steps nothing");
}

/// A run over `fake_lingara`: plans answered in order (then `kept`), each
/// turn the next SSE script, or `Err(status)` refused.
pub(super) fn wire(doc: &Value, plans: Vec<Reply>, turns: Vec<Result<Vec<String>, u16>>) -> (FakeLingara, Embed, DialogueId) {
    let plans = std::sync::Mutex::new(std::collections::VecDeque::from(plans));
    let turns = std::sync::Mutex::new(std::collections::VecDeque::from(turns));
    let fake = FakeLingara::start(move |seen, _| {
        if seen.path == PLAN {
            return plans.lock().unwrap().pop_front().unwrap_or_else(|| kept_reply("unavailable"));
        }
        match turns.lock().unwrap().pop_front().unwrap_or_else(|| Ok(Vec::new())) {
            Err(status) => refused(status, "unavailable"),
            Ok(mut frames) => {
                frames.insert(0, frame("delta", json!({ "text": "好" })));
                frames.push(frame("done", json!({})));
                Reply::Sse(frames, After::End)
            }
        }
    });
    let embed = started(config(&fake.url));
    let d = embed.dialogue_load(source(doc), session()).unwrap();
    wait_for(&embed, 5 * SECS, move |e| matches!(e, EmbedEvent::CheckpointReached { dialogue, .. } if *dialogue == d));
    (fake, embed, d)
}

/// Says a line and collects until the turn ends, then a little longer.
pub(super) fn say(embed: &Embed, d: DialogueId) -> Vec<EmbedEvent> {
    embed.dialogue_say(d, "你好").unwrap();
    let (_, before) = wait_for(embed, 5 * SECS, move |e| match e {
        EmbedEvent::NpcTurn { dialogue, update: NpcTurnUpdate::Finished { .. }, .. } => *dialogue == d,
        EmbedEvent::Error { .. } => true,
        _ => false,
    });
    before.into_iter().chain(collect(embed, SECS / 5)).collect()
}

fn wire_model(embed: &Embed, d: DialogueId) -> Value {
    let progress = embed.dialogue_snapshot(d).unwrap().procedural.unwrap().progress;
    serde_json::from_str(progress.adaptive.as_deref().unwrap()).unwrap()
}

pub(super) fn topic(id: &str) -> String {
    frame("topic", json!({ "id": id }))
}

// 18.12.26d AC2 (a failed turn), AC4 (the topic through the library)
#[test]
fn a_topic_crosses_the_wire_and_a_failed_turn_steps_nothing() {
    let turns = vec![Err(503), Ok(vec![topic("river"), transition("p1_0_x0", "p1_1")])];
    let (fake, embed, d) = wire(&adaptive_stall(None), vec![planned_reply(&first_plan())], turns);
    let before = wire_model(&embed, d);
    say(&embed, d);
    assert_eq!(wire_model(&embed, d), before, "a failed turn moves neither the window nor the model");
    say(&embed, d);
    assert_eq!(wire_model(&embed, d)["model"]["drives"][2]["score"], json!(raised(350)), "the `topic` frame reached the step");
    let turns: Vec<Value> = fake.seen().into_iter().filter(|s| s.path != PLAN).map(|s| s.body).collect();
    let sent = json!([{ "id": "tea", "about": "the tea on offer" }, { "id": "river", "about": "the river" }]);
    assert_eq!(turns.last().unwrap()["checkpoint"]["topics"], sent, "the open topics, through the library's model");
}

// 18.12.26d AC3
#[test]
fn an_adaptive_document_loads_through_either_door() {
    let text = adaptive_stall(None).to_string();
    let inline = scripted(&adaptive_stall(None), session(), vec![planned(first_plan())], vec![]);
    assert!(agenda(&inline.plans()[0]).is_some(), "the inline door opens an adaptive run");
    inline.embed.dialogue_validate(&text).expect("`dialogue_validate` accepts it");

    const ID: &str = "3f2a9c1e-7b4d-4e8a-9c0f-1a2b3c4d5e6f";
    let api = Arc::new(FakeApi::default());
    api.exports.lock().unwrap().push_back(Ok(crate::api::Exported::Body { rev: 1, etag: "\"a\"".into(), ir_json: text.clone() }));
    api.plan_answers.lock().unwrap().push_back(planned(first_plan()));
    let embed = crate::tests::unpaused(config("http://127.0.0.1:9"), &api);
    let d = embed.dialogue_load(DialogueSource::Stored { dialogue_id: ID.into() }, session()).unwrap();
    wait_for(&embed, 5 * SECS, move |e| matches!(e, EmbedEvent::CheckpointReached { dialogue, .. } if *dialogue == d));
    assert_eq!(agenda(&api.plan_bodies.lock().unwrap()[0]), Some(ids(&AGENDA)), "the stored door opens it too");

    for other in [json!({ "schema": "dialogue.v2", "kind": "bogus" }).to_string(), "not json".to_owned()] {
        let want = lingara_dialogue_ir::load_document(&other).unwrap_err().to_string();
        assert_eq!(inline.embed.dialogue_validate(&other).unwrap_err().message, want, "any other kind keeps today's error");
    }
}

// 18.12.26d AC4
#[test]
fn topics_go_out_only_with_edges() {
    let turns = vec![
        crossing_bearing("p1_0_x0", "p1_1", "tea"),
        vec![TurnFrame::Topic { id: "night".into() }, TurnFrame::Topic { id: "tea".into() }],
        // `river` first, or `tea` would cross this Elicit's done exit (ADR 23.12.26a).
        vec![TurnFrame::Topic { id: "river".into() }, TurnFrame::Topic { id: "tea".into() }],
        crossing("p1_1_x0", "p1_2"),
        crossing("p1_2_x0", "p1_3"),
        bearing("tea"),
    ];
    let plans = vec![planned(first_plan()), kept("unavailable"), kept("unavailable"), kept("unavailable"), kept("unavailable")];
    let run = scripted(&adaptive_stall(None), session(), plans, turns);
    run.say();
    assert_eq!(scores(&run)[1], raised(450), "a topic held until `done`, before a `transition`");
    let events = run.say();
    assert!(events.iter().any(|e| matches!(e, EmbedEvent::Log { message, .. } if message.contains("did not send"))), "`night` is closed: not sent, so ignored");
    assert_eq!(scores(&run)[1], relaxed(raised(450) as i32, 450, 1), "an ignored topic is no topic");
    let events = run.say();
    assert!(events.iter().any(|e| matches!(e, EmbedEvent::Log { message, .. } if message.contains("second topic"))), "a second topic is ignored");
    for _ in 0..3 {
        run.say();
    }
    let bodies = turn_bodies(&run);
    let sent = json!([{ "id": "tea", "about": "the tea on offer" }, { "id": "river", "about": "the river" }]);
    assert_eq!(bodies[0]["checkpoint"]["topics"], sent, "a turn that offers edges sends the open topics");
    let last = bodies.last().unwrap();
    assert!(last.get("edges").is_none() && last["checkpoint"].get("topics").is_none(), "the sketch offers no edges, so no topics: {last}");
    let procedural = scripted(&tea_stall(), session(), vec![planned(first_plan())], vec![vec![]]);
    procedural.say();
    assert!(turn_bodies(&procedural)[0]["checkpoint"].get("topics").is_none(), "a procedural run never sends them");
}

/// The turns that shift the agenda on `p1_1`, an Elicit on `tea`: on the Open
/// `river` would cross to it instead (ADR 23.12.26a §5).
fn crossed_then_river() -> Vec<Vec<TurnFrame>> {
    vec![crossing("p1_0_x0", "p1_1"), bearing("river")]
}

// 21.12.26j AC5
#[test]
fn a_shift_plan_carries_its_beats() {
    let shifted = replan_from_elicit("p1_1", "p3");
    let plans = vec![planned(first_plan()), kept("unavailable"), planned(shifted.clone())];
    let run = scripted(&adaptive_stall(None), session(), plans, crossed_then_river());
    run.say();
    let mut events = run.say();
    events.extend(run.quiet());
    assert_eq!(reasons(&run), ["start", "crossed", "shift"]);
    let beats = events.iter().find_map(|e| match e {
        EmbedEvent::DialoguePlanned { outcome: PlanOutcome::Accepted, beats, .. } => Some(beats.clone()),
        _ => None,
    });
    let want: Vec<lingara_dialogue_ir::procedural::Beat> = serde_json::from_value(shifted["beats"].clone()).unwrap();
    assert_eq!(beats, Some(want), "{events:?}");
}

// 18.12.26d AC5
#[test]
fn a_shift_over_threshold_asks_one_shift_plan() {
    let plans = vec![planned(first_plan()), kept("unavailable"), kept("unavailable")];
    let run = scripted(&adaptive_stall(None), session(), plans, crossed_then_river());
    run.say();
    let events = run.say();
    assert_eq!(reasons(&run), ["start", "crossed", "shift"]);
    let body = &run.plans()[2];
    assert_eq!((body["current"].as_str(), body["id_prefix"].as_str()), (Some("p1_1"), Some("p3")), "from the current beat");
    assert_eq!(body["frontier"], first_plan(), "with the frontier");
    assert_eq!(agenda(body), Some(ids(&RIVER_FIRST)));
    assert_eq!(shifts(&events), [(ids(&RIVER_FIRST), ShiftPlan::Asked)]);
}

// 18.12.26d AC6
#[test]
fn exhausted_then_crossed_outrank_a_shift() {
    let plans = vec![planned(first_plan()), kept("unavailable")];
    let run = scripted(&adaptive_stall(None), session(), plans, vec![crossing_bearing("p1_0_x0", "p1_1", "river")]);
    let events = run.say();
    assert_eq!(reasons(&run), ["start", "crossed"], "a crossing asks `crossed`, not `shift`");
    assert_eq!(agenda(&run.plans()[1]), Some(ids(&RIVER_FIRST)), "and carries the new agenda");
    assert_eq!((adaptive(&run)["shifts"].clone(), shifts(&events)), (json!(0), vec![(ids(&RIVER_FIRST), ShiftPlan::Carried)]), "an outranked shift spends nothing");

    let plans = vec![planned(first_plan()), kept("unavailable"), kept("unavailable")];
    let run = scripted(&adaptive_stall(None), session(), plans, vec![crossing("p1_0_x0", "p1_1"), crossing_bearing("p1_1_x0", "p1_2", "river")]);
    run.say();
    let events = run.say();
    assert_eq!(reasons(&run), ["start", "crossed", "exhausted"], "an exhausted beat asks `exhausted`, not `shift`");
    assert_eq!((adaptive(&run)["shifts"].clone(), shifts(&events)[0].1), (json!(0), ShiftPlan::Carried));
}

// 18.12.26d AC7
#[test]
fn a_shift_is_exempt_from_once_per_beat() {
    // `p1_1` was asked from by `crossed`; the shift is asked from it anyway.
    let plans = vec![planned(first_plan()), kept("unavailable"), kept("unavailable")];
    let run = scripted(&adaptive_stall(Some(2)), session(), plans, vec![crossing("p1_0_x0", "p1_1"), bearing("river")]);
    run.say();
    assert_eq!(run.embed.shared.dialogues.once_per_beat(run.d), Some((true, false)), "`crossed` asked from `p1_1`");
    run.say();
    assert_eq!(reasons(&run), ["start", "crossed", "shift"]);
    assert_eq!(run.plans()[2]["current"], "p1_1");

    // Restored on `p1_1`, nothing asked from it yet: the shift leaves the
    // beat's once-per-beat ask unspent. (A replan's anchor is at depth 0 and
    // W7 puts sketches at `plan_depth + 1`, so no landing can make the beat
    // exhausted; the state is the observable.)
    let first = scripted(&adaptive_stall(Some(2)), session(), vec![planned(first_plan()), kept("unavailable")], vec![crossing("p1_0_x0", "p1_1")]);
    first.say();
    let resumed = scripted(&adaptive_stall(Some(2)), restoring(&first.snapshot()), vec![kept("unavailable")], vec![bearing("river")]);
    assert_eq!(resumed.embed.shared.dialogues.once_per_beat(resumed.d), Some((false, false)));
    resumed.say();
    assert_eq!(reasons(&resumed), ["shift"]);
    assert_eq!(resumed.embed.shared.dialogues.once_per_beat(resumed.d), Some((false, false)), "a shift sets neither `asked_here` nor clears `crossed`");
}

// 18.12.26d AC8
#[test]
fn a_shift_in_flight_is_not_queued() {
    let plans = vec![planned(first_plan()), kept("unavailable"), kept("unavailable")];
    let run = scripted(&adaptive_stall(Some(2)), session(), plans, vec![crossing("p1_0_x0", "p1_1"), bearing("river"), vec![]]);
    run.hold_plans(true);
    run.say();
    let events = run.say();
    assert_eq!(shifts(&events), [(ids(&RIVER_FIRST), ShiftPlan::InFlight)]);
    assert_eq!(reasons(&run), ["start", "crossed"], "a shift meeting a call in flight asks nothing");
    run.hold_plans(false);
    run.release_plan();
    run.quiet();
    assert_eq!(reasons(&run), ["start", "crossed"], "and is not queued behind it");
    let events = run.say();
    assert_eq!(reasons(&run), ["start", "crossed", "shift"], "the next step compares against the agenda the crossed call carried");
    assert_eq!(shifts(&events)[0].1, ShiftPlan::Asked);
}

/// A run with a budget of 1, spent on the Practise `p1_2` by a line on
/// `river`; `more` are the turns after it.
fn shifted_on_practise(more: Vec<Vec<TurnFrame>>) -> Scripted {
    let mut turns = vec![crossing("p1_0_x0", "p1_1"), crossing("p1_1_x0", "p1_2"), bearing("river")];
    turns.extend(more);
    let plans = vec![planned(first_plan()), kept("unavailable"), kept("unavailable"), kept("unavailable")];
    let run = scripted(&adaptive_stall(Some(1)), session(), plans, turns);
    (0..3).for_each(|_| drop(run.say()));
    run
}

// 18.12.26d AC9
#[test]
fn the_budget_counts_asks_and_bounds_the_run() {
    // On a Practise, whose done exit no topic crosses.
    let run = shifted_on_practise(vec![bearing("tea")]);
    assert_eq!(adaptive(&run)["shifts"], 1, "a shift ask counts before its answer");
    let events = run.say();
    assert_eq!(shifts(&events), [(ids(&["tea", "river", "paid_up"]), ShiftPlan::Spent)]);
    assert_eq!(reasons(&run), ["start", "crossed", "exhausted", "shift"], "a spent budget asks no more");
    assert_eq!(adaptive(&run)["model"]["topics"][0]["raised"], 1, "the model still steps");
    let progress = run.procedural().progress;
    assert_eq!(usize::from(progress.plans), run.plans().len());
    assert!(progress.plans <= 1 + progress.beats + 1, "at most 1 + beats + budget");
}

// 18.12.26d AC10
#[test]
fn a_restore_keeps_the_model_and_the_spent_budget() {
    let run = shifted_on_practise(vec![]);
    let saved = adaptive(&run);
    assert_eq!((saved["shifts"].clone(), saved["model"]["carried"].clone()), (json!(1), json!(RIVER_FIRST)), "the model, its `carried` included");
    let resumed = scripted(&adaptive_stall(Some(1)), restoring(&run.snapshot()), vec![], vec![bearing("tea")]);
    // The load's own ask must land first, or the shift would say `in_flight`.
    resumed.quiet();
    assert_eq!(adaptive(&resumed), saved, "resumed as saved");
    let events = resumed.say();
    assert_eq!(shifts(&events)[0].1, ShiftPlan::Spent, "a spent budget stays spent");
    assert_eq!(reasons(&resumed), ["exhausted"], "the restored beat's own plan, and no `shift`");
}

/// The adaptive progress of a run that shifted once, for AC11's edits.
fn saved_run() -> Scripted {
    let plans = vec![planned(first_plan()), kept("unavailable"), kept("unavailable")];
    let run = scripted(&adaptive_stall(Some(1)), session(), plans, crossed_then_river());
    run.say();
    run.say();
    assert_eq!(adaptive(&run)["shifts"], 1);
    run
}

fn refused_with(run: &Scripted, doc: &Value, edit: impl Fn(&mut Value)) {
    let mut session = restoring(&run.snapshot());
    let progress = session.progress.as_mut().unwrap();
    let mut text: Value = serde_json::from_str(progress.adaptive.as_deref().unwrap()).unwrap();
    edit(&mut text);
    progress.adaptive = Some(text.to_string());
    let err = run.embed.dialogue_load(source(doc), session).unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidInput, "{}", err.message);
}

// 18.12.26d AC11
#[test]
fn a_restore_that_would_refill_or_misshape_is_refused() {
    let run = saved_run();
    let doc = adaptive_stall(Some(1));
    let mut bare = restoring(&run.snapshot());
    bare.progress = None;
    assert_eq!(run.embed.dialogue_load(source(&doc), bare).unwrap_err().kind, ErrorKind::InvalidInput, "a frontier alone would refill the budget");
    let mut textless = restoring(&run.snapshot());
    textless.progress.as_mut().unwrap().adaptive = None;
    assert_eq!(run.embed.dialogue_load(source(&doc), textless).unwrap_err().kind, ErrorKind::InvalidInput);
    let edits: Vec<Edit> = vec![
        Box::new(|t| t["model"]["drives"][0]["id"] = json!("tea")),
        Box::new(|t| t["model"]["drives"][1]["base"] = json!(451)),
        Box::new(|t| t["model"]["drives"].as_array_mut().unwrap().truncate(2)),
        Box::new(|t| t["model"]["topics"].as_array_mut().unwrap().swap(0, 1)),
        Box::new(|t| t["model"]["drives"][0]["score"] = json!(1001)),
        Box::new(|t| t["model"]["drives"][0]["settled"] = json!(true)),
        Box::new(|t| t["model"]["agenda"] = json!(["river", "paid_up", "tea", "paid_up"])),
        Box::new(|t| t["model"]["agenda"] = json!(["river", "ferry"])),
        Box::new(|t| t["model"]["agenda"] = json!(["river", "river"])),
        Box::new(|t| t["model"]["carried"] = json!(["tea", "tea"])),
        Box::new(|t| {
            t["model"]["drives"][1]["score"] = json!(0);
        }),
        Box::new(|t| t["shifts"] = json!(2)),
        Box::new(|t| t["met"] = json!(["ferry_paid"])),
        Box::new(|t| t["met"] = json!(["paid_up", "paid_up"])),
        Box::new(|t| t["extra"] = json!(1)),
    ];
    for edit in edits {
        refused_with(&run, &doc, edit);
    }
    let mut procedural = restoring(&run.snapshot());
    procedural.progress.as_mut().unwrap().adaptive = Some(json!({ "model": {}, "shifts": 0, "met": [] }).to_string());
    let err = run.embed.dialogue_load(source(&tea_stall()), procedural).unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidInput, "`adaptive` on a procedural document");
}

// 18.12.26d AC12
#[test]
fn a_kept_or_failed_shift_plan_is_not_retried() {
    let rejected = planned(fragment("p1_1", vec![beat("p1_1", "close", 0)]));
    for answer in [kept("rejected"), kept("unavailable"), rejected] {
        let plans = vec![planned(first_plan()), kept("unavailable"), answer];
        let run = scripted(&adaptive_stall(Some(3)), session(), plans, crossed_then_river());
        run.say();
        run.say();
        assert_eq!(run.frontier(), first_plan(), "the frontier is kept");
        run.say();
        run.say();
        assert_eq!(reasons(&run), ["start", "crossed", "shift"], "nothing asks it again: `carried` holds what it sent");
    }
    let plans = vec![planned_reply(&first_plan()), kept_reply("unavailable"), refused(503, "unavailable")];
    let turns = vec![Ok(vec![transition("p1_0_x0", "p1_1")]), Ok(vec![topic("river")]), Ok(vec![]), Ok(vec![])];
    let (fake, embed, d) = wire(&adaptive_stall(Some(3)), plans, turns);
    for _ in 0..4 {
        say(&embed, d);
    }
    assert_eq!(fake.seen().iter().filter(|s| s.path == PLAN).count(), 3, "a failed shift plan is not retried");

    // Timed out, under paused time: the core's own wait. The `start` plan times
    // out too, so the run is on the seed's Open, which `river` does not leave.
    let api = Arc::new(FakeApi::default());
    *api.plan_delay.lock().unwrap() = Some(std::time::Duration::from_secs(20));
    *api.turn_scripts.lock().unwrap() = vec![bearing("river"), vec![]].into();
    let embed = crate::tests::paused(config("http://127.0.0.1:9"), &api);
    let d = embed.dialogue_load(source(&adaptive_stall(Some(3))), session()).unwrap();
    wait_for(&embed, 5 * SECS, move |e| matches!(e, EmbedEvent::CheckpointReached { dialogue, .. } if *dialogue == d));
    let mut events = say(&embed, d);
    events.extend(collect(&embed, SECS / 2));
    assert!(events.iter().any(|e| matches!(e, EmbedEvent::DialoguePlanned { reason: Some(PlanKeptReason::Timeout), .. })), "{events:?}");
    say(&embed, d);
    let asked: Vec<Value> = api.plan_bodies.lock().unwrap().clone();
    assert_eq!(asked.iter().map(|b| b["reason"].clone()).collect::<Vec<_>>(), [json!("start"), json!("shift")]);
}

// 18.12.26d AC13
#[test]
fn a_dark_planner_turns_plans_off_and_the_model_steps() {
    let (fake, embed, d) = wire(&adaptive_stall(None), vec![refused(404, "not_found")], vec![Ok(vec![topic("river")])]);
    let seeded: Value = serde_json::from_str(&embed.dialogue_snapshot(d).unwrap().procedural.unwrap().frontier).unwrap();
    assert_eq!(seeded["beats"][1]["atom"], "close", "a dark start walks the seed");
    let events = say(&embed, d);
    assert_eq!(wire_model(&embed, d)["model"]["drives"][2]["score"], json!(raised(350)), "the model still steps");
    assert_eq!(shifts(&events), [(ids(&RIVER_FIRST), ShiftPlan::Off)]);
    assert_eq!(fake.seen().iter().filter(|s| s.path == PLAN).count(), 1, "and no plan is asked");
}

// 18.12.26d AC14
#[test]
fn dialogue_shifted_says_how_the_shift_was_served() {
    // A budget of 0 never asks a shift: `spent`.
    let run = scripted(&adaptive_stall(Some(0)), session(), vec![planned(first_plan())], crossed_then_river());
    run.say();
    let events = run.say();
    assert_eq!((shifts(&events), run.plans().len()), (vec![(ids(&RIVER_FIRST), ShiftPlan::Spent)], 2));

    // After the `DialoguePlanned` of the same settle point: a crossed answer
    // held through a turn is applied at (4), then the shift is asked at (5).
    let plans = vec![planned(first_plan()), planned(replan_from_elicit("p1_1", "p2")), kept("unavailable")];
    let run = scripted(&adaptive_stall(Some(2)), session(), plans, vec![crossing("p1_0_x0", "p1_1"), bearing("river")]);
    run.hold_plans(true);
    run.say();
    run.api.hold_turns.store(true, Ordering::SeqCst);
    run.embed.dialogue_say(run.d, "你好").unwrap();
    run.quiet();
    run.hold_plans(false);
    run.release_plan();
    run.quiet();
    run.api.release_turns.notify_one();
    let events = run.quiet();
    let order: Vec<&str> = events.iter().filter_map(|e| match e {
        EmbedEvent::DialoguePlanned { outcome: PlanOutcome::Accepted, .. } => Some("planned"),
        EmbedEvent::DialogueShifted { plan: ShiftPlan::Asked, .. } => Some("shifted"),
        _ => None,
    }).collect();
    assert_eq!(order, ["planned", "shifted"]);

    // A run that ends at the settle point emits none: with the default
    // `on_limit` it has no goodbye, so its first turn is its last.
    let doc = adaptive_of(tea_stall_ending(json!({ "max_turns": 1, "max_beats": 6 })), drives(), json!({ "threshold": 3 }));
    let run = scripted(&doc, session(), vec![planned(first_plan())], vec![bearing("river")]);
    let events = run.say();
    assert!(events.iter().any(|e| matches!(e, EmbedEvent::DialogueEnded { .. })) && shifts(&events).is_empty(), "{events:?}");
}

// 18.12.26d AC15
#[test]
fn no_score_or_fact_value_leaves_the_device() {
    let plans = vec![planned(first_plan()), kept("unavailable"), kept("unavailable")];
    let run = scripted(&adaptive_stall(Some(2)), session(), plans, crossed_then_river());
    run.embed.dialogue_set_fact(run.d, "lanterns", FactValue::Number(4242.into())).unwrap();
    let mut events = run.say();
    events.extend(run.say());
    assert_eq!(reasons(&run), ["start", "crossed", "shift"], "every reason but `exhausted` is read");
    let mut bodies = run.plans();
    bodies.extend(turn_bodies(&run));
    for body in &bodies {
        let mut copy = body.clone();
        copy.as_object_mut().unwrap().remove("document");
        let text = copy.to_string();
        for word in ["score", "\"base\"", "settled", "raised", "4242", "600"] {
            assert!(!text.contains(word), "`{word}` left the device: {text}");
        }
        if let Some(agenda) = body.get("agenda") {
            assert!(agenda.as_array().unwrap().iter().all(Value::is_string), "the agenda is ids");
        }
    }
    let shifted = shifts(&events);
    assert!(!shifted.is_empty() && shifted.iter().all(|(agenda, _)| agenda.iter().all(|id| AGENDA.contains(&id.as_str()))), "the event carries ids only");
}
