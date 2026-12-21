//! Events to signals, methods to K1 commands, refusals to sentinels, and
//! no secret anywhere (ADR 1.10.26ab D3, D4, D10). K1's own refusals come
//! from a real `Embed` on a closed loopback port, Poll-sourced and with no
//! stream, so nothing leaves the machine.

use std::sync::Arc;

use lingara_embed::{Command, Embed, EmbedEvent, EmbedError, PracticePhase};
use serde_json::{Value, json};

use super::fake_core::{FakeCore, snapshot};
use crate::binding::{Binding, Returns};
use crate::commands::build;
use crate::config::Props;
use crate::convert::{Finished, SignalCall, signals_for};
use crate::pump::{Core, Library};

fn vector() -> Value {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../conformance/vectors/json-shape.json")).expect("json-shape.json");
    serde_json::from_str(&text).expect("the vector parses")
}

fn examples(kind: &str) -> Vec<Value> {
    vector()["tagged"][kind].as_array().cloned().expect(kind)
}

/// D3's typed signal per event `type`, and the JSON type of each argument.
fn expected(event: &Value) -> (&'static str, Vec<&'static str>) {
    match event["type"].as_str().unwrap_or_default() {
        "token_needed" => ("token_needed", vec!["int", "str"]),
        "stream" => ("stream_changed", vec!["obj", "str"]),
        "lingara" => ("event_received", vec!["str", "str", "str", "obj"]),
        "world_sent" => ("world_sent", vec!["int", "str", "obj"]),
        "practice" => ("practice_changed", vec!["int", "obj"]),
        "error" => ("error_raised", vec!["obj"]),
        "log" => ("log_received", vec!["str", "str", "str"]),
        "closed" => ("closed", vec!["str"]),
        // 21.12.26k §2: a procedural reach's typed signal is `beat_reached`, at calls[1].
        "checkpoint_reached" if event.get("beat").is_some() => ("beat_reached", vec!["int", "obj"]),
        "checkpoint_reached" => ("checkpoint_reached", vec!["int", "str", "str", "str"]),
        // 3.11.26j D13: a traced end's typed signal is `dialogue_traced`, at calls[1].
        "dialogue_ended" if event.get("trace").is_some() => ("dialogue_traced", vec!["int", "array"]),
        "dialogue_ended" => ("dialogue_ended", vec!["int", "str", "str", "str"]),
        // 21.12.26k §2: an accepted plan's typed signal is `dialogue_beats`, at calls[1].
        "dialogue_planned" if event.get("beats").is_some() => ("dialogue_beats", vec!["int", "array"]),
        "dialogue_planned" => ("dialogue_planned", vec!["int", "str", "array", "str"]),
        // 18.12.26d AC25: (dialogue, agenda, plan).
        "dialogue_shifted" => ("dialogue_shifted", vec!["int", "array", "str"]),
        // 28.10.26i AC8
        "dialogue_loaded" => ("dialogue_loaded", vec!["int", "str", "int"]),
        "dialogue_load_failed" => ("dialogue_load_failed", vec!["int", "obj"]),
        // 18.12.26h AC17: (dialogue, database, outcome, skipped, detail).
        "dialogue_knowledge" => ("dialogue_knowledge", vec!["int", "str", "str", "int", "str"]),
        // 30.10.26p AC7: (latest, deprecated, message).
        "update_available" => ("update_available", vec!["str", "bool", "str"]),
        _ => match event["update"]["type"].as_str().unwrap_or_default() {
            "opened" => ("npc_turn_opened", vec!["int", "int"]),
            "fragment" => ("npc_fragment", vec!["int", "str"]),
            "notice" => ("npc_notice", vec!["int", "str", "str"]),
            "finished" => ("npc_replied", vec!["int", "str"]),
            _ => ("npc_turn_cancelled", vec!["int"]),
        },
    }
}

fn kind_of(value: &Value) -> &'static str {
    match value {
        Value::Number(n) if n.is_i64() || n.is_u64() => "int",
        Value::String(_) => "str",
        Value::Bool(_) => "bool",
        Value::Object(_) => "obj",
        Value::Array(_) => "array",
        _ => "other",
    }
}

/// Every event in the vector, plus one `npc_turn` per update in it.
fn every_event() -> Vec<Value> {
    let mut events = examples("EmbedEvent");
    let turns = examples("NpcTurnUpdate").into_iter().map(|update| json!({ "type": "npc_turn", "dialogue": 4, "request": 5, "update": update }));
    events.extend(turns);
    events
}

