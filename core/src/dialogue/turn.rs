//! One turn in flight (D8): `Opened` when the headers are in, B3's frames
//! in order, and, for a graph, N2's `transition` held until `done` (ADR
//! 28.10.26f D5). A procedural run's plan answer that lands mid-turn is
//! applied in `end_turn`, after the held crossing (ADR 3.11.26j D3).

use std::sync::Arc;

use serde_json::Value;

use crate::api::TurnFrame;
use crate::dialogue::graph;
use crate::dialogue::graph::procedural::Finished;
use crate::error::EmbedError;
use crate::shared::Shared;
use crate::types::{DialogueId, DialoguePhase, EmbedEvent, LogLevel, NpcTurnUpdate, RequestId};

/// What a turn has received so far: the reply, the transition it holds, and
/// the topic A1's judge named (ADR 18.12.26d D3), held until `done` too.
#[derive(Default)]
struct Received {
    reply: String,
    held: Option<(String, String)>,
    topic: Option<String>,
}

async fn on_frame(shared: &Shared, dialogue: DialogueId, request: RequestId, frame: TurnFrame, got: &mut Received) {
    let update = |update| EmbedEvent::NpcTurn { dialogue, request, update };
    match frame {
        TurnFrame::Delta(text) => {
            got.reply.push_str(&text);
            shared.outbox.send(update(NpcTurnUpdate::Fragment { text })).await;
        }
        TurnFrame::Notice { code, message } => shared.outbox.send(update(NpcTurnUpdate::Notice { code, message })).await,
        TurnFrame::Transition { edge, to } if got.held.is_none() => got.held = Some((edge, to)),
        TurnFrame::Transition { edge, .. } => shared.diag.warn(graph::TARGET, format!("a second transition in one turn (over `{edge}`) was ignored")),
        TurnFrame::Topic { id } if got.topic.is_none() => got.topic = Some(id),
        TurnFrame::Topic { id } => shared.diag.warn(graph::TARGET, format!("a second topic in one turn (`{id}`) was ignored")),
        TurnFrame::Other => {}
    }
}

/// One turn: `Opened` when the headers are in, then the frames in order.
pub(super) async fn turn(shared: Arc<Shared>, dialogue: DialogueId, request: RequestId, body: Value) {
    let mut frames = match shared.api.dialogue_turn(body).await {
        Ok(frames) => frames,
        Err(error) => return end_turn(&shared, dialogue, request, Err(error)).await,
    };
    let current = shared.dialogues.with(dialogue, |d| {
        let current = d.turn.as_ref().is_some_and(|t| t.request == request);
        if current {
            d.phase = DialoguePhase::Streaming;
        }
        Ok(current)
    });
    if current != Ok(true) {
        return;
    }
    shared.outbox.send(EmbedEvent::NpcTurn { dialogue, request, update: NpcTurnUpdate::Opened }).await;
    let mut got = Received::default();
    let result = loop {
        match frames.next().await {
            Some(Ok(frame)) => on_frame(&shared, dialogue, request, frame, &mut got).await,
            Some(Err(error)) => break Err(error),
            None => break Ok(got),
        }
    };
    end_turn(&shared, dialogue, request, result).await;
}

/// The judge's topic, if the turn sent it; one it did not send is ignored
/// with a warn line and read as no topic, as an unsent edge is (D3).
fn sent_topic<'a>(sent: &[String], id: &'a str, steps: &mut Vec<graph::Step>) -> Option<&'a str> {
    if sent.iter().any(|s| s == id) {
        return Some(id);
    }
    steps.push(graph::log(LogLevel::Warn, format!("a topic the turn did not send (`{id}`) was ignored")));
    None
}

/// Back to `Idle`. Only a finished turn moves the window, and only it
/// crosses, after `Finished`: its held transition, or, when it held none, the
/// exit its topic answers (ADR 23.12.26a §2). A transition the graph refuses
/// is still the judge's choice, so the topic does not stand in for it. A
/// failed turn leaves both as they were, so saying the line again sends the
/// same state. Then the settle point: for a procedural run, a plan answer held
/// during the turn is applied after the crossing (ADR 3.11.26j D3).
async fn end_turn(shared: &Arc<Shared>, dialogue: DialogueId, request: RequestId, result: Result<Received, EmbedError>) {
    let ended = shared.dialogues.with(dialogue, |d| {
        let Some(turn) = d.turn.take_if(|t| t.request == request) else { return Ok(None) };
        d.phase = DialoguePhase::Idle;
        let before = d.here();
        let mut steps = Vec::new();
        let mut topic = None;
        if let Ok(got) = &result {
            d.window.push_turn(&turn.line, &got.reply);
            if let (Some(graph), Some((edge, to))) = (d.graph.as_mut(), &got.held) {
                steps = graph.apply_judged(&turn.sent, edge, to);
            }
            topic = got.topic.as_deref().and_then(|id| sent_topic(&turn.topics, id, &mut steps));
            if got.held.is_none() {
                steps.extend(d.cross_on_topic(&turn.sent, topic));
            }
        }
        Ok(Some(d.settle(&before, steps, result.is_ok().then_some(Finished { topic }))))
    });
    let Ok(Some((steps, plan))) = ended else { return };
    let event = match result {
        Ok(got) => EmbedEvent::NpcTurn { dialogue, request, update: NpcTurnUpdate::Finished { text: got.reply } },
        Err(error) => EmbedEvent::Error { error: error.with_request(request) },
    };
    shared.outbox.send(event).await;
    graph::emit(shared, dialogue, steps);
    plan.into_iter().for_each(|body| graph::procedural::plan::spawn(shared, dialogue, body));
}
