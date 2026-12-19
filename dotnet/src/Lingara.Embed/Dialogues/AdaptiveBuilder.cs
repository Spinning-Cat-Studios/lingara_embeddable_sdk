using System.Collections.Generic;

namespace Lingara.Embed.Dialogues
{
    /// <summary>
    /// Writes an adaptive dialogue in C# (ADR 18.12.26e), for Unity and Godot C#: <c>dialogue.v3</c>,
    /// <c>kind: adaptive</c>. It wraps a <see cref="ProceduralBuilder"/>, which carries everything procedural
    /// (<see cref="ProceduralBuilder.Knowledge"/> included), and adds the drives the NPC weighs and the bounds on how
    /// far it may adapt. <see cref="Build"/> runs the procedural structural checks, then A0's rules 3 and 5–9; the rest
    /// of the crate's rules run in <c>DialogueLoad</c> and <c>DialogueValidate</c>.
    /// </summary>
    public sealed class AdaptiveBuilder
    {
        public AdaptiveBuilder(ProceduralBuilder procedural) => Base = procedural;

        internal ProceduralBuilder Base { get; }

        internal List<Drive> Drives { get; } = new List<Drive>();

        internal byte? Threshold { get; private set; }

        internal byte? Budget { get; private set; }

        /// <summary>A drive over a goal or a topic of the document, in author order.</summary>
        public AdaptiveBuilder Drive(Drive drive)
        {
            Drives.Add(drive);
            return this;
        }

        /// <summary>
        /// The re-plan threshold (agenda positions) and the shift budget (plans a run may ask on a shift). An unset
        /// member stays unset, and the core supplies its default; with neither set no <c>adapt</c> is written.
        /// </summary>
        public AdaptiveBuilder Adapt(byte? threshold = null, byte? budget = null)
        {
            Threshold = threshold;
            Budget = budget;
            return this;
        }

        /// <summary>The document, once the procedural and adaptive structural checks pass.</summary>
        /// <exception cref="System.ArgumentException">A structural fault, named by its JSON path.</exception>
        public AdaptiveDialogue Build()
        {
            ProceduralChecks.Run(Base);
            AdaptiveChecks.Run(this);
            return new AdaptiveDialogue(this);
        }
    }

    /// <summary>One weighted drive: exactly one of a goal and a topic, by id, weight 0–1 (O1).</summary>
    public sealed class Drive
    {
        private Drive(string? goal, string? topic, double weight)
        {
            GoalId = goal;
            TopicId = topic;
            Weight = weight;
        }

        internal string? GoalId { get; }

        internal string? TopicId { get; }

        internal double Weight { get; }

        /// <summary>The id the drive names, whichever kind it is.</summary>
        internal string Id => GoalId ?? TopicId ?? string.Empty;

        /// <summary>A drive toward a goal of the document.</summary>
        public static Drive Goal(string id, double weight) => new Drive(id, null, weight);

        /// <summary>A drive toward a topic of the document.</summary>
        public static Drive Topic(string id, double weight) => new Drive(null, id, weight);
    }
}