fn practice(session: u64, phase: PracticePhase, retryable: Option<bool>) -> EmbedEvent {
    let mut snapshot = snapshot(phase);
    snapshot.failure = retryable.map(|r| EmbedError { retryable: r, ..EmbedError::new(lingara_embed::ErrorKind::Unavailable, "report failed") });
    EmbedEvent::Practice { session, snapshot }
}

fn names(calls: &[SignalCall]) -> Vec<&'static str> {
    calls.iter().map(|c| c.name).collect()
}

/// 1.10.26ab AC1: every `EmbedEvent` variant in `json-shape.json` maps to
/// `core_event` with the whole event, then its D3 signal with D3's arguments
/// in order; `NpcTurn`'s five updates map to five signals; an unknown
/// Lingara event type keeps its raw `data`; `practice_finished` fires once
/// per session, on D3's terminal rule.
#[test]
fn every_core_event_maps_to_its_signals() {
    let events = every_event();
    let mut turn_signals = std::collections::BTreeSet::new();
    for raw in &events {
        let event: EmbedEvent = serde_json::from_value(raw.clone()).expect("a K1 event");
        let calls = signals_for(&event, &mut Finished::default());
        assert_eq!(calls[0], SignalCall::new("core_event", vec![serde_json::to_value(&event).unwrap()]), "{raw}");
        let (name, kinds) = expected(raw);
        assert_eq!(calls[1].name, name, "{raw}");
        assert_eq!(calls[1].args.iter().map(kind_of).collect::<Vec<_>>(), kinds, "{raw}");
        if raw["type"] == "npc_turn" {
            turn_signals.insert(name);
        }
    }
    assert_eq!(turn_signals.len(), 5, "opened, fragment, notice, finished, cancelled");

    let lingara = examples("EmbedEvent").into_iter().find(|e| e["type"] == "lingara").unwrap();
    let event: EmbedEvent = serde_json::from_value(lingara).unwrap();
    assert_eq!(signals_for(&event, &mut Finished::default())[1].args[3], json!({ "n": 1 }), "an unknown type keeps its raw data");

    let mut finished = Finished::default();
    let walk = [practice(3, PracticePhase::Unanswered, None), practice(3, PracticePhase::ReportFailed, Some(true)), practice(3, PracticePhase::Reported, None), practice(3, PracticePhase::Ended, None)];
    let fired: Vec<_> = walk.iter().map(|e| names(&signals_for(e, &mut finished))).collect();
    assert_eq!(fired[1], ["core_event", "practice_changed"], "a retryable report_failed is not terminal");
    assert_eq!(fired[2], ["core_event", "practice_changed", "practice_finished"]);
    assert_eq!(fired[3], ["core_event", "practice_changed"], "once per session");
    for phase in [PracticePhase::Ended, PracticePhase::Failed] {
        assert!(names(&signals_for(&practice(9, phase, None), &mut Finished::default())).contains(&"practice_finished"));
    }
    assert!(names(&signals_for(&practice(9, PracticePhase::ReportFailed, Some(false)), &mut finished)).contains(&"practice_finished"));
}

/// A binding over a real K1 handle that cannot reach anything.
pub fn real_binding() -> Binding {
    let start = Box::new(|c| Embed::start(c).map(|e| Box::new(e) as Box<dyn Core>));
    let mut binding = Binding::new(Arc::new(Library::default()), start);
    let props = Props { base_url: "http://127.0.0.1:9".into(), stream_on_start: false, ..Props::default() };
    let source = binding.tokens.source("");
    assert_eq!(binding.start(props.config(source)), Some(false));
    binding.take_signals();
    binding
}

/// A refusal: the sentinel, `error_raised` with the error, and `last_error`.
fn refused(binding: &mut Binding, kind: &str, fields: Vec<(&str, Value)>, returns: Returns) -> Value {
    let answer = binding.call(build(kind, fields), returns);
    assert_eq!(answer, crate::binding::sentinel(returns), "{kind} returns D3's sentinel");
    let signals = binding.take_signals();
    assert_eq!(names(&signals), ["error_raised"], "{kind} emits error_raised before it returns");
    assert_eq!(signals[0].args[0], binding.last_error(), "{kind}'s error is readable from last_error");
    binding.last_error()
}

fn mei(level: u8) -> Value {
    json!({ "npc": { "name": "Mei" }, "source_lang": "en", "target_lang": "zh", "level": level })
}

