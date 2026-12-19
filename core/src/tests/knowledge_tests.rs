//! A dialogue's `knowledge` file (ADR 18.12.26h): the value rule, the event,
//! and when the file is read, all over `fake_knowledge` and `fake_api` in
//! real time. The SQLite reader's own tests are `sqlite_knowledge_tests`.

use std::collections::BTreeMap;
use std::sync::Arc;

use lingara_dialogue_ir::knowledge::{EntryRow, KnowledgeRows, KnowledgeScope, schema_tables};
use lingara_dialogue_ir::{Knowledge, KnowledgeOrder, load_adaptive};
use serde_json::{Map, Value, json};

use crate::api::Exported;
use crate::config::EmbedConfig;
use crate::dialogue::graph::knowledge;
use crate::embed::Embed;
use crate::error::ErrorKind;
use crate::knowledge::{RawKnowledge, SourceFault, source};
use crate::tests::fake_api::FakeApi;
use crate::tests::fake_knowledge::{FakeKnowledge, good, rows};
use crate::tests::procedural_fixture::{beat, crossing, ending, fragment, on, planned, tea_stall, to};
use crate::tests::{SECS, collect, config, dialogue_vector, launch_over, wait_for};
use crate::types::{DialogueId, DialogueSource, EmbedEvent, FactValue, GraphSession, KnowledgeOutcome, LogLevel, NpcTurnUpdate};

const DB: &str = "village.sqlite";

/// A v3 static dialogue reading `DB`. `east` opens only on the game's own
/// `gate`, so a filled value that reached a predicate would cross it.
fn village(max_entries: u8, order: &str) -> Value {
    json!({
        "schema": "dialogue.v3", "kind": "static", "id": "village", "pedagogy": "none",
        "endings": [{ "id": "success" }, { "id": "failure" }],
        "npcs": [{ "id": "elena", "name": "Elena" }, { "id": "tomas", "name": "Tomas" }],
        "facts": [
            { "key": "gate", "type": "string", "default": "the north gate" }, { "key": "well", "type": "string", "default": "dry" },
            { "key": "road", "type": "string", "default": "muddy" }, { "key": "door", "type": "string" },
            { "key": "trust", "type": "number", "default": 0 }
        ],
        "knowledge": { "database": DB, "max_entries": max_entries, "order": order },
        "start": "intro",
        "checkpoints": [
            { "id": "intro", "goal": "Elena is wary", "may_disclose": ["gate", "well", "road", "door", "trust"], "edges": [
                { "id": "east", "to": "ask", "predicate": "gate == \"the east gate\"" },
                { "id": "hello", "to": "ask", "when": "the player greets her" }] },
            { "id": "ask", "goal": "Admit she saw soldiers", "edges": [{ "id": "bye", "to": "success", "when": "the player says goodbye" }] }
        ]
    })
}

/// `village` as it would be written without the member: today's dialogue.
fn village_today() -> Value {
    let mut doc = village(1, "rank");
    doc.as_object_mut().unwrap().remove("knowledge");
    doc
}

fn session(npc: &str, facts: &[(&str, &str)]) -> GraphSession {
    let facts = facts.iter().map(|(k, v)| ((*k).to_owned(), FactValue::String((*v).to_owned()))).collect::<BTreeMap<_, _>>();
    GraphSession { npc: Some(npc.into()), source_lang: "en".into(), target_lang: "es".into(), level: 2, scene: None, facts, checkpoint: None, window: vec![], frontier: None, progress: None }
}

fn inline(doc: &Value) -> DialogueSource {
    DialogueSource::Ir { ir_json: doc.to_string() }
}

/// A handle over a fresh fake `Api`, reading `knowledge`.
fn handle(knowledge: &Arc<FakeKnowledge>) -> (Arc<FakeApi>, Embed) {
    let api = Arc::new(FakeApi::default());
    let embed = launch_over(config("http://127.0.0.1:9"), &api, knowledge, false);
    (api, embed)
}

fn finished(d: DialogueId) -> impl Fn(&EmbedEvent) -> bool {
    move |e| matches!(e, EmbedEvent::NpcTurn { dialogue, update: NpcTurnUpdate::Finished { .. }, .. } if *dialogue == d)
}

