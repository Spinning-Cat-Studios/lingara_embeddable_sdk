//! Which entries a turn gets (ADR 18.12.26a §7). Pure, so every reader fills
//! the same keys from the same file.

use super::KnowledgeOrder;
use super::rows::CheckedKnowledge;

/// One filled key: the fact, the entry chosen for it, and the entry's body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selected {
    pub key: String,
    pub entry: String,
    pub body: String,
}

/// The keys `npc` fills this turn, in the order they were filled.
///
/// `keys` is the checkpoint's or beat's `may_disclose`, in order, minus the
/// keys the game has set; a key left out is never filled. Each key gets the
/// lowest-`rank` entry the NPC knows for it, ties by entry id in byte order.
/// Under [`KnowledgeOrder::Rank`] keys are filled by that rank, ties in
/// `keys` order; under [`KnowledgeOrder::Disclose`] in `keys` order. At most
/// `max_entries` keys are filled, and a key with no entry is skipped.
pub fn select(checked: &CheckedKnowledge, npc: &str, keys: &[&str], max_entries: u8, order: KnowledgeOrder) -> Vec<Selected> {
    let mut chosen: Vec<(u32, Selected)> = keys.iter().filter_map(|key| best_entry(checked, npc, key)).collect();
    if order == KnowledgeOrder::Rank {
        // A stable sort keeps `keys` order between equal ranks.
        chosen.sort_by_key(|(rank, _)| *rank);
    }
    chosen.into_iter().take(usize::from(max_entries)).map(|(_, selected)| selected).collect()
}

/// The entry `npc` knows for `key` with the lowest `(rank, entry id)`.
fn best_entry(checked: &CheckedKnowledge, npc: &str, key: &str) -> Option<(u32, Selected)> {
    let known = checked.knows.iter().filter(|((n, _), _)| n == npc);
    let for_key = known.filter_map(|((_, entry), rank)| checked.entries.get(entry).filter(|e| e.fact == key).map(|e| (*rank, entry, e)));
    let (rank, entry, known) = for_key.min_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)))?;
    Some((rank, Selected { key: key.into(), entry: entry.clone(), body: known.body.clone() }))
}
