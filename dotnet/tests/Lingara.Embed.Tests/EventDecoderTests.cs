using System.IO;
using System.Linq;
using System.Text;
using System.Text.Json;
using Lingara.Embed.Events;
using Xunit;

namespace Lingara.Embed.Tests
{
    /// <summary>The decoder against K1's shape vector and the committed schema (ADR 1.10.26aa D12).</summary>
    public class EventDecoderTests
    {
        private static EmbedEvent Decode(JsonElement example) => EventDecoder.Decode(Encoding.UTF8.GetBytes(example.GetRawText()), keepRaw: true);

        private static void Carried(EmbedEvent evt)
        {
            switch (evt)
            {
                case EmbedEvent.TokenNeeded e:
                    Assert.Equal((1L, TokenReason.Initial), (e.Request.Value, e.Reason));
                    break;
                case EmbedEvent.StreamChanged e:
                    Assert.IsType<StreamState.Live>(e.State);
                    Assert.Equal("lgr_evt_1", e.Cursor);
                    break;
                case EmbedEvent.LingaraReceived e:
                    Assert.Equal(("lgr_evt_1", "game.custom", "2026-10-01T12:00:00Z", "{\"n\":1}"), (e.Event.Id, e.Event.EventType, e.Event.CreatedAt, e.Event.DataJson));
                    Assert.IsType<LingaraEventDetail.Other>(e.Event.Detail);
                    break;
                case EmbedEvent.WorldSent e:
                    Assert.Equal((2L, "lgr_evt_2"), (e.Request.Value, e.EventId));
                    Assert.Equal(("started", "8f0e2c1a-0000-4000-8000-000000000001", "generating"), (e.Reaction!.Status, e.Reaction.PlanId, e.Reaction.PlanStatus));
                    Assert.Null(e.Reaction.Code);
                    break;
                case EmbedEvent.Practice e:
                    CarriedPractice(e);
                    break;
                default:
                    CarriedTheRest(evt);
                    break;
            }
        }

        private static void CarriedTheRest(EmbedEvent evt)
        {
            switch (evt)
            {
                case EmbedEvent.NpcTurn e:
                    Assert.Equal((4L, 5L), (e.Dialogue.Value, e.Request.Value));
                    Assert.Equal("Ni", Assert.IsType<NpcTurnUpdate.Fragment>(e.Update).Text);
                    break;
                case EmbedEvent.Failed e:
                    Assert.Equal((ErrorKind.RateLimited, "rate_limited", "slow down", 429, "rate_limited", 30000L, true, 5L),
                        (e.Error.Kind, e.Error.KindName, e.Error.Message, e.Error.Status, e.Error.Code, e.Error.RetryAfterMs, e.Error.Retryable, e.Error.Request!.Value.Value));
                    break;
                case EmbedEvent.Log e:
                    Assert.Equal((LogLevel.Warn, "lingara_embed::token", "a token lifetime was clamped"), (e.Level, e.Target, e.Message));
                    break;
                case EmbedEvent.Closed e:
                    Assert.Equal(CloseReason.Requested, e.Reason);
                    break;
                // 30.10.26p AC6
                case EmbedEvent.UpdateAvailable e:
                    Assert.Equal(("1.2.0", true, "1.1.x stops minting on 1 December; please update."), (e.Latest, e.Deprecated, e.Message));
                    break;
                case EmbedEvent.CheckpointReached e:
                    Assert.Equal((4L, "ask_about_brother", "explained", CrossedVia.Judge), (e.Dialogue.Value, e.Checkpoint, e.Edge, e.Via));
                    break;
                case EmbedEvent.DialogueEnded e:
                    Assert.Equal(("success", "ask_about_brother", "gate"), (e.Outcome, e.Checkpoint, e.Edge));
                    break;
                default:
                    CarriedStored(evt);
                    break;
            }
        }

