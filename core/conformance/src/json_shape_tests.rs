//! `conformance/vectors/json-shape.json` against the crate (D10). Here, not
//! in `core/src/tests/`, because the packaged crate carries no
//! `conformance/`.

use std::collections::BTreeSet;

use lingara_embed::*;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::matching::without_nulls;

fn vector() -> Value {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../conformance/vectors/json-shape.json");
    serde_json::from_str(&std::fs::read_to_string(path).expect("json-shape.json")).expect("JSON")
}

/// The variant tags the type's own schema declares, so a variant added to
/// the crate without an example fails here.
fn declared<T: schemars::JsonSchema>() -> BTreeSet<String> {
    fn walk(v: &Value, out: &mut BTreeSet<String>) {
        if let Some(tag) = v.pointer("/properties/type/const").and_then(Value::as_str) {
            out.insert(tag.to_owned());
        }
        for tag in v.pointer("/properties/type/enum").and_then(Value::as_array).into_iter().flatten() {
            out.extend(tag.as_str().map(str::to_owned));
        }
        let children = v.get("oneOf").or_else(|| v.get("anyOf")).and_then(Value::as_array);
        children.into_iter().flatten().for_each(|c| walk(c, out));
    }
    let schema = serde_json::to_value(schemars::schema_for!(T)).unwrap();
    let mut tags = BTreeSet::new();
    walk(&schema, &mut tags);
    tags
}

/// The secret-bearing values, as they serialise.
fn redacted(mut example: Value) -> Value {
    let secret = "[REDACTED]";
    if example["type"] == "provide_token" || example["type"] == "provide_token_for" {
        example["token"] = secret.into();
    }
    for header in example.get_mut("headers").and_then(Value::as_array_mut).into_iter().flatten() {
        header["value"] = secret.into();
    }
    example
}

fn tagged<T: DeserializeOwned + Serialize + schemars::JsonSchema>(name: &str, vector: &Value) {
    let examples = vector["tagged"][name].as_array().unwrap_or_else(|| panic!("no {name} examples"));
    let tags: BTreeSet<String> = examples.iter().map(|e| e["type"].as_str().expect("a type tag").to_owned()).collect();
    assert_eq!(tags, declared::<T>(), "{name}: one example per variant");
    for example in examples {
        let value: T = serde_json::from_value(example.clone()).unwrap_or_else(|e| panic!("{name} {example}: {e}"));
        let back = serde_json::to_value(&value).unwrap();
        assert_eq!(without_nulls(&back), without_nulls(&redacted(example.clone())), "{name}");
    }
}

fn words<T: DeserializeOwned + Serialize + schemars::JsonSchema>(name: &str, vector: &Value) {
    let words = vector["words"][name].as_array().unwrap_or_else(|| panic!("no {name} words"));
    let schema = serde_json::to_value(schemars::schema_for!(T)).unwrap();
    let declared: BTreeSet<&str> = schema["enum"].as_array().or_else(|| schema["oneOf"].as_array()).expect("an enum").iter().flat_map(|v| v.as_str().or_else(|| v["const"].as_str())).collect();
    let listed: BTreeSet<&str> = words.iter().filter_map(Value::as_str).collect();
    assert_eq!(listed, declared, "{name}: every word");
    for word in words {
        let value: T = serde_json::from_value(word.clone()).unwrap_or_else(|e| panic!("{name} {word}: {e}"));
        assert_eq!(&serde_json::to_value(value).unwrap(), word);
    }
}

// 1.10.26y AC17
#[test]
fn every_variant_matches_the_shape_vector() {
    let v = vector();
    tagged::<Command>("Command", &v);
    tagged::<CommandOutcome>("CommandOutcome", &v);
    tagged::<EmbedEvent>("EmbedEvent", &v);
    tagged::<StreamState>("StreamState", &v);
    tagged::<NpcTurnUpdate>("NpcTurnUpdate", &v);
    tagged::<PracticeSource>("PracticeSource", &v);
    tagged::<TokenSourceConfig>("TokenSourceConfig", &v);
    tagged::<LingaraEventDetail>("LingaraEventDetail", &v);
    words::<TokenReason>("TokenReason", &v);
    words::<ErrorKind>("ErrorKind", &v);
    words::<LogLevel>("LogLevel", &v);
    words::<CloseReason>("CloseReason", &v);
    words::<PracticePhase>("PracticePhase", &v);
    words::<PracticeOutcome>("PracticeOutcome", &v);
    words::<DialoguePhase>("DialoguePhase", &v);
    words::<Speaker>("Speaker", &v);
    every_command_is_its_flat_method(&v);
}

