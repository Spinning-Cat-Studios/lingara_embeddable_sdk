//! The adaptive builder (ADR 18.12.26e §2, §5): AC1–AC3. Every case is a
//! single edit to A0's ferryman, read from `adaptive-builder-refusals.json`.

use serde_json::Value;

use super::builder_tests::{ferryman, ferryman_procedural, vector};
use crate::build::{Adapt, Adaptive, Drive, Goal, Procedural, Termination, Topic};
use crate::{Document, KnowledgeOrder, SCHEMA_V2, SCHEMA_V3, load_adaptive, load_document};

/// A0's three drives: the goal, then two topics.
fn ferryman_drives() -> Vec<Drive> {
    vec![Drive::goal("fare_agreed", 0.8), Drive::topic("flood", 0.5), Drive::topic("smuggling", 0.2)]
}

/// The ferryman with its limits set to `max_beats` (12 in the vector).
fn with_max_beats(p: Procedural, max_beats: u16) -> Procedural {
    p.termination(Termination::new(40, max_beats).success("fare_agreed", "crossed").stall(6, "turned_back").on_limit("turned_back"))
}

fn adaptive(base: Procedural, drives: Vec<Drive>, adapt: Adapt) -> Adaptive {
    drives.into_iter().fold(Adaptive::new(base), Adaptive::drive).adapt(adapt)
}

/// The builder edit each `case` names, over both lists. An unknown case fails.
fn case_builder(case: &str) -> Adaptive {
    let base = ferryman_procedural(|p| p);
    let mut drives = ferryman_drives();
    let plain = Adapt::default();
    match case {
        "no_drives" => adaptive(base, Vec::new(), plain),
        "nine_drives" => {
            let base = base
                .topic(Topic::new("tide", "the tide at dusk"))
                .topic(Topic::new("toll", "the toll at the far landing"))
                .topic(Topic::new("lantern", "the lantern on the bow"));
            let topics = ["cargo", "fare", "flood", "family", "smuggling", "tide", "toll", "lantern"];
            let nine = std::iter::once(Drive::goal("fare_agreed", 0.5)).chain(topics.map(|t| Drive::topic(t, 0.5))).collect();
            adaptive(base, nine, plain)
        }
        "drive_names_no_goal" => adaptive(base, extra(drives, Drive::goal("weather", 0.5)), plain),
        "drive_names_no_topic" => adaptive(base, extra(drives, Drive::topic("weather", 0.5)), plain),
        "drive_twice" => adaptive(base, extra(drives, Drive::topic("flood", 0.5)), plain),
        "drive_twice_across_kinds" => {
            let base = base.goal(Goal::new("smuggling", "the crates go unexamined").predicate("fare_paid"));
            adaptive(base, extra(drives, Drive::goal("smuggling", 0.5)), plain)
        }
        "weight_out_of_range" => {
            drives[0] = Drive::goal("fare_agreed", 1.5);
            adaptive(base, drives, plain)
        }
        "threshold_zero" => adaptive(base, drives, plain.threshold(0)),
        "threshold_over_agenda" => adaptive(base, drives, plain.threshold(4)),
        "threshold_over_drives" => {
            drives.pop();
            adaptive(base, drives, plain.threshold(3))
        }
        "budget_over_max_beats" => adaptive(base, drives, plain.budget(13)),
        "budget_over_ceiling" => adaptive(with_max_beats(base, 20), drives, plain.budget(17)),
        "budget_zero" => adaptive(base, drives, plain.budget(0)),
        "budget_at_max_beats" => adaptive(base, drives, plain.budget(12)),
        "budget_at_ceiling" => adaptive(with_max_beats(base, 20), drives, plain.budget(16)),
        "threshold_one" => adaptive(base, drives, plain.threshold(1)),
        "threshold_at_agenda" => adaptive(base, drives, plain.threshold(3)),
        "weights_at_edges" => {
            drives[0] = Drive::goal("fare_agreed", 0.0);
            drives[1] = Drive::topic("flood", 1.0);
            adaptive(base, drives, plain)
        }
        other => panic!("unknown adaptive builder case {other:?}"),
    }
}

fn extra(mut drives: Vec<Drive>, drive: Drive) -> Vec<Drive> {
    drives.push(drive);
    drives
}

fn refusals() -> Value {
    serde_json::from_str(&vector("adaptive-builder-refusals.json")).unwrap()
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap()
}

// 18.12.26e AC1
#[test]
fn adaptive_builder_writes_the_golden_bytes() {
    let golden = vector("ferryman.adaptive.canonical.json");
    let bare = adaptive(ferryman_procedural(|p| p), ferryman_drives(), Adapt::default()).build().unwrap();
    assert_eq!(bare.to_canonical_json(), golden);
    let mut no_call = Adaptive::new(ferryman_procedural(|p| p));
    for drive in ferryman_drives() {
        no_call = no_call.drive(drive);
    }
    assert_eq!(no_call.build().unwrap().to_canonical_json(), golden, "no `adapt` call");

    let full = vector("ferryman.adaptive-full.canonical.json");
    let knowing = ferryman_procedural(|p| p.knowledge("ferry.knowledge.sqlite", 4).knowledge_order(KnowledgeOrder::Disclose));
    let built = adaptive(knowing, ferryman_drives(), Adapt::default().threshold(2).budget(3)).build().unwrap();
    assert_eq!(built.to_canonical_json(), full);
    let (read, warnings) = load_adaptive(&full).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(read.to_canonical_json(), full, "the crate reads and writes it back");

    for case in refusals()["accept"].as_array().unwrap() {
        case_builder(text(case)).build().unwrap_or_else(|e| panic!("{case}: {e}"));
    }
}

// 18.12.26e AC2
#[test]
fn adaptive_builder_refuses_each_vector_case() {
    let file = refusals();
    let rows = file["refuse"].as_array().unwrap();
    assert!(!rows.is_empty());
    for row in rows {
        let case = text(&row["case"]);
        let err = case_builder(case).build().expect_err(case);
        assert_eq!((err.rule.as_str(), err.path.as_str()), (text(&row["rule"]), text(&row["path"])), "{case}: {err}");
    }
    assert!(std::panic::catch_unwind(|| case_builder("not_a_case")).is_err(), "an unknown case fails");
}

// 18.12.26e AC3
#[test]
fn the_adaptive_builder_writes_v3_and_moves_no_other_schema() {
    let plain = adaptive(ferryman_procedural(|p| p), ferryman_drives(), Adapt::default()).build().unwrap();
    assert_eq!(plain.base.schema, SCHEMA_V3);
    assert!(plain.to_canonical_json().contains(r#""schema":"dialogue.v3""#));

    let procedural = ferryman(|p| p).unwrap();
    assert_eq!(procedural.schema, SCHEMA_V2);
    let canonical = |doc| Document::Procedural(doc).to_canonical_json();
    assert_eq!(canonical(procedural), vector("ferryman.procedural.canonical.json").trim_end());
    let knowing = ferryman(|p| p.knowledge("ferry.knowledge.sqlite", 4).knowledge_order(KnowledgeOrder::Disclose)).unwrap();
    assert_eq!(knowing.schema, SCHEMA_V3);
    assert_eq!(canonical(knowing), vector("ferryman.knowledge.canonical.json"));
    for name in ["guard.v1.canonical.json", "guard.v2.canonical.json"] {
        let text = vector(name);
        assert_eq!(load_document(&text).unwrap().0.to_canonical_json(), text.trim_end(), "{name}");
    }
}
