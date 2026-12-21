using System;
using System.Collections.Generic;

namespace Lingara.Embed.Events
{
    /// <summary>
    /// What a game polls (K1 D2): one nested class per K1 <c>EmbedEvent</c>
    /// variant, then <see cref="Unknown"/> for a type a newer core added. Four
    /// names differ from K1's on purpose (ADR 1.10.26aa D8): <c>stream</c> is
    /// <see cref="StreamChanged"/>, <c>lingara</c> is <see cref="LingaraReceived"/>
    /// and <c>error</c> is <see cref="Failed"/>. The wire tags stay K1's.
    /// </summary>
    public abstract class EmbedEvent
    {
        private EmbedEvent(string type) => Type = type;

        /// <summary>The wire tag: <c>token_needed</c>, <c>npc_turn</c>, …</summary>
        public string Type { get; }

        /// <summary>The event's JSON as polled, when <c>EmbedOptions.KeepRawJson</c> is set.</summary>
        public string? RawJson { get; internal set; }

        /// <summary>The core needs a token: answer with <c>ProvideToken</c> or <c>TokenUnavailable</c>.</summary>
        public sealed class TokenNeeded : EmbedEvent
        {
            public TokenNeeded() : base("token_needed") { }

            public RequestId Request { get; init; }

            public TokenReason Reason { get; init; }
        }

        public sealed class StreamChanged : EmbedEvent
        {
            public StreamChanged() : base("stream") { }

            public StreamState State { get; init; } = new StreamState.Paused();

            public string? Cursor { get; init; }
        }

        public sealed class LingaraReceived : EmbedEvent
        {
            public LingaraReceived() : base("lingara") { }

            public LingaraEvent Event { get; init; } = new LingaraEvent();
        }

        public sealed class WorldSent : EmbedEvent
        {
            public WorldSent() : base("world_sent") { }

            public RequestId Request { get; init; }

            public string EventId { get; init; } = string.Empty;

            public Reaction? Reaction { get; init; }
        }

        public sealed class Practice : EmbedEvent
        {
            public Practice() : base("practice") { }

            public SessionId Session { get; init; }

            public PracticeSnapshot Snapshot { get; init; } = new PracticeSnapshot();
        }

        public sealed class NpcTurn : EmbedEvent
        {
            public NpcTurn() : base("npc_turn") { }

            public DialogueId Dialogue { get; init; }

            public RequestId Request { get; init; }

            public NpcTurnUpdate Update { get; init; } = new NpcTurnUpdate.Opened();
        }

        /// <summary>A graph dialogue reached a checkpoint: at its start, or by an edge (ADR 28.10.26f).</summary>
        public sealed class CheckpointReached : EmbedEvent
        {
            public CheckpointReached() : base("checkpoint_reached") { }

            public DialogueId Dialogue { get; init; }

            public string Checkpoint { get; init; } = string.Empty;

            /// <summary>The edge crossed; null at the start.</summary>
            public string? Edge { get; init; }

            public CrossedVia Via { get; init; }

            /// <summary>The beat a procedural run is on (ADR 21.12.26k); null on a static graph.</summary>
            public PlannedBeat? Beat { get; init; }
        }

        /// <summary>A graph dialogue's story ended: an edge to an ending, or a close (<see cref="DialogueOutcome.Abandoned"/>).</summary>
        public sealed class DialogueEnded : EmbedEvent
        {
            public DialogueEnded() : base("dialogue_ended") { }

            public DialogueId Dialogue { get; init; }

            /// <summary>The ending's id, as the dialogue declares it, or <see cref="DialogueOutcome.Abandoned"/>.</summary>
            public string Outcome { get; init; } = string.Empty;

            /// <summary>The checkpoint the story left.</summary>
            public string Checkpoint { get; init; } = string.Empty;

            public string? Edge { get; init; }

            /// <summary>A procedural run's whole path, as ids (ADR 3.11.26j D13); null for a static graph.</summary>
            public IReadOnlyList<TracedBeat>? Trace { get; init; }
        }

        /// <summary>
        /// A procedural run's plan landed (ADR 3.11.26j D9): <see cref="PlanOutcome.Accepted"/> with the new
        /// expansion's checkpoint ids, or <see cref="PlanOutcome.Kept"/> with <see cref="Reason"/>. The run never depends on it.
        /// </summary>
        public sealed class DialoguePlanned : EmbedEvent
        {
            public DialoguePlanned() : base("dialogue_planned") { }

            public DialogueId Dialogue { get; init; }

