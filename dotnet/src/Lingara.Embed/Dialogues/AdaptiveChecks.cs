using System;
using System.Linq;

namespace Lingara.Embed.Dialogues
{
    /// <summary>
    /// An adaptive document's structural checks (ADR 18.12.26e §3): A0's §4 rules 3 and 5–9, at the crate's paths
    /// and rule words, in the crate's order. None needs a grammar. Rule 4 (a drive with neither or both members) has
    /// no check: <see cref="Drive"/>'s two constructors cannot write one. The refusal vector holds these copies to the
    /// crate's answers on both sides of every bound.
    /// </summary>
    internal static class AdaptiveChecks
    {
        private const int MaxDrives = 8;
        private const int MaxAgenda = 3;
        private const int MaxShiftBudget = 16;
        private const string DrivesPath = "adaptive.drives";

        public static void Run(AdaptiveBuilder a)
        {
            var drives = a.Drives;
            if (drives.Count < 1 || drives.Count > MaxDrives)
            {
                throw Fault(DrivesPath, "bound", $"holds {drives.Count} drives; it must hold 1 to {MaxDrives}");
            }

            for (var i = 0; i < drives.Count; i++)
            {
                var drive = drives[i];
                var path = drive.GoalId != null ? $"{DrivesPath}[{i}].goal" : $"{DrivesPath}[{i}].topic";
                Names(a.Base, drive, path);
                if (drives.Take(i).Any(earlier => earlier.Id == drive.Id))
                {
                    throw Fault(path, "duplicate_id", $"repeats the drive \"{drive.Id}\"");
                }

                if (double.IsNaN(drive.Weight) || double.IsInfinity(drive.Weight) || drive.Weight < 0 || drive.Weight > 1)
                {
                    throw Fault($"{DrivesPath}[{i}].weight", "number_range", "must be a number from 0 to 1");
                }
            }

            Bounds(a);
        }

        /// <summary>Rule 5: the id names a goal (or a topic) of the document (O1).</summary>
        private static void Names(ProceduralBuilder p, Drive drive, string path)
        {
            var found = drive.GoalId != null
                ? p.Goals.Any(g => g.Id == drive.GoalId)
                : p.Topics.Any(t => t.Id == drive.TopicId);
            if (!found)
            {
                throw Fault(path, "unknown_target", $"names no {(drive.GoalId != null ? "goal" : "topic")}: \"{drive.Id}\"");
            }
        }

        /// <summary>Rules 8 and 9: the threshold within the agenda, the budget within O2's cap. A budget of 0 is valid.</summary>
        private static void Bounds(AdaptiveBuilder a)
        {
            var mostThreshold = Math.Min(MaxAgenda, a.Drives.Count);
            if (a.Threshold is byte threshold && (threshold < 1 || threshold > mostThreshold))
            {
                throw Fault("adaptive.adapt.threshold", "number_range", $"is {threshold}; it must be from 1 to {mostThreshold}");
            }

            var cap = Math.Min(a.Base.Rules.MaxBeats, MaxShiftBudget);
            if (a.Budget is byte budget && budget > cap)
            {
                throw Fault("adaptive.adapt.budget", "number_range", $"is {budget}; it must be from 0 to {cap}");
            }
        }

        private static ArgumentException Fault(string path, string rule, string message) => new ArgumentException($"{path}: {message} ({rule})");
    }
}
