// The event half is a table from each K1 event `type` to its own function
// (ADR 1.10.26ac D5), so no function grows past the complexity budget. Every
// event `type` in ffi/schema/messages.schema.json appears below as a string
// literal; unreal/tools/check_coverage.sh fails the PR that adds one without
// it.
#include "LingaraEventDecoder.h"

#include "LingaraJsonShapes.h"
#include "Serialization/JsonReader.h"
#include "Serialization/JsonSerializer.h"

using namespace LingaraJsonShapes;

namespace
{
	using FDecode = bool (*)(const FObjectPtr&, FLingaraDecodedEvent&);

	FObjectPtr Parse(const FString& Json)
	{
		FObjectPtr Object;
		const TSharedRef<TJsonReader<TCHAR>> Reader = TJsonReaderFactory<TCHAR>::Create(Json);
		return FJsonSerializer::Deserialize(Reader, Object) ? Object : nullptr;
	}

	bool TokenNeeded(const FObjectPtr& O, FLingaraDecodedEvent& Out)
	{
		Out.TokenNeeded.Reason = TokenReason(OptString(O, TEXT("reason")));
		return ReadId(O, TEXT("request"), Out.TokenNeeded.Request);
	}

	bool Stream(const FObjectPtr& O, FLingaraDecodedEvent& Out)
	{
		Out.Stream.Cursor = OptString(O, TEXT("cursor"));
		return ReadStreamState(OptObject(O, TEXT("state")), Out.Stream.State);
	}

	bool Lingara(const FObjectPtr& O, FLingaraDecodedEvent& Out)
	{
		return ReadLingaraEvent(OptObject(O, TEXT("event")), Out.Lingara);
	}

	bool WorldSent(const FObjectPtr& O, FLingaraDecodedEvent& Out)
	{
		if (const FObjectPtr Reaction = OptObject(O, TEXT("reaction")))
		{
			Out.WorldSent.bHasReaction = ReadReaction(Reaction, Out.WorldSent.Reaction);
		}
		return ReadId(O, TEXT("request"), Out.WorldSent.Request) && O->TryGetStringField(TEXT("event_id"), Out.WorldSent.EventId);
	}

	bool Practice(const FObjectPtr& O, FLingaraDecodedEvent& Out)
	{
		return ReadId(O, TEXT("session"), Out.Practice.Session)
			&& ReadPracticeSnapshot(OptObject(O, TEXT("snapshot")), Out.Practice.Snapshot);
	}

	bool NpcTurn(const FObjectPtr& O, FLingaraDecodedEvent& Out)
	{
		return ReadId(O, TEXT("dialogue"), Out.NpcTurn.Dialogue) && ReadId(O, TEXT("request"), Out.NpcTurn.Request)
			&& ReadNpcTurnUpdate(OptObject(O, TEXT("update")), Out.NpcTurn.Update);
	}

	// A plan's beat, the IR's `Beat` (ADR 21.12.26k §1): id, atom and depth are
	// required, as in the IR; the rest are false, empty or none when absent.
	bool ReadPlannedBeat(const FObjectPtr& E, FLingaraPlannedBeat& Beat)
	{
		if (!E.IsValid())
		{
			return false;
		}
		E->TryGetBoolField(TEXT("sketch"), Beat.bSketch);
		Beat.Topic = OptString(E, TEXT("topic"));
		Beat.Goal = OptString(E, TEXT("goal"));
		Beat.Ending = OptString(E, TEXT("ending"));
		Beat.Angle = OptString(E, TEXT("angle"));
		const TArray<TSharedPtr<FJsonValue>>* Exits = nullptr;
		if (E->TryGetArrayField(TEXT("exits"), Exits))
		{
			for (const TSharedPtr<FJsonValue>& Value : *Exits)
			{
				const FObjectPtr X = Value->AsObject();
				FLingaraPlannedExit& Exit = Beat.Exits.AddDefaulted_GetRef();
				X->TryGetStringField(TEXT("to"), Exit.To);
				Exit.Detour = OptString(X, TEXT("detour"));
			}
		}
		return E->TryGetStringField(TEXT("id"), Beat.Id) && E->TryGetStringField(TEXT("atom"), Beat.Atom)
			&& E->TryGetNumberField(TEXT("depth"), Beat.Depth);
	}

