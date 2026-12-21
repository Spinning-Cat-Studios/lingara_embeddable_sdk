// The optional Godot 4 C# node over Lingara.Embed (ADR 1.10.26aa D11). Add it to
// a scene, set the token URL, and connect to its signals. GDScript projects use
// the Godot addon instead: never both in one project.
using System;
using System.Collections.Generic;
using System.Net.Http;
using System.Text.Json;
using System.Threading.Tasks;
using Godot;
using Lingara.Embed;
using Lingara.Embed.Dialogues;
using Lingara.Embed.Events;

public partial class LingaraEmbedNode : Node
{
    [Signal] public delegate void NpcTurnFragmentEventHandler(long dialogue, long request, string text);
    [Signal] public delegate void NpcTurnFinishedEventHandler(long dialogue, long request, string text);
    [Signal] public delegate void PracticeChangedEventHandler(long session, string phase);
    [Signal] public delegate void FailedEventHandler(string kind, string message, long request);

    /// <summary>Your own server's endpoint: it mints a native embed token (no origin) and returns { token, expires_at }.</summary>
    [Export] public string TokenUrl { get; set; } = "http://127.0.0.1:8787/token"; // tools/demo-token-server while you develop

    /// <summary>The platform embed version this build was registered against, e.g. 1.1.0: your server is told it.</summary>
    [Export] public string EmbedVersion { get; set; } = "";

    public LingaraEmbedClient Client { get; private set; }

    // System.Net.Http's, not Godot's own HttpClient node.
    private static readonly System.Net.Http.HttpClient Http = new System.Net.Http.HttpClient();
    private readonly List<EmbedEvent> events = new List<EmbedEvent>();

    public override void _Ready()
    {
        Client = LingaraEmbedClient.Create(new EmbedOptions
        {
            StreamOnStart = false,
            UserAgentSuffix = "godot/" + (string)Engine.GetVersionInfo()["string"],
            EmbedVersion = string.IsNullOrEmpty(EmbedVersion) ? null : EmbedVersion,
        });
    }

    public override void _ExitTree()
    {
        Client?.Dispose();
        Client = null;
    }

    // lingara:begin poll
    public override void _Process(double delta)
    {
        if (Client == null) return;
        events.Clear();
        Client.Drain(events); // at most 256 a frame; the rest wait for the next
        foreach (var e in events)
        {
            switch (e)
            {
                case EmbedEvent.TokenNeeded _: _ = FetchToken(); break;
                case EmbedEvent.NpcTurn { Update: NpcTurnUpdate.Fragment f } t:
                    EmitSignal(SignalName.NpcTurnFragment, t.Dialogue.Value, t.Request.Value, f.Text); break;
                case EmbedEvent.NpcTurn { Update: NpcTurnUpdate.Finished f } t:
                    EmitSignal(SignalName.NpcTurnFinished, t.Dialogue.Value, t.Request.Value, f.Text); break;
                case EmbedEvent.Practice p: EmitSignal(SignalName.PracticeChanged, p.Session.Value, p.Snapshot.Phase.ToString()); break;
                case EmbedEvent.Failed f: EmitSignal(SignalName.Failed, f.Error.KindName, f.Error.Message, f.Error.Request?.Value ?? 0); break;
                case EmbedEvent.Log log: GD.Print($"[lingara] {log.Level} {log.Target}: {log.Message}"); break;
                // Once per session, for you: log it, never draw it for the player.
                case EmbedEvent.UpdateAvailable u: GD.PushWarning($"[lingara] update available: latest {u.Latest ?? "none"}, deprecated {u.Deprecated}"); break;
                // A procedural run's reach names the beat it is on; a static graph's has none.
                case EmbedEvent.CheckpointReached { Beat: { } beat }: GD.Print($"[lingara] beat {beat.Atom} {beat.Topic ?? "-"}"); break;
            }
        }
    }
    // lingara:end

