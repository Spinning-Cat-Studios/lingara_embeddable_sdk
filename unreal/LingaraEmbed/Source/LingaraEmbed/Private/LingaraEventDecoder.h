// K1's JSON into the plugin's USTRUCTs (ADR 1.10.26ac D5): the event half,
// one function per K1 event `type`, and the answer half (CommandOutcome,
// EmbedError, EmbedStatus). Hand-written over FJsonObject, never
// FJsonObjectConverter: K1's snake_case keys do not match PascalCase
// properties, and the converter would miss them silently.
#pragma once

#include "CoreMinimal.h"
#include "LingaraEventTypes.h"

enum class ELingaraDecodedType : uint8
{
	TokenNeeded, Stream, Lingara, WorldSent, Practice, NpcTurn, CheckpointReached, DialogueEnded, DialoguePlanned, DialogueLoaded, DialogueLoadFailed, DialogueKnowledge, DialogueShifted, Error, Log, UpdateAvailable, Closed, Unknown
};

// One beat of a procedural run's path (ADR 3.11.26j D13): ids and counters,
// never text. An absent member is empty; an open beat's LeftTurn is -1.
struct FLingaraTracedBeat
{
	FString Id;
	FString Atom;
	FString Topic;
	FString Goal;
	FString Ending;
	FString LeftByEdge;
	FString Via;
	int64 EnteredTurn = 0;
	int64 LeftTurn = -1;
	int64 PlanSeq = 0;
};

// A way out of a plan's beat, one level deeper: an empty Detour is the done
// exit, a topic id a player-led branch on that topic (ADR 21.12.26k).
struct FLingaraPlannedExit
{
	FString To;
	FString Detour;
};

// One beat of a procedural plan, the IR's `Beat` (ADR 21.12.26k §1). An
// absent optional member is empty, an absent sketch false; Depth widens the
// IR's u8, as the trace's counters are widened.
struct FLingaraPlannedBeat
{
	FString Id;
	FString Atom;
	int32 Depth = 0;
	bool bSketch = false;
	FString Topic;
	FString Goal;
	FString Ending;
	FString Angle;
	TArray<FLingaraPlannedExit> Exits;
};

// A graph dialogue's story step (ADR 28.10.26f): `checkpoint_reached` sets
// Via, `dialogue_ended` sets Outcome, the ending's id as the dialogue
// declares it or "abandoned" (ADR 3.11.26g §11.3); an absent edge is empty. A stored
// dialogue's `dialogue_loaded` sets StoreId and Rev, and its
// `dialogue_load_failed` sets Dialogue and the event's Error (ADR 28.10.26i).
// A procedural run's `dialogue_ended` also sets Trace, and its
// `dialogue_planned` sets Outcome (`accepted` or `kept`), Checkpoints and
// Reason (ADR 3.11.26j). An accepted plan also sets Beats, and a procedural
// reach sets Beat and bHasBeat (ADR 21.12.26k). No delegate carries it until
// K2 types it.
struct FLingaraGraphStep
{
	int64 Dialogue = 0;
	FString Checkpoint;
	FString Edge;
	FString Via;
	FString Outcome;
	FString StoreId;
	int64 Rev = 0;
	FString Reason;
	TArray<FString> Checkpoints;
	TArray<FLingaraTracedBeat> Trace;
	TArray<FLingaraPlannedBeat> Beats;
	bool bHasBeat = false;
	FLingaraPlannedBeat Beat;
};

// What a load found of its dialogue's `knowledge` file (ADR 18.12.26h §6):
// Outcome is `loaded`, `no_directory`, `missing`, `invalid` or
// `unsupported`; an absent Detail is empty. Decoded only: this plugin sets no
// knowledge directory yet, so a dialogue with `knowledge` says
// `no_directory`. No delegate carries it until K2 types it.
struct FLingaraDialogueKnowledge
{
	int64 Dialogue = 0;
	FString Database;
	FString Outcome;
	int64 Skipped = 0;
	FString Detail;
};

// An adaptive run's agenda moved (ADR 18.12.26d D7): Agenda is its drive ids
// in order, empty when every drive is settled; Plan is `off`, `in_flight`,
// `carried`, `spent` or `asked`. No delegate carries it until K2 types it.
struct FLingaraDialogueShift
{
	int64 Dialogue = 0;
	TArray<FString> Agenda;
	FString Plan;
};

// One polled event. Only the member its Type names is filled.
struct FLingaraDecodedEvent
{
	ELingaraDecodedType Type = ELingaraDecodedType::Unknown;
	FString TypeName;
	FLingaraTokenNeeded TokenNeeded;
	FLingaraStreamChange Stream;
	FLingaraEvent Lingara;
	FLingaraWorldSent WorldSent;
	FLingaraPracticeUpdate Practice;
	FLingaraNpcTurn NpcTurn;
	FLingaraGraphStep Graph;
	FLingaraDialogueKnowledge Knowledge;
	FLingaraDialogueShift Shift;
	FLingaraEmbedError Error;
	ELingaraLogLevel LogLevel = ELingaraLogLevel::Info;
	FString LogTarget;
	FString LogMessage;
	FLingaraUpdateAvailable Update;
	ELingaraCloseReason CloseReason = ELingaraCloseReason::Unknown;
};

enum class ELingaraOutcomeType : uint8 { Done, Id, Practice, Dialogue, Unknown };

// K1's CommandOutcome.
struct FLingaraOutcome
{
	ELingaraOutcomeType Type = ELingaraOutcomeType::Unknown;
	int64 Id = 0;
	bool bHasSnapshot = false;
	FLingaraPracticeSnapshot PracticeSnapshot;
	FLingaraDialogueSnapshot DialogueSnapshot;
};

namespace LingaraEventDecoder
{
	// True with Type Unknown for a `type` this plugin does not know (the
	// caller routes it to OnUnknownEvent). False when the text is not a JSON
	// object, or a known type's body does not decode; TypeName is still set.
	LINGARAEMBED_API bool DecodeEvent(const FString& Json, FLingaraDecodedEvent& Out);

	LINGARAEMBED_API bool DecodeOutcome(const FString& Json, FLingaraOutcome& Out);
	LINGARAEMBED_API bool DecodeError(const FString& Json, FLingaraEmbedError& Out);
	LINGARAEMBED_API bool DecodeStatus(const FString& Json, FLingaraEmbedStatus& Out);
}