fn round_trip<T: DeserializeOwned + Serialize>(example: &Value) -> T {
    let value: T = serde_json::from_value(example.clone()).unwrap_or_else(|e| panic!("{example}: {e}"));
    assert_eq!(without_nulls(&serde_json::to_value(&value).unwrap()), without_nulls(example), "{example}");
    value
}

// 28.10.26f AC14
#[test]
fn graph_variants_match_the_shape_vector() {
    let v = vector();
    // The graph's own types; its commands and events ride the three
    // enums above, whose tag sets this pins.
    tagged::<DialogueSource>("DialogueSource", &v);
    words::<CrossedVia>("CrossedVia", &v);
    // The outcome is an open string since ADR 3.11.26g; the three v1 words stay as cases.
    for word in v["words"]["DialogueOutcome"].as_array().unwrap() {
        let ended = serde_json::json!({ "type": "dialogue_ended", "dialogue": 4, "outcome": word, "checkpoint": "ask", "edge": null });
        round_trip::<EmbedEvent>(&ended);
    }
    words::<Pedagogy>("Pedagogy", &v);
    let tags = |name: &str| v["tagged"][name].as_array().unwrap().iter().map(|e| e["type"].as_str().unwrap().to_owned()).collect::<BTreeSet<_>>();
    for tag in ["dialogue_load", "dialogue_set_fact", "dialogue_validate"] {
        assert!(tags("Command").contains(tag), "{tag}");
    }
    for tag in ["checkpoint_reached", "dialogue_ended"] {
        assert!(tags("EmbedEvent").contains(tag), "{tag}");
    }
    // A tag has one example, so the graph's struct-level shapes live apart.
    let config: DialogueConfig = round_trip(&v["structs"]["DialogueConfig"][0]);
    assert_eq!((config.languages.len(), config.pedagogy), (2, Some(Pedagogy::None)));
    let snapshot: DialogueSnapshot = round_trip(&v["structs"]["DialogueSnapshot"][0]);
    assert_eq!(snapshot.graph.and_then(|g| g.outcome).as_deref(), Some("success"));
    every_command_is_its_flat_method(&v);

    // The C ABI's committed message schema is schemars' over these types
    // (`make check-ffi-schema` holds it byte-equal); it names every new tag.
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../ffi/schema/messages.schema.json");
    let committed = std::fs::read_to_string(path).expect("messages.schema.json");
    for tag in ["dialogue_load", "dialogue_set_fact", "dialogue_validate", "checkpoint_reached", "dialogue_ended", "ended"] {
        assert!(committed.contains(&format!("\"{tag}\"")), "messages.schema.json lacks {tag}: run make ffi-schema");
    }
}

// 28.10.26i AC7
#[test]
fn stored_variants_match_the_shape_vector() {
    let v = vector();
    let tags = |name: &str| v["tagged"][name].as_array().unwrap().iter().map(|e| e["type"].as_str().unwrap().to_owned()).collect::<BTreeSet<_>>();
    assert!(tags("DialogueSource").contains("stored"));
    assert!(tags("EmbedEvent").contains("dialogue_loaded") && tags("EmbedEvent").contains("dialogue_load_failed"));
    assert!(v["words"]["DialoguePhase"].as_array().unwrap().contains(&Value::from("loading")));
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../ffi/schema/messages.schema.json");
    let committed = std::fs::read_to_string(path).expect("messages.schema.json");
    for tag in ["stored", "dialogue_loaded", "dialogue_load_failed", "loading"] {
        assert!(committed.contains(&format!("\"{tag}\"")), "messages.schema.json lacks {tag}: run make ffi-schema");
    }
}

