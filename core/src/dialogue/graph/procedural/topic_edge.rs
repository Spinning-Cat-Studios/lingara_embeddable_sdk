//! The exit a topic answers (ADR 23.12.26a). The turn judge can name the topic
//! the player spoke of and, in the same verdict, no exit, though the beat's
//! exit asks for just that. When it does, the core crosses the exit itself, so
//! the contradiction cannot hold a run still. Only an adaptive run sends
//! topics, so only an adaptive run moves this way.

use lingara_dialogue_ir::procedural::{AtomKind, Beat, Exit, PlanFragment};

use crate::dialogue::Dialogue;
use crate::dialogue::graph::{Step, log};
use crate::types::LogLevel;

/// The exit of `beat` that `topic` answers: an Elicit's done exit on its own
/// topic, else the first detour onto the topic, else an Open's way out.
fn answered<'a>(frontier: &PlanFragment, beat: &'a Beat, topic: &str) -> Option<&'a Exit> {
    if beat.atom == AtomKind::Elicit && beat.topic.as_deref() == Some(topic) {
        return beat.done_exit();
    }
    let detour = beat.exits.iter().find(|exit| exit.detour.as_deref() == Some(topic));
    detour.or_else(|| way_out(frontier, beat))
}

/// An Open's done exit: a player who raises any of the character's subjects
/// has said why they are here. Not onto a Close: naming a subject is not a
/// goodbye, and a Close has no way back.
fn way_out<'a>(frontier: &PlanFragment, beat: &'a Beat) -> Option<&'a Exit> {
    let done = beat.done_exit().filter(|_| beat.atom == AtomKind::Open)?;
    let next = frontier.beat(&done.to)?;
    (next.atom != AtomKind::Close).then_some(done)
}

impl Dialogue {
    /// Crosses the exit `topic` answers, after a finished turn that held no
    /// transition: `sent` is the edges that turn offered, and `topic` one it
    /// sent. The edge is found by its target, which W8 gives to one exit only,
    /// so the crate's edge-id suffixes stay its own. None matches on a
    /// Practise's `_again`, which does not offer its beat's detour.
    pub(in crate::dialogue) fn cross_on_topic(&mut self, sent: &[String], topic: Option<&str>) -> Vec<Step> {
        let (Some(graph), Some(run), Some(topic)) = (self.graph.as_mut(), self.procedural.as_ref(), topic) else { return Vec::new() };
        let Some(beat) = run.beat_here(&graph.current().id) else { return Vec::new() };
        let Some(exit) = answered(&run.frontier, &beat, topic) else { return Vec::new() };
        let offered = graph.current().edges.iter().find(|edge| edge.to == exit.to && sent.contains(&edge.id));
        let Some(edge) = offered.map(|edge| edge.id.clone()) else { return Vec::new() };
        let mut steps = graph.apply_judged(sent, &edge, &exit.to);
        steps.push(log(LogLevel::Info, format!("crossed `{edge}` on the topic `{topic}`: the judge named the topic and no edge")));
        steps
    }
}
