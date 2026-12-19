# Lingara.Embed

Lingara inside a Unity or Godot C# game: practice, NPC dialogue and the world
event stream, polled from your game loop. This is the **player half**. It runs
in the game, holds no secret, and never mints a token. The server half, which
mints tokens and verifies webhooks, is the separate package
`Lingara.Embed.Server`.

One native core (`lingara-embed`) does the networking on its own thread. This
package moves its JSON through a small C ABI. It has no dependencies and uses
no reflection, so IL2CPP and NativeAOT compile it unchanged.

## Install

**Unity 2022.3 LTS or later**: install [NuGetForUnity](https://github.com/GlitchEnzo/NuGetForUnity),
then search for `Lingara.Embed`. NuGetForUnity places each platform's native
library and sets its import settings.

**Godot 4.4 or later, C# (.NET 8)**: add the package to your game's `.csproj`:

```xml
<PackageReference Include="Lingara.Embed" Version="x.y.z" />
```

Godot desktop exports carry the matching native library. Godot's C# Android
and iOS exports are experimental in Godot itself, so this package supports
them on a best-effort basis.

**GDScript or C#? Pick one.** A GDScript project uses the Godot addon (K4).
A C# project uses this package. A project that loads both runs two cores and
two connections for one player.

## The loop

```csharp
using Lingara.Embed;
using Lingara.Embed.Events;

var client = LingaraEmbedClient.Create(new EmbedOptions { UserAgentSuffix = "my-game/1.4" });
var events = new List<EmbedEvent>();

// once a frame, on the main thread
events.Clear();
client.Drain(events);              // at most 256 a frame; the rest wait for the next
foreach (var e in events)
{
    switch (e)
    {
        case EmbedEvent.TokenNeeded need: /* ask your server, then ProvideToken */ break;
        case EmbedEvent.NpcTurn turn: /* append turn.Update's text */ break;
        case EmbedEvent.Failed failed: /* failed.Error.Request names the command */ break;
        case EmbedEvent.Log log: /* route to your engine's log */ break;
    }
}

// at quit
client.Dispose();
```

Create **one client per player**. Each client owns its own I/O thread and
connection, so a split-screen game creates one per local player and no more.

## Tokens

The core asks for a token with a `TokenNeeded` event. It asks once at start,
again before the token expires, and again if the server rejects it. Your game
asks **your** server, which mints an embed token with `Lingara.Embed.Server`.
Then the game hands it over:

```csharp
client.ProvideToken(handoff.token, handoff.expires_at);   // or ProvideTokenFor(token, expiresIn)
client.TokenUnavailable("offline");                       // your server call failed: fail the waiters now
```

- **Mint native tokens without `origin`.** A native game sends no origin
  header, and an origin-bound token is refused.
- **Never put a client secret in a game.** Anything in a game binary can be
  extracted. Mint on your server and hand the game only the short-lived
  `lgr_et_` token.
- **Or let the core fetch tokens.** Set `EmbedOptions.TokenEndpoint` to your
  server's URL and the core POSTs `{}` there and reads the handoff body
  itself. `SetTokenEndpoint` re-points it mid-session, for example after a
  player signs in.

## What it can do

| Area | Methods | Answers with |
|---|---|---|
| Stream | `StreamPause`, `StreamResume`, `Status.Cursor` | `StreamChanged`, `LingaraReceived` |
| World | `SendContext` | `WorldSent` |
| Practice | `PracticeStart`, `PracticeAnswer`, `PracticeChoose`, `PracticeReveal`, `PracticeSelfGrade`, `PracticeNext`, `PracticeFinish`, `GetPracticeSnapshot` | the new snapshot, in the call; `Practice` for I/O |
| Dialogue | `DialogueOpen`, `DialogueSay`, `DialogueSetLevel`, `DialogueSetScene`, `DialogueCancel`, `DialogueClose`, `GetDialogueSnapshot` | `NpcTurn` (`Opened`, `Fragment`, `Finished`) |
| Dialogue graphs | `DialogueLoad`, `DialogueSetFact`, `DialogueValidate` | `CheckpointReached`, `DialogueEnded`, `DialogueKnowledge` ([Knowledge](#knowledge)) |

## Writing a dialogue

`Lingara.Embed.Dialogues` writes a `dialogue.v1` graph in C#, for Unity and
Godot C# alike. Parts keep the order you add them in (the core crosses the
first open edge with no `when`; the judge takes the first match), and a
predicate is text, never a lambda.

```csharp
using Lingara.Embed.Dialogues;

var ir = new DialogueBuilder("missing_brother", start: "introduction")
    .Title("The missing brother").Pedagogy(Pedagogy.None)
    .Npc("elena", "Elena", n => n.Persona("a farmer who distrusts soldiers")
        .Speaks("es", Level.Native, Level.Native)
        .Speaks("en", Level.Cefr("A2"), Level.Cefr("B1")))
    .Fact("trust", FactType.Number, defaultValue: 0)
    .Fact("eastern_gate", FactType.String)
    .Checkpoint("introduction", "Elena is wary and asks who the player is", c => c
        .Discloses("eastern_gate")
        .Edge("gate", Outcome.Success, predicate: "trust >= 0.4", when: "the player asks where soldiers might take a prisoner"))
    .Build();
var elena = client.DialogueLoad(ir, new GraphSession { Npc = "elena", SourceLang = "en", TargetLang = "es", Level = 2 });
```

`Build` checks the structure (ids, unique names, every `to` and disclosed
fact declared, a `default` of the fact's type, levels 1–9, no loop of edges
without `when`) and throws `ArgumentException` naming the JSON path; the
predicate grammar, the length bounds and the byte cap are the core's, which
`DialogueLoad` and `DialogueValidate` run. `ToCanonicalJson()` is the
canonical text the Rust and GDScript builders write too, byte for byte.

Levels run 1–9: `Level.Cefr("A1"…"C2")` is 1–6, `Level.Jlpt("N5"…"N1")` is
1–5 (reversed), `Level.Native` is 9, and an HSK, TOPIK or General label is
its number. A helper does not check the language. Under `subtle` the NPC
speaks at the lower of its level and the learner's; under `none`, at its own.
A builder's number `default` is an integer up to 2^53 − 1 or has at most four
decimal places in `1e-4 ≤ |x| < 1e9`; set other values with `DialogueSetFact`.

A demo plan must be started with `new PracticeSource.Plan { PlanId = …, Report = false }`,
so playing it reports nothing.

## Knowledge

A `dialogue.v3` document may name a `knowledge` file: a SQLite database the
core reads for the NPC's facts, by file name, from one directory you give it.
Set `EmbedOptions.KnowledgeDirectory` to that directory's **absolute** path
before `Create`; a relative or empty one is refused as `Config`. The core
never creates the directory or writes in it. Left null, a dialogue with
`knowledge` still runs, as if it named no file.

**Unity.** The component in the docs takes `knowledgeFolder` (default
`Lingara`) under `Assets/StreamingAssets`, and `knowledgeFiles`, each file's
name. On desktop and iOS it passes `Application.streamingAssetsPath/<folder>`.
On Android that path is inside the APK, where SQLite cannot open a file, so
it first copies each named file with `UnityWebRequest` to
`Application.persistentDataPath/<folder>` and passes that. List every file
there: a file left out of `knowledgeFiles` is `Missing` on Android only.

**Godot C#.** Pass a `user://` or absolute folder through
`ProjectSettings.GlobalizePath`. A `res://` folder is inside the `.pck` once
the game is exported, so copy its files to `user://` first (as the
GDExtension loader does), then pass the globalized `user://` path:

```csharp
DirAccess.MakeDirRecursiveAbsolute("user://lingara/knowledge");
DirAccess.CopyAbsolute("res://lingara/knowledge/gate.knowledge.sqlite", "user://lingara/knowledge/gate.knowledge.sqlite");
options.KnowledgeDirectory = ProjectSettings.GlobalizePath("user://lingara/knowledge");
```

Add `*.sqlite` to the export preset's non-resource filter, or it is left out
of the `.pck`.

**The event.** Each load of a dialogue that names a file says once what
became of it, before the first `CheckpointReached`:
`EmbedEvent.DialogueKnowledge` with `Dialogue`, `Database` (the file name),
`Outcome`, `Skipped` and `Detail`. It is for your log, never the player's
screen.

| `Outcome` | Means | The dialogue |
|---|---|---|
| `Loaded` | the file was read; `Skipped` counts malformed rows the core left out | uses the knowledge |
| `NoDirectory` | no `KnowledgeDirectory` was set | runs as if it named no file |
| `Missing` | no file of that name in the directory | runs as if it named no file |
| `Invalid` | the file could not be opened or is not a knowledge database; `Detail` says why | runs as if it named no file |
| `Unsupported` | a directory is set, but this build of the library has no reader | runs as if it named no file |

A file that cannot be used never stops the player and never fails the load.

### What knowledge adds

Not measured yet: `tools/knowledge-size/measure.sh ffi <rid>` prints what the
reader adds to the native library per rid, raw and deflated into the nupkg
(ADR 18.12.26h §9). The figures, each with its rid, version and date, land
here once it has run.

## Errors

A command the core refuses throws `EmbedException`. Its `Error` is the core's
error: `Kind`, `Message`, `Retryable`, and `Status` and `Code` for a server
refusal. A failure that arrives later is never thrown. It is an
`EmbedEvent.Failed` in the queue, and its `Error.Request` names the command
it answers.

## Platforms

Windows x64, macOS (universal), Linux x64 (glibc 2.28 or later), Android
arm64 (API 23 or later) and iOS arm64 (13.0 or later, statically linked). On
iOS, set `LingaraEmbedClient.NativeMode = NativeLibraryMode.StaticInternal`
before the first `Create`. The Unity component in the docs does this for you.
