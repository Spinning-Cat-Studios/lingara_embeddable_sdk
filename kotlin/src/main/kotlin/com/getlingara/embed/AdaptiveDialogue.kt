@file:JvmName("AdaptiveDialogues")

package com.getlingara.embed

// The Kotlin adaptive builder (ADR 18.12.26e): a procedural document plus the
// drives its NPC weighs, always `dialogue.v3`, `kind: adaptive`. It writes
// plain JSON text like the procedural DSL, with no checks of its own:
// `canonicalJson()` hands the text to the core, which reads it without
// validating, and `dialogueValidate` refuses a mistake at the crate's path.

/** An adaptive dialogue: every procedural member, plus [AdaptiveDialogueBuilder.drives] and [AdaptiveDialogueBuilder.adapt]. */
public fun adaptiveDialogue(
    id: String,
    premise: String,
    block: AdaptiveDialogueBuilder.() -> Unit,
): AdaptiveDialogue = AdaptiveDialogue(AdaptiveDialogueBuilder(id, premise).apply(block).adaptiveJson())

/** A built document: [json] as written, [canonicalJson] what `DialogueLoad` sends. */
public class AdaptiveDialogue internal constructor(
    public val json: String,
) {
    /** The crate's canonical form. The document's rules are `dialogueValidate`'s, as for a procedural one. */
    @Throws(EmbedException::class)
    public fun canonicalJson(): String = canonicalDialogue(json)
}

/** The procedural box, and what the NPC wants inside it. */
@ProceduralDsl
public class AdaptiveDialogueBuilder internal constructor(
    id: String,
    premise: String,
) : ProceduralDialogueBuilder(id, premise) {
    private val drives = mutableListOf<String>()
    private var adapt: String? = null

    /** The drives, in author order: each names a goal or a topic of this document, weight 0–1. */
    public fun drives(block: DrivesSpec.() -> Unit) {
        drives += DrivesSpec().apply(block).items
    }

    /**
     * The re-plan threshold (agenda positions) and the shift budget (plans a run may ask on a shift). A null member
     * is not written, and the core supplies its default; with both null no `adapt` is written.
     */
    public fun adapt(
        threshold: Int? = null,
        budget: Int? = null,
    ) {
        adapt = if (threshold == null && budget == null) null else obj("threshold" to threshold?.let(::num), "budget" to budget?.let(::num))
    }

    // `drives` is always written, `[]` when none was added, so a missing drive is
    // the core's `bound` at `adaptive.drives` at validate, never a walk error.
    internal fun adaptiveJson(): String = json("adaptive", "adaptive" to obj("drives" to arr(drives), "adapt" to adapt))
}

/** The drives of an adaptive dialogue. */
@ProceduralDsl
public class DrivesSpec internal constructor() {
    internal val items = mutableListOf<String>()

    /** A drive toward a goal of the document. */
    public fun goal(
        id: String,
        weight: Double,
    ) {
        items += obj("goal" to quote(id), "weight" to num(weight))
    }

    /** A drive toward a topic of the document. */
    public fun topic(
        id: String,
        weight: Double,
    ) {
        items += obj("topic" to quote(id), "weight" to num(weight))
    }
}