/// Says one line and answers the turn body's `facts` (empty when absent).
fn turn_facts(api: &FakeApi, embed: &Embed, d: DialogueId) -> Map<String, Value> {
    embed.dialogue_say(d, "hola").unwrap();
    wait_for(embed, 5 * SECS, finished(d));
    let body = api.turn_bodies.lock().unwrap().last().cloned().expect("a turn body");
    body.get("facts").and_then(Value::as_object).cloned().unwrap_or_default()
}

/// One load of `doc` as `npc` over `file`: the turn's facts and every event before it.
fn one_turn(doc: &Value, s: GraphSession, file: Result<RawKnowledge, SourceFault>) -> (Map<String, Value>, Vec<EmbedEvent>) {
    let fake = FakeKnowledge::new();
    fake.put(DB, file);
    let (api, embed) = handle(&fake);
    let d = embed.dialogue_load(inline(doc), s).unwrap();
    let events = collect(&embed, SECS / 10);
    (turn_facts(&api, &embed, d), events)
}

fn knowledge_events(events: &[EmbedEvent]) -> Vec<(KnowledgeOutcome, u32, Option<String>)> {
    let of = |e: &EmbedEvent| match e {
        EmbedEvent::DialogueKnowledge { database, outcome, skipped, detail, .. } if database == DB => Some((*outcome, *skipped, detail.clone())),
        _ => None,
    };
    events.iter().filter_map(of).collect()
}

/// Elena knows the well and the east gate; only Tomas knows the road.
fn village_rows() -> KnowledgeRows {
    rows("village", &["elena", "tomas"], &[
        ("elena", "w1", "well", "full of water", 0),
        ("elena", "g1", "gate", "the east gate", 0),
        ("tomas", "r1", "road", "washed out", 0),
    ])
}

// 18.12.26h AC1
#[test]
fn the_value_rule_per_key() {
    let (facts, _) = one_turn(&village(1, "rank"), session("elena", &[("gate", "the west gate")]), good(village_rows()));
    let expected = json!({ "gate": "the west gate", "well": "full of water", "trust": 0 });
    assert_eq!(Value::Object(facts), expected, "set wins; known fills; governed-unknown `road` and default-less `door` send nothing; `trust` its default; the set `gate` is not counted against max_entries 1");
}

// 18.12.26h AC2
#[test]
fn max_entries_bounds_what_the_file_fills() {
    let ranked = rows("village", &["elena"], &[
        ("elena", "g1", "gate", "the east gate", 5),
        ("elena", "w1", "well", "full of water", 1),
        ("elena", "r1", "road", "washed out", 3),
    ]);
    let filled = |order: &str| one_turn(&village(2, order), session("elena", &[]), good(ranked.clone())).0;
    let by_rank = filled("rank");
    assert_eq!(Value::Object(by_rank.clone()), json!({ "well": "full of water", "road": "washed out", "trust": 0 }), "the two best ranks; `gate` is withheld");
    let by_disclose = filled("disclose");
    assert_eq!(Value::Object(by_disclose.clone()), json!({ "gate": "the east gate", "well": "full of water", "trust": 0 }), "may_disclose order");
    let may_disclose = ["gate", "well", "road", "door", "trust"];
    for facts in [by_rank, by_disclose] {
        assert!(facts.len() <= 16 && facts.keys().all(|k| may_disclose.contains(&k.as_str())));
    }
}

/// `tea_stall` reading `DB`, with a topic and a goal over the governed `rumour`.
fn tea_knowing() -> Value {
    let mut doc = tea_stall();
    doc["schema"] = json!("dialogue.v3");
    doc["knowledge"] = json!({ "database": DB, "max_entries": 2 });
    doc["procedural"]["topics"][2]["when"] = json!("rumour == \"the river flooded\"");
    let goal = json!({ "id": "heard", "describe": "the player heard the news", "predicate": "rumour == \"the river flooded\"", "when": "The player hears it." });
    doc["procedural"]["goals"].as_array_mut().unwrap().push(goal);
    doc
}

