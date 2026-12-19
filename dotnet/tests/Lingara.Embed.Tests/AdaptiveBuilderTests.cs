using System;
using System.Collections.Generic;
using System.Linq;
using Lingara.Embed.Dialogues;
using Lingara.Embed.Json;
using Xunit;
using static Lingara.Embed.Tests.DialogueBuilderTests;

namespace Lingara.Embed.Tests
{
    /// <summary>The C# adaptive builder (ADR 18.12.26e §2, §3, §5) against the shared dialogue vectors.</summary>
    public class AdaptiveBuilderTests
    {
        private static List<Drive> FerrymanDrives() =>
            new List<Drive> { Drive.Goal("fare_agreed", 0.8), Drive.Topic("flood", 0.5), Drive.Topic("smuggling", 0.2) };

        private static ProceduralBuilder MaxBeats(ProceduralBuilder p, int maxBeats) =>
            p.Termination(40, maxBeats, r => r.Success("fare_agreed", "crossed").Stall(6, "turned_back").OnLimit("turned_back"));

        private static AdaptiveBuilder Adaptive(ProceduralBuilder p, IEnumerable<Drive> drives, byte? threshold = null, byte? budget = null) =>
            drives.Aggregate(new AdaptiveBuilder(p), (a, d) => a.Drive(d)).Adapt(threshold, budget);

        private static List<Drive> Extra(Drive drive) => FerrymanDrives().Append(drive).ToList();

        private static List<Drive> Replace(params (int At, Drive Drive)[] changes)
        {
            var drives = FerrymanDrives();
            foreach (var (at, drive) in changes)
            {
                drives[at] = drive;
            }

            return drives;
        }

        /// <summary>The builder edit each vector case names, over both lists; an unknown case fails.</summary>
        private static AdaptiveBuilder Case(string name)
        {
            var p = Ferryman();
            return name switch
            {
                "no_drives" => Adaptive(p, Array.Empty<Drive>()),
                "nine_drives" => Adaptive(
                    p.Topic("tide", "the tide at dusk").Topic("toll", "the toll at the far landing").Topic("lantern", "the lantern on the bow"),
                    new[] { Drive.Goal("fare_agreed", 0.5) }.Concat(
                        new[] { "cargo", "fare", "flood", "family", "smuggling", "tide", "toll", "lantern" }.Select(t => Drive.Topic(t, 0.5)))),
                "drive_names_no_goal" => Adaptive(p, Extra(Drive.Goal("weather", 0.5))),
                "drive_names_no_topic" => Adaptive(p, Extra(Drive.Topic("weather", 0.5))),
                "drive_twice" => Adaptive(p, Extra(Drive.Topic("flood", 0.5))),
                "drive_twice_across_kinds" => Adaptive(
                    p.Goal("smuggling", "the crates go unexamined", predicate: "fare_paid"), Extra(Drive.Goal("smuggling", 0.5))),
                "weight_out_of_range" => Adaptive(p, Replace((0, Drive.Goal("fare_agreed", 1.5)))),
                "threshold_zero" => Adaptive(p, FerrymanDrives(), threshold: 0),
                "threshold_over_agenda" => Adaptive(p, FerrymanDrives(), threshold: 4),
                "threshold_over_drives" => Adaptive(p, FerrymanDrives().Take(2), threshold: 3),
                "budget_over_max_beats" => Adaptive(p, FerrymanDrives(), budget: 13),
                "budget_over_ceiling" => Adaptive(MaxBeats(p, 20), FerrymanDrives(), budget: 17),
                "budget_zero" => Adaptive(p, FerrymanDrives(), budget: 0),
                "budget_at_max_beats" => Adaptive(p, FerrymanDrives(), budget: 12),
                "budget_at_ceiling" => Adaptive(MaxBeats(p, 20), FerrymanDrives(), budget: 16),
                "threshold_one" => Adaptive(p, FerrymanDrives(), threshold: 1),
                "threshold_at_agenda" => Adaptive(p, FerrymanDrives(), threshold: 3),
                "weights_at_edges" => Adaptive(p, Replace((0, Drive.Goal("fare_agreed", 0)), (1, Drive.Topic("flood", 1)))),
                _ => throw new InvalidOperationException($"unknown adaptive builder case \"{name}\""),
            };
        }

        // 18.12.26e AC4
        [Fact]
        public void AdaptiveBuilderWritesTheGoldenBytes()
        {
            var golden = DialogueVector("ferryman.adaptive.canonical.json");
            Assert.Equal(golden, Adaptive(Ferryman(), FerrymanDrives()).Build().ToCanonicalJson());
            var noCall = FerrymanDrives().Aggregate(new AdaptiveBuilder(Ferryman()), (a, d) => a.Drive(d));
            Assert.Equal(golden, noCall.Build().ToCanonicalJson());
            Assert.Equal(golden, noCall.Adapt().Build().ToCanonicalJson());

            var knowing = Ferryman(p => p.Knowledge("ferry.knowledge.sqlite", 4, KnowledgeOrder.Disclose));
            var full = Adaptive(knowing, FerrymanDrives(), threshold: 2, budget: 3).Build();
            Assert.Equal(DialogueVector("ferryman.adaptive-full.canonical.json"), full.ToCanonicalJson());

            foreach (var name in ParsedVector("adaptive-builder-refusals.json")["accept"].Items)
            {
                Case(name.Text!).Build();
            }
        }

        // 18.12.26e AC5
        [Fact]
        public void AdaptiveBuilderRefusesEachVectorCase()
        {
            var rows = ParsedVector("adaptive-builder-refusals.json")["refuse"].Items;
            Assert.NotEmpty(rows);
            foreach (var row in rows)
            {
                var message = Assert.Throws<ArgumentException>(() => Case(row["case"].Text!).Build()).Message;
                Assert.StartsWith($"{row["path"].Text}:", message, StringComparison.Ordinal);
                Assert.EndsWith($"({row["rule"].Text})", message, StringComparison.Ordinal);
            }

            Assert.Throws<InvalidOperationException>(() => Case("not_a_case"));
        }
    }
}