	// A procedural reach's beat (ADR 21.12.26k §2); a static reach has none.
	bool CheckpointReached(const FObjectPtr& O, FLingaraDecodedEvent& Out)
	{
		Out.Graph.Edge = OptString(O, TEXT("edge"));
		Out.Graph.Via = OptString(O, TEXT("via"));
		if (const FObjectPtr Beat = OptObject(O, TEXT("beat")))
		{
			Out.Graph.bHasBeat = ReadPlannedBeat(Beat, Out.Graph.Beat);
			if (!Out.Graph.bHasBeat)
			{
				return false;
			}
		}
		return ReadId(O, TEXT("dialogue"), Out.Graph.Dialogue) && O->TryGetStringField(TEXT("checkpoint"), Out.Graph.Checkpoint);
	}

	// An accepted plan's beats (ADR 21.12.26k §2); a kept plan has none.
	bool ReadPlannedBeats(const FObjectPtr& O, TArray<FLingaraPlannedBeat>& Out)
	{
		const TArray<TSharedPtr<FJsonValue>>* Entries = nullptr;
		if (!O->TryGetArrayField(TEXT("beats"), Entries))
		{
			return true;
		}
		for (const TSharedPtr<FJsonValue>& Value : *Entries)
		{
			if (!ReadPlannedBeat(Value->AsObject(), Out.AddDefaulted_GetRef()))
			{
				return false;
			}
		}
		return true;
	}

	// A procedural run's path (ADR 3.11.26j D13); a static end has no `trace`.
	void ReadTrace(const FObjectPtr& O, TArray<FLingaraTracedBeat>& Out)
	{
		const TArray<TSharedPtr<FJsonValue>>* Entries = nullptr;
		if (!O->TryGetArrayField(TEXT("trace"), Entries))
		{
			return;
		}
		for (const TSharedPtr<FJsonValue>& Value : *Entries)
		{
			const FObjectPtr E = Value->AsObject();
			FLingaraTracedBeat& Beat = Out.AddDefaulted_GetRef();
			E->TryGetStringField(TEXT("id"), Beat.Id);
			Beat.Atom = OptString(E, TEXT("atom"));
			Beat.Topic = OptString(E, TEXT("topic"));
			Beat.Goal = OptString(E, TEXT("goal"));
			Beat.Ending = OptString(E, TEXT("ending"));
			Beat.LeftByEdge = OptString(E, TEXT("left_by_edge"));
			Beat.Via = OptString(E, TEXT("via"));
			E->TryGetNumberField(TEXT("entered_turn"), Beat.EnteredTurn);
			E->TryGetNumberField(TEXT("left_turn"), Beat.LeftTurn);
			E->TryGetNumberField(TEXT("plan_seq"), Beat.PlanSeq);
		}
	}

	bool DialogueEnded(const FObjectPtr& O, FLingaraDecodedEvent& Out)
	{
		Out.Graph.Edge = OptString(O, TEXT("edge"));
		// Any ending id, never a closed word set (ADR 3.11.26g §11.3).
		Out.Graph.Outcome = OptString(O, TEXT("outcome"));
		ReadTrace(O, Out.Graph.Trace);
		return ReadId(O, TEXT("dialogue"), Out.Graph.Dialogue) && O->TryGetStringField(TEXT("checkpoint"), Out.Graph.Checkpoint);
	}

	// A procedural run's plan landed (ADR 3.11.26j D9): an absent reason is empty.
	bool DialoguePlanned(const FObjectPtr& O, FLingaraDecodedEvent& Out)
	{
		Out.Graph.Reason = OptString(O, TEXT("reason"));
		O->TryGetStringArrayField(TEXT("checkpoints"), Out.Graph.Checkpoints);
		return ReadPlannedBeats(O, Out.Graph.Beats) && ReadId(O, TEXT("dialogue"), Out.Graph.Dialogue)
			&& O->TryGetStringField(TEXT("outcome"), Out.Graph.Outcome);
	}

