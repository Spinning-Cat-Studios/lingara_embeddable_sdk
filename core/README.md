# lingara-embed

Lingara inside a game: the player-side core that every engine kit wraps.
It talks to Lingara on a thread of its own and gives the engine only plain
data. Each frame the engine drains a queue of typed events; it answers with
plain commands. Nothing crosses as a callback, a future or a generic.

The engine kits (Bevy, Unity, Godot, Unreal, the JVM) are built on this
crate. A Rust game may also use it directly.

## The poll loop

```rust,no_run
use lingara_embed::{Embed, EmbedConfig, EmbedEvent, TokenSourceConfig};

let embed = Embed::start(EmbedConfig {
    token_source: TokenSourceConfig::Http {
        url: "https://my-game.example/lingara/token".into(),
        headers: vec![],
    },
    user_agent_suffix: Some("my-game/1.4".into()),
    ..Default::default()
})?;

// Every frame:
for event in embed.drain(256) {
    match event {
        EmbedEvent::Lingara { event } => println!("{} {}", event.event_type, event.data_json),
        EmbedEvent::Practice { session, snapshot } => println!("session {session}: {:?}", snapshot.phase),
        EmbedEvent::NpcTurn { update, .. } => println!("{update:?}"),
        EmbedEvent::Error { error } => eprintln!("{error}"),
        _ => {}
    }
}
# Ok::<(), lingara_embed::EmbedError>(())
```

No method blocks or awaits. Create **one** `Embed` per game: each owns one
OS thread. `close()` returns at once; `close_and_wait(1000)` also joins the
thread, so a host can unload the library after it. Dropping the handle is
`close()`. The queue is bounded (`queue_capacity`, 1024): a game that stops
polling loses nothing, because the stream stops reading and the server
holds the backlog. 256 events per frame is a good cap.

## Tokens

A game holds only an **embed token** (`lgr_et_…`), minted by your server for
one player and valid for 15 minutes. Anything else is refused locally,
whichever source it came from: a client-credentials token belongs on your
server, never in a game binary.

Three sources:

- **Poll** (the default): the core raises `TokenNeeded { request, reason }`
  ahead of the queue and waits for your answer:

  ```rust,no_run
  # use lingara_embed::{Embed, EmbedConfig, EmbedEvent};
  # let embed = Embed::start(EmbedConfig::default())?;
  # let (token, expires_at) = (String::new(), String::new());
  if let Some(EmbedEvent::TokenNeeded { .. }) = embed.poll_event() {
      // ask your server, then:
      embed.provide_token(token, expires_at)?;
  }
  # Ok::<(), lingara_embed::EmbedError>(())
  ```

  `provide_token_for(token, expires_in_secs)` takes the lifetime from the
  mint's `expires_in`, for a host that holds the whole mint answer.
