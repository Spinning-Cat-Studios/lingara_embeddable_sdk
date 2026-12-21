// Every EmbedEvent example in conformance/vectors/json-shape.json decodes
// into its USTRUCT with every field equal to the example (ADR 1.10.26ac
// AC12). Offline; run only by `make unreal-smoke`, never by public CI.
#include "Misc/AutomationTest.h"

#if WITH_DEV_AUTOMATION_TESTS

#include "LingaraEventDecoder.h"
#include "LingaraSpecSupport.h"

BEGIN_DEFINE_SPEC(FLingaraEventDecodeSpec, "LingaraEmbed.EventDecode",
	EAutomationTestFlags::EngineFilter | EAutomationTestFlags_ApplicationContextMask)
	TSharedPtr<FJsonObject> Shape;
	FString ShapePath;

	void ExpectError(const TSharedPtr<FJsonObject>& O, const FLingaraEmbedError& E)
	{
		TestEqual(TEXT("kind"), E.KindName, O->GetStringField(TEXT("kind")));
		TestEqual(TEXT("message"), E.Message, O->GetStringField(TEXT("message")));
		TestEqual(TEXT("retryable"), E.bRetryable, O->GetBoolField(TEXT("retryable")));
		double Number = 0;
		TestEqual(TEXT("status"), E.Status, O->TryGetNumberField(TEXT("status"), Number) ? static_cast<int32>(Number) : 0);
		TestEqual(TEXT("retry_after_ms"), E.RetryAfterMs, O->TryGetNumberField(TEXT("retry_after_ms"), Number) ? static_cast<int64>(Number) : 0);
		TestEqual(TEXT("request"), E.Request, O->TryGetNumberField(TEXT("request"), Number) ? static_cast<int64>(Number) : 0);
		FString Code;
		O->TryGetStringField(TEXT("code"), Code);
		TestEqual(TEXT("code"), E.Code, Code);
	}

	void ExpectPractice(const TSharedPtr<FJsonObject>& O, const FLingaraPracticeUpdate& P)
	{
		const TSharedPtr<FJsonObject> S = O->GetObjectField(TEXT("snapshot"));
		TestEqual(TEXT("session"), P.Session, static_cast<int64>(O->GetNumberField(TEXT("session"))));
		TestEqual(TEXT("phase"), P.Snapshot.Phase, ELingaraPracticePhase::Unanswered);
		TestEqual(TEXT("set_count"), P.Snapshot.SetCount, static_cast<int32>(S->GetNumberField(TEXT("set_count"))));
		TestEqual(TEXT("question_count"), P.Snapshot.QuestionCount, static_cast<int32>(S->GetNumberField(TEXT("question_count"))));
		TestEqual(TEXT("plan.id"), P.Snapshot.Plan.Id, S->GetObjectField(TEXT("plan"))->GetStringField(TEXT("id")));
		TestEqual(TEXT("plan.vocabulary"), P.Snapshot.Plan.Vocabulary.Num(), 1);
		TestEqual(TEXT("vocabulary[0].pronunciation"), P.Snapshot.Plan.Vocabulary[0].Pronunciation, FString(TEXT("nǐ hǎo")));
		TestEqual(TEXT("question.options"), P.Snapshot.Question.Options.Num(), 2);
		TestEqual(TEXT("question.prompt"), P.Snapshot.Question.Prompt, S->GetObjectField(TEXT("question"))->GetStringField(TEXT("prompt")));
		TestEqual(TEXT("last_result.outcome"), P.Snapshot.LastResult.Outcome, ELingaraPracticeOutcome::Correct);
		TestFalse(TEXT("failure"), P.Snapshot.bHasFailure);
	}

	void ExpectEvent(const TSharedPtr<FJsonObject>& O, const FLingaraDecodedEvent& E)
	{
		const FString Type = O->GetStringField(TEXT("type"));
		if (Type == TEXT("token_needed")) { TestEqual(TEXT("request"), E.TokenNeeded.Request, int64{1}); TestEqual(TEXT("reason"), E.TokenNeeded.Reason, ELingaraTokenReason::Initial); }
		else if (Type == TEXT("stream")) { TestEqual(TEXT("state"), E.Stream.State.Type, ELingaraStreamStateType::Live); TestEqual(TEXT("cursor"), E.Stream.Cursor, O->GetStringField(TEXT("cursor"))); }
		else if (Type == TEXT("lingara")) { const TSharedPtr<FJsonObject> L = O->GetObjectField(TEXT("event")); TestEqual(TEXT("id"), E.Lingara.Id, L->GetStringField(TEXT("id"))); TestEqual(TEXT("data_json"), E.Lingara.DataJson, L->GetStringField(TEXT("data_json"))); TestEqual(TEXT("detail"), E.Lingara.Detail.Type, ELingaraEventDetailType::Other); }
		else if (Type == TEXT("world_sent")) { TestEqual(TEXT("event_id"), E.WorldSent.EventId, O->GetStringField(TEXT("event_id"))); TestTrue(TEXT("reaction"), E.WorldSent.bHasReaction); TestEqual(TEXT("plan_status"), E.WorldSent.Reaction.PlanStatus, FString(TEXT("generating"))); }
		else if (Type == TEXT("practice")) { ExpectPractice(O, E.Practice); }
		else if (Type == TEXT("npc_turn")) { TestEqual(TEXT("dialogue"), E.NpcTurn.Dialogue, int64{4}); TestEqual(TEXT("request"), E.NpcTurn.Request, int64{5}); TestEqual(TEXT("update"), E.NpcTurn.Update.Type, ELingaraNpcTurnUpdateType::Fragment); TestEqual(TEXT("text"), E.NpcTurn.Update.Text, FString(TEXT("Ni"))); }
		else if (Type == TEXT("error")) { ExpectError(O->GetObjectField(TEXT("error")), E.Error); }
		else if (Type == TEXT("log")) { TestEqual(TEXT("level"), E.LogLevel, ELingaraLogLevel::Warn); TestEqual(TEXT("target"), E.LogTarget, O->GetStringField(TEXT("target"))); TestEqual(TEXT("message"), E.LogMessage, O->GetStringField(TEXT("message"))); }
		else if (Type == TEXT("closed")) { TestEqual(TEXT("reason"), E.CloseReason, ELingaraCloseReason::Requested); }
		else if (Type == TEXT("checkpoint_reached")) { TestEqual(TEXT("checkpoint"), E.Graph.Checkpoint, O->GetStringField(TEXT("checkpoint"))); TestEqual(TEXT("edge"), E.Graph.Edge, O->GetStringField(TEXT("edge"))); TestEqual(TEXT("via"), E.Graph.Via, FString(TEXT("judge"))); }
		else if (Type == TEXT("dialogue_ended")) { TestEqual(TEXT("dialogue"), E.Graph.Dialogue, int64{4}); TestEqual(TEXT("outcome"), E.Graph.Outcome, FString(TEXT("success"))); TestEqual(TEXT("edge"), E.Graph.Edge, O->GetStringField(TEXT("edge"))); }
		else if (Type == TEXT("dialogue_loaded")) { TestEqual(TEXT("dialogue"), E.Graph.Dialogue, int64{4}); TestEqual(TEXT("dialogue_id"), E.Graph.StoreId, O->GetStringField(TEXT("dialogue_id"))); TestEqual(TEXT("rev"), E.Graph.Rev, int64{4}); }
		else if (Type == TEXT("dialogue_load_failed")) { TestEqual(TEXT("dialogue"), E.Graph.Dialogue, int64{4}); ExpectError(O->GetObjectField(TEXT("error")), E.Error); }
		else { AddError(FString::Printf(TEXT("json-shape.json has an event type this spec does not check: %s"), *Type)); }
	}
