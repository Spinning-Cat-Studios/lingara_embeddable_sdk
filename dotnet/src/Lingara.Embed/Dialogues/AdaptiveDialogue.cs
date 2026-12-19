using System.Collections.Generic;
using System.Linq;
using Lingara.Embed.Json;
using static Lingara.Embed.Dialogues.ProceduralDialogue;

namespace Lingara.Embed.Dialogues
{
    /// <summary>
    /// A built adaptive dialogue (ADR 18.12.26e): immutable, <c>kind: adaptive</c>, always <c>dialogue.v3</c>.
    /// <see cref="ToCanonicalJson"/> is the procedural tree plus the <c>adaptive</c> member, held to the Rust
    /// builder's bytes by the shared golden vectors.
    /// </summary>
    public sealed class AdaptiveDialogue
    {
        private readonly AdaptiveBuilder a;

        internal AdaptiveDialogue(AdaptiveBuilder builder) => a = builder;

        public string Id => a.Base.Cast.Id;

        public IReadOnlyList<DialogueNpc> Npcs => a.Base.Cast.Npcs;

        /// <summary>JCS over the normal form: no whitespace, no trailing newline.</summary>
        public string ToCanonicalJson()
        {
            var root = Tree(a.Base, "adaptive");
            Add(root, "adaptive", AdaptiveTree());
            return CanonicalJson.Write(root);
        }

        /// <summary>
        /// <c>drives</c> in author order, and <c>adapt</c> with only the members set. With neither set there is no
        /// <c>adapt</c> member at all: A0's normal form has no empty <c>adapt</c>.
        /// </summary>
        private JsonValue AdaptiveTree()
        {
            var spec = Obj(("drives", Arr(a.Drives.Select(DriveTree))));
            var adapt = Obj();
            if (a.Threshold is byte threshold)
            {
                Add(adapt, "threshold", Num(threshold));
            }

            if (a.Budget is byte budget)
            {
                Add(adapt, "budget", Num(budget));
            }

            if (adapt.Members.Count > 0)
            {
                Add(spec, "adapt", adapt);
            }

            return spec;
        }

        private static JsonValue DriveTree(Drive d) => d.GoalId != null
            ? Obj(("goal", Str(d.GoalId)), ("weight", Num(d.Weight)))
            : Obj(("topic", Str(d.TopicId!)), ("weight", Num(d.Weight)));
    }
}