/// 1.10.26ab AC2: every flat method builds the `Command` K1's flat method
/// would; K1's refusals and failed narrowings return D3's sentinel, emit
/// `error_raised` before returning and are readable from `last_error`; a
/// refused `execute` does the same beside its `{"error": …}`; a practice
/// method's snapshot is both returned and emitted.
#[test]
fn methods_build_k1_commands_and_refusals_surface() {
    for example in examples("Command") {
        let mut fields: Vec<(&str, Value)> = Vec::new();
        let object = example.as_object().unwrap();
        for (key, value) in object.iter().filter(|(k, _)| *k != "type") {
            fields.push((key.as_str(), value.clone()));
        }
        let want: Command = serde_json::from_value(example.clone()).unwrap();
        assert_eq!(build(example["type"].as_str().unwrap(), fields).unwrap(), want);
    }

    let mut b = real_binding();
    let long = json!({ "npc": { "name": "M".repeat(40) }, "source_lang": "en", "target_lang": "zh", "level": 2 });
    assert_eq!(refused(&mut b, "dialogue_open", vec![("config", long)], Returns::Id)["kind"], "invalid_input");
    assert_eq!(refused(&mut b, "provide_token", vec![("token", "lgr_at_x".into()), ("expires_at", "2030-01-01T00:00:00Z".into())], Returns::Bool)["kind"], "invalid_input");
    let negative = refused(&mut b, "dialogue_say", vec![("dialogue", (-1).into()), ("line", "hi".into())], Returns::Id);
    assert!(negative["kind"] == "invalid_input" && negative["message"].as_str().unwrap().starts_with("dialogue"), "{negative}");
    let level = refused(&mut b, "dialogue_set_level", vec![("dialogue", 1.into()), ("level", 300.into())], Returns::Bool);
    assert!(level["message"].as_str().unwrap().starts_with("level"), "{level}");

    let id = b.call(build("dialogue_open", vec![("config", mei(2))]), Returns::Id);
    assert!(id.as_i64().unwrap() > 0 && b.last_error() == json!({}));
    let say = || vec![("dialogue", id.clone()), ("line", Value::from("你好"))];
    assert!(b.call(build("dialogue_say", say()), Returns::Id).as_i64().unwrap() > 0, "the turn waits for a token");
    assert_eq!(refused(&mut b, "dialogue_say", say(), Returns::Id)["kind"], "busy");

    let answer = b.execute(json!({ "type": "dialogue_set_level", "dialogue": id, "level": 0 }));
    assert_eq!(answer["error"], b.last_error());
    assert_eq!(names(&b.take_signals()), ["error_raised"]);
    assert_eq!(b.execute(json!({ "type": "dialogue_snapshot", "dialogue": id }))["ok"]["type"], "dialogue");
    b.stop();

    let fake = FakeCore::default();
    fake.state().phase = Some(PracticePhase::Reported);
    let mut f = Binding::new(Arc::new(Library::default()), Box::new(move |_| Ok(Box::new(fake.clone()) as Box<dyn Core>)));
    f.start(Props::default().config(json!({ "type": "poll" })));
    f.take_signals();
    let snap = f.call(build("practice_next", vec![("session", 7.into())]), Returns::Practice(Some(7)));
    let signals = f.take_signals();
    assert_eq!(names(&signals), ["practice_changed", "practice_finished"]);
    assert_eq!(signals[0].args, vec![Value::from(7), snap.clone()], "returned and emitted");
    assert_eq!(snap["phase"], "reported");
}

