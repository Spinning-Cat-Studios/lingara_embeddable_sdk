# Changelog

## v0.3.0-alpha.12 — 2026-12-24


Generated from Lingara API 2026-12-saved-koi (development) at spec backend@ac9d5a5a9eacaffd38168ac53876b4a165f272f0.

### Added

### Changed

- **Behaviour change:** a procedural or adaptive run at its limit now winds down before it closes, and **a run whose `termination.on_limit` names an ending may take up to 3 turns more than `max_turns`**, each metered as any turn. `max_turns` is now the last ordinary turn. On `limit_close` the character says it will have to stop soon, for up to `min(2, max_turns / 4)` turns: a goodbye there ends the run on `on_limit`, and the success goal can still be met. If neither happens the run moves to a new checkpoint, `limit_farewell`, where the character says goodbye, and ends on `on_limit` after that one turn. A game can now see `CheckpointReached` for `limit_farewell`, a checkpoint no plan listed. No stall ends a run on either beat. For a strict stop at `max_turns`, leave `on_limit` at its default (`abandoned`). An older core refuses a snapshot saved on `limit_farewell` (ADR 24.12.26b).

### Fixed

### Removed

## v0.3.0-alpha.11 — 2026-12-23


Generated from Lingara API 2026-12-saved-koi (development) at spec backend@ac9d5a5a9eacaffd38168ac53876b4a165f272f0.

### Added

### Changed

- A pre-release of `Lingara.Embed` or `Lingara.Embed.Server` may become installable from NuGet some hours after its GitHub Release, while NuGet validates it. A stable release still waits until both install (ADR 23.12.26c).
- **Behaviour change:** a procedural or adaptive run whose `termination.on_limit` names an ending is no longer cut off at its limit. The crossing that reaches `max_beats`, or the end of turn `max_turns - 1`, moves it to a goodbye beat, `limit_close`, where the player can still answer and meet the success goal; the run then ends on `on_limit`. `max_turns` is still the most turns a run takes, and no plan is asked there. A game can now see `CheckpointReached` for `limit_close`, a checkpoint no plan listed. A spec with the default `on_limit` (`abandoned`) ends at its limit as before (ADR 23.12.26d).

### Fixed

### Removed

## v0.3.0-alpha.10 — 2026-12-23


Generated from Lingara API 2026-12-saved-koi (development) at spec backend@ac9d5a5a9eacaffd38168ac53876b4a165f272f0.

### Added

### Changed

- An adaptive run moves on when the turn judge names the topic of the beat it is on, or one the beat has a detour onto, but no transition. It also leaves its opening on any topic, unless the opening leads to a Close. The crossing is a `checkpoint_reached` with `via: judge`, as before (ADR 23.12.26a).

### Fixed

### Removed

## v0.3.0-alpha.9 — 2026-12-22


Generated from Lingara API 2026-12-saved-koi (development) at spec backend@ac9d5a5a9eacaffd38168ac53876b4a165f272f0.

### Added

### Changed

- **Procedural and adaptive dialogues: a judged success goal can be met from any planned beat.** When `termination.success` names a goal with a `when` and no `predicate`, and the NPC allows detours (it is neither Low-following nor Railroad), every planned beat now offers that `when` to the judge first, not only a Practise beat aimed at it. Meeting it moves the run to a new checkpoint, `goal_close`, which ends on the success ending at the goodbye, at a stall or at `max_turns`. **This changes how existing games of that shape play:** a loosely worded goal ("the customer agrees to buy") can close the story early, and a player who backs out on `goal_close` still ends on success. Word the `when` as the finished act ("the customer has paid"), or use a `predicate`. A snapshot saved on `goal_close` does not load in an older core.
- **Adaptive dialogues: a plan request names the topic the player last spoke about.** When the judge named a topic on the last finished turn, the next plan carries it as `player_topic`, so the planner can offer a detour onto it. Nothing changes in a kit's API, events or snapshots, and a procedural run's request is as it was.
- **The kits now depend on the `lingara` library from `0.3.0-alpha.5`**, the first release that can send `player_topic`. The server kits move to it too.

### Fixed

### Removed

## v0.3.0-alpha.8 — 2026-12-22


Generated from Lingara API 2026-12-festive-robin (development) at spec backend@911796dfd667d6f5f5e944c4e0388a3c9895131d.

### Added

