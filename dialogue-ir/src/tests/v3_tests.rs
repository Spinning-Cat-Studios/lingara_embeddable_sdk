//! `dialogue.v3`'s write rule and reader for the static and procedural kinds
//! (ADR 18.12.26a §1): AC1–AC3 and AC11.

use serde_json::{Value, json};

use super::builder_tests::{ferryman, gate_keeper_v3, vector};
use crate::canonical::to_string;
use crate::ir::{Disposition, Ending};
use crate::version::write_schema;
use crate::{
    Document, Knowledge, Rule, SCHEMA_V1, SCHEMA_V2, SCHEMA_V3, Strictness, WarningCode, document_from_value, from_json, load_document,
    validate, validate_with,
};

fn value(name: &str) -> Value {
    serde_json::from_str(&vector(name)).unwrap()
}

fn number(x: f64) -> serde_json::Number {
    serde_json::Number::from_f64(x).unwrap()
}

// 18.12.26a AC1
#[test]
fn write_rule_moves_only_on_a_v3_member() {
    let v1 = from_json(&vector("two-keepers.canonical.json")).unwrap();
    type Flip = (&'static str, Box<dyn Fn(&mut crate::DialogueIr)>, &'static str);
    // The cases `v2_tests::the_write_rule_names_v1_only_when_v1_can_say_it` covers.
    let flips: Vec<Flip> = vec![
        ("none", Box::new(|_| {}), SCHEMA_V1),
        ("label", Box::new(|ir| ir.endings[0].label = Some("Won".into())), SCHEMA_V2),
        ("named ending", Box::new(|ir| ir.endings.push(Ending::bare("fled"))), SCHEMA_V2),
        ("disposition", Box::new(|ir| ir.npcs[0].disposition = Some(Disposition { suggestibility: number(0.5), initiative: number(0.5) })), SCHEMA_V2),
        ("steer_to", Box::new(|ir| ir.checkpoints[0].steer_to = Some("asks_about_brother".into())), SCHEMA_V2),
        ("only success", Box::new(|ir| ir.endings.truncate(1)), SCHEMA_V1),
    ];
    for (what, flip, today) in flips {
        let mut ir = v1.clone();
        flip(&mut ir);
        assert_eq!(write_schema(&Document::Static(ir.clone())), today, "{what}");
        ir.knowledge = Some(Knowledge::new("a.sqlite", 1));
        assert_eq!(write_schema(&Document::Static(ir)), SCHEMA_V3, "{what} with knowledge");
    }
    let mut procedural = ferryman(|p| p).unwrap();
    assert_eq!(write_schema(&Document::Procedural(procedural.clone())), SCHEMA_V2);
    procedural.knowledge = Some(Knowledge::new("a.sqlite", 1));
    assert_eq!(write_schema(&Document::Procedural(procedural)), SCHEMA_V3);
}

// 18.12.26a AC2
#[test]
fn v1_and_v2_vectors_are_unchanged() {
    let dir = format!("{}/../conformance/vectors/dialogue", env!("CARGO_MANIFEST_DIR"));
    let mut canonical = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        let Ok(parsed) = serde_json::from_str::<Value>(&text) else { continue };
        let schema = parsed.get("schema").and_then(Value::as_str);
        if schema != Some(SCHEMA_V1) && schema != Some(SCHEMA_V2) {
            continue;
        }
        let (doc, _) = load_document(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let written = doc.to_canonical_json();
        if text.trim_end() == to_string(&parsed) {
            // A canonical file is written back to its own bytes.
            assert_eq!(written, text.trim_end(), "{}", path.display());
            canonical += 1;
        } else {
            // An authored (not normal-form) file loads, and its canonical form is a fixed point.
            assert_eq!(load_document(&written).unwrap().0.to_canonical_json(), written, "{}", path.display());
        }
    }
    assert!(canonical >= 8, "only {canonical} canonical v1/v2 vectors read");
}

// 18.12.26a AC3
#[test]
fn knowledge_is_a_v3_member() {
    let reference = json!({ "database": "tavern.knowledge.sqlite", "max_entries": 8 });
    let mut v2 = value("missing-brother.v2.json");
    v2["knowledge"] = reference.clone();
    let err = document_from_value(&v2).expect_err("refused under v2");
    assert_eq!((err.rule, err.path.as_str(), err.message.as_str()), (Rule::UnknownMember, "knowledge", "is not a member of dialogue.v2"));
    let mut v3 = v2.clone();
    v3["schema"] = json!(SCHEMA_V3);
    let (doc, _) = load_document(&v3.to_string()).expect("loads under v3");
    assert!(doc.to_canonical_json().contains(r#""schema":"dialogue.v3""#));
    v3["colour"] = json!("red");
    let err = document_from_value(&v3).expect_err("closed");
    assert_eq!((err.rule, err.message.as_str()), (Rule::UnknownMember, "is not a member of dialogue.v3"));
    // A v3 document with no v3 member is written back at the rule's schema.
    let mut plain = value("missing-brother.v2.json");
    plain["schema"] = json!(SCHEMA_V3);
    assert!(load_document(&plain.to_string()).unwrap().0.to_canonical_json().contains(r#""schema":"dialogue.v2""#));
    let mut gate = value("gate-keeper.v3.canonical.json");
    gate.as_object_mut().unwrap().remove("knowledge");
    assert!(load_document(&gate.to_string()).unwrap().0.to_canonical_json().contains(r#""schema":"dialogue.v1""#));
    // A procedural v3 document passes `validate_with`.
    let (procedural, _) = load_document(&vector("ferryman.knowledge.canonical.json")).unwrap();
    assert!(matches!(procedural, Document::Procedural(_)));
    validate_with(&procedural, Strictness::Save).unwrap();
    // An unknown schema is refused at `schema`.
    let mut v4 = value("two-keepers.canonical.json");
    v4["schema"] = json!("dialogue.v4");
    assert_eq!(load_document(&v4.to_string()).unwrap_err().path, "schema");
}

/// A static graph whose only reachable end is `abandoned`, under `schema`.
fn only_abandoned(schema: &str) -> Value {
    let mut doc = json!({
        "schema": schema, "id": "walk_away", "npcs": [{ "id": "npc", "name": "Npc" }], "start": "a",
        "checkpoints": [{ "id": "a", "goal": "Talk", "edges": [{ "id": "leave", "to": "abandoned", "when": "the player leaves" }] }]
    });
    if schema == SCHEMA_V3 {
        doc["endings"] = json!([{ "id": "done" }]);
        doc["knowledge"] = json!({ "database": "walk.sqlite", "max_entries": 1 });
    }
    doc
}

// 18.12.26a AC11
#[test]
fn v3_takes_v2s_graph_rule() {
    let built = gate_keeper_v3().unwrap();
    validate(&built).unwrap();
    let warned = validate_with(&document_from_value(&only_abandoned(SCHEMA_V3)).unwrap(), Strictness::Load).unwrap();
    assert_eq!(warned.iter().map(|w| w.code).collect::<Vec<_>>(), [WarningCode::OutcomeUnreachable]);
    let v1 = validate_with(&document_from_value(&only_abandoned(SCHEMA_V1)).unwrap(), Strictness::Load).unwrap();
    assert!(v1.is_empty(), "{v1:?}");
}