        // 28.10.26i AC12
        private static void CarriedStored(EmbedEvent evt)
        {
            switch (evt)
            {
                case EmbedEvent.DialogueLoaded e:
                    Assert.Equal((4L, "3f2a9c1e-7b4d-4e8a-9c0f-1a2b3c4d5e6f", 4L), (e.Dialogue.Value, e.StoreId, e.Rev));
                    break;
                case EmbedEvent.DialogueLoadFailed e:
                    Assert.Equal((4L, ErrorKind.NotFound, "dialogue_not_active", false), (e.Dialogue.Value, e.Error.Kind, e.Error.Code, e.Error.Retryable));
                    break;
                // 3.11.26j D9
                case EmbedEvent.DialoguePlanned e:
                    Assert.Equal((4L, PlanOutcome.Kept, 0, (PlanKeptReason?)PlanKeptReason.Stale), (e.Dialogue.Value, e.Outcome, e.Checkpoints.Count, e.Reason));
                    break;
                // 18.12.26d AC29
                case EmbedEvent.DialogueShifted e:
                    Assert.Equal((4L, ShiftPlan.Asked), (e.Dialogue.Value, e.Plan));
                    Assert.Equal(new[] { "river", "paid_up", "tea" }, e.Agenda);
                    break;
                // 18.12.26h §6
                case EmbedEvent.DialogueKnowledge e:
                    Assert.Equal((4L, "village.sqlite", KnowledgeOutcome.Invalid, 0u, "the table `npc` is missing"), (e.Dialogue.Value, e.Database, e.Outcome, e.Skipped, e.Detail));
                    break;
                default:
                    Assert.Fail($"{evt.Type} decoded to {evt.GetType().Name}");
                    break;
            }
        }

        private static void CarriedPractice(EmbedEvent.Practice e)
        {
            var s = e.Snapshot;
            Assert.Equal(3L, e.Session.Value);
            Assert.Equal((PracticePhase.Unanswered, 0u, 2u, 0u, 3u), (s.Phase, s.SetIndex, s.SetCount, s.QuestionIndex, s.QuestionCount));
            Assert.Equal(("At the market", (byte)2, "en", "zh"), (s.Plan!.Title, s.Plan.Level, s.Plan.SourceLang, s.Plan.TargetLang));
            Assert.Equal(("你好", "hello", "nǐ hǎo"), (s.Plan.Vocabulary[0].Word, s.Plan.Vocabulary[0].Translation, s.Plan.Vocabulary[0].Pronunciation));
            Assert.Equal(("multiple_choice", "Hello is…", false), (s.Question!.Kind, s.Question.Prompt, s.Question.SelfGraded));
            Assert.Equal(new[] { "再见", "你好" }, s.Question.Options);
            Assert.Equal((PracticeOutcome.Correct, "你好", "a greeting"), (s.LastResult!.Outcome, s.LastResult.Expected, s.LastResult.Explanation));
            Assert.Null(s.Failure);
        }

        // 1.10.26aa AC15
        [Fact]
        public void EveryShapeVectorEventDecodesAndUnknownIsKept()
        {
            using var vector = JsonDocument.Parse(File.ReadAllText(Support.Vector("json-shape.json")));
            var examples = vector.RootElement.GetProperty("tagged").GetProperty("EmbedEvent").EnumerateArray().ToList();
            Assert.Equal(17, examples.Count);
            foreach (var example in examples)
            {
                var evt = Decode(example);
                Assert.Equal(example.GetProperty("type").GetString(), evt.Type);
                Assert.Equal(example.GetRawText(), evt.RawJson);
                Carried(evt);
            }

            using var schema = JsonDocument.Parse(File.ReadAllText(Support.Vector("messages.schema.json")));
            var types = schema.RootElement.GetProperty("$defs").GetProperty("EmbedEvent").GetProperty("oneOf").EnumerateArray()
                .Select(v => v.GetProperty("properties").GetProperty("type").GetProperty("const").GetString()!);
            Assert.All(types, t => Assert.Contains(t, EventDecoder.Types));

            const string future = "{\"type\":\"weather\",\"sky\":\"clear\"}";
            var unknown = Assert.IsType<EmbedEvent.Unknown>(EventDecoder.Decode(Encoding.UTF8.GetBytes(future), keepRaw: false));
            Assert.Equal(("weather", future), (unknown.Type, unknown.Json));
        }

        // 18.12.26h AC14
        [Fact]
        public void Dialogue_knowledge_decodes_every_outcome()
        {
            using var vector = JsonDocument.Parse(File.ReadAllText(Support.Vector("json-shape.json")));
            var words = vector.RootElement.GetProperty("words").GetProperty("KnowledgeOutcome").EnumerateArray().Select(w => w.GetString()!).ToList();
            Assert.Equal(5, words.Count);
            foreach (var word in words)
            {
                var json = "{\"type\":\"dialogue_knowledge\",\"dialogue\":7,\"database\":\"gate.knowledge.sqlite\",\"outcome\":\"" + word + "\",\"skipped\":3,\"detail\":null}";
                var evt = Assert.IsType<EmbedEvent.DialogueKnowledge>(EventDecoder.Decode(Encoding.UTF8.GetBytes(json), keepRaw: false));
                Assert.NotEqual(KnowledgeOutcome.Unknown, evt.Outcome);
                Assert.Equal((7L, "gate.knowledge.sqlite", 3u, (string?)null), (evt.Dialogue.Value, evt.Database, evt.Skipped, evt.Detail));
            }

            const string noDirectory = "{\"type\":\"dialogue_knowledge\",\"dialogue\":1,\"database\":\"a.sqlite\",\"outcome\":\"no_directory\",\"skipped\":0,\"detail\":null}";
            var told = Assert.IsType<EmbedEvent.DialogueKnowledge>(EventDecoder.Decode(Encoding.UTF8.GetBytes(noDirectory), keepRaw: false));
            Assert.Equal(KnowledgeOutcome.NoDirectory, told.Outcome);
        }