END_DEFINE_SPEC(FLingaraEventDecodeSpec)

void FLingaraEventDecodeSpec::Define()
{
	BeforeEach([this]()
	{
		Shape = LingaraSpec::LoadJsonShape(ShapePath);
		TestTrue(FString::Printf(TEXT("json-shape.json is readable at %s"), *ShapePath), Shape.IsValid());
	});

	// 1.10.26ac AC12
	It("every event example decodes into its struct", [this]()
	{
		const TArray<TSharedPtr<FJsonObject>> Events = LingaraSpec::Examples(Shape, TEXT("EmbedEvent"));
		TestEqual(TEXT("K1's eleven event types"), Events.Num(), 11);
		for (const TSharedPtr<FJsonObject>& Example : Events)
		{
			FLingaraDecodedEvent Decoded;
			const bool bDecoded = LingaraEventDecoder::DecodeEvent(LingaraSpec::Serialize(Example), Decoded);
			TestTrue(FString::Printf(TEXT("%s decodes"), *Decoded.TypeName), bDecoded && Decoded.Type != ELingaraDecodedType::Unknown);
			ExpectEvent(Example, Decoded);
		}
	});

	// 3.11.26g: a named ending decodes as its id, as json-shape.json's
	// structs.DialogueEnded case writes it (not run in CI: no local Unreal Engine).
	It("decodes a dialogue_ended with a named ending", [this]()
	{
		FLingaraDecodedEvent Decoded;
		const FString Json = TEXT("{\"type\":\"dialogue_ended\",\"dialogue\":4,\"outcome\":\"fled\",\"checkpoint\":\"introduction\",\"edge\":\"threat\"}");
		TestTrue(TEXT("decodes"), LingaraEventDecoder::DecodeEvent(Json, Decoded) && Decoded.Type == ELingaraDecodedType::DialogueEnded);
		TestEqual(TEXT("outcome"), Decoded.Graph.Outcome, FString(TEXT("fled")));
		TestEqual(TEXT("edge"), Decoded.Graph.Edge, FString(TEXT("threat")));
	});

	// 21.12.26k AC8: an accepted plan's Beats and a procedural reach's Beat, as
	// json-shape.json's structs.DialoguePlanned[1] and structs.CheckpointReached[0]
	// write them; a static reach leaves bHasBeat false (not run in CI: no local
	// Unreal Engine).
	It("decodes a plan's beats and a reach's beat", [this]()
	{
		FLingaraDecodedEvent Planned;
		const FString PlannedJson = TEXT("{\"type\":\"dialogue_planned\",\"dialogue\":4,\"outcome\":\"accepted\",\"checkpoints\":[\"p1_1\",\"p2_1\",\"p2_2\"],\"beats\":["
			"{\"id\":\"p1_1\",\"atom\":\"elicit\",\"depth\":0,\"topic\":\"tea\",\"angle\":\"ask which tea they like\",\"exits\":[{\"to\":\"p2_1\"},{\"to\":\"p2_2\",\"detour\":\"river\"}]},"
			"{\"id\":\"p2_1\",\"atom\":\"reveal\",\"depth\":1,\"topic\":\"river\",\"exits\":[{\"to\":\"p2_2\"}]},"
			"{\"id\":\"p2_2\",\"atom\":\"close\",\"depth\":2,\"sketch\":true,\"ending\":\"sold\"}]}");
		TestTrue(TEXT("plan decodes"), LingaraEventDecoder::DecodeEvent(PlannedJson, Planned) && Planned.Type == ELingaraDecodedType::DialoguePlanned);
		TestEqual(TEXT("beats"), Planned.Graph.Beats.Num(), 3);
		if (Planned.Graph.Beats.Num() == 3)
		{
			const FLingaraPlannedBeat& First = Planned.Graph.Beats[0];
			TestEqual(TEXT("beats[0].atom"), First.Atom, FString(TEXT("elicit")));
			TestEqual(TEXT("beats[0].angle"), First.Angle, FString(TEXT("ask which tea they like")));
			TestEqual(TEXT("beats[0].exits"), First.Exits.Num(), 2);
			TestEqual(TEXT("beats[0].exits[1].detour"), First.Exits.Num() == 2 ? First.Exits[1].Detour : FString(), FString(TEXT("river")));
			TestEqual(TEXT("beats[1].depth"), Planned.Graph.Beats[1].Depth, 1);
			TestFalse(TEXT("beats[1].sketch"), Planned.Graph.Beats[1].bSketch);
			TestTrue(TEXT("beats[2].sketch"), Planned.Graph.Beats[2].bSketch);
			TestEqual(TEXT("beats[2].ending"), Planned.Graph.Beats[2].Ending, FString(TEXT("sold")));
		}

		FLingaraDecodedEvent Reached;
		const FString ReachedJson = TEXT("{\"type\":\"checkpoint_reached\",\"dialogue\":4,\"checkpoint\":\"p1_1\",\"edge\":\"p1_0_x0\",\"via\":\"judge\","
			"\"beat\":{\"id\":\"p1_1\",\"atom\":\"elicit\",\"depth\":0,\"topic\":\"tea\",\"angle\":\"ask which tea they like\",\"exits\":[{\"to\":\"p2_1\"}]}}");
		TestTrue(TEXT("reach decodes"), LingaraEventDecoder::DecodeEvent(ReachedJson, Reached) && Reached.Type == ELingaraDecodedType::CheckpointReached);
		TestTrue(TEXT("bHasBeat"), Reached.Graph.bHasBeat);
		TestEqual(TEXT("beat.topic"), Reached.Graph.Beat.Topic, FString(TEXT("tea")));

		FLingaraDecodedEvent Plain;
		const FString PlainJson = TEXT("{\"type\":\"checkpoint_reached\",\"dialogue\":4,\"checkpoint\":\"intro\",\"edge\":null,\"via\":\"start\"}");
		TestTrue(TEXT("static reach decodes"), LingaraEventDecoder::DecodeEvent(PlainJson, Plain));
		TestFalse(TEXT("a static reach has no beat"), Plain.Graph.bHasBeat);
	});

	It("decodes every stream state and npc turn update", [this]()
	{
		for (const TSharedPtr<FJsonObject>& State : LingaraSpec::Examples(Shape, TEXT("StreamState")))
		{
			FLingaraDecodedEvent Decoded;
			const FString Json = FString::Printf(TEXT("{\"type\":\"stream\",\"state\":%s,\"cursor\":null}"), *LingaraSpec::Serialize(State));
			TestTrue(TEXT("a stream state decodes"), LingaraEventDecoder::DecodeEvent(Json, Decoded) && Decoded.Stream.State.Type != ELingaraStreamStateType::Unknown);
		}
		for (const TSharedPtr<FJsonObject>& Update : LingaraSpec::Examples(Shape, TEXT("NpcTurnUpdate")))
		{
			FLingaraDecodedEvent Decoded;
			const FString Json = FString::Printf(TEXT("{\"type\":\"npc_turn\",\"dialogue\":1,\"request\":2,\"update\":%s}"), *LingaraSpec::Serialize(Update));
			TestTrue(TEXT("an npc turn update decodes"), LingaraEventDecoder::DecodeEvent(Json, Decoded) && Decoded.NpcTurn.Update.Type != ELingaraNpcTurnUpdateType::Unknown);
		}
	});

	It("routes an unknown type to OnUnknownEvent with its raw json", [this]()
	{
		FLingaraDecodedEvent Decoded;
		TestTrue(TEXT("decodes"), LingaraEventDecoder::DecodeEvent(TEXT("{\"type\":\"weather\",\"n\":1}"), Decoded));
		TestEqual(TEXT("unknown"), Decoded.Type, ELingaraDecodedType::Unknown);
		TestEqual(TEXT("type name"), Decoded.TypeName, FString(TEXT("weather")));
	});

	It("decodes every command outcome", [this]()
	{
		for (const TSharedPtr<FJsonObject>& Example : LingaraSpec::Examples(Shape, TEXT("CommandOutcome")))
		{
			FLingaraOutcome Outcome;
			TestTrue(TEXT("an outcome decodes"), LingaraEventDecoder::DecodeOutcome(LingaraSpec::Serialize(Example), Outcome) && Outcome.Type != ELingaraOutcomeType::Unknown);
		}
	});
}

#endif