/// 28.10.26f D8: the graph's three methods build K1's commands and answer
/// as K1 does; its two events reach their signals with `""` for no edge.
#[test]
fn graph_methods_and_events() {
    let ir = r#"{"schema":"dialogue.v1","id":"g","npcs":[{"id":"elena","name":"Elena"}],"start":"intro","checkpoints":[{"id":"intro","goal":"Wary"}]}"#;
    let mut b = real_binding();
    assert_eq!(b.call(build("dialogue_validate", vec![("ir_json", ir.into())]), Returns::Bool), json!(true));
    assert_eq!(refused(&mut b, "dialogue_validate", vec![("ir_json", "{}".into())], Returns::Bool)["kind"], "invalid_input");
    let source = json!({ "type": "ir", "ir_json": ir });
    let session = json!({ "source_lang": "en", "target_lang": "es", "level": 2 });
    let id = b.call(build("dialogue_load", vec![("source", source), ("session", session)]), Returns::Id);
    assert!(id.as_i64().unwrap() > 0, "{id}");
    let fact = vec![("dialogue", id.clone()), ("key", "trust".into()), ("value", 0.4.into())];
    assert_eq!(refused(&mut b, "dialogue_set_fact", fact, Returns::Bool)["kind"], "invalid_input", "an undeclared fact");
    b.stop();

    let start = EmbedEvent::CheckpointReached { dialogue: 4, checkpoint: "intro".into(), edge: None, via: lingara_embed::CrossedVia::Start, beat: None };
    let calls = signals_for(&start, &mut Finished::default());
    assert_eq!(calls[1], SignalCall::new("checkpoint_reached", vec![4.into(), "intro".into(), "".into(), "start".into()]));
    let ended = EmbedEvent::DialogueEnded { dialogue: 4, outcome: lingara_embed::ABANDONED.into(), checkpoint: "intro".into(), edge: None, trace: None };
    let calls = signals_for(&ended, &mut Finished::default());
    assert_eq!(calls[1], SignalCall::new("dialogue_ended", vec![4.into(), "abandoned".into(), "intro".into(), "".into()]));
}

// 3.11.26j AC29
#[test]
fn a_traced_end_signals_its_path_first() {
    let traced: EmbedEvent = serde_json::from_value(vector()["structs"]["DialogueEnded"][1].clone()).expect("a traced end");
    let calls = signals_for(&traced, &mut Finished::default());
    assert_eq!(names(&calls), ["core_event", "dialogue_traced", "dialogue_ended"], "the path first, then the unchanged end");
    let trace = calls[1].args[1].as_array().expect("an Array");
    assert_eq!(trace.len(), 2);
    assert!(trace.iter().all(Value::is_object), "one Dictionary per entry");
    assert_eq!((trace[0]["id"].as_str(), trace[0]["via"].as_str(), trace[1]["left_by_edge"].as_str()), (Some("p1_0"), Some("start"), Some("p1_1_end")));
    assert_eq!(calls[2], SignalCall::new("dialogue_ended", vec![4.into(), "sold".into(), "p1_1".into(), "p1_1_end".into()]));

    let plain: EmbedEvent = serde_json::from_value(vector()["structs"]["DialogueEnded"][0].clone()).expect("a static end");
    assert_eq!(names(&signals_for(&plain, &mut Finished::default())), ["core_event", "dialogue_ended"], "a static end has no trace");
}

/// 21.12.26k AC1: an accepted plan emits `dialogue_beats` (one Dictionary per
/// beat) just before `dialogue_planned`, and a procedural reach emits
/// `beat_reached` just before `checkpoint_reached`, reaches after a kept plan
/// included; a kept plan and a static reach emit neither, and the existing
/// signals keep their four arguments.
#[test]
fn the_beats_reach_their_signals() {
    for planned in vector()["structs"]["DialoguePlanned"].as_array().unwrap() {
        let (name, kinds) = expected(planned);
        let calls = signals_for(&serde_json::from_value(planned.clone()).unwrap(), &mut Finished::default());
        assert_eq!((calls[1].name, calls[1].args.iter().map(kind_of).collect::<Vec<_>>()), (name, kinds), "{planned}");
    }
    let accepted: EmbedEvent = serde_json::from_value(vector()["structs"]["DialoguePlanned"][1].clone()).expect("an accepted plan with beats");
    let calls = signals_for(&accepted, &mut Finished::default());
    assert_eq!(names(&calls), ["core_event", "dialogue_beats", "dialogue_planned"], "the beats first, then the unchanged plan");
    let beats = calls[1].args[1].as_array().expect("an Array");
    assert_eq!(beats.len(), 3);
    assert!(beats.iter().all(Value::is_object), "one Dictionary per beat");
    assert_eq!(beats[0], vector()["structs"]["DialoguePlanned"][1]["beats"][0], "the IR's member names, as the core wrote them");
    assert!(beats[1].get("sketch").is_none() && beats[2].get("exits").is_none(), "a false sketch and empty exits are omitted");
    assert_eq!(calls[2].args.len(), 4, "dialogue_planned keeps its four arguments");

    let reached: EmbedEvent = serde_json::from_value(vector()["structs"]["CheckpointReached"][0].clone()).expect("a procedural reach");
    let calls = signals_for(&reached, &mut Finished::default());
    assert_eq!(names(&calls), ["core_event", "beat_reached", "checkpoint_reached"], "the beat first, then the unchanged reach");
    assert_eq!(calls[1].args, vec![Value::from(4), vector()["structs"]["CheckpointReached"][0]["beat"].clone()]);
    assert_eq!(calls[2], SignalCall::new("checkpoint_reached", vec![4.into(), "p1_1".into(), "p1_0_x0".into(), "judge".into()]));

    let kept = examples("EmbedEvent").into_iter().find(|e| e["type"] == "dialogue_planned").unwrap();
    let kept: EmbedEvent = serde_json::from_value(kept).unwrap();
    assert_eq!(names(&signals_for(&kept, &mut Finished::default())), ["core_event", "dialogue_planned"], "a kept plan has no beats");
    let plain = examples("EmbedEvent").into_iter().find(|e| e["type"] == "checkpoint_reached").unwrap();
    let plain: EmbedEvent = serde_json::from_value(plain).unwrap();
    assert_eq!(names(&signals_for(&plain, &mut Finished::default())), ["core_event", "checkpoint_reached"], "a static reach has no beat");
    // A reach after a kept plan is still a reach with a beat: the emission keys on `beat` alone.
    let EmbedEvent::CheckpointReached { beat, .. } = &reached else { unreachable!() };
    let after_kept = EmbedEvent::CheckpointReached { dialogue: 4, checkpoint: "p1_0".into(), edge: None, via: lingara_embed::CrossedVia::Start, beat: beat.clone() };
    assert_eq!(names(&signals_for(&after_kept, &mut Finished::default())), ["core_event", "beat_reached", "checkpoint_reached"]);
}

