# lingara-dialogue-ir

The Lingara dialogue graph format, `dialogue.v1`, `dialogue.v2` and
`dialogue.v3` (the adaptive kind, and a `knowledge` database): its Rust
types, its load-time checks, and the fact-predicate language an edge's
`predicate` is written in.

A dialogue is a cast of NPCs, the facts a game tracks, and checkpoints joined
by edges. An edge's `predicate` is a game condition the embed core evaluates
(`trust >= 0.4`); its `when` is a conversational condition the server's judge
evaluates. An edge with no `when` is crossed by the core alone.

This crate is the one implementation of those rules. The embed core
(`lingara-embed`, which re-exports it as `lingara_embed::dialogue_ir`) runs a
dialogue with it, and the Lingara server validates a saved one with the same
parser, so the two can never disagree about what a predicate means. It depends
on `serde` and `serde_json` only (`schemars` behind the optional `schema`
feature): no async runtime, no HTTP client.

## Loading and validating

```rust
let text = r#"{
  "schema": "dialogue.v1", "id": "missing_brother",
  "npcs": [{ "id": "elena", "name": "Elena" }],
  "facts": [{ "key": "trust", "type": "number", "default": 0 }],
  "start": "introduction",
  "checkpoints": [
    { "id": "introduction", "goal": "Elena is wary and asks who the player is",
      "edges": [{ "id": "gate", "to": "success", "predicate": "trust >= 0.4",
                  "when": "the player asks where soldiers might take a prisoner" }] }
  ]
}"#;
let (ir, warnings) = lingara_dialogue_ir::load(text)?;
assert_eq!(ir.start, "introduction");
assert!(warnings.is_empty());
# Ok::<(), lingara_dialogue_ir::IrError>(())
```

`from_json` reads a document and refuses an unknown member or a member of the
wrong type; `validate` checks the schema's bounds and the seven rules the
schema cannot say. Every refusal is an `IrError` naming a dotted JSON path,
such as `checkpoints[1].edges[0].predicate: unknown fact "trst"`. An
unreachable checkpoint, and text the schema allows but a turn refuses (a blank
`goal`, a two-line `when`), are warnings, not refusals. Top-level `x-` members
(a canvas's `x-layout`) are kept and ignored.

The frozen `dialogue.v1` bounds are in `limits`, under the schema's names
(`MAX_TITLE_CHARS`, `MAX_PREDICATE_CHARS`, `MAX_IR_BYTES` …), and v2's new
ones beside them. Each refusal also carries a `rule` (`Rule::UnknownTarget`,
`Rule::SteerTarget` …) and each warning a `code`, spelled as the Lingara
server publishes them. `validate_with(&doc, Strictness::Save)` refuses the
text faults a load only warns about.

## dialogue.v2: endings, the stance, and two kinds

`dialogue.v2` adds three things, and a document v1 can still say is written
back as `dialogue.v1`, byte for byte (`version::write_schema` is the rule).

- **Named endings.** `endings` declares 1–8 ways the story can end, in its
  own words (`{"id": "fled", "label": "Ran off"}`). An edge's `to` names a
  checkpoint, a declared ending or the built-in `abandoned`; the three share
  one namespace. A v1 document reads as declaring `success` and `failure`.
- **The steering stance.** An NPC's `disposition` holds `suggestibility` (how
  readily it follows the player off its goal) and `initiative` (how hard it
  drives back), both 0 to 1. A model only ever reads them as bands
  (`disposition::Stance`: Low, Medium, High, and Railroad at 0.9 initiative).
  A checkpoint's `steer_to` names the edge with a `when` the NPC drives toward.
- **Two kinds.** `kind: "static"` is a graph its author writes. `kind:
  "procedural"` replaces `start` and `checkpoints` with a `ProceduralSpec`: a
  premise, the facts that may be disclosed, topics, goals, the atoms the
  planner may compose (Open, Elicit, Reveal, Practise, Close), the horizon and
  when to stop. A planner returns a `PlanFragment` of atom instances only;
  `procedural::within_spec` checks it, and `procedural::expand` turns it into
  an ordinary static `DialogueIr`, the same way every time. A procedural
  frontier *is* a static graph, so the runner walks it unchanged.

`from_json` and `load` answer a static graph and refuse a procedural document
by name; `load_document` reads either kind.

## Adaptive dialogues (dialogue.v3)

A third kind, `kind: "adaptive"`, is read only as `dialogue.v3`. It is a
procedural document, unchanged, plus a top-level `adaptive` block: what the
NPC wants, by how much, and when a change in that is worth a new plan.