/// A first plan whose second beat reveals the river, so its `may_disclose` is `["rumour"]`.
fn revealing() -> Value {
    fragment("p1_0", vec![
        to(beat("p1_0", "open", 0), "p1_1"),
        to(on(beat("p1_1", "reveal", 1), "river"), "p1_2"),
        ending(beat("p1_2", "close", 2), "sold"),
    ])
}

fn keeper_knows_the_flood() -> Result<RawKnowledge, SourceFault> {
    good(rows("tea_stall", &["keeper"], &[("keeper", "f1", "rumour", "the river flooded", 0)]))
}

fn procedural(fake: &Arc<FakeKnowledge>) -> (Arc<FakeApi>, Embed, DialogueId) {
    let (api, embed) = handle(fake);
    *api.plan_answers.lock().unwrap() = vec![planned(revealing())].into();
    let mut s = session("keeper", &[]);
    s.target_lang = "zh".into();
    let d = embed.dialogue_load(inline(&tea_knowing()), s).unwrap();
    wait_for(&embed, 5 * SECS, |e| matches!(e, EmbedEvent::CheckpointReached { dialogue, .. } if *dialogue == d));
    (api, embed, d)
}

// 18.12.26h AC3
#[test]
fn a_procedural_run_reads_once_and_keeps_it() {
    let fake = FakeKnowledge::new();
    fake.put(DB, keeper_knows_the_flood());
    let (api, embed, d) = procedural(&fake);
    *api.turn_scripts.lock().unwrap() = vec![crossing("p1_0_x0", "p1_1")].into();
    assert!(turn_facts(&api, &embed, d).is_empty(), "the Open beat discloses nothing");
    wait_for(&embed, 5 * SECS, |e| matches!(e, EmbedEvent::CheckpointReached { checkpoint, .. } if checkpoint == "p1_1"));
    let facts = turn_facts(&api, &embed, d);
    assert_eq!(facts.get("rumour"), Some(&json!("the river flooded")), "the planned Reveal beat's may_disclose, filled");
    assert_eq!(fake.reads(), 1, "read at load, not again when the first plan landed");
}

// 18.12.26h AC4
#[test]
fn predicates_never_see_an_entry() {
    let fake = FakeKnowledge::new();
    fake.put(DB, good(village_rows()));
    let (api, embed) = handle(&fake);
    let d = embed.dialogue_load(inline(&village(2, "rank")), session("elena", &[])).unwrap();
    let facts = turn_facts(&api, &embed, d);
    assert_eq!(facts.get("gate"), Some(&json!("the east gate")), "voiced");
    assert_eq!(embed.dialogue_snapshot(d).unwrap().graph.unwrap().checkpoint, "intro", "the edge read the default, not the entry");
    embed.dialogue_set_fact(d, "gate", FactValue::String("the east gate".into())).unwrap();
    assert_eq!(embed.dialogue_snapshot(d).unwrap().graph.unwrap().checkpoint, "ask", "the game's own value opens it");

    // A topic's `when` and a goal's predicate over the governed `rumour`.
    let fake = FakeKnowledge::new();
    fake.put(DB, keeper_knows_the_flood());
    let (api, _embed, _) = procedural(&fake);
    let plan = api.plan_bodies.lock().unwrap()[0].clone();
    assert!(!plan["open_topics"].as_array().unwrap().contains(&json!("night")), "the topic read the default");
    assert!(!plan["goals_met"].as_array().unwrap().contains(&json!("heard")), "the goal read the default");
}

// 18.12.26h AC5
#[test]
fn the_snapshot_holds_no_knowledge() {
    let fake = FakeKnowledge::new();
    fake.put(DB, good(village_rows()));
    let (api, embed) = handle(&fake);
    let d = embed.dialogue_load(inline(&village(2, "rank")), session("elena", &[])).unwrap();
    assert_eq!(turn_facts(&api, &embed, d).get("well"), Some(&json!("full of water")));
    let snapshot = embed.dialogue_snapshot(d).unwrap();
    let saved = serde_json::to_string(&snapshot).unwrap();
    assert!(!saved.contains("full of water") && !saved.contains("the east gate"), "no entry body in {saved}");

    let graph = snapshot.graph.unwrap();
    let restored = GraphSession { checkpoint: Some(graph.checkpoint), facts: graph.facts, window: snapshot.window, ..session("elena", &[]) };
    let again = embed.dialogue_load(inline(&village(2, "rank")), restored).unwrap();
    let events = collect(&embed, SECS / 10);
    assert_eq!(fake.reads(), 2, "a restore is a load: it reads the file again");
    let own = events.iter().filter(|e| matches!(e, EmbedEvent::DialogueKnowledge { dialogue, .. } if *dialogue == again)).count();
    assert_eq!(own, 1, "and emits its own event");
}

