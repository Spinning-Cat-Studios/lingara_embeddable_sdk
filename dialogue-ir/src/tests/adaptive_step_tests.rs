//! The adaptive kind's model, observations and step (ADR 18.12.26b §5–§7):
//! AC6–AC13.

use serde_json::{Value, json};

use super::adaptive_tests::{ferryman_adaptive, ferryman_adaptive_value};
use super::builder_tests::vector;
use super::procedural_tests::{case, fragment};
use crate::adaptive::{NpcModel, Observation, Signal, TopicState, goal_crossed, step, turn_observations};
use crate::floor::ParticipantId;
use crate::{AdaptiveDialogue, Strictness, adaptive_from_value, validate_adaptive};

/// The vector document with its drives replaced, validated.
fn with_drives(drives: Value) -> AdaptiveDialogue {
    let mut value = ferryman_adaptive_value();
    value["adaptive"]["drives"] = drives;
    let doc = adaptive_from_value(&value).unwrap();
    validate_adaptive(&doc, Strictness::Load).unwrap();
    doc
}

fn bears(topic: Option<&str>) -> Observation {
    Observation { speaker: ParticipantId::player(), signal: Signal::BearsOn { topic: topic.map(str::to_string) } }
}

fn met(goal: &str) -> Observation {
    Observation { speaker: ParticipantId::player(), signal: Signal::GoalMet { goal: goal.into() } }
}

fn scores(model: &NpcModel) -> Vec<u16> {
    model.drives.iter().map(|d| d.score).collect()
}

// 18.12.26b AC6
#[test]
fn weights_map_once_onto_the_scale() {
    let doc = with_drives(json!([
        { "topic": "cargo", "weight": 0 },
        { "topic": "fare", "weight": 0.0005 },
        { "topic": "flood", "weight": 0.5 },
        { "topic": "family", "weight": 0.8 },
        { "topic": "smuggling", "weight": 1 }
    ]));
    let model = NpcModel::start(&doc);
    assert_eq!(model.drives.iter().map(|d| d.base).collect::<Vec<_>>(), [0, 1, 500, 800, 1000]);
    assert_eq!(scores(&model), [0, 1, 500, 800, 1000]);
    assert!(model.drives.iter().all(|d| !d.settled));
    assert!(model.topics.iter().all(|t| t.state == TopicState::Open && t.raised == 0));
    assert_eq!(model.topics.len(), doc.base.procedural.topics.len());
    assert!(model.carried.is_empty());
    assert_eq!(model.agenda, ["smuggling", "family", "flood"]);
}

// 18.12.26b AC7
#[test]
fn step_follows_its_table() {
    let doc = ferryman_adaptive();
    let spec = &doc.adaptive;
    let mut model = NpcModel::start(&doc);
    // Relax: a quarter of the way back to base, truncating toward zero.
    model.drives[1].score = 901;
    model.drives[2].score = 99;
    let (model, _) = step(spec, model, &bears(None));
    assert_eq!(scores(&model), [800, 901 - 100, 99 + 25]);
    // A player's topic bumps its drive by 250, capped at 1000.
    let (mut model, _) = step(spec, model, &bears(Some("smuggling")));
    assert_eq!(model.drives[2].score, 124 + 19 + 250, "relax 124 to 143, bump");
    model.drives[1].score = 1000;
    let (model, _) = step(spec, model, &bears(Some("flood")));
    assert_eq!(model.drives[1].score, 1000, "relax 1000 to 875, bump capped");
    assert_eq!((model.topics[2].state, model.topics[2].raised), (TopicState::Raised, 1));
    // A met goal settles its drive.
    let (model, _) = step(spec, model, &met("fare_agreed"));
    assert_eq!((model.drives[0].score, model.drives[0].settled), (0, true));
    // The third raise exhausts the topic and settles its drive, unbumped.
    let (model, _) = step(spec, model, &bears(Some("flood")));
    let (model, _) = step(spec, model, &bears(Some("flood")));
    assert_eq!((model.topics[2].state, model.topics[2].raised), (TopicState::Exhausted, 3));
    assert_eq!((model.drives[1].score, model.drives[1].settled), (0, true));
    // A settled drive never returns: not by relaxing, raising or meeting again.
    let mut model = model;
    for observation in [bears(None), bears(Some("flood")), met("fare_agreed"), bears(None)] {
        model = step(spec, model, &observation).0;
        assert!(model.drives[0].settled && model.drives[1].settled && model.drives[0].score == 0 && model.drives[1].score == 0);
        assert!(!model.agenda.iter().any(|id| id == "fare_agreed" || id == "flood"));
    }
    assert_eq!(model.topics[2].raised, 3, "an exhausted topic is not raised again");
}

// 18.12.26b AC8
#[test]
fn a_line_with_no_topic_only_relaxes() {
    let doc = ferryman_adaptive();
    let mut start = NpcModel::start(&doc);
    start.drives[2].score = 600;
    let (relaxed, _) = step(&doc.adaptive, start.clone(), &bears(None));
    assert_eq!(scores(&relaxed), [800, 500, 500]);
    let elder = Observation { speaker: ParticipantId::new("old_li"), signal: Signal::BearsOn { topic: Some("smuggling".into()) } };
    for observation in [bears(Some("weather")), elder] {
        let (after, _) = step(&doc.adaptive, start.clone(), &observation);
        assert_eq!(after, relaxed, "{observation:?}");
        assert!(after.topics.iter().all(|t| t.state == TopicState::Open && t.raised == 0));
    }
}

