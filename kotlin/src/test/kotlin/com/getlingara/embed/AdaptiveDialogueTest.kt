package com.getlingara.embed

import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertTrue

// The Kotlin adaptive DSL (ADR 18.12.26e §2, §3, §5) against the shared dialogue vectors.
class AdaptiveDialogueTest {
    private val root = File(System.getProperty("lingara.root"))

    private fun vector(name: String): String = File(root, "conformance/vectors/dialogue/$name").readText()

    private class Wants(
        val goal: Boolean,
        val id: String,
        val weight: Double,
    )

    private val ferrymanDrives = listOf(Wants(true, "fare_agreed", 0.8), Wants(false, "flood", 0.5), Wants(false, "smuggling", 0.2))

    private fun adaptive(
        list: List<Wants> = ferrymanDrives,
        edit: AdaptiveDialogueBuilder.() -> Unit = {},
    ): AdaptiveDialogue =
        adaptiveDialogue("the_ferryman", "The player needs to cross the river before dark") {
            ferrymanBody()
            edit()
            drives { list.forEach { if (it.goal) goal(it.id, it.weight) else topic(it.id, it.weight) } }
        }

    private fun extra(drive: Wants) = ferrymanDrives + drive

    // The DSL edit each vector case names, over both lists; an unknown case fails.
    private fun case(name: String): AdaptiveDialogue =
        when (name) {
            "no_drives" -> adaptive(emptyList())
            "nine_drives" -> {
                val topics = listOf("cargo", "fare", "flood", "family", "smuggling", "tide", "toll", "lantern")
                adaptive(listOf(Wants(true, "fare_agreed", 0.5)) + topics.map { Wants(false, it, 0.5) }) {
                    topic("tide", "the tide at dusk")
                    topic("toll", "the toll at the far landing")
                    topic("lantern", "the lantern on the bow")
                }
            }
            "drive_names_no_goal" -> adaptive(extra(Wants(true, "weather", 0.5)))
            "drive_names_no_topic" -> adaptive(extra(Wants(false, "weather", 0.5)))
            "drive_twice" -> adaptive(extra(Wants(false, "flood", 0.5)))
            "drive_twice_across_kinds" ->
                adaptive(extra(Wants(true, "smuggling", 0.5))) {
                    goal("smuggling", "the crates go unexamined", predicate = "fare_paid")
                }
            "weight_out_of_range" -> adaptive(listOf(Wants(true, "fare_agreed", 1.5)) + ferrymanDrives.drop(1))
            "threshold_zero" -> adaptive { adapt(threshold = 0) }
            "threshold_over_agenda" -> adaptive { adapt(threshold = 4) }
            "threshold_over_drives" -> adaptive(ferrymanDrives.take(2)) { adapt(threshold = 3) }
            "budget_over_max_beats" -> adaptive { adapt(budget = 13) }
            "budget_over_ceiling" ->
                adaptive {
                    ferrymanTermination(20)
                    adapt(budget = 17)
                }
            "budget_zero" -> adaptive { adapt(budget = 0) }
            "budget_at_max_beats" -> adaptive { adapt(budget = 12) }
            "budget_at_ceiling" ->
                adaptive {
                    ferrymanTermination(20)
                    adapt(budget = 16)
                }
            "threshold_one" -> adaptive { adapt(threshold = 1) }
            "threshold_at_agenda" -> adaptive { adapt(threshold = 3) }
            "weights_at_edges" -> adaptive(listOf(Wants(true, "fare_agreed", 0.0), Wants(false, "flood", 1.0), ferrymanDrives[2]))
            else -> throw IllegalArgumentException("unknown adaptive builder case \"$name\"")
        }

    // The vector file is flat, and the kit has no JSON reader on its test
    // classpath, so its two lists are read by pattern.
    private class Refusal(
        val case: String,
        val path: String,
    )

    private val refusalFile get() = vector("adaptive-builder-refusals.json")

    private fun refuseRows(): List<Refusal> =
        Regex("""\{\s*"case":\s*"([a-z_]+)",\s*"path":\s*"([^"]+)",\s*"rule":\s*"[a-z_]+"\s*}""")
            .findAll(refusalFile)
            .map { Refusal(it.groupValues[1], it.groupValues[2]) }
            .toList()

    private fun acceptCases(): List<String> {
        val list = Regex(""""accept":\s*\[([^\]]*)]""").find(refusalFile)!!.groupValues[1]
        return Regex(""""([a-z_]+)"""").findAll(list).map { it.groupValues[1] }.toList()
    }

    private fun <T> withEmbed(body: (LingaraEmbed) -> T): T {
        val embed = LingaraEmbed.start(EmbedConfig(baseUrl = "http://127.0.0.1:9", streamOnStart = false))
        try {
            return body(embed)
        } finally {
            embed.close()
        }
    }

    // 18.12.26e AC6: the DSL's text, through canonicalDialogue, is both golden
    // vectors, and the core's validation accepts them and every accept row.
    @Test
    fun `adaptive dsl canonicalises to the golden bytes`() {
        val golden = vector("ferryman.adaptive.canonical.json")
        val full = vector("ferryman.adaptive-full.canonical.json")
        assertEquals(golden, adaptive().canonicalJson())
        assertEquals(golden, adaptive { adapt() }.canonicalJson())
        val knowing =
            adaptive {
                knowledge("ferry.knowledge.sqlite", 4, KnowledgeOrder.DISCLOSE)
                adapt(threshold = 2, budget = 3)
            }
        assertEquals(full, knowing.canonicalJson())
        withEmbed { embed ->
            embed.dialogueValidate(golden)
            embed.dialogueValidate(full)
            val accept = acceptCases()
            assertTrue(accept.isNotEmpty())
            accept.forEach { embed.dialogueValidate(case(it).canonicalJson()) }
        }
    }

    // 18.12.26e AC7: every refuse row canonicalises, then dialogueValidate
    // refuses it at the row's path.
    @Test
    fun `adaptive dsl refusals surface at validate`() {
        val rows = refuseRows()
        // Every `refuse` row was read: the pattern cannot silently skip one.
        assertEquals(Regex(""""case":""").findAll(refusalFile).count(), rows.size)
        assertTrue(rows.isNotEmpty())
        withEmbed { embed ->
            for (row in rows) {
                val canonical = case(row.case).canonicalJson()
                val refused = assertFailsWith<EmbedException.Failed>(row.case) { embed.dialogueValidate(canonical) }
                assertTrue(refused.error.message.startsWith("${row.path}:"), "${row.case}: ${refused.error.message}")
            }
        }
        assertFailsWith<IllegalArgumentException> { case("not_a_case") }
    }
}