	bool DialogueLoaded(const FObjectPtr& O, FLingaraDecodedEvent& Out)
	{
		return ReadId(O, TEXT("dialogue"), Out.Graph.Dialogue) && O->TryGetStringField(TEXT("dialogue_id"), Out.Graph.StoreId)
			&& ReadId(O, TEXT("rev"), Out.Graph.Rev);
	}

	bool DialogueLoadFailed(const FObjectPtr& O, FLingaraDecodedEvent& Out)
	{
		return ReadId(O, TEXT("dialogue"), Out.Graph.Dialogue) && ReadError(OptObject(O, TEXT("error")), Out.Error);
	}

	// ADR 18.12.26h §11: decoded only; a null `detail` reads as empty.
	bool DialogueKnowledge(const FObjectPtr& O, FLingaraDecodedEvent& Out)
	{
		Out.Knowledge.Detail = OptString(O, TEXT("detail"));
		return ReadId(O, TEXT("dialogue"), Out.Knowledge.Dialogue) && O->TryGetStringField(TEXT("database"), Out.Knowledge.Database)
			&& O->TryGetStringField(TEXT("outcome"), Out.Knowledge.Outcome) && ReadId(O, TEXT("skipped"), Out.Knowledge.Skipped);
	}

	// ADR 18.12.26d D7: decoded only; the agenda is written even when empty.
	bool DialogueShifted(const FObjectPtr& O, FLingaraDecodedEvent& Out)
	{
		return ReadId(O, TEXT("dialogue"), Out.Shift.Dialogue) && O->TryGetStringArrayField(TEXT("agenda"), Out.Shift.Agenda)
			&& O->TryGetStringField(TEXT("plan"), Out.Shift.Plan);
	}

	bool Error(const FObjectPtr& O, FLingaraDecodedEvent& Out)
	{
		return ReadError(OptObject(O, TEXT("error")), Out.Error);
	}

	bool Log(const FObjectPtr& O, FLingaraDecodedEvent& Out)
	{
		Out.LogLevel = LogLevel(OptString(O, TEXT("level")));
		Out.LogTarget = OptString(O, TEXT("target"));
		return O->TryGetStringField(TEXT("message"), Out.LogMessage);
	}

	// ADR 30.10.26p: a null `latest` or `message` reads as empty.
	bool UpdateAvailable(const FObjectPtr& O, FLingaraDecodedEvent& Out)
	{
		Out.Update.Latest = OptString(O, TEXT("latest"));
		Out.Update.Message = OptString(O, TEXT("message"));
		return O->TryGetBoolField(TEXT("deprecated"), Out.Update.bDeprecated);
	}

	bool Closed(const FObjectPtr& O, FLingaraDecodedEvent& Out)
	{
		Out.CloseReason = CloseReason(OptString(O, TEXT("reason")));
		return true;
	}

	struct FRow
	{
		const TCHAR* Tag;
		ELingaraDecodedType Type;
		FDecode Decode;
	};

