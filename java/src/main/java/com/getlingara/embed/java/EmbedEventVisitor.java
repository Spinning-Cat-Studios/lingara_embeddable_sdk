package com.getlingara.embed.java;

import com.getlingara.embed.EmbedEvent;

/**
 * One method per {@link EmbedEvent} subclass, for {@link LingaraEmbedJava#visit}: Java 17 has no
 * pattern matching for {@code switch} over a sealed hierarchy, so this is its exhaustive dispatch
 * (ADR 1.10.26ae D4). {@code unknown} is a variant of a newer core.
 *
 * @param <R> what each method returns
 */
public interface EmbedEventVisitor<R> {
  R tokenNeeded(EmbedEvent.TokenNeeded event);

  R stream(EmbedEvent.Stream event);

  R lingara(EmbedEvent.Lingara event);

  R worldSent(EmbedEvent.WorldSent event);

  R practice(EmbedEvent.Practice event);

  R npcTurn(EmbedEvent.NpcTurn event);

  R checkpointReached(EmbedEvent.CheckpointReached event);

  /** The story ended; a procedural run's {@code getTrace()} is the path it took (ADR 3.11.26j). */
  R dialogueEnded(EmbedEvent.DialogueEnded event);

  /** A procedural run's plan landed: accepted, or kept with why (ADR 3.11.26j D9). */
  R dialoguePlanned(EmbedEvent.DialoguePlanned event);

  /** A stored dialogue's revision is loaded (ADR 28.10.26i); {@code checkpointReached} follows. */
  R dialogueLoaded(EmbedEvent.DialogueLoaded event);

  /** A stored dialogue could not load; its id is gone. */
  R dialogueLoadFailed(EmbedEvent.DialogueLoadFailed event);

  /**
   * Once per load of a dialogue with {@code knowledge} (ADR 18.12.26h): what its file held, or why
   * the run goes on without it.
   */
  R dialogueKnowledge(EmbedEvent.DialogueKnowledge event);

  /** An adaptive run's agenda moved (ADR 18.12.26d D7); {@code plan} names the planner's state. */
  R dialogueShifted(EmbedEvent.DialogueShifted event);

  R error(EmbedEvent.Error event);

  R log(EmbedEvent.Log event);

  /**
   * Once per handle: this build's embed version has a newer or better one (ADR 30.10.26p). Log it;
   * never draw it for the player.
   */
  R updateAvailable(EmbedEvent.UpdateAvailable event);

  R closed(EmbedEvent.Closed event);

  R unknown(EmbedEvent.Unknown event);
}