    // lingara:begin tokenSource
    // Your own server mints the token: never put a client secret in a game. The
    // continuation may run off the main thread, which the client allows.
    private async Task FetchToken()
    {
        try
        {
            using var request = new HttpRequestMessage(HttpMethod.Post, TokenUrl) { Content = new StringContent("{}") };
            if (!string.IsNullOrEmpty(EmbedVersion)) request.Headers.Add("Lingara-Embed-Version", EmbedVersion);
            using var response = await Http.SendAsync(request);
            response.EnsureSuccessStatusCode();
            using var body = JsonDocument.Parse(await response.Content.ReadAsStringAsync());
            Client?.ProvideToken(body.RootElement.GetProperty("token").GetString(), body.RootElement.GetProperty("expires_at").GetString());
        }
        catch (Exception e) when (e is HttpRequestException || e is JsonException || e is KeyNotFoundException)
        {
            Client?.TokenUnavailable(e.Message); // fail the waiting calls now
        }
    }
    // lingara:end

    // lingara:begin dialogue
    public long OpenDialogue(string npc, string sourceLang, string targetLang, byte level) =>
        Client.DialogueOpen(new DialogueConfig { Npc = new Npc { Name = npc }, SourceLang = sourceLang, TargetLang = targetLang, Level = level }).Value;

    // The reply streams back as NpcTurnFragment signals, then one NpcTurnFinished.
    public long Say(long dialogue, string line) => Client.DialogueSay(new DialogueId(dialogue), line).Value;
    // lingara:end

    // lingara:begin dialogueGraph
    // A story as a graph: checkpoints joined by edges. An edge's predicate is a game
    // condition Lingara's core evaluates; its `when` is a conversational one the server's
    // judge reads. Two NPCs share this graph, each with their own fluency (1–9).
    public static Dialogue MissingBrother() => new DialogueBuilder("missing_brother", start: "introduction")
        .Title("The missing brother").Pedagogy(Pedagogy.None)
        .Npc("elena", "Elena", n => n.Persona("a farmer who distrusts soldiers")
            .Speaks("es", Level.Native, Level.Native)
            .Speaks("en", Level.Cefr("A2"), Level.Cefr("B1")))
        .Npc("tomas", "Tomás", n => n.Persona("Elena's neighbour, a retired soldier")
            .Speaks("es", Level.Native, Level.Native)
            .Speaks("en", 6, 7))
        .Fact("trust", FactType.Number, defaultValue: 0)
        .Fact("suspicion", FactType.Number, defaultValue: 0.4)
        .Fact("alarm_raised", FactType.Boolean, defaultValue: false)
        .Fact("eastern_gate", FactType.String)
        .Checkpoint("introduction", "Elena is wary and asks who the player is", c => c
            .Edge("alarm", Outcome.Failure, predicate: "alarm_raised")
            .Edge("explained", "ask_about_brother", when: "the player says who they are and why they are here"))
        .Checkpoint("ask_about_brother", "Admit she saw soldiers ride toward \"the old mill\"; reveal the gate only if she trusts the player", c => c
            .Discloses("eastern_gate")
            .Edge("gate", Outcome.Success, predicate: "trust >= 0.4", when: "the player asks where soldiers might take a prisoner")
            .Edge("neighbour", "ask_tomas", when: "the player asks who else saw the soldiers")
            .Edge("leaves", Outcome.Abandoned, when: "the player walks away"))
        .Checkpoint("ask_tomas", "Tomás says the soldiers spoke of the road to 長安", c => c
            .Edge("suspicious", Outcome.Failure, predicate: "suspicion > 0.5")
            .Edge("back_to_elena", "ask_about_brother", when: "the player returns to Elena with what Tomás said"))
        .Build(); // structural checks; DialogueLoad runs the core's full ones

    // Elena speaks Spanish to a learner at level 2; CheckpointReached and DialogueEnded
    // events follow as the story moves, and Say talks to her as to any NPC.
    public long LoadElena(string sourceLang) =>
        Client.DialogueLoad(MissingBrother(), new GraphSession { Npc = "elena", SourceLang = sourceLang, TargetLang = "es", Level = 2 }).Value;

