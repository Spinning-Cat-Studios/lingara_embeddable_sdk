//! D6's Messages and `LingaraStatus`. Every payload is `lingara-embed`'s own
//! type where it has one: the plugin adds names, never shapes.

use bevy::ecs::entity::Entity;
use bevy::ecs::message::Message;
use bevy::ecs::resource::Resource;
use lingara_embed::dialogue_ir::procedural::Beat;
use lingara_embed::{
    CloseReason, CrossedVia, EmbedError, EmbedEvent, EmbedStatus, FactValue, Header, KnowledgeOutcome, LingaraEvent, PlanKeptReason, PlanOutcome,
    PracticeSnapshot, PracticeSource, Reaction, RequestId, Secret, ShiftPlan, TokenReason, TracedBeat, UpdateAvailable, WorldContext,
};

use crate::practice::PracticeAction;

// ── Out: what the plugin writes for the game ──

/// Every `EmbedEvent`, unmapped, in queue order, before its typed Message.
/// The escape hatch for a variant this plugin does not map.
#[derive(Message, Debug, Clone, PartialEq)]
pub struct LingaraRawEvent(pub EmbedEvent);

/// The Poll source needs a token: ask your server, then send `ProvideToken`
/// (or `TokenUnavailable`).
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LingaraTokenNeeded {
    pub request: RequestId,
    pub reason: TokenReason,
}

/// This build's `embed_version` has a newer or better one (ADR 30.10.26p),
/// written once per handle. For the developer: never draw it for a player.
/// The core's `Warn` line reaches `bevy::log` beside it.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct LingaraUpdateAvailable {
    pub latest: Option<String>,
    pub deprecated: bool,
    pub message: Option<String>,
}

/// One event off the stream. Every type the core does not type, `practice.completed`
/// included, arrives as `Other` with its raw `data_json`.
#[derive(Message, Debug, Clone, PartialEq)]
pub struct LingaraEventReceived(pub LingaraEvent);

/// The `202` for a `WorldContextChanged`.
#[derive(Message, Debug, Clone, PartialEq)]
pub struct WorldContextSent {
    pub request: RequestId,
    pub event_id: String,
    pub reaction: Option<Reaction>,
}

/// An NPC finished a reply: the full text, uncut, and the level it was asked at.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct NpcReplied {
    pub entity: Entity,
    pub text: String,
    pub level: u8,
}

/// A graph NPC's story reached `checkpoint`: by its load (`Start`), an
/// edge with no `when` (`Auto`) or the judge (`Judge`), across `edge`. A
/// procedural or adaptive NPC's names the `beat` it is on (ADR 21.12.26j);
/// a static one's is `None`.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct CheckpointReached {
    pub entity: Entity,
    pub checkpoint: String,
    pub edge: Option<String>,
    pub via: CrossedVia,
    pub beat: Option<Beat>,
}

/// A graph NPC's story ended on `outcome`: a declared ending's id, or
/// `abandoned` (ADR 3.11.26g §11.3). The component stays, and its removal
/// closes the dialogue as it always does. A procedural NPC's carries the
/// whole path it took, as ids (ADR 3.11.26j D13); a static one's is `None`.
#[derive(Message, Debug, Clone, PartialEq)]
pub struct DialogueEnded {
    pub entity: Entity,
    pub outcome: String,
    pub trace: Option<Vec<TracedBeat>>,
}

/// A procedural NPC's plan landed (ADR 3.11.26j D10): `accepted`, with the
/// new expansion's checkpoint ids and the fragment's `beats` (ADR
/// 21.12.26j), or `kept`, with why and no beats. The NPC talks on either
/// way; a game may show that it is "thinking ahead".
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct DialoguePlanned {
    pub entity: Entity,
    pub outcome: PlanOutcome,
    pub checkpoints: Vec<String>,
    pub reason: Option<PlanKeptReason>,
    pub beats: Vec<Beat>,
}

/// An adaptive NPC's agenda moved (ADR 18.12.26d D7): its drive ids, most
/// pressing first, and what the planner was doing. A game may show what the
/// NPC is now after; the NPC talks on either way.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct DialogueShifted {
    pub entity: Entity,
    pub agenda: Vec<String>,
    pub plan: ShiftPlan,
}

/// A stored dialogue on `entity` loaded at revision `rev` (ADR 3.11.26f §5).
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct DialogueLoaded {
    pub entity: Entity,
    pub dialogue_id: String,
    pub rev: u64,
}

/// It could not load. The component stays; removing it closes nothing further.
/// The next `LingaraConnect` tries the load again.
#[derive(Message, Debug, Clone, PartialEq)]
pub struct DialogueLoadFailed {
    pub entity: Entity,
    pub error: EmbedError,
}

