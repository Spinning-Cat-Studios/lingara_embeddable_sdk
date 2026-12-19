//! The kit names itself (D3, EK10); the knowledge directory reaches the core
//! (ADR 18.12.26h).

use lingara_embed::{EmbedEvent, KnowledgeOutcome};

use super::fake_core::{Fake, app, read};
use crate::config::LingaraConfig;
use crate::messages::{DialogueKnowledge, LingaraRawEvent};
use crate::{NpcDialogue, NpcTranscript};

/// 1.10.26z AC17: `bevy_lingara/<version>`, then the game's own suffix.
#[test]
fn the_user_agent_names_the_plugin_then_the_game() {
    let kit = format!("bevy_lingara/{}", env!("CARGO_PKG_VERSION"));
    let fake = Fake::default();
    let _plain = app(LingaraConfig::new(), &fake);
    let _named = app(LingaraConfig::new().user_agent_suffix("my-game/1.4"), &fake);
    let suffixes: Vec<Option<String>> = fake.state().starts.iter().map(|c| c.user_agent_suffix.clone()).collect();
    assert_eq!(suffixes, [Some(kit.clone()), Some(format!("{kit} my-game/1.4"))]);
}

/// 30.10.26p D4: `.embed_version()` reaches the core's config.
#[test]
fn the_embed_version_reaches_the_core() {
    let fake = Fake::default();
    let _declared = app(LingaraConfig::new().embed_version("1.1.0"), &fake);
    let versions: Vec<Option<String>> = fake.state().starts.iter().map(|c| c.embed_version.clone()).collect();
    assert_eq!(versions, [Some("1.1.0".to_owned())]);
}

/// 18.12.26h AC18: `.knowledge_dir()` reaches the core's config, and the
/// core's `DialogueKnowledge` is a Message on the NPC's entity, still raw.
// 18.12.26h AC18
#[test]
fn the_knowledge_dir_reaches_the_core_and_the_event_the_npc() {
    let fake = Fake::default();
    let mut app = app(LingaraConfig::new().source_lang("en").knowledge_dir("/games/gate/knowledge"), &fake);
    let dirs: Vec<Option<String>> = fake.state().starts.iter().map(|c| c.knowledge_dir.clone()).collect();
    assert_eq!(dirs, [Some("/games/gate/knowledge".to_owned())]);

    let npc = app.world_mut().spawn(NpcDialogue::stored("0b9f6c1e-3c1d-4f7a-9a51-2d1e8b7c6a40", "guard", "es", 2).unwrap()).id();
    app.update();
    let id = app.world().get::<NpcTranscript>(npc).and_then(NpcTranscript::id).expect("an open dialogue");
    read::<LingaraRawEvent>(&mut app);
    let event = EmbedEvent::DialogueKnowledge { dialogue: id, database: "gate.knowledge.sqlite".into(), outcome: KnowledgeOutcome::Invalid, skipped: 0, detail: Some("the table `npc` is missing".into()) };
    fake.push(event.clone());
    app.update();
    let want = DialogueKnowledge { entity: npc, database: "gate.knowledge.sqlite".into(), outcome: KnowledgeOutcome::Invalid, skipped: 0, detail: Some("the table `npc` is missing".into()) };
    assert_eq!(read::<DialogueKnowledge>(&mut app), [want]);
    assert!(read::<LingaraRawEvent>(&mut app).contains(&LingaraRawEvent(event)));
}