// 30.10.26p D5: the update notice's event and command field are in the vector and the schema.
#[test]
fn update_variants_match_the_shape_vector() {
    let v = vector();
    let example = |name: &str, tag: &str| v["tagged"][name].as_array().unwrap().iter().find(|e| e["type"] == tag).cloned().unwrap();
    let event: EmbedEvent = round_trip(&example("EmbedEvent", "update_available"));
    assert!(matches!(event, EmbedEvent::UpdateAvailable { deprecated: true, latest: Some(_), message: Some(_) }));
    let command: Command = serde_json::from_value(example("Command", "provide_token")).unwrap();
    assert!(matches!(command, Command::ProvideToken { update_available: Some(UpdateAvailable { deprecated: true, .. }), .. }));
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../ffi/schema/messages.schema.json");
    let committed = std::fs::read_to_string(path).expect("messages.schema.json");
    assert!(committed.contains("\"update_available\""), "messages.schema.json lacks update_available: run make ffi-schema");
}

// 3.11.26g AC18
#[test]
fn dialogue_ended_carries_any_ending() {
    let v = vector();
    let event: EmbedEvent = round_trip(&v["structs"]["DialogueEnded"][0]);
    assert!(matches!(&event, EmbedEvent::DialogueEnded { outcome, .. } if outcome == "fled" && !is_abandoned(outcome)));
    assert!(is_abandoned(ABANDONED));

    // The C ABI's schema types the outcome as a string, never a closed enum.
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../ffi/schema/messages.schema.json");
    let schema: Value = serde_json::from_str(&std::fs::read_to_string(path).expect("messages.schema.json")).unwrap();
    assert!(schema.pointer("/$defs/DialogueOutcome").is_none(), "run make ffi-schema");
    let events = schema.pointer("/$defs/EmbedEvent/oneOf").and_then(Value::as_array).expect("EmbedEvent's variants");
    let ended = events.iter().find(|e| e.pointer("/properties/type/const").and_then(Value::as_str) == Some("dialogue_ended")).unwrap();
    assert_eq!(ended.pointer("/properties/outcome/type").and_then(Value::as_str), Some("string"));
}

// 3.11.26j AC18
#[test]
fn procedural_variants_match_the_shape_vector() {
    let v = vector();
    let example = |tag: &str| v["tagged"]["EmbedEvent"].as_array().unwrap().iter().find(|e| e["type"] == tag).cloned().unwrap();
    let kept: EmbedEvent = round_trip(&example("dialogue_planned"));
    assert!(matches!(kept, EmbedEvent::DialoguePlanned { outcome: PlanOutcome::Kept, reason: Some(PlanKeptReason::Stale), .. }));
    let accepted: EmbedEvent = round_trip(&v["structs"]["DialoguePlanned"][0]);
    assert!(matches!(accepted, EmbedEvent::DialoguePlanned { outcome: PlanOutcome::Accepted, reason: None, ref checkpoints, .. } if checkpoints.len() == 3));
    let plain: EmbedEvent = round_trip(&v["structs"]["DialogueEnded"][0]);
    assert!(matches!(plain, EmbedEvent::DialogueEnded { trace: None, .. }));
    let traced: EmbedEvent = round_trip(&v["structs"]["DialogueEnded"][1]);
    assert!(matches!(&traced, EmbedEvent::DialogueEnded { trace: Some(t), .. } if t.len() == 2 && t[1].left_by_edge.as_deref() == Some("p1_1_end")));
    let session: GraphSession = round_trip(&v["structs"]["GraphSession"][0]);
    let progress = session.progress.expect("progress");
    assert!(session.frontier.is_some() && progress.visited[0].atom == AtomKind::Open && progress.trace.len() == 2);
    let snapshot: DialogueSnapshot = round_trip(&v["structs"]["DialogueSnapshot"][1]);
    assert_eq!(snapshot.procedural.map(|p| p.progress.next_prefix), Some(3));
    words::<PlanOutcome>("PlanOutcome", &v);
    words::<PlanKeptReason>("PlanKeptReason", &v);
    words::<AtomKind>("AtomKind", &v);

    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../ffi/schema/messages.schema.json");
    let committed = std::fs::read_to_string(path).expect("messages.schema.json");
    for name in ["\"dialogue_planned\"", "\"TracedBeat\"", "\"ProceduralProgress\"", "\"ProceduralSnapshot\"", "\"VisitedBeat\""] {
        assert!(committed.contains(name), "messages.schema.json lacks {name}: run make ffi-schema");
    }
}

