//! The `knowledge` member and the `knowledge.v1` validator (ADR 18.12.26a
//! §2, §5–§7): AC4–AC8 and AC18.

use serde_json::{Value, json};

use super::builder_tests::{ferryman, vector};
use crate::ir::{FactDecl, FactType};
use crate::knowledge::{
    CheckedKnowledge, EntryRow, KnowledgeFault, KnowledgeRows, KnowledgeScope, KnowsRow, NpcRow, check_rows, check_tables, schema_tables,
    select,
};
use crate::limits::KNOWLEDGE_DATABASE_PATTERN;
use crate::procedural::{expand, seed};
use crate::{DialogueIr, IrError, KnowledgeOrder, NpcProfile, Rule, from_json, load_document};

fn gate(edit: impl FnOnce(&mut Value)) -> Result<crate::Document, IrError> {
    let mut doc: Value = serde_json::from_str(&vector("gate-keeper.v3.canonical.json")).unwrap();
    edit(&mut doc);
    load_document(&doc.to_string()).map(|(doc, _)| doc)
}

fn refused(edit: impl FnOnce(&mut Value)) -> (Rule, String) {
    let err = gate(edit).expect_err("refused");
    (err.rule, err.path)
}

// 18.12.26a AC4
#[test]
fn database_is_a_name() {
    assert_eq!(KNOWLEDGE_DATABASE_PATTERN, "^[a-z0-9](?:[a-z0-9._-]{0,62}[a-z0-9])?$");
    for bad in ["a".repeat(65), "a/b".into(), "a\\b".into(), ".a".into(), "a.".into(), "Tavern.sqlite".into(), String::new()] {
        let err = gate(|v| v["knowledge"]["database"] = json!(bad)).expect_err(&bad);
        assert_eq!((err.rule, err.path.as_str()), (Rule::IdPattern, "knowledge.database"), "{bad}");
        assert!(err.message.contains(KNOWLEDGE_DATABASE_PATTERN), "{bad}");
    }
    for good in ["a".repeat(64), "a".into(), "tavern.knowledge.sqlite".into()] {
        gate(|v| v["knowledge"]["database"] = json!(good)).unwrap_or_else(|e| panic!("{good}: {e}"));
    }
    // v3 adds no rule word: the list Backend pins is unchanged.
    assert_eq!(Rule::ALL.len(), 31);
}