fn leaks(value: &Value, secret: &str) -> bool {
    value.to_string().contains(secret)
}

/// 1.10.26ab AC13: no token or header value reaches a signal argument,
/// `execute`'s answer, `last_error` or a log line; the token commands echo
/// `[REDACTED]`; an `extra_config` holding `token_source` is refused with
/// `config`.
#[test]
fn no_secret_reaches_a_signal_or_an_answer() {
    let secret = "SeCrEtVaLuE123";
    let token = format!("lgr_et_{secret}");
    let commands = [
        build("provide_token", vec![("token", token.clone().into()), ("expires_at", "2030-01-01T00:00:00Z".into())]),
        build("provide_token_for", vec![("token", token.clone().into()), ("expires_in_secs", 900.into())]),
        build("set_token_endpoint", vec![("url", "https://game.example/t".into()), ("headers", json!([{ "name": "cookie", "value": secret }]))]),
    ];
    for command in commands {
        let echoed = serde_json::to_value(command.unwrap()).unwrap();
        assert!(!leaks(&echoed, secret) && leaks(&echoed, lingara_embed::REDACTED), "{echoed}");
    }

    let mut b = real_binding();
    let mut seen = Vec::new();
    let at = format!("lgr_at_{secret}");
    seen.push(b.call(build("provide_token", vec![("token", at.into()), ("expires_at", "2030-01-01T00:00:00Z".into())]), Returns::Bool));
    seen.push(b.last_error());
    assert!(b.set_token_endpoint("https://game.example/t", json!({ "cookie": secret })));
    seen.push(b.execute(json!({ "type": "provide_token", "token": token, "expires_at": "not a time" })));
    seen.push(b.last_error());
    seen.push(b.execute(json!({ "type": "set_token_endpoint", "url": "https://game.example/t", "headers": [{ "name": "c", "value": secret }] })));
    b.frame(256);
    seen.extend(b.take_signals().into_iter().flat_map(|c| c.args));
    seen.push(b.status());
    assert!(seen.iter().all(|v| !leaks(v, secret)), "{seen:?}");
    b.stop();

    let props = Props { extra_config: json!({ "token_source": { "type": "poll" } }), ..Props::default() };
    assert_eq!(props.config(json!({ "type": "poll" })).unwrap_err().kind, lingara_embed::ErrorKind::Config);
    let owned = Props { extra_config: json!({ "base_url": "https://x.example" }), ..Props::default() };
    assert_eq!(owned.config(json!({ "type": "poll" })).unwrap_err().kind, lingara_embed::ErrorKind::Config);
}