        // 3.11.26g AC27
        [Fact]
        public void Dialogue_ended_carries_any_ending()
        {
            using var vector = JsonDocument.Parse(File.ReadAllText(Support.Vector("json-shape.json")));
            var named = vector.RootElement.GetProperty("structs").GetProperty("DialogueEnded")[0];
            var fled = Assert.IsType<EmbedEvent.DialogueEnded>(Decode(named));
            Assert.Equal(("fled", "introduction", "threat"), (fled.Outcome, fled.Checkpoint, fled.Edge));

            const string closed = "{\"type\":\"dialogue_ended\",\"dialogue\":4,\"outcome\":\"abandoned\",\"checkpoint\":\"intro\",\"edge\":null}";
            var abandoned = Assert.IsType<EmbedEvent.DialogueEnded>(EventDecoder.Decode(Encoding.UTF8.GetBytes(closed), keepRaw: false));
            Assert.Equal(DialogueOutcome.Abandoned, abandoned.Outcome);
            Assert.Null(abandoned.Edge);
            Assert.Null(abandoned.Trace);
        }

        // 3.11.26j D9: a snapshot's procedural half decodes, and fed back as a session's
        // `frontier` and `progress` it encodes to the shape vector's GraphSession, so a
        // C# game restores a run with what it saved.
        [Fact]
        public void Procedural_snapshot_restores_through_the_session()
        {
            using var vector = JsonDocument.Parse(File.ReadAllText(Support.Vector("json-shape.json")));
            var structs = vector.RootElement.GetProperty("structs");
            var raw = Encoding.UTF8.GetBytes(structs.GetProperty("DialogueSnapshot")[1].GetRawText());
            var snapshot = Lingara.Embed.Json.TypeDecoders.OptDialogue(Lingara.Embed.Json.JsonReader.Parse(raw))!;
            var saved = snapshot.Procedural!;
            Assert.Equal((3, 2, 1), (saved.Progress.NextPrefix, saved.Progress.Trace.Count, saved.Progress.Beats));

            var session = new GraphSession
            {
                Npc = "keeper", SourceLang = "en", TargetLang = "zh", Level = 2,
                Checkpoint = snapshot.Graph!.Checkpoint, Frontier = saved.Frontier, Progress = saved.Progress,
            };
            var sent = Lingara.Embed.Json.JsonReader.Parse(Lingara.Embed.Commands.CommandEncoder.DialogueLoad("{}", session))["session"];
            var want = structs.GetProperty("GraphSession")[0];
            Assert.Equal(want.GetProperty("frontier").GetString(), sent.Str("frontier"));
            var progress = sent.Obj("progress");
            var wanted = want.GetProperty("progress");
            Assert.Equal(wanted.GetProperty("next_prefix").GetInt64(), progress.Long("next_prefix"));
            Assert.Equal(wanted.GetProperty("plans").GetInt64(), progress.Long("plans"));
            var trace = progress["trace"].Items;
            Assert.Equal(2, trace.Count);
            Assert.Equal(("p1_0", "open", "start", 1L), (trace[0].Str("id"), trace[0].Str("atom"), trace[0].Str("via"), trace[0].Long("left_turn")));
            Assert.True(trace[1]["left_turn"].IsNull, "the current beat is still open");
            Assert.Equal("open", progress["visited"].Items[0].Str("atom"));
        }

