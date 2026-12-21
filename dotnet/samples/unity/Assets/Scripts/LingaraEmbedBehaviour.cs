// The optional Unity component over Lingara.Embed (ADR 1.10.26aa D10). Drop it on
// a GameObject, set the token URL, and listen to its C# events. It is a snippet,
// not part of the package: a nupkg cannot reference UnityEngine.dll.
using System;
using System.Collections;
using System.Collections.Generic;
using Lingara.Embed;
using Lingara.Embed.Dialogues;
using Lingara.Embed.Events;
using UnityEngine;
using UnityEngine.Networking;

public sealed class LingaraEmbedBehaviour : MonoBehaviour
{
    [Tooltip("Your own server's endpoint: it mints a native embed token (no origin) and returns { token, expires_at }.")]
    public string tokenUrl = "http://127.0.0.1:8787/token"; // tools/demo-token-server while you develop
    [Tooltip("The platform embed version this build was registered against, e.g. 1.1.0: your server is told it, and Lingara answers when an update is out.")]
    public string embedVersion = "";
    public bool streamOnStart;
    [Tooltip("The folder under Assets/StreamingAssets that holds your dialogues' knowledge files (.sqlite).")]
    public string knowledgeFolder = "Lingara";
    [Tooltip("Each knowledge file in that folder, by name: Android copies them out of the APK, where SQLite cannot open them.")]
    public string[] knowledgeFiles = new string[0];

    public event Action<EmbedEvent.NpcTurn> NpcTurn;
    public event Action<EmbedEvent.Practice> Practice;
    public event Action<EmbedEvent.LingaraReceived> LingaraReceived;
    public event Action<EmbedEvent.Failed> Failed;

    public LingaraEmbedClient Client { get; private set; }

    private readonly List<EmbedEvent> events = new List<EmbedEvent>();

    private void Awake()
    {
#if UNITY_IOS && !UNITY_EDITOR
        LingaraEmbedClient.NativeMode = NativeLibraryMode.StaticInternal;
#endif
        Client = LingaraEmbedClient.Create(new EmbedOptions
        {
            StreamOnStart = streamOnStart,
            UserAgentSuffix = "unity/" + Application.unityVersion,
            EmbedVersion = string.IsNullOrEmpty(embedVersion) ? null : embedVersion,
            KnowledgeDirectory = KnowledgeDirectory(),
        });
#if UNITY_EDITOR
        // Unity never unloads a native plugin in the editor: a client leaked across
        // a domain reload would keep its I/O thread alive.
        UnityEditor.AssemblyReloadEvents.beforeAssemblyReload += Shutdown;
#endif
        Application.quitting += Shutdown;
    }

    // A dialogue's `knowledge` names a SQLite file; the core reads it from this folder, as an
    // absolute path. On desktop and iOS StreamingAssets is a real folder. On Android it is inside
    // the APK, so each named file is copied to persistentDataPath first, with UnityWebRequest (the
    // only reader of a jar: URL). The copy blocks Awake on purpose: other components use Client in
    // their Start. A file that fails to copy is the core's `missing` outcome, never a crash.
    private string KnowledgeDirectory()
    {
        if (string.IsNullOrEmpty(knowledgeFolder)) return null;
        var bundled = System.IO.Path.Combine(Application.streamingAssetsPath, knowledgeFolder);
#if UNITY_ANDROID && !UNITY_EDITOR
        var copied = System.IO.Path.Combine(Application.persistentDataPath, knowledgeFolder);
        System.IO.Directory.CreateDirectory(copied);
        foreach (var file in knowledgeFiles)
        {
            var target = System.IO.Path.Combine(copied, file);
            using (var request = new UnityWebRequest(bundled + "/" + file, UnityWebRequest.kHttpVerbGET, new DownloadHandlerFile(target), null))
            {
                var copy = request.SendWebRequest();
                while (!copy.isDone) { }
                if (request.result != UnityWebRequest.Result.Success)
                    Debug.LogWarning($"[lingara] could not copy knowledge file {file}: {request.error}");
            }
        }
        return copied;
#else
        return bundled;
#endif
    }

    // Once per load of a dialogue with `knowledge`: anything but Loaded runs it without the file.
    private static void LogKnowledge(EmbedEvent.DialogueKnowledge k)
    {
        var line = $"[lingara] knowledge {k.Database}: {k.Outcome}, {k.Skipped} rows skipped {k.Detail}";
        if (k.Outcome == KnowledgeOutcome.Loaded && k.Skipped == 0) Debug.Log(line);
        else Debug.LogWarning(line);
    }

    private void OnDestroy() => Shutdown();

    private void Shutdown()
    {
#if UNITY_EDITOR
        UnityEditor.AssemblyReloadEvents.beforeAssemblyReload -= Shutdown;
#endif
        Application.quitting -= Shutdown;
        Client?.Dispose();
        Client = null;
    }

