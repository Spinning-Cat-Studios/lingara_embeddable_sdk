//! Both builders' `knowledge` setters (ADR 18.12.26a §8): naming a database
//! makes the document `dialogue.v3`. The name pattern and the range are the
//! crate's own checks, which `build()` runs.

use crate::knowledge::{Knowledge, KnowledgeOrder};

use super::{Dialogue, Procedural};

/// `knowledge` with `max_entries` and any order already set kept.
fn set(current: &mut Option<Knowledge>, database: &str, max_entries: u8) {
    let order = current.as_ref().map(|k| k.order).unwrap_or_default();
    *current = Some(Knowledge { order, ..Knowledge::new(database, max_entries) });
}

fn set_order(current: &mut Option<Knowledge>, order: KnowledgeOrder) {
    if let Some(knowledge) = current {
        knowledge.order = order;
    }
}

impl Dialogue {
    /// The `knowledge.v1` database the NPCs know their facts from, and the
    /// most facts it fills in one turn: the dialogue is then `dialogue.v3`.
    pub fn knowledge(mut self, database: &str, max_entries: u8) -> Self {
        set(&mut self.ir.knowledge, database, max_entries);
        self
    }

    /// Which keys a turn fills first; `rank` unless set. Call after [`Dialogue::knowledge`].
    pub fn knowledge_order(mut self, order: KnowledgeOrder) -> Self {
        set_order(&mut self.ir.knowledge, order);
        self
    }
}

impl Procedural {
    /// The `knowledge.v1` database the NPCs know their facts from, and the
    /// most facts it fills in one turn: the document is then `dialogue.v3`.
    pub fn knowledge(mut self, database: &str, max_entries: u8) -> Self {
        set(&mut self.doc.knowledge, database, max_entries);
        self
    }

    /// Which keys a turn fills first; `rank` unless set. Call after [`Procedural::knowledge`].
    pub fn knowledge_order(mut self, order: KnowledgeOrder) -> Self {
        set_order(&mut self.doc.knowledge, order);
        self
    }
}
