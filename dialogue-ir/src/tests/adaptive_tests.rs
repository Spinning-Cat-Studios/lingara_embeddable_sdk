//! The adaptive kind's document (ADR 18.12.26b §2–§4): AC1–AC5.

use serde_json::{Value, json};

use super::builder_tests::vector;
use super::procedural_tests::{case, fragment};
use crate::adaptive::{AdaptBounds, budget_cap};
use crate::limits::MAX_IR_BYTES;
use crate::procedural::{GAME_WORDING, within_spec};
use crate::{
    AdaptiveDialogue, Document, IrError, Rule, SCHEMA_V3, Strictness, adaptive_from_value, document_from_value, from_json,
    load_adaptive, load_document, validate_adaptive, validate_with,
};

pub(super) fn ferryman_adaptive_value() -> Value {
    serde_json::from_str(&vector("ferryman.adaptive.json")).unwrap()
}

pub(super) fn ferryman_adaptive() -> AdaptiveDialogue {
    let (doc, warnings) = load_adaptive(&vector("ferryman.adaptive.json")).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    doc
}

fn read_and_validate(value: &Value) -> Result<AdaptiveDialogue, IrError> {
    let doc = adaptive_from_value(value)?;
    validate_adaptive(&doc, Strictness::Load).map(|_| doc)
}

fn refusal(mutate: impl FnOnce(&mut Value)) -> (Rule, String) {
    let mut value = ferryman_adaptive_value();
    mutate(&mut value);
    let err = read_and_validate(&value).expect_err("refused");
    (err.rule, err.path)
}