// 18.12.26b AC9
#[test]
fn agenda_orders_and_cuts() {
    let doc = with_drives(json!([
        { "topic": "cargo", "weight": 0.3 },
        { "topic": "fare", "weight": 0.9 },
        { "topic": "family", "weight": 0 },
        { "topic": "flood", "weight": 0.9 },
        { "topic": "smuggling", "weight": 0.6 }
    ]));
    let model = NpcModel::start(&doc);
    assert_eq!(model.agenda, ["fare", "flood", "smuggling"], "highest first, ties in declaration order, cut to three");
    let mut model = model;
    model.drives[1].settled = true;
    model.drives[1].score = 0;
    let (model, _) = step(&doc.adaptive, model, &bears(None));
    assert_eq!(model.agenda, ["flood", "smuggling", "cargo"], "settled and zero drives never enter");
}

// 18.12.26b AC10
#[test]
fn shift_counts_moved_positions() {
    let doc = ferryman_adaptive();
    let spec = &doc.adaptive;
    let moved_against = |carried: &[&str]| {
        let mut model = NpcModel::start(&doc);
        model.carried = carried.iter().map(|s| s.to_string()).collect();
        step(spec, model, &bears(None)).1
    };
    // The agenda stays [fare_agreed, flood, smuggling] throughout.
    assert_eq!(moved_against(&["flood", "smuggling"]).moved, 3, "a new top pushes the others down");
    assert_eq!(moved_against(&["flood", "fare_agreed", "smuggling"]).moved, 2, "a swap of the first two");
    assert_eq!(moved_against(&["fare_agreed", "flood", "cargo"]).moved, 1, "a new third");
    assert_eq!(moved_against(&["fare_agreed", "flood"]).moved, 1, "missing on one side differs");
    assert!(moved_against(&["flood", "fare_agreed", "smuggling"]).over(spec), "default threshold min(2, 3) = 2");
    assert!(!moved_against(&["fare_agreed", "flood", "cargo"]).over(spec));
    let mut eager = doc.adaptive.clone();
    eager.adapt.threshold = Some(1);
    assert!(moved_against(&["fare_agreed", "flood", "cargo"]).over(&eager));
    // `mark_carried` resets the base of comparison.
    let model = NpcModel::start(&doc).mark_carried();
    assert_eq!(step(spec, model, &bears(None)).1.moved, 0);
    // Two drives: the third position is empty on both sides, so equal.
    let pair = with_drives(json!([{ "topic": "flood", "weight": 0.5 }, { "topic": "cargo", "weight": 0.4 }]));
    let (_, shift) = step(&pair.adaptive, NpcModel::start(&pair).mark_carried(), &bears(None));
    assert_eq!(shift.moved, 0);
    assert_eq!(pair.adaptive.adapt.threshold(pair.adaptive.drives.len()), 2);
    assert_eq!(crate::adaptive::AdaptBounds::default().threshold(1), 1);
}

// 18.12.26b AC11
#[test]
fn a_judged_practise_exit_meets_its_goal() {
    let crossings: Value = serde_json::from_str(&vector("adaptive-crossings.json")).unwrap();
    let plan = fragment(&case(crossings["case"].as_str().unwrap())["fragment"]);
    let edges = crossings["edges"].as_array().unwrap();
    assert!(edges.len() >= 10);
    for edge in edges {
        let id = edge["edge"].as_str().unwrap();
        assert_eq!(goal_crossed(&plan, id), edge["goal"].as_str(), "{id}");
    }
}

// 18.12.26b AC12
#[test]
fn a_turn_observes_goals_then_its_topic() {
    let mut value = ferryman_adaptive_value();
    let goals = value["procedural"]["goals"].as_array_mut().unwrap();
    goals.insert(0, json!({ "id": "cargo_loaded", "describe": "the cargo is aboard", "when": "The cargo is loaded." }));
    let doc = adaptive_from_value(&value).unwrap();
    validate_adaptive(&doc, Strictness::Load).unwrap();
    let player = ParticipantId::player();
    let observed = turn_observations(&doc, &player, &["fare_agreed", "weather", "cargo_loaded", "fare_agreed"], Some("weather"));
    let expected = [met("cargo_loaded"), met("fare_agreed"), bears(None)];
    assert_eq!(observed, expected, "goals in procedural.goals order, deduped; an undeclared topic dropped");
    let observed = turn_observations(&doc, &player, &[], Some("flood"));
    assert_eq!(observed, [bears(Some("flood"))]);
    let elder = ParticipantId::new("old_li");
    assert!(turn_observations(&doc, &elder, &["fare_agreed"], None).iter().all(|o| o.speaker == elder));
}

// 18.12.26b AC13
#[test]
fn steps_replay_their_vector() {
    let all: Value = serde_json::from_str(&vector("adaptive-steps.json")).unwrap();
    for replay in all["replays"].as_array().unwrap() {
        let name = replay["name"].as_str().unwrap();
        let doc = if replay["drives"].is_null() { ferryman_adaptive() } else { with_drives(replay["drives"].clone()) };
        let mut model: Option<NpcModel> = None;
        for (i, s) in replay["steps"].as_array().unwrap().iter().enumerate() {
            let next = match s["do"].as_str().unwrap() {
                "start" => NpcModel::start(&doc),
                "mark_carried" => model.take().unwrap().mark_carried(),
                _ => {
                    let observation: Observation = serde_json::from_value(s["observation"].clone()).unwrap();
                    let (next, shift) = step(&doc.adaptive, model.take().unwrap(), &observation);
                    assert_eq!(u64::from(shift.moved), s["moved"].as_u64().unwrap(), "{name} step {i}");
                    next
                }
            };
            let expected: NpcModel = serde_json::from_value(s["model"].clone()).unwrap();
            assert_eq!(next, expected, "{name} step {i}");
            model = Some(next);
        }
    }
}