// 21.12.26j AC7
#[test]
fn the_beat_vectors_round_trip() {
    let v = vector();
    let planned: EmbedEvent = round_trip(&v["structs"]["DialoguePlanned"][1]);
    let EmbedEvent::DialoguePlanned { beats, .. } = &planned else { panic!("{planned:?}") };
    assert_eq!(beats.iter().map(|b| b.id.as_str()).collect::<Vec<_>>(), ["p1_1", "p2_1", "p2_2"]);
    assert!(beats[0].angle.is_some() && beats[0].exits[1].detour.as_deref() == Some("river") && beats[2].sketch);
    let reached: EmbedEvent = round_trip(&v["structs"]["CheckpointReached"][0]);
    assert!(matches!(&reached, EmbedEvent::CheckpointReached { beat: Some(b), .. } if b.id == "p1_1" && b.atom == AtomKind::Elicit));
    let committed = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../ffi/schema/messages.schema.json")).expect("messages.schema.json");
    assert!(committed.contains("\"Beat\""), "messages.schema.json lacks Beat: run make ffi-schema");
}

// 18.12.26d AC16
#[test]
fn dialogue_shifted_round_trips() {
    let v = vector();
    let example = v["tagged"]["EmbedEvent"].as_array().unwrap().iter().find(|e| e["type"] == "dialogue_shifted").cloned().unwrap();
    let asked: EmbedEvent = round_trip(&example);
    assert!(matches!(&asked, EmbedEvent::DialogueShifted { plan: ShiftPlan::Asked, agenda, .. } if agenda.len() == 3), "{asked:?}");
    let carried: EmbedEvent = round_trip(&v["structs"]["DialogueShifted"][0]);
    assert!(matches!(&carried, EmbedEvent::DialogueShifted { plan: ShiftPlan::Carried, agenda, .. } if agenda.is_empty()), "an empty agenda is written");
    words::<ShiftPlan>("ShiftPlan", &v);

    // The progress member: opaque text, round-tripped as written, omitted when absent.
    let session: GraphSession = round_trip(&v["structs"]["GraphSession"][0]);
    let text = session.progress.and_then(|p| p.adaptive).expect("`progress.adaptive`");
    assert!(serde_json::from_str::<serde_json::Value>(&text).is_ok_and(|t| t["shifts"] == 0));
    let snapshot: DialogueSnapshot = round_trip(&v["structs"]["DialogueSnapshot"][1]);
    assert_eq!(snapshot.procedural.map(|p| p.progress.adaptive), Some(None), "a procedural run's progress has none");

    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../ffi/schema/messages.schema.json");
    let committed = std::fs::read_to_string(path).expect("messages.schema.json");
    for name in ["\"dialogue_shifted\"", "\"ShiftPlan\"", "\"adaptive\""] {
        assert!(committed.contains(name), "messages.schema.json lacks {name}: run make ffi-schema");
    }
}

// 18.12.26h AC27
#[test]
fn dialogue_knowledge_round_trips() {
    let v = vector();
    let example = v["tagged"]["EmbedEvent"].as_array().unwrap().iter().find(|e| e["type"] == "dialogue_knowledge").cloned().unwrap();
    let event: EmbedEvent = round_trip(&example);
    let invalid = matches!(&event, EmbedEvent::DialogueKnowledge { outcome: KnowledgeOutcome::Invalid, skipped: 0, detail: Some(d), .. } if d.contains("npc"));
    assert!(invalid, "{event:?}");
    let loaded = serde_json::json!({ "type": "dialogue_knowledge", "dialogue": 4, "database": "village.sqlite", "outcome": "loaded", "skipped": 3, "detail": null });
    assert!(matches!(round_trip::<EmbedEvent>(&loaded), EmbedEvent::DialogueKnowledge { outcome: KnowledgeOutcome::Loaded, skipped: 3, detail: None, .. }));
    words::<KnowledgeOutcome>("KnowledgeOutcome", &v);

    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../ffi/schema/messages.schema.json");
    let committed = std::fs::read_to_string(path).expect("messages.schema.json");
    for name in ["\"dialogue_knowledge\"", "\"KnowledgeOutcome\"", "\"knowledge_dir\""] {
        assert!(committed.contains(name), "messages.schema.json lacks {name}: run make ffi-schema");
    }
}

