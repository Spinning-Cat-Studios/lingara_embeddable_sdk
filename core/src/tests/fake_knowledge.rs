//! A knowledge source with no file behind it (ADR 18.12.26h §1): a map from
//! file name to what a read answers, a count of reads, and, when a test
//! watches a handle, whether its dialogue map was locked during a read.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};

use lingara_dialogue_ir::knowledge::{EntryRow, KnowledgeRows, KnowsRow, NpcRow, schema_tables};

use crate::knowledge::{KnowledgeSource, RawKnowledge, SourceFault};
use crate::shared::Shared;
use crate::sync::lock;

#[derive(Default)]
pub struct FakeKnowledge {
    files: Mutex<HashMap<String, Result<RawKnowledge, SourceFault>>>,
    reads: AtomicUsize,
    /// The `dialogue` each read named, in order.
    dialogues: Mutex<Vec<String>>,
    watched: Mutex<Weak<Shared>>,
    locked_during_read: AtomicBool,
}

impl FakeKnowledge {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// What a read of `database` answers from now on. An unnamed file is `Missing`.
    pub fn put(&self, database: &str, answer: Result<RawKnowledge, SourceFault>) {
        lock(&self.files).insert(database.to_owned(), answer);
    }

    pub fn reads(&self) -> usize {
        self.reads.load(Ordering::SeqCst)
    }

    pub fn dialogues(&self) -> Vec<String> {
        lock(&self.dialogues).clone()
    }

    /// Records, on each read, whether `shared`'s dialogue map was locked.
    pub fn watch(&self, shared: &Arc<Shared>) {
        *lock(&self.watched) = Arc::downgrade(shared);
    }

    pub fn locked_during_read(&self) -> bool {
        self.locked_during_read.load(Ordering::SeqCst)
    }
}

impl KnowledgeSource for FakeKnowledge {
    fn read(&self, database: &str, dialogue: &str) -> Result<RawKnowledge, SourceFault> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        lock(&self.dialogues).push(dialogue.to_owned());
        if let Some(shared) = lock(&self.watched).upgrade() {
            let locked = shared.dialogues.locked();
            self.locked_during_read.fetch_or(locked, Ordering::SeqCst);
        }
        lock(&self.files).get(database).cloned().unwrap_or(Err(SourceFault::Missing))
    }
}

/// A good file: C0's four tables, its schema row, and `rows`.
pub fn good(rows: KnowledgeRows) -> Result<RawKnowledge, SourceFault> {
    Ok(RawKnowledge { tables: schema_tables(), schema_row: Some("knowledge.v1".into()), rows })
}

fn some(text: &str) -> Option<String> {
    Some(text.to_owned())
}

/// Rows for `dialogue`: each NPC, then each `(npc, entry id, fact, body, rank)`.
pub fn rows(dialogue: &str, npcs: &[&str], known: &[(&str, &str, &str, &str, i64)]) -> KnowledgeRows {
    let npcs = npcs.iter().map(|npc| NpcRow { dialogue: some(dialogue), npc: some(npc) }).collect();
    let mut out = KnowledgeRows { npcs, ..KnowledgeRows::default() };
    for &(npc, id, fact, body, rank) in known {
        if !out.entries.iter().any(|e| e.id.as_deref() == Some(id)) {
            out.entries.push(EntryRow { dialogue: some(dialogue), id: some(id), fact: some(fact), body: some(body) });
        }
        out.knows.push(KnowsRow { dialogue: some(dialogue), npc: some(npc), entry: some(id), rank: Some(rank) });
    }
    out
}