- `DialoguePlanned` carries `beats`, an accepted plan's beats in fragment order, and `CheckpointReached` carries `beat`, the beat a procedural or adaptive run is on, in the core, its JSON schema and `bevy_lingara`'s Messages. Both are absent on a kept plan and a static graph, whose events are unchanged (ADR 21.12.26j).
- Godot: two companion signals, `dialogue_beats(dialogue, beats)` just before an accepted `dialogue_planned` and `beat_reached(dialogue, beat)` just before a procedural `checkpoint_reached`, each beat a Dictionary keyed by the IR's member names. No existing signal's arguments change (ADR 21.12.26k).
- Kotlin and Java: `PlannedBeat` and `PlannedExit`, with `EmbedEvent.DialoguePlanned.beats` (empty when absent) and `EmbedEvent.CheckpointReached.beat` (null when absent) (ADR 21.12.26k).
- .NET (Unity and Godot C#): `PlannedBeat` and `PlannedExit`, with `EmbedEvent.DialoguePlanned.Beats` and `EmbedEvent.CheckpointReached.Beat` (ADR 21.12.26k).
- Unreal: `FLingaraGraphStep` decodes `Beats`, `Beat` and `bHasBeat`; no Blueprint delegate carries them yet (ADR 21.12.26k).
- The Unity, Godot C# and Kotlin snippets log the beat a procedural reach is on (ADR 21.12.26k).

### Changed

- **Breaking** — Java: constructing `EmbedEvent.DialoguePlanned` or `EmbedEvent.CheckpointReached` positionally now takes the trailing `beats` (a `List`) or `beat` (nullable) argument; code that only receives the events is unaffected, and Kotlin callers keep compiling through the defaulted parameters (ADR 21.12.26k).

### Fixed

### Removed

## v0.3.0-alpha.7 — 2026-12-19


Generated from Lingara API 2026-12-festive-robin (development) at spec backend@911796dfd667d6f5f5e944c4e0388a3c9895131d.

### Added

- The knowledge reader (ADR 18.12.26h): a `dialogue.v3` document's `knowledge` file is read once per load, checked with `lingara-dialogue-ir`'s validator, and fills each turn's `may_disclose` keys from what the bound NPC knows. The core's `knowledge` feature (off by default) compiles a bundled SQLite.
- `EmbedConfig.knowledge_dir`: the absolute directory a dialogue's file is read from. Mirrored as `EmbedOptions.KnowledgeDirectory` (C#, Unity's `knowledgeFolder` and `knowledgeFiles`), the UniFFI record's `knowledgeDir` and `LingaraEmbedJava.Builder.knowledgeDir(Path)`, Godot's `knowledge_dir` property, and Bevy's `LingaraConfig::knowledge_dir`.
- `EmbedEvent::DialogueKnowledge { dialogue, database, outcome, skipped, detail }` and `KnowledgeOutcome` (`loaded`, `no_directory`, `missing`, `invalid`, `unsupported`), in every binding: a C# event, a Java visitor method (a new abstract method on `EmbedEventVisitor`), the Godot `dialogue_knowledge` signal, Unreal's decoder and a Bevy Message on the NPC's entity.
- `LingaraKnowledge.install(Context, String)` in `natives-android`: copies a game's `*.sqlite` assets to app storage and answers the directory.
- EK16: a dialogue with `knowledge` and no directory runs as today and says `no_directory` once.
- Adaptive dialogues in the core (ADR 18.12.26d): a `dialogue.v3` document of `kind: adaptive` loads inline or stored and runs as a procedural run whose NPC keeps a model of its drives. Every plan body carries `agenda`; a turn that offers edges carries `checkpoint.topics`, and the judge's `topic` frame steps the model; an agenda that moves past `adapt.threshold` asks a `shift` plan, at most `adapt.budget` a run, so a run makes at most `1 + beats + budget` plan calls.
- `EmbedEvent::DialogueShifted { dialogue, agenda, plan }` and `ShiftPlan` (`off`, `in_flight`, `carried`, `spent`, `asked`), in every binding: a C# event, a Java visitor method (a new abstract method on `EmbedEventVisitor`), the UniFFI enum variant, the Godot `dialogue_shifted` signal, Unreal's decoder and a Bevy Message on the NPC's entity.
- `ProceduralProgress.adaptive`: an adaptive run's model, shifts and met topics as opaque text, saved in the snapshot and required on its restore. Mirrored as the UniFFI record's `adaptive` and C#'s `ProceduralProgress.Adaptive`.
- EK15: an adaptive run's agenda, topics and `shift` plans, and `dialogue_shifted`'s five words.
- The adaptive builders (ADR 18.12.26e): `dialogue_ir::build::Adaptive` with `Drive` and `Adapt` (Rust, and Bevy through it), `AdaptiveBuilder` with `Drive` (C#, for Unity and Godot C#) and the `adaptiveDialogue { drives { … }; adapt(…) }` DSL (Kotlin, and Java through `AdaptiveDialogues`). Each wraps its kit's procedural builder, writes `dialogue.v3`, `kind: adaptive`, and is held to the shared golden vectors and `adaptive-builder-refusals.json`. `NpcDialogue::adaptive` opens one on a Bevy entity, and `canonicalDialogue` canonicalises the third kind.
- Per kit: Unity (dotnet), Godot (GDExtension and C#), the JVM kits on desktop and Android, and Bevy (opt-in `knowledge` feature) read the file. Unreal's library carries the reader but its plugin has no setting yet, so its dialogues report `no_directory`. The web widget does not read knowledge. `tools/knowledge-size/measure.sh` measures what the reader adds to each prebuilt library; the figures are not yet in the kit READMEs.

### Changed

- The library floor is `lingara` 0.3.0-alpha.3 in every server kit, the clients release that carries the adaptive wire (`agenda`, `checkpoint.topics`, the `topic` turn event).
- The kits are built and linted on one pinned Rust, 1.98.1, locally and in CI, in place of the day's stable (ADR 18.12.26m). The MSRV checks still run at 1.87.

### Fixed

### Removed

## v0.3.0-alpha.6 — 2026-12-18


Generated from Lingara API 2026-11-current-crayfish (development) at spec backend@4192b74c530c31d917c48f3950359ec9af151f4b.

### Added

### Changed

### Fixed

- The `0.3.0-alpha.5` release CI failed on two lints and published nothing. This release carries the same changes, plus the two fixes below. Its notes are in `v0.3.0-alpha.5.md`.
- `lingara-dialogue-ir`: the adaptive agenda now sorts with `sort_by_key(Reverse(score))`, which clippy's `unnecessary_sort_by` lint (Rust 1.98 and later) requires. It is still a stable sort, so ties keep their declaration order.
- `godot/demo/tests/ek_match.gd`: `contains` hands its object and array branches to two helpers, so it passes gdlint 4.8's `max-returns` rule. Matching is unchanged.

### Removed

## v0.3.0-alpha.5 — 2026-12-18


Generated from Lingara API 2026-11-current-crayfish (development) at spec backend@4192b74c530c31d917c48f3950359ec9af151f4b.

### Added

- `lingara-dialogue-ir`: a third dialogue kind, `adaptive`, read only as `dialogue.v3`. It is a procedural document with a top-level `adaptive` block of weighted drives and `adapt` bounds. `load_adaptive`, `adaptive_from_value` and `validate_adaptive` read, check and write it. `load_document` refuses it by name, and `Document` is unchanged.
- `lingara-dialogue-ir`: the `adaptive` module holds `NpcModel`, `Observation`, `goal_crossed`, `turn_observations` and a pure integer `step`, which advances the model by one observation and reports the agenda's `Shift`. The new limits are `MAX_DRIVES`, `MAX_AGENDA`, `MAX_SHIFT_BUDGET` and `SCORE_SCALE`.
- Conformance vectors `ferryman.adaptive.json`, `ferryman.adaptive.canonical.json`, `adaptive-steps.json` and `adaptive-crossings.json`.
- `lingara-dialogue-ir`: static and procedural documents read as `dialogue.v3`, which adds an optional top-level `knowledge` member (`database`, `max_entries`, `order`) naming a `knowledge.v1` database. A writer emits `dialogue.v3` exactly when a document has the member (or is adaptive); every v1 and v2 document is written to the same bytes as before, and no rule word is added.
- `knowledge.v1`: the schema of that database (`dialogue-ir/knowledge/knowledge.v1.sql`) and a committed template built from it. `lingara-dialogue-ir`'s pure `knowledge` module checks a file's tables (`check_tables`), skips and reports bad rows (`check_rows`) and fixes which entries a turn gets (`select`); the crate links no SQLite.
- Builders: `knowledge(…)` on the Rust static and procedural builders (with `knowledge_order`), the C# `DialogueBuilder` and `ProceduralBuilder`, GDScript's `LingaraDialogue` and the Kotlin procedural DSL. Conformance vectors `gate-keeper.v3.canonical.json` and `ferryman.knowledge.canonical.json`.
- The `knowledge` member is read by no kit in this release: a dialogue that sets it loads, and its NPCs behave as if it were absent, until the core's reader ships.

### Changed

### Fixed

### Removed

## v0.3.0-alpha.4 — 2026-12-02


Generated from Lingara API 2026-11-current-crayfish (development) at spec backend@4192b74c530c31d917c48f3950359ec9af151f4b.

### Added

- `lingara-dialogue-ir`: the `floor` module (ADR 2.12.26k). Multi-party turn-taking as pure functions: each participant `bid`s from its own `view_for` the floor, `arbitrate` picks one speaker or none, and `record`, `join` and `leave` advance the table. `limits::MAX_SEATS` (8) bounds it, and `conformance/vectors/dialogue/floor-turns.json` pins a replayed conversation.

### Changed

- `spec/`: re-vendored from Backend (ADR 6.11.26b). `dialogue.v2.schema.json` now publishes a checkpoint's optional `label` (1 to 80 characters, display text only), which `lingara-dialogue-ir` has accepted since `0.3.0-alpha.3`.

### Fixed

- `conformance/vectors/dialogue/labelled-checkpoint.v2.canonical.json` no longer ends in a newline, so it matches every other canonical vector byte for byte (ADR 6.11.26b). The bytes the crate writes are unchanged.

### Removed

## v0.3.0-alpha.3 — 2026-11-06


Generated from Lingara API 2026-11-current-crayfish (development) at spec backend@eace1b3bb63d501ecc2f338770860fbf4db8b747.

### Added

- `lingara-dialogue-ir`: an optional `label` on a `dialogue.v2` checkpoint (ADR 6.11.26b), display text only — 1 to 80 characters, one line, never referenced by an edge, `start` or `steer_to`. `Checkpoint.label: Option<String>`; any labelled checkpoint makes the document write as `dialogue.v2`. A `dialogue.v1` checkpoint with `label` is still `unknown_member`. Pinned by the new vector `conformance/vectors/dialogue/labelled-checkpoint.v2.canonical.json`.

### Changed

### Fixed

### Removed

## v0.3.0-alpha.2 — 2026-11-06


Generated from Lingara API 2026-11-current-crayfish (development) at spec backend@eace1b3bb63d501ecc2f338770860fbf4db8b747.

### Added

- `lingara-dialogue-ir`: `procedural::TUTOR_WORDING`, the Pro tutor's `AtomWording` beside `GAME_WORDING` (Backend ADR 3.11.26r §5). Only the words differ: Warm-up, Check, Teach, Practise and Recap expand to the same ids, edges and disclosures as the game's atoms, so the server's `within_spec` / `expand_with` and the client's expansion read one constant.

### Changed

### Fixed

### Removed

## v0.3.0-alpha.1 — 2026-11-04


Generated from Lingara API 2026-10-dauntless-hoopoe (development) at spec backend@897aae2fcf74cebd19aa9ccf9dd116bc2c3a043f.

### Added

- `bevy_lingara`: `NpcDialogue::stored(dialogue_id, npc_id, target_lang, level)` loads a dialogue saved on Lingara by its store id, with `with_display_name` for the name shown before it loads; the core's `DialogueLoaded` and `DialogueLoadFailed` now reach the entity as typed Messages (a failed load is retried on the next `LingaraConnect`) (ADR 3.11.26f §5)

- `lingara-dialogue-ir`: `dialogue.v2` (ADR 3.11.26g). Named `endings` (1–8, one namespace with the checkpoints and `abandoned`); an NPC's steering stance, `disposition { suggestibility, initiative }`, read as bands by `disposition::Stance`, and `steer_to` on a checkpoint; and the procedural kind, a `ProceduralSpec` the planner fills with five atoms, a `PlanFragment`, a deterministic `procedural::expand` into an ordinary static graph, and `procedural::within_spec` / `within_spec_restored`. `load_document` reads either kind into a `Document`; `validate_with(&Document, Strictness)` refuses on save what a load warns. `version::write_schema` is the one write rule: a document v1 can say is still written as `dialogue.v1`, byte-identical
- Every kit: a story's outcome is the ending's id, so a graph ends in the story's own words (`DialogueEnded { outcome: "fled" }`); `ABANDONED` / `is_abandoned` (Rust), `DialogueOutcome.Abandoned` (C#) and `"abandoned"` everywhere else name the one built-in ending. The Rust, C# and GDScript builders gain `ending(id, label)` (ADR 3.11.26g §11)

### Changed

- **Breaking** — every kit: the outcome type is now a string, the ending's id, not a closed `success` / `failure` / `abandoned` enum. `EmbedEvent::DialogueEnded.outcome` and `GraphSnapshot.outcome` (Rust, the C ABI's message schema, the JVM kit's UniFFI record), Bevy's `DialogueEnded.outcome` (no longer `Copy`), C#'s `DialogueEnded.Outcome` and `GraphSnapshot.Outcome`, and Unreal's decoded `Outcome` all carry the id. A caller that matched on the enum compares the string instead; a saved snapshot still reads (ADR 3.11.26g §11.3)
- **Breaking** — `lingara-dialogue-ir`: `IrError` gains `rule: Rule` and `Warning` gains `code: WarningCode`, the words Backend publishes, so a refusal maps to its wire rule; `NpcProfile`, `Checkpoint` and `DialogueIr` gain the v2 members. The crate now warns `outcome_unreachable` ("no ending reachable") for a graph no path ends, as Backend already did
- The core refuses a procedural dialogue on `dialogue_load` with `invalid_input` "this kit cannot run procedural dialogues yet: upgrade lingara-embed", and logs once at `info` that a static v2 graph's stance loads but is not sent yet (ADR 3.11.26g §9)

### Fixed

### Removed

## v0.2.0-alpha.7 — 2026-11-01


Generated from Lingara API 2026-10-dauntless-hoopoe (development) at spec backend@897aae2fcf74cebd19aa9ccf9dd116bc2c3a043f.

### Added

- Every server kit takes the player build's declared version: an `embed_version` mint option (each language's casing) and an `embedVersionFrom(headers)` helper that reads the `Lingara-Embed-Version` header case-insensitively, trimmed, and returns nothing for a missing or blank one (ADR 31.10.26f).
- `tokenHandoff` forwards Lingara's update notice as a third key, `update_available` (`{latest, deprecated, message}`, `null`s kept), when the mint answered one. Without it the body is byte-identical to before; an integrator who parses the handoff strictly must now accept the third key (ADR 31.10.26f).
- Conformance: ES8 (the declared version), a second ES6 case, and three `token-handoff.json` vectors carrying `update_available`.

### Changed

- The library floor rises to `lingara` 0.2.0-alpha.7, the first release whose mint takes `embed_version` and whose `MintedToken` exposes `update_available` (ADR 31.10.26f).

### Fixed

### Removed

## v0.2.0-alpha.6 — 2026-10-31


Generated from Lingara API 2026-10-dauntless-hoopoe (development) at spec backend@897aae2fcf74cebd19aa9ccf9dd116bc2c3a043f.

### Added

- `embed_version` in every player kit's config (`EmbedConfig.embed_version`, `EmbedOptions.EmbedVersion`, Bevy's `.embed_version()`, Godot's `embed_version` property, Unreal's `EmbedVersion` setting, Java's `.embedVersion()`): the core's Http source sends it to your token endpoint as `Lingara-Embed-Version`, never to Lingara. A malformed value is refused at `start` as `Config` (ADR 30.10.26p).
- The player side reads the handoff's optional `update_available` and says it once per handle: one `Warn` log line (`lingara_embed::update`) and one `UpdateAvailable` event, in every binding's idiom (`LingaraUpdateAvailable`, the `update_available` signal, `EmbedEvent.UpdateAvailable`, `OnUpdateAvailable`, `EmbedEventVisitor.updateAvailable`, the widget's `lingara:update-available`). A malformed notice is dropped; the token is accepted either way. Never drawn for a player.
- `provide_token_with_update` and the `update_available` field on `ProvideToken` / `ProvideTokenFor`, for hosts that fetch the handoff themselves.
- EK13 and `conformance/vectors/update-notice.json`.

### Changed

- **Rust source break:** `IssuedToken` and `Command::ProvideToken` / `ProvideTokenFor` gain `update_available`; a struct literal adds `update_available: None`. The JSON wire is additive. `EmbedEventVisitor` (Java) gains `updateAvailable`.

### Fixed

### Removed

## v0.2.0-alpha.5 — 2026-10-30


Generated from Lingara API 2026-10-expensive-sauger (development) at spec backend@76f880270d80e3a46ad92e74b492a5bbcc5dd9c9.

### Added

### Changed

### Fixed

- Rust: the core's own tests pass again when run from the published crate, and when the whole workspace is tested at once. A test of a stored dialogue read its example from outside the crate, so it could not compile from the packaged `.crate`, and a test of a graph turn checked the order of the keys in its `facts` object, which JSON does not fix. Neither change touches the shipped libraries.

### Removed

## v0.2.0-alpha.4 — 2026-10-30


Generated from Lingara API 2026-10-expensive-sauger (development) at spec backend@76f880270d80e3a46ad92e74b492a5bbcc5dd9c9.

### Added

### Changed

### Fixed

- The core builds from source again. `v0.2.0-alpha.2` and `v0.2.0-alpha.3` shipped without two of `lingara-dialogue-ir`'s source files (the `build` module's `fact` and `parts`), so the crate and every kit built on it failed to compile with `file not found for module`. The files now ship. `lingara_dialogue_ir::build` keeps its name and contents, and no behaviour changes.

### Removed

## v0.2.0-alpha.3 — 2026-10-30


Generated from Lingara API 2026-10-expensive-sauger (development) at spec backend@76f880270d80e3a46ad92e74b492a5bbcc5dd9c9.

### Added

### Changed

### Fixed

- The core builds again from source. `v0.2.0-alpha.2` left out two of `lingara-dialogue-ir`'s source files (`src/build/fact.rs` and `src/build/parts.rs`), which a repository-wide ignore of `build/` directories had hidden, so the crate and every kit built on it failed to compile with `file not found for module`. The files are back, and the ignore now leaves that directory alone. No behaviour changes.

### Removed

## v0.2.0-alpha.2 — 2026-10-30


Generated from Lingara API 2026-10-expensive-sauger (development) at spec backend@76f880270d80e3a46ad92e74b492a5bbcc5dd9c9.

### Added

- Dialogue graphs: every kit can run a `dialogue.v1` story. `dialogue_load` opens a run of a graph (its IR as text), `dialogue_set_fact` sets the facts its predicates read, and `dialogue_validate` checks a document without opening anything. A turn sends the current checkpoint, the edges whose predicates hold (in the order the dialogue lists them) and only the facts the checkpoint may disclose; an edge with no `when` is crossed with no turn. Two new events, `checkpoint_reached` and `dialogue_ended`, say where the story went, and a dialogue's snapshot carries its `graph` so a game can save and restore it. Graphs need `enable_npc_dialogue_graphs` on the client. Rust re-exports the IR crate as `lingara_embed::dialogue_ir`; C#, Godot, Kotlin, Java and Unreal gain the three commands and two events (the idiomatic builders follow).
- Loading a dialogue by id: `dialogue_load` takes `{ type: stored, dialogue_id }`, the store id of a dialogue saved and activated on the Lingara platform. The core fetches the active revision with the player's embed token (which needs `dialogues:read`), caches it per handle for five minutes, and then runs it as an inline graph, so an activated revision reaches new conversations without a game update. The dialogue answers in a new phase, `loading`, until `dialogue_loaded` (with the revision) or `dialogue_load_failed` arrives. C#, Godot, Kotlin, Java, Unreal and Bevy see the new source and the two events.
- NPC fluency: a dialogue's config may carry the NPC's `languages` (each with a speaking and a comprehension level, 1–9) and a `pedagogy` (`subtle` or `none`).

### Changed

- Every kit now needs the `lingara` library at `0.2.0-alpha.6` or later, the release that carries the graph turn and its `transition` frame. In Java, `new DialogueConfig(…)` takes the two new fields (`List.of(), null` for none); Kotlin defaults them.

### Fixed

### Removed

## v0.2.0-alpha.1 — 2026-10-29


Generated from Lingara API 2026-10-expensive-sauger (development) at spec backend@6b556aa7c240143e192e5570f29c1151c4196afd.

### Added

### Changed

### Fixed

- C and C++: the release check on each `lingara-embed-ffi` zip no longer fails a complete zip at random, with a wrong `no LICENSE` (or another file it had found) and a `printf: write error: Broken pipe`. The core's test of an NPC turn's request now checks only the fields the core sets, so it keeps passing when a newer `lingara` adds a defaulted field such as `pedagogy`. Neither change touches the shipped libraries.

### Removed

## v0.1.0-alpha.9 — 2026-10-29


Generated from Lingara API 2026-10-expensive-sauger (development) at spec backend@6b556aa7c240143e192e5570f29c1151c4196afd.

### Added

- `lingara-dialogue-ir`, a new crate on crates.io: the `dialogue.v1` dialogue graph format's Rust types, its load-time checks (each refusal naming its JSON path), and the fact-predicate language an edge's `predicate` is written in, with its grammar shipped as `predicate.ebnf`. It depends only on `serde` and `serde_json`, so a server can validate a dialogue with the same parser the game runs (ADR 28.10.26f, Phase A).

### Changed

### Fixed

### Removed

## v0.1.0-alpha.8 — 2026-10-13


Generated from Lingara API 2026-10-virile-dragon (development) at spec backend@df3362ff852184f65973a1b7bbf159b696125755.

### Added

### Changed

### Fixed

- C and C++: the Linux and Android `liblingara_embed.so` now carries a `DT_SONAME`, so a consumer records the bare `liblingara_embed.so` and finds it through its RUNPATH. Without one, a vcpkg manifest-mode build linked a build-tree-relative path, and the binary failed to load from any other working directory.

### Removed

## v0.1.0-alpha.7 — 2026-10-13


Generated from Lingara API 2026-10-virile-dragon (development) at spec backend@df3362ff852184f65973a1b7bbf159b696125755.

### Added

- C and C++: each release carries a vcpkg overlay port (`lingara-embed-vcpkg-port-<version>.zip`) and a Conan 2 recipe (`lingara-embed-conan-recipe-<version>.zip`) over the prebuilt libraries, and every `lingara-embed-ffi` zip is now a CMake package: `find_package(lingara-embed)` gives `lingara::embed` (C) and `lingara::embed_cpp` (C++17). The ffi zip's files moved under `include/`, `lib/`, `bin/` and `share/lingara-embed/`, beside a `LICENSE`.

### Changed

### Fixed

### Removed

## v0.1.0-alpha.6 — 2026-10-13


Generated from Lingara API 2026-10-virile-dragon (development) at spec backend@df3362ff852184f65973a1b7bbf159b696125755.

### Fixed

- The repository now ships its `.gitattributes`, so a Windows checkout gets LF line endings and the C header and JSON schema freshness tests pass there; under v0.1.0-alpha.5 they reported `include/lingara_embed.h` and `schema/messages.schema.json` as stale on Windows. The packages themselves are unchanged.

## v0.1.0-alpha.5 — 2026-10-13


Generated from Lingara API 2026-10-virile-dragon (development) at spec backend@df3362ff852184f65973a1b7bbf159b696125755.

### Fixed

- The first release to reach the registries. v0.1.0-alpha.1 through v0.1.0-alpha.4 stopped in their release builds and were never published (alpha.4's Bevy leg ran out of disk); this version carries the same fifteen packages, changed only in their version.

## v0.1.0-alpha.4 — 2026-10-13


Generated from Lingara API 2026-10-virile-dragon (development) at spec backend@df3362ff852184f65973a1b7bbf159b696125755.

### Fixed

- The first release to reach the registries. v0.1.0-alpha.1, v0.1.0-alpha.2 and v0.1.0-alpha.3 stopped in their release builds and were never published; this version carries the same fifteen packages, changed only in their version.

## v0.1.0-alpha.3 — 2026-10-13


Generated from Lingara API 2026-10-virile-dragon (development) at spec backend@df3362ff852184f65973a1b7bbf159b696125755.

### Fixed

- Never published: like v0.1.0-alpha.1 and v0.1.0-alpha.2, its release build stopped before the registries. It carries the same fifteen packages, changed only in their version.

## v0.1.0-alpha.2 — 2026-10-13


Generated from Lingara API 2026-10-virile-dragon (development) at spec backend@df3362ff852184f65973a1b7bbf159b696125755.

### Fixed

- Never published: like v0.1.0-alpha.1, its release build stopped before the registries. It carries the same fifteen packages, changed only in their version.

## v0.1.0-alpha.1 — 2026-10-13


Generated from Lingara API 2026-10-virile-dragon (development) at spec backend@df3362ff852184f65973a1b7bbf159b696125755.

### Added

The first release: fifteen packages, every one a pre-release, at one version. Each line names the package's release id, then where it is published.

- `core`: the crate `lingara-embed` on crates.io, the player core and, behind its `server` feature, the Rust server kit.
- `bevy`: the crate `bevy_lingara` on crates.io.
- `dotnet`: `Lingara.Embed` on NuGet, with its five native libraries.
- `dotnetserver`: `Lingara.Embed.Server` on NuGet.
- `typescript`: `@lingara/embed` on npm, under the `next` tag; the CDN build is the same package on jsDelivr.
- `kotlin`: `com.getlingara:lingara-embed-kotlin` on Maven Central, the JVM player kit for Kotlin, libGDX and Android.
- `java`: `com.getlingara:lingara-embed-java` on Maven Central, the Java facade over it.
- `nativesdesktop`: `com.getlingara:lingara-embed-natives-desktop` on Maven Central, the Windows, macOS and Linux libraries where JNA looks for them.
- `nativesandroid`: `com.getlingara:lingara-embed-natives-android` on Maven Central, the arm64 library as an AAR.
- `kotlinserver`: `com.getlingara:lingara-embed-server-kotlin` on Maven Central.
- `javaserver`: `com.getlingara:lingara-embed-server-java` on Maven Central.
- `go`: the module `github.com/Spinning-Cat-Studios/lingara_embeddable_sdk/go`.
- `ruby`: the gem `lingara-embed` on RubyGems.
- `php`: `spinningcatstudios/lingara-embed` on Packagist.
- `godot`: the GDScript addon on the Godot Asset Library, downloaded from this release's `lingara-embed-godot-<version>.zip`. The Unreal plugin is not released yet.


- `@lingara/embed`: the `<lingara-embed>` element. One tag and a `tokenProvider` frame Lingara practice in a website, over protocol v1 of the hosted practice page; no runtime dependencies, SSR-safe, and a script-tag build with its SRI value.
- The C ABI (`lingara_embed.h`): nine functions that move the core's own JSON through caller-owned buffers, for Windows x64, macOS (universal), Linux x64 (glibc 2.28), Android arm64 and iOS arm64. Each platform's libraries and the header ship as a release asset for C and C++ callers.
- `Lingara.Embed` on NuGet: the player half of C# for Unity 2022.3+ (Mono and IL2CPP) and Godot 4.4+ C#. It has no dependencies and uses no reflection. It ships the five native libraries, and the Unity and Godot snippets show the token, poll, dialogue and practice flow.
- The server kits, in eight languages: `@lingara/embed/server`, `lingara-embed`'s `server` feature, the Go module, `com.getlingara:lingara-embed-server-java` and `-server-kotlin`, the `lingara-embed` gem, `spinningcatstudios/lingara-embed` and `Lingara.Embed.Server`. Each mints a player's token, hands it to the player as exactly `{token, expires_at}`, renders the widget snippet, verifies a webhook and routes it to the player it concerns through a `PlayerDirectory` you implement over your own store, and deletes a player. Seven sit on their language's `lingara` library at one floor (`LIBRARY_FLOOR`, 0.2.0-alpha.1); `Lingara.Embed.Server` (.NET 8) carries its own minimal client and webhook verifier and has no dependencies.
- The ES conformance contract: seven behaviours, 21 cases run against every server kit, and the `snippet.json` and `token-handoff.json` vectors.
- `bevy_lingara` for Bevy 0.20: a plugin over `lingara-embed` that drains its event queue once per frame and never blocks it. An NPC the player talks to is an `NpcDialogue` component with an `NpcTranscript` beside it; a practice session is a `PracticeSession` component; tokens, world context and every core event are Bevy Messages. It adds only Bevy's ECS to a game's build, and passes every EK case.
- The Bevy demo: two NPCs in two languages at two levels, and a practice session over a plan Lingara makes, with a headless test.
- The Godot addon for GDScript (Godot 4.5 and later): one `LingaraEmbed` node, added as the `Lingara` autoload, that drains `lingara-embed`'s event queue once per frame and emits one signal per event, with methods that take and return `Dictionary`s in the core's own JSON. `LingaraNpc` is a talking character in one node. Windows x64, macOS (universal), Linux x64, Android arm64 and iOS arm64 (experimental). It passes every EK case under Godot 4.5 and 4.7. C# projects use `Lingara.Embed` instead.
- The Godot demo: two NPCs in two languages at two levels, typed lines, and a practice session over a plan Lingara makes, with a headless test.
- The Unreal plugin `LingaraEmbed`, source for Unreal Engine 5.6, 5.7 and 5.8: a game instance subsystem that drains the core's queue once per tick and broadcasts one Blueprint delegate per event, one Blueprint node per core command (with `Ok` and `Refused` exec pins), the **Lingara Say** and **Fetch Token From URL** async nodes, and Project Settings that hold no credential. Win64, Mac, Linux, Android arm64 and iOS. Not yet tested in the engine: its engine-free half (the C++ wrapper over the C ABI) passes every EK case.
- `lingara_embed.hpp`: an engine-free C++17 wrapper over the C ABI, header-only, with no exceptions or RTTI, for C++ callers outside Unreal too.
- The demo token server: a loopback stand-in for a game's own token route, for the demos, with a `--fake` mode that needs no credentials.

### Changed

### Fixed

### Removed