// 18.12.26b AC1
#[test]
fn v2_documents_are_unchanged() {
    for name in [
        "two-keepers.canonical.json",
        "missing-brother.v2.canonical.json",
        "gate-keeper.v1.canonical.json",
        "gate-keeper.v2.canonical.json",
        "guard.v1.canonical.json",
        "guard.v2.canonical.json",
        "labelled-checkpoint.v2.canonical.json",
        "ferryman.procedural.canonical.json",
    ] {
        let text = vector(name);
        let (doc, _) = load_document(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(doc.to_canonical_json(), text.trim_end(), "{name}");
    }
    // `adaptive` is not a v2 kind: the v2 walk's `one_of` refuses it.
    let mut v2: Value = serde_json::from_str(&vector("ferryman.procedural.json")).unwrap();
    v2["kind"] = json!("adaptive");
    let err = document_from_value(&v2).expect_err("refused");
    assert_eq!((err.rule, err.path.as_str()), (Rule::Bound, "kind"));
    // An assembled static graph under v3 validates since ADR 18.12.26a §1;
    // one under an unknown schema is still refused at `schema`.
    let mut ir = from_json(&vector("two-keepers.canonical.json")).unwrap();
    ir.schema = SCHEMA_V3.into();
    validate_with(&Document::Static(ir.clone()), Strictness::Load).expect("v3 validates");
    ir.schema = "dialogue.v4".into();
    let err = validate_with(&Document::Static(ir), Strictness::Load).expect_err("refused");
    assert_eq!((err.rule, err.path.as_str()), (Rule::Bound, "schema"));
}

// 18.12.26b AC2
#[test]
fn adaptive_vector_round_trips() {
    let doc = ferryman_adaptive();
    let first_plan = case("first_plan");
    within_spec(&doc.base, "ma_ren", None, &[], "p1", &fragment(&first_plan["fragment"]), &GAME_WORDING).unwrap();
    let canonical = doc.to_canonical_json();
    assert_eq!(canonical, vector("ferryman.adaptive.canonical.json").trim_end());
    assert!(canonical.contains(r#""schema":"dialogue.v3""#) && canonical.contains(r#""kind":"adaptive""#));
    assert!(!canonical.contains("adapt\""), "an unset `adapt` is not written");
    let again = load_adaptive(&canonical).unwrap().0;
    assert_eq!(again, doc);
    // `"adapt": {}` and no `adapt` have one canonical form.
    let mut empty = ferryman_adaptive_value();
    empty["adaptive"]["adapt"] = json!({});
    assert_eq!(read_and_validate(&empty).unwrap().to_canonical_json(), canonical);
}

// 18.12.26b AC3
#[test]
fn adaptive_is_refused_by_the_other_readers() {
    let text = vector("ferryman.adaptive.json");
    let err = load_document(&text).expect_err("refused");
    assert_eq!((err.rule, err.path.as_str()), (Rule::KindMismatch, "kind"));
    assert!(err.message.contains("load_adaptive"), "{}", err.message);
    let mut under_v2 = ferryman_adaptive_value();
    under_v2["schema"] = json!("dialogue.v2");
    let err = adaptive_from_value(&under_v2).expect_err("refused");
    assert_eq!((err.rule, err.path.as_str()), (Rule::KindMismatch, "schema"));
    let procedural = vector("ferryman.procedural.json");
    let err = load_adaptive(&procedural).expect_err("refused");
    assert_eq!((err.rule, err.path.as_str()), (Rule::KindMismatch, "schema"));
    // Reading does not validate: no drives reads, and validation refuses it.
    let mut no_drives = ferryman_adaptive_value();
    no_drives["adaptive"]["drives"] = json!([]);
    let read = adaptive_from_value(&no_drives).expect("reads");
    let err = validate_adaptive(&read, Strictness::Load).expect_err("refused");
    assert_eq!((err.rule, err.path.as_str()), (Rule::Bound, "adaptive.drives"));
    // An assembled value under v2 never passed the walk; validation checks it.
    let mut assembled = ferryman_adaptive();
    assembled.base.schema = "dialogue.v2".into();
    let err = validate_adaptive(&assembled, Strictness::Load).expect_err("refused");
    assert_eq!((err.rule, err.path.as_str()), (Rule::KindMismatch, "schema"));
    // Any other v3 document reads since ADR 18.12.26a §1, which replaced
    // this ADR's interim refusal with the v3 walk.
    let mut static_v3: Value = serde_json::from_str(&vector("missing-brother.v2.json")).unwrap();
    static_v3["schema"] = json!(SCHEMA_V3);
    assert!(matches!(document_from_value(&static_v3), Ok(Document::Static(_))));
}

type Case = (Rule, &'static str, Box<dyn FnOnce(&mut Value)>);

/// §4 rules 1–2: the walk.
fn shape_cases() -> Vec<Case> {
    vec![
        (Rule::MissingMember, "adaptive", Box::new(|v| drop(v.as_object_mut().unwrap().remove("adaptive")))),
        (Rule::UnknownMember, "adaptive.drives[0].why", Box::new(|v| v["adaptive"]["drives"][0]["why"] = json!("fare"))),
        (Rule::UnknownMember, "adaptive.adapt.speed", Box::new(|v| v["adaptive"]["adapt"] = json!({ "speed": 1 }))),
        (Rule::UnknownMember, "adaptive.mood", Box::new(|v| v["adaptive"]["mood"] = json!(1))),
        (Rule::Bound, "adaptive.drives[0].weight", Box::new(|v| v["adaptive"]["drives"][0]["weight"] = json!("high"))),
        (Rule::NumberRange, "adaptive.adapt.budget", Box::new(|v| v["adaptive"]["adapt"] = json!({ "budget": 300 }))),
        (Rule::Bound, "kind", Box::new(|v| v["kind"] = json!("procedural"))),
        (Rule::KindMismatch, "start", Box::new(|v| v["start"] = json!("p1_0"))),
    ]
}

/// §4 rules 3–8 (rule 9 is AC5's).
fn rule_cases() -> Vec<Case> {
    let drive = |n: usize| json!({ "topic": format!("t{n}"), "weight": 0.5 });
    vec![
        (Rule::Bound, "adaptive.drives", Box::new(|v| v["adaptive"]["drives"] = json!([]))),
        (Rule::Bound, "adaptive.drives", Box::new(move |v| v["adaptive"]["drives"] = (0..9).map(drive).collect())),
        (Rule::MissingMember, "adaptive.drives[0]", Box::new(|v| v["adaptive"]["drives"][0] = json!({ "weight": 0.5 }))),
        (Rule::Bound, "adaptive.drives[0]", Box::new(|v| v["adaptive"]["drives"][0]["topic"] = json!("fare"))),
        (Rule::UnknownTarget, "adaptive.drives[0].goal", Box::new(|v| v["adaptive"]["drives"][0]["goal"] = json!("ferry_sunk"))),
        (Rule::UnknownTarget, "adaptive.drives[1].topic", Box::new(|v| v["adaptive"]["drives"][1]["topic"] = json!("weather"))),
        (
            Rule::DuplicateId,
            "adaptive.drives[1].topic",
            Box::new(|v| {
                v["procedural"]["topics"].as_array_mut().unwrap().push(json!({ "id": "fare_agreed", "about": "the agreed fare" }));
                v["adaptive"]["drives"][1]["topic"] = json!("fare_agreed");
            }),
        ),
        (Rule::DuplicateId, "adaptive.drives[2].topic", Box::new(|v| v["adaptive"]["drives"][2]["topic"] = json!("flood"))),
        (Rule::NumberRange, "adaptive.drives[0].weight", Box::new(|v| v["adaptive"]["drives"][0]["weight"] = json!(1.5))),
        (Rule::NumberRange, "adaptive.adapt.threshold", Box::new(|v| v["adaptive"]["adapt"] = json!({ "threshold": 0 }))),
        (Rule::NumberRange, "adaptive.adapt.threshold", Box::new(|v| v["adaptive"]["adapt"] = json!({ "threshold": 4 }))),
        (
            Rule::NumberRange,
            "adaptive.adapt.threshold",
            Box::new(|v| {
                drop(v["adaptive"]["drives"].as_array_mut().unwrap().pop());
                v["adaptive"]["adapt"] = json!({ "threshold": 3 });
            }),
        ),
    ]
}

// 18.12.26b AC4
#[test]
fn adaptive_rules_refuse_their_counter_examples() {
    for (rule, path, mutate) in shape_cases().into_iter().chain(rule_cases()) {
        assert_eq!(refusal(mutate), (rule, path.to_string()), "{path}");
    }
    // The size rule measures the whole adaptive text, not the procedural form.
    let mut value = ferryman_adaptive_value();
    value["x-pad"] = json!("");
    let probe = adaptive_from_value(&value).unwrap();
    let procedural_len = Document::Procedural(probe.base.clone()).to_canonical_json().len();
    value["x-pad"] = json!("p".repeat(MAX_IR_BYTES - procedural_len));
    let padded = adaptive_from_value(&value).unwrap();
    assert_eq!(Document::Procedural(padded.base.clone()).to_canonical_json().len(), MAX_IR_BYTES);
    let err = validate_adaptive(&padded, Strictness::Load).expect_err("refused");
    assert_eq!((err.rule, err.path.as_str()), (Rule::Bound, ""));
}

// 18.12.26b AC5
#[test]
fn budget_is_capped_and_defaulted() {
    for (max_beats, default, cap) in [(2, 1, 2), (12, 3, 12), (64, 16, 16)] {
        assert_eq!((AdaptBounds::default().budget(max_beats), budget_cap(max_beats)), (default, cap), "{max_beats}");
    }
    assert_eq!(AdaptBounds::default().budget(1), 1);
    assert_eq!(AdaptBounds { threshold: None, budget: Some(0) }.budget(64), 0);
    let with = |max_beats: u16, budget: u8| {
        let mut value = ferryman_adaptive_value();
        value["procedural"]["termination"]["max_beats"] = json!(max_beats);
        value["adaptive"]["adapt"] = json!({ "budget": budget });
        read_and_validate(&value).map(|_| ()).map_err(|e| (e.rule, e.path))
    };
    let refused = Err((Rule::NumberRange, "adaptive.adapt.budget".to_string()));
    assert_eq!(with(64, 17), refused);
    assert_eq!(with(2, 3), refused);
    assert_eq!(with(64, 16), Ok(()));
    assert_eq!(with(2, 2), Ok(()));
    assert_eq!(with(12, 0), Ok(()), "a budget of 0 loads");
}