fn invalid_files() -> Vec<(&'static str, Result<RawKnowledge, SourceFault>)> {
    let no_npc_table = RawKnowledge { tables: schema_tables().into_iter().filter(|t| t.name != "npc").collect(), schema_row: Some("knowledge.v1".into()), ..RawKnowledge::default() };
    let old_version = RawKnowledge { tables: schema_tables(), schema_row: Some("knowledge.v0".into()), ..RawKnowledge::default() };
    vec![
        ("a table fault", Ok(no_npc_table)),
        ("a version fault", Ok(old_version)),
        ("TooManyRows", Err(SourceFault::TooManyRows("entry"))),
        ("an unreadable file", Err(SourceFault::Unreadable("file is not a database".into()))),
    ]
}

// 18.12.26h AC6
#[test]
fn a_file_that_cannot_be_used_runs_as_today() {
    let (today, _) = one_turn(&village_today(), session("elena", &[]), good(village_rows()));
    let mut cases: Vec<(&str, Result<RawKnowledge, SourceFault>, KnowledgeOutcome)> = vec![
        ("no directory", Err(SourceFault::NoDirectory), KnowledgeOutcome::NoDirectory),
        ("missing", Err(SourceFault::Missing), KnowledgeOutcome::Missing),
        ("unsupported", Err(SourceFault::Unsupported), KnowledgeOutcome::Unsupported),
    ];
    cases.extend(invalid_files().into_iter().map(|(what, file)| (what, file, KnowledgeOutcome::Invalid)));
    for (what, file, outcome) in cases {
        let (facts, events) = one_turn(&village(2, "rank"), session("elena", &[]), file);
        let seen = knowledge_events(&events);
        assert_eq!(seen.len(), 1, "{what}: one event");
        assert_eq!((seen[0].0, seen[0].1), (outcome, 0), "{what}");
        assert_eq!(seen[0].2.is_some(), outcome == KnowledgeOutcome::Invalid, "{what}: `detail` says why a file is invalid");
        assert_eq!(serde_json::to_string(&facts).unwrap(), serde_json::to_string(&today).unwrap(), "{what}: the body is today's");
    }
}

/// Ten `npc_knows` rows naming no entry: each is skipped.
fn dangling(n: usize) -> KnowledgeRows {
    let mut out = village_rows();
    out.knows.extend((0..n).map(|i| lingara_dialogue_ir::knowledge::KnowsRow {
        dialogue: Some("village".into()),
        npc: Some("elena".into()),
        entry: Some(format!("gone{i}")),
        rank: Some(0),
    }));
    out
}

// 18.12.26h AC7
#[test]
fn the_load_says_what_it_found_once() {
    let (facts, events) = one_turn(&village(2, "rank"), session("elena", &[]), good(dangling(10)));
    assert_eq!(knowledge_events(&events), vec![(KnowledgeOutcome::Loaded, 10, None)], "one `loaded`, with the count");
    let warned = events.iter().filter(|e| matches!(e, EmbedEvent::Log { level: LogLevel::Warn, message, .. } if message.contains("skipped a `npc_knows` row"))).count();
    assert_eq!(warned, 8, "the first eight row faults");
    assert_eq!(facts.get("well"), Some(&json!("full of water")), "the good rows still fill");

    let fake = FakeKnowledge::new();
    let (_api, embed) = handle(&fake);
    embed.dialogue_load(inline(&village_today()), session("elena", &[])).unwrap();
    let events = collect(&embed, SECS / 10);
    assert!(!events.iter().any(|e| matches!(e, EmbedEvent::DialogueKnowledge { .. })), "no member, no event");
    assert_eq!(fake.reads(), 0, "and nothing read");
}