```json
"adaptive": {
  "drives": [
    { "goal": "fare_agreed", "weight": 0.8 },
    { "topic": "flood", "weight": 0.5 },
    { "topic": "smuggling", "weight": 0.2 }
  ],
  "adapt": { "threshold": 2, "budget": 3 }
}
```

`load_adaptive` reads and validates one into an `AdaptiveDialogue`, whose
`base` is an ordinary `ProceduralDialogue`, so `expand`, `seed` and
`within_spec` take `&doc.base` as they are. `adaptive_from_value` reads
without validating; `validate_adaptive` checks a value a builder assembled.
`load_document` refuses an adaptive document by name: it is not a `Document`.

**The rules.** `drives` holds 1 to 8. Each drive names exactly one `goal` or
`topic` of the same document, and no two drives name one id, even across the
two kinds. A `weight` is from 0 to 1. `adapt` is optional, and so are both of
its members:

- `threshold` is how many agenda positions must move before a re-plan, from 1
  to `min(3, drives)`, default `min(2, drives)`;
- `budget` is how many re-plans a run may ask for a shift, from 0 to
  `min(max_beats, 16)`, default `max(1, max_beats / 4)`.

**The model.** `NpcModel::start` maps each weight once onto `0..=1000`. From
then on every number is an integer, so every platform steps the same model
the same way. `step(spec, model, observation)` makes no call and reads no
clock. An `Observation` is a goal met (`GoalMet`) or the topic a line bore on
(`BearsOn`, or none). `turn_observations` orders one turn's observations, and
`goal_crossed` names the goal a judged Practise exit meets. Each step runs
four rules in order:

| # | Step | Rule |
|---|---|---|
| 1 | Relax | every unsettled drive moves a quarter of the way back to its base, truncating toward zero |
| 2 | Goal | a met goal settles its drive: score 0, for good |
| 3 | Topic | a player's line on a declared topic raises it. The drive over it gains 250, capped at 1000, and the third raise exhausts the topic and settles its drive |
| 4 | Agenda | the unsettled drives above 0, highest first, ties in declaration order, at most three |

**The shift.** `Shift.moved` counts the agenda positions that differ from what
the last plan request carried (`mark_carried`). Rank is counted, not score,
because the planner is told an order. `Shift::over` says the threshold is
reached. Whether a plan is asked, against the budget, is the run's decision.

**The cost.** Each plan call is one `embed:play` unit. A procedural run makes
at most `1 + max_beats` plan calls, plus one per restore. An adaptive run adds
at most its budget. At the largest document that is `1 + 64 + 16` = **81
plan units**, plus one per restore, and a whole run with its turns (at most
200, and 3 more for the goodbye of a spec that names an `on_limit` ending) is at
most **284 units**, plus one per restore.

## Knowledge: a database of what each NPC knows (dialogue.v3)

A static or procedural document may name a `knowledge.v1` database the game
ships beside it:

```json
"knowledge": { "database": "tavern.knowledge.sqlite", "max_entries": 8, "order": "rank" }
```

`database` is a lower-case file name, never a path
(`KNOWLEDGE_DATABASE_PATTERN`, refused `id_pattern`); `max_entries`, 1–16, is
the most facts the database fills in one turn; `order` is `rank` (the
default, always written) or `disclose`. A document with the member is written
as `dialogue.v3`; one without it is written exactly as before. The write rule
is `version::write_schema`: `dialogue.v3` if and only if the kind is
`adaptive` or the document has `knowledge`, otherwise v1 or v2 as above. The
builders take it as `.knowledge(database, max_entries)` and
`.knowledge_order(order)`.

The file's schema is `knowledge/knowledge.v1.sql` in this repository (four
tables: `lingara_meta`, `npc`, `entry`, `npc_knows`), with a committed empty
template, `knowledge/knowledge.v1.sqlite`. Neither is in the crate package,
and the crate links no SQLite: a reader runs the queries and hands the results
to the pure `knowledge` module. `check_tables` holds the four tables to their
columns (other tables are ignored) and the `lingara_meta` schema row to
`knowledge.v1`; a fault means the file is treated as absent. `check_rows`
keeps the dialogue's own good rows and skips a bad one, never failing the
file; `select` fixes which entries a turn gets. Entries fill declared
`string` facts only, so no bound of the turn changes. No kit reads the
database yet.

## The floor: who speaks next

`floor` decides turn-taking when a conversation has more than two members.
It counts lines, not seconds, and never reads text: who was addressed is the
caller's input.

- Each member's view (`view_for`) gives a `bid`: a player seat bids 0 (the
  caller substitutes `Bid::claim()`, 100, while the player is typing); the
  member who spoke last bids 0 while anyone else is seated; an addressed NPC
  bids 99; any other NPC bids `min(95, 1 + initiative / 2 + 10 × lines silent)`.