            public PlanOutcome Outcome { get; init; }

            public IReadOnlyList<string> Checkpoints { get; init; } = Array.Empty<string>();

            public PlanKeptReason? Reason { get; init; }

            /// <summary>An accepted plan's beats, in fragment order (ADR 21.12.26k); empty when kept.</summary>
            public IReadOnlyList<PlannedBeat> Beats { get; init; } = Array.Empty<PlannedBeat>();
        }

        /// <summary>
        /// An adaptive run's agenda moved (ADR 18.12.26d D7): its drive ids in order, and what the planner
        /// was doing. It follows any <see cref="DialoguePlanned"/> of the same turn; the run never depends on it.
        /// </summary>
        public sealed class DialogueShifted : EmbedEvent
        {
            public DialogueShifted() : base("dialogue_shifted") { }

            public DialogueId Dialogue { get; init; }

            /// <summary>The drive ids the NPC now pursues, most pressing first; empty when every drive is settled.</summary>
            public IReadOnlyList<string> Agenda { get; init; } = Array.Empty<string>();

            public ShiftPlan Plan { get; init; }
        }

        /// <summary>A stored dialogue's revision is loaded (ADR 28.10.26i); <c>CheckpointReached</c> follows.</summary>
        public sealed class DialogueLoaded : EmbedEvent
        {
            public DialogueLoaded() : base("dialogue_loaded") { }

            public DialogueId Dialogue { get; init; }

            /// <summary>The store id it was loaded by (<c>dialogue_id</c>), lowercased.</summary>
            public string StoreId { get; init; } = string.Empty;

            /// <summary>The revision the dialogue runs.</summary>
            public long Rev { get; init; }
        }

        /// <summary>
        /// Once per load of a dialogue that names a <c>knowledge</c> file (ADR 18.12.26h §6): whether the core
        /// could read it. It precedes the first <c>CheckpointReached</c>; any outcome but
        /// <see cref="KnowledgeOutcome.Loaded"/> runs the dialogue as if it had no file.
        /// </summary>
        public sealed class DialogueKnowledge : EmbedEvent
        {
            public DialogueKnowledge() : base("dialogue_knowledge") { }

            public DialogueId Dialogue { get; init; }

            /// <summary>The file name the dialogue declares.</summary>
            public string Database { get; init; } = string.Empty;

            public KnowledgeOutcome Outcome { get; init; }

            /// <summary>Rows the core skipped as malformed; non-zero only with <see cref="KnowledgeOutcome.Loaded"/>.</summary>
            public uint Skipped { get; init; }

            /// <summary>What was wrong, for <see cref="KnowledgeOutcome.Invalid"/>; for the developer's log.</summary>
            public string? Detail { get; init; }
        }

        /// <summary>A stored dialogue could not load; its id is gone.</summary>
        public sealed class DialogueLoadFailed : EmbedEvent
        {
            public DialogueLoadFailed() : base("dialogue_load_failed") { }

            public DialogueId Dialogue { get; init; }

            public EmbedError Error { get; init; } = new EmbedError();
        }

        /// <summary>An asynchronous failure; <c>Error.Request</c> names the command it answers.</summary>
        public sealed class Failed : EmbedEvent
        {
            public Failed() : base("error") { }

            public EmbedError Error { get; init; } = new EmbedError();
        }

        /// <summary>The core's diagnostics at or above <c>LogLevel</c>: route to the engine's log.</summary>
        public sealed class Log : EmbedEvent
        {
            public Log() : base("log") { }

            public LogLevel Level { get; init; }

            public string Target { get; init; } = string.Empty;

            public string Message { get; init; } = string.Empty;
        }

        /// <summary>
        /// Once per handle: this build's <c>EmbedVersion</c> has a newer or better
        /// one (ADR 30.10.26p). For the developer's log, never the player's screen.
        /// </summary>
        public sealed class UpdateAvailable : EmbedEvent
        {
            public UpdateAvailable() : base("update_available") { }

            public string? Latest { get; init; }

            public bool Deprecated { get; init; }

            public string? Message { get; init; }
        }

        /// <summary>The core closed itself; every later command is refused.</summary>
        public sealed class Closed : EmbedEvent
        {
            public Closed() : base("closed") { }

            public CloseReason Reason { get; init; }
        }

        /// <summary>A type this package does not know: its tag and its raw JSON.</summary>
        public sealed class Unknown : EmbedEvent
        {
            public Unknown(string type, string json) : base(type) => Json = json;

            public string Json { get; }
        }
    }
}