        // 3.11.26j D9, D13: the new event, and a traced end.
        [Fact]
        public void Procedural_events_decode_with_their_trace()
        {
            using var vector = JsonDocument.Parse(File.ReadAllText(Support.Vector("json-shape.json")));
            var structs = vector.RootElement.GetProperty("structs");
            var planned = Assert.IsType<EmbedEvent.DialoguePlanned>(Decode(structs.GetProperty("DialoguePlanned")[0]));
            Assert.Equal((PlanOutcome.Accepted, (PlanKeptReason?)null), (planned.Outcome, planned.Reason));
            Assert.Equal(new[] { "p1_1", "p2_1", "p2_2" }, planned.Checkpoints);

            var traced = Assert.IsType<EmbedEvent.DialogueEnded>(Decode(structs.GetProperty("DialogueEnded")[1]));
            Assert.Equal(2, traced.Trace!.Count);
            var (first, last) = (traced.Trace[0], traced.Trace[1]);
            Assert.Equal(("p1_0", (AtomKind?)AtomKind.Open, CrossedVia.Start, 0, (int?)1, "p1_0_x0"), (first.Id, first.Atom, first.Via, first.EnteredTurn, first.LeftTurn, first.LeftByEdge));
            Assert.Equal(("sold", "p1_1_end", 1), (last.Ending, last.LeftByEdge, last.PlanSeq));
        }

        // 21.12.26k AC7: an accepted plan's beats and a procedural reach's beat, every member
        // read; an event without them decodes as an empty list and null.
        [Fact]
        public void Procedural_events_decode_with_their_beats()
        {
            using var vector = JsonDocument.Parse(File.ReadAllText(Support.Vector("json-shape.json")));
            var structs = vector.RootElement.GetProperty("structs");
            var planned = Assert.IsType<EmbedEvent.DialoguePlanned>(Decode(structs.GetProperty("DialoguePlanned")[1]));
            Assert.Equal(3, planned.Beats.Count);
            var (first, middle, last) = (planned.Beats[0], planned.Beats[1], planned.Beats[2]);
            Assert.Equal(("p1_1", AtomKind.Elicit, 0, false, "tea", "ask which tea they like"), (first.Id, first.Atom, first.Depth, first.Sketch, first.Topic, first.Angle));
            Assert.Equal(2, first.Exits.Count);
            Assert.Equal(("p2_1", (string?)null, "p2_2", "river"), (first.Exits[0].To, first.Exits[0].Detour, first.Exits[1].To, first.Exits[1].Detour));
            Assert.Equal((AtomKind.Reveal, 1, "river", (string?)null), (middle.Atom, middle.Depth, middle.Topic, middle.Goal));
            Assert.Equal((AtomKind.Close, 2, true, "sold", 0), (last.Atom, last.Depth, last.Sketch, last.Ending, last.Exits.Count));

            var reached = Assert.IsType<EmbedEvent.CheckpointReached>(Decode(structs.GetProperty("CheckpointReached")[0]));
            Assert.Equal(("p1_1", AtomKind.Elicit, "tea", 1), (reached.Beat!.Id, reached.Beat.Atom, reached.Beat.Topic, reached.Beat.Exits.Count));

            var kept = Assert.IsType<EmbedEvent.DialoguePlanned>(Decode(structs.GetProperty("DialoguePlanned")[0]));
            Assert.Empty(kept.Beats);
            const string plain = "{\"type\":\"checkpoint_reached\",\"dialogue\":4,\"checkpoint\":\"intro\",\"edge\":null,\"via\":\"start\"}";
            Assert.Null(Assert.IsType<EmbedEvent.CheckpointReached>(EventDecoder.Decode(Encoding.UTF8.GetBytes(plain), keepRaw: false)).Beat);
        }

        // 18.12.26d AC29: the shift event with an empty agenda, and an adaptive run's
        // progress text decoded and encoded back as it came, so a restore keeps it.
        [Fact]
        public void Adaptive_shift_and_progress_round_trip()
        {
            using var vector = JsonDocument.Parse(File.ReadAllText(Support.Vector("json-shape.json")));
            var structs = vector.RootElement.GetProperty("structs");
            var carried = Assert.IsType<EmbedEvent.DialogueShifted>(Decode(structs.GetProperty("DialogueShifted")[0]));
            Assert.Equal((ShiftPlan.Carried, 0), (carried.Plan, carried.Agenda.Count));

            var wanted = structs.GetProperty("GraphSession")[0].GetProperty("progress");
            var raw = Encoding.UTF8.GetBytes(wanted.GetRawText());
            var progress = Lingara.Embed.Json.ProceduralDecoders.Progress(Lingara.Embed.Json.JsonReader.Parse(raw));
            Assert.Equal(wanted.GetProperty("adaptive").GetString(), progress.Adaptive);

            var session = new GraphSession { Npc = "keeper", SourceLang = "en", TargetLang = "zh", Level = 2, Checkpoint = "p1_1", Frontier = "{}", Progress = progress };
            var sent = Lingara.Embed.Json.JsonReader.Parse(Lingara.Embed.Commands.CommandEncoder.DialogueLoad("{}", session))["session"];
            Assert.Equal(progress.Adaptive, sent.Obj("progress").Str("adaptive"));
        }
    }
}