- `arbitrate` picks one speaker or none: the highest urge, then the member
  silent longest, then the earliest joiner, then the lower id.
- `record` advances the floor after the line has finished; `join` and `leave`
  change the table (at most `limits::MAX_SEATS`, 8). `Seat::npc` maps an NPC's
  `disposition.initiative` onto 0..=100 once.

Without addressing, every one of *n* NPCs speaks at least once in every
*n* + 4 lines. Members who keep addressing each other can hold the floor; a
caller that wants the bound limits how it addresses.

## Predicates

```rust
use lingara_dialogue_ir::{FactDecl, FactType, FactValue, predicate};
use std::collections::BTreeMap;

let facts = [FactDecl { key: "trust".into(), kind: FactType::Number, default: None }];
let parsed = predicate::check("trust >= 0.4", &facts)?;
let mut set = BTreeMap::new();
set.insert("trust".to_string(), FactValue::Number(serde_json::Number::from_f64(0.5).unwrap()));
assert!(predicate::eval(&parsed, &|key| predicate::value(&set, &facts, key)));
# Ok::<(), predicate::PredicateError>(())
```

The grammar is `predicate.ebnf`, shipped in this crate, and the crate's tests
hold the parser to every example it lists. Within `dialogue.v1` the grammar
only ever accepts more, so an older server never refuses what a newer kit
loads. A fact read by a predicate must be declared; a fact with no value set
and no `default` is *unset*, and every comparison over it is `false`. Declare
a `default` and you never meet that rule.

## Writing a dialogue

`build` writes the same document from code, in the order you add its parts
(edge order matters: the core crosses the first open edge with no `when`, and
the judge takes the first match). A predicate is text, never a closure.
`build()` runs `validate`, so a built dialogue is one the core accepts.

```rust
use lingara_dialogue_ir::build::{Checkpoint, Dialogue, Edge, Fact, Npc, Outcome};
use lingara_dialogue_ir::{Level, Pedagogy};

let ir = Dialogue::new("missing_brother", "introduction")
    .title("The missing brother")
    .pedagogy(Pedagogy::None)
    .npc(Npc::new("elena", "Elena").persona("a farmer who distrusts soldiers")
        .speaks("es", Level::NATIVE, Level::NATIVE)
        .speaks("en", Level::cefr("A2")?, Level::cefr("B1")?))
    .fact(Fact::number("trust").default(0.0))
    .fact(Fact::string("eastern_gate"))
    .checkpoint(Checkpoint::new("introduction", "Elena is wary and asks who the player is")
        .discloses("eastern_gate")
        .edge(Edge::new("gate", Outcome::Success).predicate("trust >= 0.4")
            .when("the player asks where soldiers might take a prisoner")))
    .build()?;
let text: String = ir.to_canonical_json(); // what `DialogueLoad` sends
assert!(text.starts_with(r#"{"checkpoints":"#));
# Ok::<(), lingara_dialogue_ir::IrError>(())
```

**Levels** run 1–9 and are numbers in the IR. `Level::cefr("A1"…"C2")` is
1–6, `Level::jlpt("N5"…"N1")` is 1–5 (reversed), and `Level::NATIVE` is 9.
HSK, TOPIK and General labels are their number, so they have no helper; write
`Level(3)`. A helper does not check the language: `cefr("A2")` on `zh` stores
2. Under `subtle` (the default) the NPC speaks at the lower of its speaking
level and the learner's, so even `NATIVE` sounds easy to a beginner; under
`none` it speaks at its own.

**Defaults** a builder writes are integers up to 2^53 − 1, or numbers with at
most four decimal places in `1e-4 ≤ |x| < 1e9`; anything else is refused at
`build()`. Set other values at run time with `DialogueSetFact`.

## Canonical form

`to_canonical_json()` writes RFC 8785 (JCS) over the IR's normal form: keys
sorted by UTF-16 code unit, no whitespace, no trailing newline, an integral
number without a fraction (`0`, never `0.0`), and only `"`, `\` and
U+0000–U+001F escaped. The same dialogue written by any kit, saved by the
server or drawn on the canvas is one byte string once every `x-` member is
removed (`comparison_form()`). `canonical::to_string` does the same for any
`serde_json::Value`. The rules and the shared vectors are in the repository's
`conformance/README.md`, *Dialogue IR*; a server that exports the IR is held
to those vectors. `validate` measures the 131 072-byte cap on this form.

## Pinning

Pin an exact version (`lingara-dialogue-ir = "=X.Y.Z"`), as the embed kits do:
the version moves with every embed SDK release, and the grammar and checks a
server runs should be the ones the game's kit runs.