// 18.12.26a AC5
#[test]
fn reference_rules_and_normal_form() {
    for n in [0, 17] {
        assert_eq!(refused(|v| v["knowledge"]["max_entries"] = json!(n)), (Rule::NumberRange, "knowledge.max_entries".into()));
    }
    for n in [1, 16] {
        gate(|v| v["knowledge"]["max_entries"] = json!(n)).unwrap();
    }
    assert_eq!(refused(|v| v["knowledge"]["order"] = json!("random")), (Rule::Bound, "knowledge.order".into()));
    assert_eq!(refused(|v| v["knowledge"]["path"] = json!("x")), (Rule::UnknownMember, "knowledge.path".into()));
    let unordered = gate(|v| drop(v["knowledge"].as_object_mut().unwrap().remove("order"))).unwrap();
    let crate::Document::Static(ir) = &unordered else { panic!("static") };
    assert_eq!(ir.knowledge.as_ref().unwrap().order, KnowledgeOrder::Rank);
    assert!(unordered.to_canonical_json().contains(r#""order":"rank""#));
}

fn column(name: &str, decl_type: &str, not_null: bool, pk: u8) -> crate::knowledge::Column {
    crate::knowledge::Column { name: name.into(), decl_type: decl_type.into(), not_null, pk }
}

// 18.12.26a AC6
#[test]
fn tables_are_closed_and_extensions_ignored() {
    let ok = Some("knowledge.v1");
    let mut tables = schema_tables();
    tables.push(crate::knowledge::Table { name: "quest".into(), columns: vec![column("entry", "TEXT", false, 0)] });
    tables[2].columns[3].decl_type = "text".into();
    assert_eq!(check_tables(&tables, ok), Ok(()));
    let fault = |table: &str, column: Option<&str>| Err(KnowledgeFault::Table { table: table.into(), column: column.map(String::from) });
    type Edit = (Box<dyn Fn(&mut Vec<crate::knowledge::Table>)>, Result<(), KnowledgeFault>);
    let cases: Vec<Edit> = vec![
        (Box::new(|t| drop(t.remove(1))), fault("npc", None)),
        (Box::new(|t| drop(t[2].columns.pop())), fault("entry", Some("body"))),
        (Box::new(|t| t[2].columns.push(column("topic", "TEXT", false, 0))), fault("entry", Some("topic"))),
        (Box::new(|t| t[1].columns[1].name = "who".into()), fault("npc", Some("npc"))),
        (Box::new(|t| t[3].columns[3].decl_type = "TEXT".into()), fault("npc_knows", Some("rank"))),
        (Box::new(|t| t[0].columns[1].not_null = false), fault("lingara_meta", Some("value"))),
        (Box::new(|t| t[1].columns[1].pk = 0), fault("npc", Some("npc"))),
    ];
    for (edit, expected) in cases {
        let mut tables = schema_tables();
        edit(&mut tables);
        assert_eq!(check_tables(&tables, ok), expected);
    }
    assert_eq!(check_tables(&schema_tables(), None), Err(KnowledgeFault::Version));
    assert_eq!(check_tables(&schema_tables(), Some("knowledge.v2")), Err(KnowledgeFault::Version));
}

fn s(text: &str) -> Option<String> {
    Some(text.into())
}

/// The gate keeper's v3 IR, with a second string fact and a number fact.
fn scope_ir() -> DialogueIr {
    let mut ir = from_json(&vector("gate-keeper.v3.canonical.json")).unwrap();
    ir.facts.push(FactDecl { key: "motto".into(), kind: FactType::String, default: None });
    ir.facts.push(FactDecl { key: "coins".into(), kind: FactType::Number, default: None });
    ir
}

fn entry(dialogue: &str, id: &str, fact: &str, body: &str) -> EntryRow {
    EntryRow { dialogue: s(dialogue), id: s(id), fact: s(fact), body: s(body) }
}

fn knows(npc: &str, entry: &str, rank: Option<i64>) -> KnowsRow {
    KnowsRow { dialogue: s("gate_keeper"), npc: s(npc), entry: s(entry), rank }
}

// 18.12.26a AC7
#[test]
fn a_bad_row_is_skipped_not_fatal() {
    let ir = scope_ir();
    let g = "gate_keeper";
    let rows = KnowledgeRows {
        npcs: vec![
            NpcRow { dialogue: s(g), npc: s("guard") },
            NpcRow { dialogue: s(g), npc: s("ghost") },
            NpcRow { dialogue: None, npc: s("guard") },
            NpcRow { dialogue: s("other"), npc: s("ghost") },
        ],
        entries: vec![
            entry(g, "e1", "password", "open sesame"),
            entry(g, "E-2", "password", "x"),
            entry(g, "e3", "nope", "x"),
            entry(g, "e4", "coins", "3"),
            entry(g, "e5", "motto", "two\nlines"),
            entry("other", "e6", "nope", "x"),
        ],
        knows: vec![knows("guard", "e1", Some(0)), knows("ghost", "e1", Some(0)), knows("guard", "e9", Some(0)), knows("guard", "e1", Some(-1)), knows("guard", "e1", None)],
    };
    let checked = check_rows(KnowledgeScope::from(&ir), rows);
    assert_eq!(checked.npcs.iter().collect::<Vec<_>>(), ["guard"]);
    assert_eq!(checked.entries.keys().collect::<Vec<_>>(), ["e1"]);
    assert_eq!(checked.knows.get(&("guard".into(), "e1".into())), Some(&0));
    assert_eq!(checked.skipped, 10, "rows for another dialogue are not counted");
    let faults: Vec<_> = checked.faults.iter().map(|f| (f.table, f.fault)).collect();
    let expected = [
        ("npc", "unknown_npc"),
        ("npc", "cell"),
        ("entry", "entry_id"),
        ("entry", "undeclared_fact"),
        ("entry", "fact_type"),
        ("entry", "entry_text"),
        ("npc_knows", "dangling_npc"),
        ("npc_knows", "dangling_entry"),
    ];
    assert_eq!(faults, expected, "the first eight are kept");
    // `motto`'s only entry was skipped and still withholds its default; `coins` is a number.
    assert_eq!(checked.governed.iter().collect::<Vec<_>>(), ["motto", "password"]);
}

// 18.12.26a §1: the adaptive root inherits `knowledge` from
// `PROCEDURAL_ROOT_V3`, and `validate_adaptive` checks the reference.
#[test]
fn adaptive_documents_carry_the_reference() {
    let mut doc: Value = serde_json::from_str(&vector("ferryman.adaptive.json")).unwrap();
    doc["knowledge"] = json!({ "database": "ferry.knowledge.sqlite", "max_entries": 4 });
    let (adaptive, _) = crate::load_adaptive(&doc.to_string()).expect("loads");
    assert_eq!(adaptive.base.knowledge.as_ref().map(|k| k.max_entries), Some(4));
    assert!(adaptive.to_canonical_json().contains(r#""knowledge":{"database":"ferry.knowledge.sqlite","max_entries":4,"order":"rank"}"#));
    doc["knowledge"]["max_entries"] = json!(0);
    let err = crate::load_adaptive(&doc.to_string()).expect_err("refused");
    assert_eq!((err.rule, err.path.as_str()), (Rule::NumberRange, "knowledge.max_entries"));
}

// 18.12.26a AC8
#[test]
fn expand_keeps_the_reference() {
    let doc = ferryman(|p| p.knowledge("ferry.knowledge.sqlite", 4)).unwrap();
    let ir = expand(&doc, "old_li", &seed(&doc, "old_li", "s")).unwrap();
    assert_eq!(ir.knowledge, doc.knowledge);
    assert!(ir.knowledge.is_some());
}

/// Two NPCs, facts `a`, `b`, `c` and `x`; `n` knows `a` twice at rank 5,
/// `b` at 1 and 3, `c` at 5; `m` knows only `c`.
fn checked() -> CheckedKnowledge {
    let npcs = ["n", "m"].map(|id| NpcProfile { id: id.into(), name: id.into(), persona: None, languages: None, disposition: None });
    let facts = ["a", "b", "c", "x"].map(|key| FactDecl { key: key.into(), kind: FactType::String, default: None });
    let scope = KnowledgeScope { id: "d", npcs: &npcs, facts: &facts };
    let row = |npc: &str, entry: &str, rank| KnowsRow { dialogue: s("d"), npc: s(npc), entry: s(entry), rank: Some(rank) };
    let rows = KnowledgeRows {
        npcs: ["n", "m"].map(|npc| NpcRow { dialogue: s("d"), npc: s(npc) }).into(),
        entries: [("a2", "a"), ("a1", "a"), ("b1", "b"), ("b2", "b"), ("c1", "c")].map(|(id, fact)| entry("d", id, fact, id)).into(),
        knows: vec![row("n", "a2", 5), row("n", "a1", 5), row("n", "b1", 3), row("n", "b2", 1), row("n", "c1", 5), row("m", "c1", 0)],
    };
    check_rows(scope, rows)
}

fn picked(checked: &CheckedKnowledge, npc: &str, keys: &[&str], max: u8, order: KnowledgeOrder) -> Vec<(String, String)> {
    select(checked, npc, keys, max, order).into_iter().map(|s| (s.key, s.entry)).collect()
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter().map(|(k, e)| ((*k).into(), (*e).into())).collect()
}

// 18.12.26a AC18
#[test]
fn select_follows_the_order() {
    let checked = checked();
    let all = ["a", "b", "c"];
    assert_eq!(picked(&checked, "n", &all, 16, KnowledgeOrder::Rank), pairs(&[("b", "b2"), ("a", "a1"), ("c", "c1")]));
    assert_eq!(picked(&checked, "n", &all, 16, KnowledgeOrder::Disclose), pairs(&[("a", "a1"), ("b", "b2"), ("c", "c1")]));
    assert_eq!(picked(&checked, "n", &all, 2, KnowledgeOrder::Rank), pairs(&[("b", "b2"), ("a", "a1")]));
    assert_eq!(picked(&checked, "n", &["x", "c"], 1, KnowledgeOrder::Disclose), pairs(&[("c", "c1")]), "x has no entry");
    assert_eq!(picked(&checked, "n", &["a", "c"], 16, KnowledgeOrder::Rank), pairs(&[("a", "a1"), ("c", "c1")]), "b left out");
    assert_eq!(picked(&checked, "m", &all, 16, KnowledgeOrder::Rank), pairs(&[("c", "c1")]), "only what m knows");
}