/// What the load of `entity`'s dialogue found of its `knowledge` file
/// (ADR 18.12.26h §6), once per load of a dialogue that names one. Anything
/// but `Loaded` means the NPC talks on without it; `skipped` counts the rows
/// a loaded file skipped, and `detail` says why a file is `Invalid`.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct DialogueKnowledge {
    pub entity: Entity,
    pub database: String,
    pub outcome: KnowledgeOutcome,
    pub skipped: u32,
    pub detail: Option<String>,
}

/// A practice session reached a terminal phase. Written once per session.
#[derive(Message, Debug, Clone, PartialEq)]
pub struct PracticeFinished {
    pub entity: Entity,
    pub snapshot: PracticeSnapshot,
}

/// Every failure, with the entity it belongs to when the plugin knows it.
/// One from a call made in `LingaraSystems::Send` arrives the next frame.
#[derive(Message, Debug, Clone, PartialEq)]
pub struct LingaraError {
    pub error: EmbedError,
    pub entity: Option<Entity>,
}

// ── In: what the game writes ──

/// Starts the handle when `autostart` is off, or after a `LingaraDisconnect`.
#[derive(Message, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LingaraConnect;

/// Closes the handle; the `Lingara` resource goes once `Closed` is drained.
#[derive(Message, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LingaraDisconnect;

/// The handoff body's fields, for the Poll source. Private fields, no
/// `Clone`, and a redacting `Debug`: nothing can read the token back out.
#[derive(Message)]
pub struct ProvideToken {
    token: Secret,
    expires_at: String,
    update: Option<UpdateAvailable>,
}

impl ProvideToken {
    pub fn new(token: impl Into<Secret>, expires_at: impl Into<String>) -> Self {
        Self { token: token.into(), expires_at: expires_at.into(), update: None }
    }

    /// With the handoff's optional `update_available` (ADR 30.10.26p), for
    /// a game that fetched the handoff itself. Read a raw one with
    /// `UpdateAvailable::from_value`, which drops a malformed notice.
    pub fn with_update(token: impl Into<Secret>, expires_at: impl Into<String>, update: Option<UpdateAvailable>) -> Self {
        Self { update, ..Self::new(token, expires_at) }
    }

    pub(crate) fn parts(&self) -> (Secret, String, Option<UpdateAvailable>) {
        (self.token.clone(), self.expires_at.clone(), self.update.clone())
    }
}

impl std::fmt::Debug for ProvideToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProvideToken").field("token", &self.token).field("expires_at", &self.expires_at).field("update", &self.update).finish()
    }
}

/// Your server cannot give this player a token: every waiting call fails now.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct TokenUnavailable {
    pub reason: String,
}

/// Re-points the Http source, for a player who signs in mid-session. Each
/// header value is a `Secret`, so `Debug` redacts it.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct SetTokenEndpoint {
    pub url: String,
    pub headers: Vec<Header>,
}

/// `world.context_changed`. Each send spends one of the player's inbound
/// cells: send it on a scene change, never from a per-frame system.
#[derive(Message, Debug, Clone, PartialEq)]
pub struct WorldContextChanged(pub WorldContext);

/// Starts a practice session on `entity`, which then holds `PracticeSession`.
#[derive(Message, Debug, Clone, PartialEq)]
pub struct StartPractice {
    pub entity: Entity,
    pub source: PracticeSource,
}

/// One learner action on the session `entity` holds.
#[derive(Message, Debug, Clone, PartialEq)]
pub struct PracticeInput {
    pub entity: Entity,
    pub action: PracticeAction,
}

/// The player says `line` to the NPC on `entity`.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct NpcSay {
    pub entity: Entity,
    pub line: String,
}

/// Sets a declared fact on the graph NPC on `entity` (`DialogueSetFact`).
/// A predicate reading it is re-evaluated by K1, which may cross an edge.
#[derive(Message, Debug, Clone, PartialEq)]
pub struct NpcSetFact {
    pub entity: Entity,
    pub key: String,
    pub value: FactValue,
}

/// Drops the reply in flight. The turn is still billed.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct NpcCancel {
    pub entity: Entity,
}

// ── Status ──

/// Where the plugin's handle is. There is no `Reconnecting`: a stream that
/// is retrying reads `Connecting` in `embed.stream`.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum LingaraPhase {
    #[default]
    NotStarted,
    StartFailed(EmbedError),
    Running,
    Closed(CloseReason),
}

/// Read it every frame. `embed` is the core's own status, refreshed once a
/// frame by `LingaraSystems::Apply`; keep its `cursor` and pass it back as
/// `resume_cursor` to resume the stream with no gap after a restart.
#[derive(Resource, Debug, Clone, PartialEq, Default)]
pub struct LingaraStatus {
    pub phase: LingaraPhase,
    pub embed: Option<EmbedStatus>,
}