- **Http**: the core `POST`s `{}` to your URL with your headers (your game
  session's cookie or bearer) and reads `{"token": "lgr_et_…", "expires_at":
  "…"}`. Any other field is ignored, so an endpoint that forwards the whole
  mint answer works too. `set_token_endpoint` re-points it, for a player who
  signs in mid-session. Header values are secrets: no rendering shows them.
- **A Rust trait**: `Embed::start_with_source(config, Arc<dyn EmbedTokenSource>)`.

A token is asked for again at `lifetime − min(60 s, lifetime / 2)`: 840 s for
a 900 s token. A device clock can be wrong by hours, so a lifetime outside
(0 s, 1 h] is taken as 300 s, with a `Log` warning. After a `401` the source
is asked once more (`reason: rejected`) and the call retried once.

**Mint native tokens without `origin`.** A token minted with an origin is
the browser widget's; a native kit never sends the origin header, so such a
token is refused on every call.

**The scopes each feature needs** (chosen at the mint):

| Feature | Scopes |
|---|---|
| The stream | `events:read` |
| `send_context` | `events:write`, plus `lesson_plans:write` with `generate` |
| Practice from a plan id | `lesson_plans:read` |
| Practice from a request | `events:write`, `lesson_plans:write`, `lesson_plans:read`; `events:read` optional |
| Practice from `Create` | `lesson_plans:write` (and `lesson_plans:read`) |
| The practice report | `events:write`, `embed:play` |
| Dialogue | `embed:play` |

A missing scope is the server's `403`, surfaced as `Forbidden`. A game whose
tokens lack `events:read` sets `stream_on_start: false`; otherwise its stream
goes `Down` at every new token.

## Updates

An update notice is for you, the developer, and never reaches the player's
screen: the core draws nothing, and a game that wants its own "please update"
prompt builds it from the event, as its own decision.

Set `EmbedConfig { embed_version: Some("1.1.0".into()), .. }` to the platform
embed version this build was registered against (`MAJOR.MINOR.PATCH`: no `v`,
no leading zeros, at most 20 characters; anything else is refused at `start`
as `Config`). The Http source sends it to your token endpoint, and only there,
as `Lingara-Embed-Version` (`lingara_embed::EMBED_VERSION_HEADER`); Lingara
learns it only from your server's mint. A Poll host or an `EmbedTokenSource`
sends that header itself. A build that sets no `embed_version` hears nothing.

When the mint answers with an `update_available` in the handoff (or you pass
one to `provide_token_with_update`, or set it on `Command::ProvideToken*`),
the first accepted token on the handle yields, in order:

1. `Log { level: Warn, target: "lingara_embed::update", message }`, the line
   `conformance/vectors/update-notice.json` pins, e.g. *lingara: embed version
   1.1.0 is deprecated; the current version is 1.2.0: …*;
2. `UpdateAvailable { latest, deprecated, message }`.

Every later token on the same handle says nothing; a new handle is told again.
A malformed `update_available` is dropped with a `Debug` line, and the token
is accepted either way. `latest` is `None` when no published version serves,
and can be *lower* than your build after a yank, so the line never says
"newer".

## The stream

The stream resumes from its cursor after a drop (`Last-Event-ID`), treats
45 s without a byte (three missed heartbeats) as a drop, and delivers each
event id once. Save `status().cursor` and pass it back as `resume_cursor` to
resume across a restart. `stream_pause()` holds no connection, for a game in
the background. Every event type reaches you as `Lingara { event }` with its
raw `data_json`; the two plan events are also typed in `event.detail`.
`stream_idle_timeout_ms` applies to every stream, NPC turns included: a
short value cuts a slow reply.

## The world

`send_context(WorldContext { scene, … })` tells Lingara where the player
is. Each send spends one of the player's inbound cells (60 an hour, 300 a
day), so send on a scene change, never every frame. The bounds are in
`lingara_embed::limits`.

## Practice

```rust,no_run
# use lingara_embed::{Embed, EmbedConfig, PracticeSource};
# let embed = Embed::start(EmbedConfig::default())?;
let session = embed.practice_start(PracticeSource::Plan { plan_id: "…".into(), report: true })?;
// …the plan arrives as a Practice event; then, in the same frame:
let snapshot = embed.practice_answer(session, "ni hao")?;
# Ok::<(), lingara_embed::EmbedError>(())
```

- **A demo plan must be started with `report: false`.** A guest may read
  and practise demo plans, but Lingara refuses a result on one, and the plan
  carries no flag the core could read.
- A question with `options` is answered by index (`practice_choose`).
  `free_response`, `phrase_translation` and `conversational_response` are
  graded by the learner (`practice_self_grade`) after seeing the model
  answer. Anything else is a typed answer, graded after folding case,
  whitespace and punctuation.
- **One report per session**: exactly one `world.practice_completed`, when
  the last set completes or at `practice_finish`, under one idempotency key.
  Each report spends one inbound cell. **Call `practice_finish` when the game
  quits** mid-session: a game that is killed loses that session's report.

## Dialogue

`dialogue_open` holds an NPC; `dialogue_say` sends one line and streams the
reply as `NpcTurn` updates: `Opened`, `Fragment`, `Notice`, then `Finished`
with the whole reply. The core keeps the last 12 lines and nothing else;
pass `dialogue_snapshot().window` to the next `dialogue_open` to carry a
conversation across a restart. Each turn spends one of the player's NPC
cells (20 an hour, 50 a day) and is billed to you, so **the core never
retries a turn**: say the line again if you want one.

A config may carry the NPC's own fluency: `languages` (1–8 entries, unique
codes, each with a `speaking` and a `comprehension` level of 1–9) and
`pedagogy` (`subtle`, the default, keeps the NPC at or below the learner's
level; `none` lets it speak at its own).

## Dialogue graphs

`dialogue_load` runs a `dialogue.v1` graph (`lingara_embed::dialogue_ir`
holds its types, its checks and the predicate language): a cast of NPCs,
the facts your game tracks, and checkpoints joined by edges. Lingara stays
stateless, so the core holds where the story is.

```rust,no_run
# use lingara_embed::{DialogueSource, Embed, EmbedConfig, FactValue, GraphSession};
# let embed = Embed::start(EmbedConfig::default())?;
let ir_json = std::fs::read_to_string("missing_brother.json").expect("the dialogue");
let session = GraphSession {
    npc: Some("elena".into()), source_lang: "en".into(), target_lang: "es".into(), level: 2,
    scene: None, facts: Default::default(), checkpoint: None, window: vec![],
    frontier: None, progress: None,
};
let dialogue = embed.dialogue_load(DialogueSource::Ir { ir_json }, session)?;
embed.dialogue_set_fact(dialogue, "alarm_raised", FactValue::Boolean(true))?;
embed.dialogue_say(dialogue, "¿Quién es usted?")?;
# Ok::<(), lingara_embed::EmbedError>(())
```

- **Facts and defaults.** A fact reads the game's last `dialogue_set_fact`,
  else its declared `default`, else *unset*, and every comparison over an
  unset fact is false. Declare a `default` and you never meet that rule.
- **Edges.** At each turn the core sends the checkpoint, its goal, and the
  edges whose `predicate` holds and that carry a `when`, **in the order the
  dialogue lists them**: when several match, the first wins. A `predicate`
  never leaves the device, and neither does a fact outside the checkpoint's
  `may_disclose`. An edge with no `when` is crossed by the core alone, as
  soon as its predicate holds and no turn is in flight.
- **Two events.** `CheckpointReached { via }` (`start`, `auto` or `judge`)
  follows the load and every crossing; a judged crossing comes after the
  reply's `Finished`. `DialogueEnded { outcome }` follows an edge to
  `success`, `failure` or `abandoned`, or a `dialogue_close` of a story that
  had not ended; `dialogue_say` and `dialogue_set_fact` are then
  `invalid_state`. A failed or cancelled turn leaves the checkpoint where it
  was, and a `transition_unavailable` notice means the judge could not run.
- **The flag.** Graphs need `enable_npc_dialogue_graphs` on your client.
  While it is off, a graph turn is a non-retryable `invalid_input` error with
  `status: 400`, `code: "invalid_request"` and the detail "`checkpoint` is
  not available to this client"; the dialogue stays as it was.
- **Saving a story.** `dialogue_snapshot().graph` holds the checkpoint and
  the facts you set. Load the same dialogue again with them, the snapshot's
  `npc` and its `window` as the `GraphSession` to carry on where it was;
  `outcome` tells you the story already ended. `dialogue_validate` checks a
  document without opening anything.
- **Writing one in Rust.** `lingara_embed::dialogue_ir::build` writes the
  same document from code (`Dialogue::new(…).npc(…).checkpoint(…).build()`),
  and `to_canonical_json()` is the text `DialogueSource::Ir` takes: see that
  crate's *Writing a dialogue*.

### Loading a dialogue by id

A dialogue a developer saves and activates on the Lingara platform loads
by its store id, with no game update:
`DialogueSource::Stored { dialogue_id }`. The core fetches the **active**
revision with the player's embed token, and the story then runs exactly as
an inline one.

- **A player can read the whole graph.** The token reads any active
  dialogue of your integrator, across every client of the same developer,
  including checkpoints the player has not reached. A beat that must stay
  secret stays out of the IR, as a fact the game sets at runtime.
- **The scope.** Your client must hold `dialogues:read` for the mint to hand
  it down. A server kit's mint with no explicit scopes hands every scope the
  client holds, so you change no code. If you list scopes, add it. Without
  it a load fails `forbidden` (`insufficient_scope`); inline dialogues keep
  working.
- **The load.** `dialogue_load` answers the id at once, in phase `loading`.
  `DialogueLoaded { dialogue_id, rev }` follows, then
  `CheckpointReached { via: start }`. A malformed id (not a UUID) is
  refused at the call. While loading, `dialogue_say` and `dialogue_cancel`
  are `invalid_state`, level and scene apply at once, `dialogue_set_fact` is
  held and checked against the fetched IR, and `dialogue_close` emits
  nothing.
- **Failures.** `DialogueLoadFailed { error }` removes the dialogue, and the
  core never retries. `not_found` covers an unknown id, another developer's,
  and the feature off; `code: "dialogue_not_active"` means nothing is
  activated yet. A `200` without `Lingara-Dialogue-Revision`, or a body the
  IR's checks refuse (`invalid_input`), is a contract fault between Lingara
  and the core, not the player's.
- **Five minutes.** A fetched revision is reused for 300 s with no request,
  then revalidated (`If-None-Match`, a `304` keeps it). So activating a
  revision reaches *new* conversations within five minutes; a running one
  never changes revision, and `DialogueLoaded.rev` says which one it got.
  The cache holds 32 ids per handle.
- **The budget.** Lingara allows 60 loads per player per hour, a `304`
  included, and each id costs at most 12 an hour. Keep three or four stored
  ids in steady rotation per player, and keep one handle for the session:
  the cache is in memory, per handle, so a recreated handle starts cold.
- **Offline means bundling.** Nothing is kept on disk. A game that must
  start a story offline, or needs exact bytes, bundles the IR and loads it
  inline.

### The stance

A `dialogue.v2` NPC may carry a `disposition` (how readily it follows the
player off its goal, how hard it drives toward it), and a checkpoint a
`steer_to` edge. Every v2 turn sends the NPC's `disposition` as written, and
`steer` (that edge's `when`) only while the edge is open. A v1 turn sends
neither, byte for byte as before.

### Procedural dialogues

A `kind: procedural` document has no checkpoints: it draws the box a planner
fills (a premise, what may come up, what may be disclosed, the atoms, and
`termination`). `dialogue_load` takes it like any other, inline or stored,
and the core keeps its **frontier**, the last plan it accepted, which the
same runner and judge walk as a static graph. Lingara keeps nothing between
calls.

- **The first plan.** The load answers its id in `loading` and asks the
  planner (`reason: start`). `DialoguePlanned` then `CheckpointReached
  { via: start }` follow. A `kept` answer, a refusal, a fragment the core's
  own `within_spec` refuses, or no answer within 15 s (`PLAN_WAIT`) all start
  the run on the crate's **seed**, an Open then a Close, so a load never fails
  for the planner's sake. A game that saved a snapshot opens at once.
- **When the core plans.** At start; after a beat crossing (`crossed`); and
  on a beat that is a sketch or leads only to sketches (`exhausted`, which
  wins). At most once per beat, one call at a time: a trigger while one is in
  flight is dropped, and an answer that lands after the run moved is `kept`
  `stale` and followed by one plan from where it is. A plan never moves a
  streaming turn: an answer that lands mid-turn is applied after `done`. On
  `goal_close`, `limit_close` and `limit_farewell` (below), and on any beat once `beats` has
  reached `max_beats`, the core plans nothing.
- **The goal met from anywhere.** A success goal with a `predicate` ends the
  run from any beat once it holds. One with only a `when` is judged: when the
  NPC allows detours (its `disposition` is neither Low-following nor Railroad;
  an NPC with none allows them), every planned beat offers the goal's `when`
  first, as the edge `‹checkpoint›_goal`. A sketch and a Close already on the
  success ending do not. Meeting it moves the run to **`goal_close`**, a Close
  the core adds, where the player can still settle the deal; the run then ends
  on the success ending at the goodbye, at a stall or at the hard stop (below). Nothing
  but closing the dialogue leads elsewhere, so a player who backs out there
  still ends on success: a game that grants something on that ending should
  word the `when` as the finished act ("the customer has paid for a book"), or
  use a `predicate`. A spec whose own ending is named `goal_close` gets no goal
  edges (ADR 22.12.26n).
- **The goodbye at the limit.** When `termination.on_limit` names an ending, a
  run at its limit is not cut off: it winds down on **`limit_close`**, a second
  Close the core adds, where the character answers, settles what is open and
  says it will have to stop soon. The crossing that reaches `max_beats` lands
  there over its own edge, instead of on the planned beat it led to. A run still
  open after turn `max_turns` moves there over `‹checkpoint›_limit`, `via: auto`,
  an edge in no graph. The goal's `when` is offered there first where every
  planned beat offers it, and leads to `goal_close`; a goodbye ends the run on
  `on_limit`. After `min(2, max_turns / 4)` turns with neither, the run moves to
  **`limit_farewell`** over `limit_close_limit`, `via: auto`. There the character
  says goodbye, and the run ends on `on_limit` after that one turn, or on the
  success ending if the goal is met on it. A run with no turns for a wind-down
  (`max_turns` 3 or less) goes straight to `limit_farewell`. A run already on a
  planned Close (not a sketch) or on `goal_close` stays there (ADR 23.12.26d,
  24.12.26b).
- **The most turns a run takes.** `max_turns` is the last ordinary turn. A spec
  whose `on_limit` names an ending gets a grace for the goodbye: the wind-down
  and one more, so a run takes at most `max_turns + 3` turns (`+ 1` under 4
  turns, `+ 2` under 8), each metered. That is the hard stop. With the default
  `on_limit` (`abandoned`), or an ending named `limit_close` or `limit_farewell`,
  there is no goodbye and no grace: the run ends at the limit, and `max_turns` is
  a strict stop.
- **What it costs.** Each plan is one metered `embed:play` unit whatever the
  answer. A run makes at most **`1 + beats`** plan calls, plus one per
  restore, and none once `beats` has reached `termination.max_beats`, so it is
  never more than `1 + max_beats`, plus one per restore: a procedural NPC's
  planning cost is a formula over its spec. A `400`, `403` or the dark
  `enable_npc_dialogue_plans` flag's `404` turns planning off for the run
  (`plans_off`), so a dark planner costs one unit a run; a `422`, `429`,
  `5xx` or network error lets the next trigger ask again. Nothing is retried.
- **No fact value leaves the device in a plan.** The core evaluates each
  topic's `when` and each goal's `predicate` itself and sends only which
  topics are open and which goals hold. A value still travels only on a turn,
  at a checkpoint whose `may_disclose` names it.
- **`DialoguePlanned { outcome, checkpoints, reason }`** says how each plan
  landed: `accepted` with the new expansion's checkpoint ids, or `kept` with
  `stale`, `rejected`, `unavailable`, `timeout` or `unparseable`. The run
  never depends on a game reading it.
- **The beats.** An accepted `DialoguePlanned` also carries `beats`, the
  fragment's beats in order, anchor first: each one's atom, topic, goal,
  ending, angle and exits (`dialogue_ir::procedural::Beat`). Every procedural
  or adaptive `CheckpointReached`, the start reach included, carries `beat`,
  the beat that checkpoint belongs to (`p1_2_again` is `p1_2`'s). `goal_close`,
  `limit_close` and `limit_farewell` are in no plan's `checkpoints` or `beats`;
  the reach of each carries a Close beat of that id, on the success ending for
  the first and on `on_limit` for the others. A kept plan
  carries no `beats` and a static graph's reach no `beat`, so their JSON is
  unchanged. A game can show the plan and the current beat with no state of
  its own (ADR 21.12.26j).
- **Termination.** The core ends the run: an ending edge; the success goal's
  predicate; `max_beats` and `max_turns` (on `on_limit`, default
  `abandoned`); and `stall.turns` turns with no crossing or accepted replan.
  Where `on_limit` names an ending, `max_beats` and turn `max_turns` lead to the
  goodbye and end nothing themselves; the run ends on `on_limit` after its turn
  on `limit_farewell`, or at the hard stop. No stall ends a run on `limit_close`
  or `limit_farewell`. On `goal_close`, `max_beats` does not apply, and the hard
  stop and the stall end the run on the success ending.
- **The trace.** `DialogueEnded.trace` (and, mid-run,
  `dialogue_snapshot().procedural.progress.trace`) is the whole path the
  player took: one entry per beat, with its beat, topic, goal and ending ids,
  the edge that left it, how it was entered, the turns it was entered and
  left at, and which accepted frontier it was entered under. It holds ids and
  counters, never a line of the conversation or a fact value, so it is safe
  to save or send to your own server. It is bounded by `max_beats + 2`
  entries (the last can only be `goal_close` or `limit_farewell`), about 10 KB at
  most, never leaves the device unless you send it, and the planner never reads
  it. Both ways out of a goodbye end on `on_limit`; the trace tells them apart: the
  player left by `limit_close_end`, or the character ended it on
  `limit_farewell`. A static run's `trace` is `None`.
- **Saving and restoring.** `dialogue_snapshot().procedural` holds the
  `frontier` and `progress`. Load the same document with them, the graph's
  `checkpoint` and `facts`, and the `window`: the run resumes there, asks no
  plan unless its beat is exhausted, and keeps its counters, so it never
  reuses a plan id prefix. A snapshot taken mid-plan saves the frontier it
  walks; the lost call is already counted.

### Adaptive dialogues

A `dialogue.v3` document of `kind: adaptive` is a procedural one with an
`adaptive` member: the NPC's **drives** (goals and topics it wants, each with
a weight) and `adapt { threshold, budget }`. The core runs it as a procedural
run and keeps the NPC's model beside the frontier (ADR 18.12.26d).

- **The agenda.** Every plan body carries `agenda`, the unsettled drive ids
  most pressing first, `[]` once every drive is settled.
- **The model steps once per finished turn**: a goal newly met (by its
  predicate, by its Practise beat's done edge, or by the crossing onto
  `goal_close`) settles its drive, and the turn's `topic` (the judge's, held until `done`) raises that drive while the
  others relax toward their weights. A failed or cancelled turn steps nothing.
- **Topics on the turn.** A turn that offers edges carries
  `checkpoint.topics`, the open topics as `{id, about}`, for the judge to name
  one; a turn that offers none carries no topics. A `topic` the turn did not
  send is ignored, with a `warn` log.
- **The topic that answers the beat.** When the judge names a topic and no
  transition, the core crosses the exit that topic answers: an Elicit's done
  exit on its own topic, else the first detour onto it, else an Open's done
  exit, unless that leads to a Close. It is reported as `CheckpointReached`
  with `via: judge`, and an `info` log names the edge and the topic. Any other
  beat stays, and a transition the judge did name is never overruled (ADR
  23.12.26a).
- **The topic on the plan.** A plan body carries `player_topic`, the topic the
  judge named on the last finished turn, so the planner can put a detour onto
  it. It is absent when that turn named none, on the `start` plan, and until
  the first finished turn after a restore: it is not in the snapshot. A failed
  or cancelled turn leaves it as it was (ADR 22.12.26p).
- **The `shift` plan.** When a step moves the agenda by `threshold` positions
  or more, the run asks one `shift` plan from the beat it is on, with the
  frontier, while idle and under `budget` (default `max(1, max_beats / 4)`).
  `exhausted` and `crossed` outrank it, and their plan carries the new agenda
  instead. A shift is exempt from once per beat, is never queued behind a call
  in flight, and is never retried.
- **What it costs.** A run makes at most **`1 + beats + budget`** plan calls,
  plus one per restore. A dark planner (`enable_npc_dialogue_adaptive`'s
  `404`) turns planning off as for a procedural run; the model still steps.
- **`DialogueShifted { agenda, plan }`** fires once per settle point that
  moved the agenda, after any `DialoguePlanned` of that point. `plan` is the
  first that holds of `off` (planning is off, or the run is on `goal_close`,
  `limit_close` or `limit_farewell` or has reached `max_beats`, where nothing is planned), `in_flight`, `carried` (an
  `exhausted` or `crossed` plan carries it), `spent` (a budget of 0 always says
  so) and `asked`. No score or fact value is in it, or in any body.
- **Saving and restoring.** An adaptive run's `progress.adaptive` holds the
  model, the shifts asked and the topics met, as opaque text. Pass it back
  unchanged: an adaptive restore with no `progress` or no `adaptive` text, or
  text that does not match the document (other drives or topics, a settled
  drive with a score, more shifts than the budget), is refused `InvalidInput`,
  as is `adaptive` text on a procedural document. A spent budget stays spent.

### Knowledge

A `dialogue.v3` document may name a knowledge file:
`"knowledge": { "database": "tavern.sqlite", "max_entries": 4, "order": "rank" }`.
The file is a SQLite database holding `knowledge.v1`'s four tables (the
template is `lingara-dialogue-ir`'s `knowledge/knowledge.v1.sqlite`); it says
which NPC knows which value of each declared `string` fact.

- **The feature.** The reader is the `knowledge` feature, off by default
  here: it compiles a bundled SQLite. The prebuilt libraries (Unity, Godot,
  the JVM kits) carry it; a Bevy game turns on `bevy_lingara/knowledge`.
- **The directory.** Set `EmbedConfig::knowledge_dir` to an absolute path of
  a directory the process can read; the file is `<dir>/<database>`. A relative
  or empty path is refused `Config`. The core never creates, writes or locks
  anything there: the file is opened read-only and immutable, so it opens in
  a read-only directory or an app bundle.
- **Once per load.** The file is read, checked and closed when the dialogue
  loads (a stored one on the I/O thread, an inline one on the caller's
  thread), never during a turn. A restore is a load and reads it again; an
  edit to the file shows at the next load. At most 4,096 rows per table for
  one dialogue (`limits::KNOWLEDGE_ROWS_MAX`); past that the file is
  `invalid`, never truncated.
- **The value rule.** Each turn, for each key of the checkpoint's
  `may_disclose`: a value the game set is sent; else the body of the entry the
  NPC knows for it (lowest `rank` first, at most `max_entries` keys a turn,
  filled by `rank` or in `may_disclose` order); else nothing for a key the file
  has an entry for, because this NPC does not know it; else its `default`. So
  adding a file can make an NPC say less. Filled values never reach a
  predicate, a plan body or a snapshot.
- **The event.** Every load of a dialogue with `knowledge` emits one
  `EmbedEvent::DialogueKnowledge { database, outcome, skipped, detail }`
  before its first `CheckpointReached`: `loaded` (with how many bad rows were
  `skipped`; the first eight are `warn` log lines), `no_directory`, `missing`,
  `invalid` (`detail` says why) or `unsupported` (a directory, but no reader
  in this build). Anything but `loaded` runs the dialogue exactly as one
  without the member: a file never stops a player.
- **WAL files.** A database left in WAL mode is read as of its main file,
  without the uncheckpointed `-wal`. Before shipping, run
  `PRAGMA wal_checkpoint(TRUNCATE)` or keep `journal_mode=DELETE`.

## Errors

Every failure is an `EmbedError` with one closed `ErrorKind` and a
`retryable` flag that depends on the kind alone. `message` is English, for
logs. Diagnostics go through the `log` facade (no logger is installed) and,
at or above `log_level`, as `Log` events for an engine with no Rust logger.

Every public method validates its input and returns an error rather than
panicking; a panic on the I/O thread closes the handle with
`Closed { reason: internal }`. Under `panic = "abort"` nothing can be caught.

## Platforms

Windows x64, macOS (arm64 and x86_64), Linux x64 (glibc 2.28), Android arm64
(API 23) and iOS arm64 (13.0). TLS is `rustls` with bundled roots on every
target; the `native-tls` feature is for desktop games that want the OS
store. No wasm32: in a browser, use the widget. MSRV: Rust 1.87.

Features: `rustls` (default), `native-tls`, `schema` (derives
`schemars::JsonSchema` on every public type, for a binding's message schema),
`server` (below; adds no dependency, and a game never needs it).

## Server feature

Your game's or site's server vouches for each player. `--features server`
adds `lingara_embed::server`, four jobs over the `lingara` client you
already hold:

```rust,ignore
use std::sync::Arc;
use lingara_embed::server::*;