    public void RaiseTheAlarm(long elena) => Client.DialogueSetFact(new DialogueId(elena), "alarm_raised", FactValue.Of(true));
    // lingara:end

    // lingara:begin proceduralDialogue
    // A procedural dialogue: nobody writes the checkpoints. You draw the box (the premise, what may
    // come up, what the NPC may disclose, and when the run stops) and Lingara's planner proposes the
    // next few beats inside it. The core checks every plan against this box, and ends the run on
    // Termination whatever the planner does.
    public static ProceduralDialogue MarketGossip() => MarketGossipBox().Build(); // structural checks; DialogueLoad runs the core's full ones

    // The box itself, before the checks: the adaptive Mei below starts from it too.
    public static ProceduralBuilder MarketGossipBox() => new ProceduralBuilder("market_gossip", "The player is buying tea and hears the market's news")
        .Title("Market gossip").Pedagogy(Pedagogy.Subtle)
        .Npc("mei", "Mei", n => n.Persona("a tea seller who hears every rumour").Disposition(0.6, 0.5))
        .Fact("tea_bought", FactType.Boolean, defaultValue: false)
        .Fact("rumour", FactType.String, defaultValue: "the night market moves to the river next week")
        .Ending("bought", "Bought the tea").Ending("left")
        .Disclosable("rumour")
        .Topic("tea", "the teas on the stall")
        .Topic("price", "what a cup costs")
        .Topic("news", "what people are saying in the market", t => t.Discloses("rumour"))
        .Forbid("the seller's family")
        .Goal("tea_paid", "a cup of tea, paid for", predicate: "tea_bought", when: "The player agrees a price and pays.")
        .Atoms(AtomKind.Open, AtomKind.Elicit, AtomKind.Reveal, AtomKind.Practise, AtomKind.Close)
        .Termination(30, 10, r => r.Success("tea_paid", "bought").Stall(6, "left").OnLimit("left"));

    // The core plans Mei's first beats before her first CheckpointReached; each plan arrives as
    // DialoguePlanned with its beats, and DialogueEnded carries the path the player took, as beat ids.
    public long LoadMei(string sourceLang) =>
        Client.DialogueLoad(MarketGossip().ToCanonicalJson(), new GraphSession { Npc = "mei", SourceLang = sourceLang, TargetLang = "zh", Level = 2 }).Value;
    // lingara:end

    // lingara:begin adaptiveDialogue
    // An adaptive dialogue: the same box, and what Mei wants inside it. Each drive names a goal or a
    // topic of the document, weighted 0–1; as the conversation goes, her agenda moves and the planner
    // follows it.
    public static AdaptiveDialogue MarketGossipAdaptive() => new AdaptiveBuilder(MarketGossipBox())
        .Drive(Drive.Goal("tea_paid", 0.8))
        .Drive(Drive.Topic("news", 0.5))
        .Drive(Drive.Topic("price", 0.3))
        .Adapt(budget: 2) // at most two re-plans when her agenda moves
        .Build(); // structural checks; DialogueLoad runs the core's full ones

    // Loaded like any procedural document; each move of her agenda arrives as a DialogueShifted event.
    public long LoadAdaptiveMei(string sourceLang) =>
        Client.DialogueLoad(MarketGossipAdaptive().ToCanonicalJson(), new GraphSession { Npc = "mei", SourceLang = sourceLang, TargetLang = "zh", Level = 2 }).Value;
    // lingara:end

    // lingara:begin practice
    // A demo plan reports nothing: start it with report = false.
    public long StartPractice(string planId, bool report) =>
        Client.PracticeStart(new PracticeSource.Plan { PlanId = planId, Report = report }).Value;

    // Each answer returns the new snapshot at once: show its LastResult, then Next.
    public PracticeSnapshot Answer(long session, PracticeSnapshot current, int choice, string typed) =>
        current.Question?.Options != null
            ? Client.PracticeChoose(new SessionId(session), (uint)choice)
            : Client.PracticeAnswer(new SessionId(session), typed);

    public PracticeSnapshot Next(long session) => Client.PracticeNext(new SessionId(session));
    // lingara:end
}