	const FRow GEvents[] = {
		{TEXT("token_needed"), ELingaraDecodedType::TokenNeeded, &TokenNeeded},
		{TEXT("stream"), ELingaraDecodedType::Stream, &Stream},
		{TEXT("lingara"), ELingaraDecodedType::Lingara, &Lingara},
		{TEXT("world_sent"), ELingaraDecodedType::WorldSent, &WorldSent},
		{TEXT("practice"), ELingaraDecodedType::Practice, &Practice},
		{TEXT("npc_turn"), ELingaraDecodedType::NpcTurn, &NpcTurn},
		{TEXT("checkpoint_reached"), ELingaraDecodedType::CheckpointReached, &CheckpointReached},
		{TEXT("dialogue_ended"), ELingaraDecodedType::DialogueEnded, &DialogueEnded},
		{TEXT("dialogue_planned"), ELingaraDecodedType::DialoguePlanned, &DialoguePlanned},
		{TEXT("dialogue_loaded"), ELingaraDecodedType::DialogueLoaded, &DialogueLoaded},
		{TEXT("dialogue_load_failed"), ELingaraDecodedType::DialogueLoadFailed, &DialogueLoadFailed},
		{TEXT("dialogue_knowledge"), ELingaraDecodedType::DialogueKnowledge, &DialogueKnowledge},
		{TEXT("dialogue_shifted"), ELingaraDecodedType::DialogueShifted, &DialogueShifted},
		{TEXT("error"), ELingaraDecodedType::Error, &Error},
		{TEXT("log"), ELingaraDecodedType::Log, &Log},
		{TEXT("update_available"), ELingaraDecodedType::UpdateAvailable, &UpdateAvailable},
		{TEXT("closed"), ELingaraDecodedType::Closed, &Closed},
	};

	bool ReadOutcomeBody(const FObjectPtr& O, FLingaraOutcome& Out)
	{
		const FObjectPtr Snapshot = OptObject(O, TEXT("snapshot"));
		switch (Out.Type)
		{
		case ELingaraOutcomeType::Id:
			return ReadId(O, TEXT("id"), Out.Id);
		case ELingaraOutcomeType::Practice:
			Out.bHasSnapshot = Snapshot.IsValid();
			return !Out.bHasSnapshot || ReadPracticeSnapshot(Snapshot, Out.PracticeSnapshot);
		case ELingaraOutcomeType::Dialogue:
			Out.bHasSnapshot = Snapshot.IsValid();
			return !Out.bHasSnapshot || ReadDialogueSnapshot(Snapshot, Out.DialogueSnapshot);
		default:
			return Out.Type == ELingaraOutcomeType::Done;
		}
	}
}

namespace LingaraEventDecoder
{
	bool DecodeEvent(const FString& Json, FLingaraDecodedEvent& Out)
	{
		const FObjectPtr O = Parse(Json);
		if (!O.IsValid() || !O->TryGetStringField(TEXT("type"), Out.TypeName))
		{
			return false;
		}
		for (const FRow& Row : GEvents)
		{
			if (Out.TypeName == Row.Tag)
			{
				Out.Type = Row.Type;
				return Row.Decode(O, Out);
			}
		}
		Out.Type = ELingaraDecodedType::Unknown;
		return true;
	}

	bool DecodeOutcome(const FString& Json, FLingaraOutcome& Out)
	{
		static const TCHAR* const Words[] = {TEXT("done"), TEXT("id"), TEXT("practice"), TEXT("dialogue")};
		const FObjectPtr O = Parse(Json);
		FString Type;
		if (!O.IsValid() || !O->TryGetStringField(TEXT("type"), Type))
		{
			return false;
		}
		Out.Type = ELingaraOutcomeType::Unknown;
		for (int32 Index = 0; Index < UE_ARRAY_COUNT(Words); ++Index)
		{
			if (Type == Words[Index])
			{
				Out.Type = static_cast<ELingaraOutcomeType>(Index);
			}
		}
		return ReadOutcomeBody(O, Out);
	}

	bool DecodeError(const FString& Json, FLingaraEmbedError& Out)
	{
		return ReadError(Parse(Json), Out);
	}

	bool DecodeStatus(const FString& Json, FLingaraEmbedStatus& Out)
	{
		const FObjectPtr O = Parse(Json);
		if (!O.IsValid() || !ReadStreamState(OptObject(O, TEXT("stream")), Out.Stream))
		{
			return false;
		}
		Out.Cursor = OptString(O, TEXT("cursor"));
		O->TryGetBoolField(TEXT("needs_token"), Out.bNeedsToken);
		O->TryGetBoolField(TEXT("closed"), Out.bClosed);
		return true;
	}
}