fn kinds(events: &[EmbedEvent], d: DialogueId) -> Vec<&'static str> {
    let kind = |e: &EmbedEvent| match e {
        EmbedEvent::DialogueLoaded { dialogue, .. } if *dialogue == d => Some("loaded"),
        EmbedEvent::DialogueKnowledge { dialogue, .. } if *dialogue == d => Some("knowledge"),
        EmbedEvent::CheckpointReached { dialogue, .. } if *dialogue == d => Some("checkpoint"),
        _ => None,
    };
    events.iter().filter_map(kind).take(3).collect()
}

// 18.12.26h AC8
#[test]
fn the_event_order_on_both_doors() {
    let fake = FakeKnowledge::new();
    fake.put(DB, good(village_rows()));
    let (api, embed) = handle(&fake);
    fake.watch(&embed.shared);
    let d = embed.dialogue_load(inline(&village(2, "rank")), session("elena", &[])).unwrap();
    assert_eq!(kinds(&collect(&embed, SECS / 10), d), ["knowledge", "checkpoint"], "inline");

    let ir_json = village(2, "rank").to_string();
    api.exports.lock().unwrap().push_back(Ok(Exported::Body { rev: 1, etag: "\"e1\"".into(), ir_json }));
    let stored = DialogueSource::Stored { dialogue_id: "3f2a9c1e-7b4d-4e8a-9c0f-1a2b3c4d5e6f".into() };
    let d = embed.dialogue_load(stored, session("elena", &[])).unwrap();
    assert_eq!(kinds(&collect(&embed, SECS / 5), d), ["loaded", "knowledge", "checkpoint"], "stored");
    assert_eq!(fake.reads(), 2);
    assert!(!fake.locked_during_read(), "no read ran under the dialogue map's lock");
}

// 18.12.26h AC9
#[test]
fn an_adaptive_run_reads_its_base() {
    // The packaged crate carries no vectors; the workspace build runs this.
    let Some(text) = dialogue_vector("ferryman.adaptive.json") else { return };
    let (mut adaptive, _) = load_adaptive(&text).unwrap();
    let reference = Knowledge { database: DB.into(), max_entries: 4, order: KnowledgeOrder::Disclose };
    adaptive.base.knowledge = Some(reference.clone());
    let fake = FakeKnowledge::new();
    let mut file = rows("the_ferryman", &["old_li"], &[("old_li", "f1", "flood_rumour", "the weir broke", 0)]);
    file.entries.push(EntryRow { dialogue: Some("the_ferryman".into()), id: Some("x1".into()), fact: Some("not_a_fact".into()), body: Some("x".into()) });
    fake.put(DB, good(file));
    let read = knowledge::read(&*fake, &reference, KnowledgeScope::from(&adaptive.base));
    assert_eq!(fake.dialogues(), ["the_ferryman"], "the base's id scopes the rows");
    let checked = read.knowledge.expect("loaded");
    assert_eq!((checked.entries.len(), checked.skipped), (1, 1), "checked over the base's declared facts");
    let filled = lingara_dialogue_ir::knowledge::select(&checked, "old_li", &["flood_rumour"], reference.max_entries, reference.order);
    assert_eq!(filled[0].body, "the weir broke", "the base's may_disclose key fills");
}

// 18.12.26h AC12
#[test]
fn the_directory_is_absolute_or_absent() {
    let with = |dir: &str| EmbedConfig { knowledge_dir: Some(dir.into()), ..EmbedConfig::default() };
    for refused in ["", "relative/knowledge", "./knowledge"] {
        assert_eq!(with(refused).validate().unwrap_err().kind, ErrorKind::Config, "{refused:?}");
    }
    let absolute = std::env::temp_dir().join("lingara-knowledge-absent");
    assert!(with(absolute.to_str().unwrap()).validate().is_ok());
    assert_eq!(source(&EmbedConfig::default()).read(DB, "village"), Err(SourceFault::NoDirectory), "the real source, unset");
    let set = source(&with(absolute.to_str().unwrap())).read(DB, "village");
    let expected = if cfg!(feature = "knowledge") { SourceFault::Missing } else { SourceFault::Unsupported };
    assert_eq!(set, Err(expected), "a directory, with or without the reader");
}