/// D1's kit token, then the game's suffix; D2's `extra_config` fills only
/// the fields no property owns; D4's endpoint before start is the source.
#[test]
fn config_names_the_kit_and_tokens_pick_their_source() {
    let props = Props { user_agent_suffix: "my-game/1.4".into(), extra_config: json!({ "token_wait_timeout_ms": 2000 }), ..Props::default() };
    let config = props.config(json!({ "type": "poll" })).unwrap();
    assert_eq!(config.user_agent_suffix.as_deref(), Some(concat!("lingara-godot/", env!("CARGO_PKG_VERSION"), " my-game/1.4")));
    assert_eq!(config.token_wait_timeout_ms, 2000);
    assert_eq!(config.api_version, None, "an empty api_version is no pin");
    // 30.10.26p D4: the embed_version property, empty being none.
    assert_eq!(config.embed_version, None);
    let declared = Props { embed_version: "1.1.0".into(), ..Props::default() }.config(json!({ "type": "poll" })).unwrap();
    assert_eq!(declared.embed_version.as_deref(), Some("1.1.0"));

    let mut tokens = crate::token::Tokens::default();
    assert_eq!(tokens.source(""), json!({ "type": "poll" }));
    assert_eq!(tokens.source("https://game.example/t")["type"], "http");
    assert!(matches!(tokens.set_endpoint(false, "https://game.example/s", json!({ "cookie": "x" })), Ok(crate::token::Endpoint::Kept)));
    assert_eq!(tokens.source("https://game.example/t")["url"], "https://game.example/s", "the kept endpoint wins");
}

/// A file system that records its copies and globalizes `user://` under `/home/u/`.
#[derive(Default)]
struct FakeFiles {
    listing: Option<Vec<String>>,
    copied: std::cell::RefCell<Vec<(String, String)>>,
}

impl crate::knowledge::Files for FakeFiles {
    fn list(&self, _dir: &str) -> Option<Vec<String>> {
        self.listing.clone()
    }
    fn make_dir(&self, _dir: &str) -> bool {
        true
    }
    fn copy(&self, from: &str, to: &str) -> bool {
        self.copied.borrow_mut().push((from.into(), to.into()));
        true
    }
    fn globalize(&self, path: &str) -> String {
        path.replace("user://", "/home/u/")
    }
}

/// 18.12.26h AC17: the property reaches K1's config; a `res://` folder
/// resolves to an absolute copy under `user://`, `*.sqlite` only; `user://`
/// is globalized and empty is none; the event reaches `dialogue_knowledge`,
/// no detail being "".
// 18.12.26h AC17
#[test]
fn knowledge_dir_reaches_the_config_and_the_event_its_signal() {
    use crate::knowledge::{COPY_DIR, directory};
    let files = FakeFiles { listing: Some(vec!["gate.knowledge.sqlite".into(), "gate.knowledge.sqlite.import".into(), "notes.txt".into()]), ..FakeFiles::default() };
    let resolved = directory(&files, "res://knowledge/");
    assert_eq!(resolved.dir, "/home/u/lingara/knowledge");
    assert!(resolved.problems.is_empty(), "{:?}", resolved.problems);
    assert_eq!(*files.copied.borrow(), [("res://knowledge/gate.knowledge.sqlite".to_owned(), format!("{COPY_DIR}/gate.knowledge.sqlite"))]);
    let missing = directory(&FakeFiles::default(), "res://nowhere");
    assert_eq!((missing.dir.as_str(), missing.problems.len()), ("/home/u/lingara/knowledge", 1), "a folder that cannot be opened still names the copy");
    assert_eq!(directory(&files, "user://db").dir, "/home/u/db");
    assert_eq!(directory(&files, "/opt/game/db").dir, "/opt/game/db");
    assert_eq!(directory(&files, "  ").dir, "", "empty is none");

    let config = Props { knowledge_dir: resolved.dir, ..Props::default() }.config(json!({ "type": "poll" })).unwrap();
    assert_eq!(config.knowledge_dir.as_deref(), Some("/home/u/lingara/knowledge"));
    assert_eq!(Props::default().config(json!({ "type": "poll" })).unwrap().knowledge_dir, None);
    let owned = Props { extra_config: json!({ "knowledge_dir": "/x" }), ..Props::default() };
    assert_eq!(owned.config(json!({ "type": "poll" })).unwrap_err().kind, lingara_embed::ErrorKind::Config, "a property owns it");

    let event = EmbedEvent::DialogueKnowledge { dialogue: 4, database: "gate.knowledge.sqlite".into(), outcome: lingara_embed::KnowledgeOutcome::NoDirectory, skipped: 0, detail: None };
    let calls = signals_for(&event, &mut Finished::default());
    assert_eq!(calls[1], SignalCall::new("dialogue_knowledge", vec![4.into(), "gate.knowledge.sqlite".into(), "no_directory".into(), 0.into(), "".into()]));
}