// Lost on restart and not shared between instances: implement
// PlayerDirectory over your own database in production.
let players = Arc::new(MemoryPlayerDirectory::new());
let embed = EmbedServer::new(client).with_directory(players.clone());

// Your token route (rate-limit it per session): mint, then hand off. The
// build's declared version rides the Lingara-Embed-Version header.
let embed_version = embed_version_from(&request_headers);
let minted = embed.mint_token(&player_ref, MintOptions { embed_version, ..MintOptions::default() }).await?;
let body = token_handoff(&minted); // {"token":"lgr_et_…","expires_at":"…"[,"update_available":{…}]}

// Your webhook route, on the raw body: 204, 401, 400 or 500.
let router = PlayerRouter::new(lingara::events::Webhook::with_secrets(secrets)?, players);
let status = router.handle(&raw_body, &headers, |routed| async move { Ok(()) }).await;

// Your account-deletion path.
embed.delete_player(&player_ref).await?;
```

- **`mint_token`** makes one `POST` per call: there is no cache, so a token
  `delete_player` revoked is never handed out again. It remembers the
  player's `subject` in your directory after a success only. Pass
  `MintOptions { origin }` for a web page; a game's server mints without one.
- **`embed_version_from`** reads the `Lingara-Embed-Version` header a player
  kit sends to your token route, trimmed; a missing or blank header is `None`,
  so the mint sends no `embed_version`. The kit does not validate it: Lingara
  does, and refuses a mint with one of three **developer** conditions, which
  your route turns into its own error (the player kit then sees
  `TokenUnavailable`, as for any failed fetch):
  - `409 embed_version_withdrawn`: a new player on a build you withdrew.
    Players who already minted on it keep minting.
  - `400 embed_version_unknown`: a well-formed version that is not one of
    this embed's published versions.
  - `400 invalid_request_body`: an `embed_version` that fails the grammar
    (`MAJOR.MINOR.PATCH`). The library's request model refuses one longer
    than 20 characters before sending, as `ServerError::Request`.
- **`token_handoff`** is `{"token","expires_at"}`, the body every player
  kit's token source and the widget's `tokenProvider` read, plus
  `update_available` (`{latest, deprecated, message}`) when the mint answered
  one, which the player kit surfaces as its update notice.
- **`PlayerDirectory`** is the one thing a kit cannot derive: Lingara's
  `subject` is pairwise. Keep a table of `player_ref` and `subject`, unique
  on `subject` (a player who links an account owns a second one).
- **`PlayerRouter::handle`** verifies first, so a forged event never reaches
  your directory. Lingara redelivers every non-`2xx`: deduplicate on the
  event id, and enqueue slow work, since delivery expects a `2xx` within 10 s.
- **`widget_snippet`** renders `<lingara-embed>` and its two module scripts.
  Pass your page's CSP `nonce` if its `script-src` allows no inline script.
  The token provider uses `credentials: "same-origin"`, so a token endpoint
  on another origin gets no cookies and must authenticate some other way.

The whole examples, on axum, are `snippets/server/rust/` in this repository.