/// What a call answered: the outcome's tag, or the error's kind.
fn shape(result: Result<CommandOutcome, EmbedError>) -> String {
    match result {
        Ok(outcome) => serde_json::to_value(outcome).unwrap()["type"].as_str().unwrap_or_default().to_owned(),
        Err(e) => format!("{:?}", e.kind),
    }
}

/// Each `Command` through `execute` answers as its flat method does.
fn every_command_is_its_flat_method(v: &Value) {
    let start = || Embed::start(EmbedConfig { base_url: "http://127.0.0.1:9".into(), stream_on_start: false, ..EmbedConfig::default() }).unwrap();
    let (by_command, by_method) = (start(), start());
    for example in v["tagged"]["Command"].as_array().unwrap() {
        let command: Command = serde_json::from_value(example.clone()).unwrap();
        let got = shape(by_command.execute(command.clone()));
        let want = shape(flat(&by_method, command));
        assert_eq!(got, want, "{example}");
    }
}

fn done(r: Result<(), EmbedError>) -> Result<CommandOutcome, EmbedError> {
    r.map(|()| CommandOutcome::Done {})
}

fn practice(r: Result<PracticeSnapshot, EmbedError>) -> Result<CommandOutcome, EmbedError> {
    r.map(|s| CommandOutcome::Practice { snapshot: Some(s) })
}

fn flat(e: &Embed, command: Command) -> Result<CommandOutcome, EmbedError> {
    let id = |r: Result<u64, EmbedError>| r.map(|id| CommandOutcome::Id { id });
    match command {
        Command::ProvideToken { token, expires_at, update_available } => done(e.provide_token_with_update(token, expires_at, update_available)),
        Command::ProvideTokenFor { token, expires_in_secs, update_available: None } => done(e.provide_token_for(token, expires_in_secs)),
        Command::TokenUnavailable { reason } => done(e.token_unavailable(&reason)),
        Command::SetTokenEndpoint { url, headers } => done(e.set_token_endpoint(&url, headers)),
        Command::StreamPause => done(e.stream_pause()),
        Command::StreamResume => done(e.stream_resume()),
        Command::SendContext { context } => id(e.send_context(context)),
        Command::PracticeStart { source } => id(e.practice_start(source)),
        Command::PracticeSnapshot { session } => Ok(CommandOutcome::Practice { snapshot: e.practice_snapshot(session) }),
        Command::PracticeAnswer { session, answer } => practice(e.practice_answer(session, &answer)),
        Command::PracticeChoose { session, option } => practice(e.practice_choose(session, option)),
        Command::PracticeReveal { session } => practice(e.practice_reveal(session)),
        Command::PracticeSelfGrade { session, correct } => practice(e.practice_self_grade(session, correct)),
        Command::PracticeNext { session } => practice(e.practice_next(session)),
        Command::PracticeFinish { session } => practice(e.practice_finish(session)),
        other => flat_dialogue(e, other),
    }
}

fn flat_dialogue(e: &Embed, command: Command) -> Result<CommandOutcome, EmbedError> {
    match command {
        Command::DialogueOpen { config } => e.dialogue_open(config).map(|id| CommandOutcome::Id { id }),
        Command::DialogueSay { dialogue, line } => e.dialogue_say(dialogue, &line).map(|id| CommandOutcome::Id { id }),
        Command::DialogueSetLevel { dialogue, level } => done(e.dialogue_set_level(dialogue, level)),
        Command::DialogueSetScene { dialogue, scene } => done(e.dialogue_set_scene(dialogue, scene)),
        Command::DialogueCancel { dialogue } => done(e.dialogue_cancel(dialogue)),
        Command::DialogueClose { dialogue } => done(e.dialogue_close(dialogue)),
        Command::DialogueSnapshot { dialogue } => Ok(CommandOutcome::Dialogue { snapshot: e.dialogue_snapshot(dialogue) }),
        Command::DialogueLoad { source, session } => e.dialogue_load(source, session).map(|id| CommandOutcome::Id { id }),
        Command::DialogueSetFact { dialogue, key, value } => done(e.dialogue_set_fact(dialogue, &key, value)),
        Command::DialogueValidate { ir_json } => done(e.dialogue_validate(&ir_json)),
        other => panic!("no flat method for {other:?}: add it to this table"),
    }
}