    // lingara:begin poll
    private void Update()
    {
        if (Client == null) return;
        events.Clear();
        Client.Drain(events); // at most 256 a frame; the rest wait for the next
        foreach (var e in events)
        {
            switch (e)
            {
                case EmbedEvent.TokenNeeded _: StartCoroutine(FetchToken()); break;
                case EmbedEvent.NpcTurn turn: NpcTurn?.Invoke(turn); break;
                case EmbedEvent.Practice practice: Practice?.Invoke(practice); break;
                case EmbedEvent.LingaraReceived received: LingaraReceived?.Invoke(received); break;
                case EmbedEvent.Failed failed: Failed?.Invoke(failed); break;
                case EmbedEvent.Log log: Debug.Log($"[lingara] {log.Level} {log.Target}: {log.Message}"); break;
                // Once per session, for you: log it, never draw it for the player.
                case EmbedEvent.UpdateAvailable update:
                    Debug.LogWarning($"[lingara] update available: latest {update.Latest ?? "none"}, deprecated {update.Deprecated}: {update.Message}");
                    break;
                case EmbedEvent.DialogueKnowledge knowledge: LogKnowledge(knowledge); break;
                // A procedural run's reach names the beat it is on; a static graph's has none.
                case EmbedEvent.CheckpointReached { Beat: { } beat }: Debug.Log($"[lingara] beat {beat.Atom} {beat.Topic ?? "-"}"); break;
            }
        }
    }
    // lingara:end

    // lingara:begin tokenSource
    [Serializable]
    private struct Notice { public string latest; public bool deprecated; public string message; }

    [Serializable]
    private struct Handoff { public string token; public string expires_at; public Notice update_available; }

    // Your own server mints the token: never put a client secret in a game.
    private IEnumerator FetchToken()
    {
        using (var request = UnityWebRequest.PostWwwForm(tokenUrl, string.Empty))
        {
            if (!string.IsNullOrEmpty(embedVersion)) request.SetRequestHeader("Lingara-Embed-Version", embedVersion);
            yield return request.SendWebRequest();
            if (Client == null) yield break;
            if (request.result != UnityWebRequest.Result.Success)
            {
                Client.TokenUnavailable(request.error); // fail the waiting calls now
                yield break;
            }
            var text = request.downloadHandler.text;
            var handoff = JsonUtility.FromJson<Handoff>(text);
            // JsonUtility has no null: an absent notice and an empty string both read as "".
            var n = handoff.update_available;
            var update = text.Contains("\"update_available\"")
                ? new UpdateAvailable { Latest = string.IsNullOrEmpty(n.latest) ? null : n.latest, Deprecated = n.deprecated, Message = string.IsNullOrEmpty(n.message) ? null : n.message }
                : null;
            Client.ProvideToken(handoff.token, handoff.expires_at, update);
        }
    }
    // lingara:end

    // lingara:begin dialogue
    public DialogueId OpenDialogue(string npc, string sourceLang, string targetLang, byte level) =>
        Client.DialogueOpen(new DialogueConfig { Npc = new Npc { Name = npc }, SourceLang = sourceLang, TargetLang = targetLang, Level = level });

    // The reply streams back as NpcTurn events: append each Fragment's text to your label.
    public RequestId Say(DialogueId dialogue, string line) => Client.DialogueSay(dialogue, line);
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
    // events follow as the story moves, and DialogueSay talks to her as to any NPC.
    public DialogueId LoadElena(string sourceLang) =>
        Client.DialogueLoad(MissingBrother(), new GraphSession { Npc = "elena", SourceLang = sourceLang, TargetLang = "es", Level = 2 });

    public void RaiseTheAlarm(DialogueId elena) => Client.DialogueSetFact(elena, "alarm_raised", FactValue.Of(true));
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
    public DialogueId LoadMei(string sourceLang) =>
        Client.DialogueLoad(MarketGossip().ToCanonicalJson(), new GraphSession { Npc = "mei", SourceLang = sourceLang, TargetLang = "zh", Level = 2 });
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
    public DialogueId LoadAdaptiveMei(string sourceLang) =>
        Client.DialogueLoad(MarketGossipAdaptive().ToCanonicalJson(), new GraphSession { Npc = "mei", SourceLang = sourceLang, TargetLang = "zh", Level = 2 });
    // lingara:end

    // lingara:begin practice
    // A demo plan reports nothing: start it with Report = false.
    public SessionId StartPractice(string planId, bool report) =>
        Client.PracticeStart(new PracticeSource.Plan { PlanId = planId, Report = report });

    // Each answer returns the new snapshot in the same frame: show its LastResult, then PracticeNext.
    public PracticeSnapshot Answer(SessionId session, PracticeSnapshot current, int choice, string typed) =>
        current.Question?.Options != null ? Client.PracticeChoose(session, (uint)choice) : Client.PracticeAnswer(session, typed);

    public PracticeSnapshot Next(SessionId session) => Client.PracticeNext(session);
    // lingara:end
}
