//! The row check (ADR 18.12.26a §6): a bad row is skipped and reported, and
//! never makes the file invalid. Only the dialogue's own rows are read.

use std::collections::{BTreeMap, BTreeSet};

use crate::ir::{DialogueIr, FactDecl, FactType, NpcProfile};
use crate::limits::MAX_FACT_STRING_CHARS;
use crate::procedural::ProceduralDialogue;
use crate::text::one_line;
use crate::is_ir_id;

/// The faults a [`CheckedKnowledge`] keeps; the rest are only counted.
pub const MAX_ROW_FAULTS: usize = 8;

/// What the row check reads of a dialogue. Every kind can make one, so an
/// adaptive document passes its procedural base.
#[derive(Debug, Clone, Copy)]
pub struct KnowledgeScope<'a> {
    /// The dialogue's slug: the `dialogue` column every row carries.
    pub id: &'a str,
    pub npcs: &'a [NpcProfile],
    pub facts: &'a [FactDecl],
}

impl<'a> From<&'a DialogueIr> for KnowledgeScope<'a> {
    fn from(ir: &'a DialogueIr) -> Self {
        KnowledgeScope { id: &ir.id, npcs: &ir.npcs, facts: &ir.facts }
    }
}

impl<'a> From<&'a ProceduralDialogue> for KnowledgeScope<'a> {
    fn from(doc: &'a ProceduralDialogue) -> Self {
        KnowledgeScope { id: &doc.id, npcs: &doc.npcs, facts: &doc.facts }
    }
}

/// A row of `npc`. A cell is `None` when it is NULL or of the wrong storage
/// class (SQLite without `STRICT` keeps any).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NpcRow {
    pub dialogue: Option<String>,
    pub npc: Option<String>,
}

/// A row of `entry`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EntryRow {
    pub dialogue: Option<String>,
    pub id: Option<String>,
    pub fact: Option<String>,
    pub body: Option<String>,
}

/// A row of `npc_knows`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KnowsRow {
    pub dialogue: Option<String>,
    pub npc: Option<String>,
    pub entry: Option<String>,
    pub rank: Option<i64>,
}

/// Every row of the three tables, as the reader read them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KnowledgeRows {
    pub npcs: Vec<NpcRow>,
    pub entries: Vec<EntryRow>,
    pub knows: Vec<KnowsRow>,
}

/// A skipped row: its table, its key cells joined by `/` (an absent cell is
/// empty), and why (`cell`, `unknown_npc`, `entry_id`, `undeclared_fact`,
/// `fact_type`, `entry_text`, `dangling_npc`, `dangling_entry`, `rank`).
/// These words are the core's: no server ever sees a row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowFault {
    pub table: &'static str,
    pub key: String,
    pub fault: &'static str,
}

/// A kept `entry` row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownEntry {
    pub fact: String,
    pub body: String,
}

/// What a file holds for one dialogue once its bad rows are skipped.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CheckedKnowledge {
    /// The kept `npc` rows' NPC ids.
    pub npcs: BTreeSet<String>,
    /// The kept `entry` rows, by entry id.
    pub entries: BTreeMap<String, KnownEntry>,
    /// The kept `npc_knows` rows: `(npc, entry)` to `rank`.
    pub knows: BTreeMap<(String, String), u32>,
    /// Every skipped row of this dialogue.
    pub skipped: usize,
    /// The first [`MAX_ROW_FAULTS`] of them.
    pub faults: Vec<RowFault>,
    /// The declared `string` facts any `entry` row names, kept or skipped:
    /// their `default` is withheld (§6), so a skipped row makes an NPC quieter.
    pub governed: BTreeSet<String>,
}

impl CheckedKnowledge {
    fn skip(&mut self, table: &'static str, key: &[&Option<String>], fault: &'static str) {
        self.skipped += 1;
        if self.faults.len() < MAX_ROW_FAULTS {
            let key = key.iter().map(|cell| cell.as_deref().unwrap_or_default()).collect::<Vec<_>>().join("/");
            self.faults.push(RowFault { table, key, fault });
        }
    }
}

/// §6's row check: `npc`, then `entry`, then `npc_knows`, each row in the
/// order given. Rows for another dialogue are neither kept nor counted.
pub fn check_rows(scope: KnowledgeScope<'_>, rows: KnowledgeRows) -> CheckedKnowledge {
    let mut out = CheckedKnowledge::default();
    let ours = |dialogue: &Option<String>| dialogue.as_deref().is_none_or(|d| d == scope.id);
    for row in rows.npcs.iter().filter(|row| ours(&row.dialogue)) {
        npc_row(scope, row, &mut out);
    }
    for row in rows.entries.iter().filter(|row| ours(&row.dialogue)) {
        entry_row(scope, row, &mut out);
    }
    for row in rows.knows.iter().filter(|row| ours(&row.dialogue)) {
        knows_row(row, &mut out);
    }
    out
}

fn npc_row(scope: KnowledgeScope<'_>, row: &NpcRow, out: &mut CheckedKnowledge) {
    let key = [&row.npc];
    match (&row.dialogue, &row.npc) {
        (Some(_), Some(npc)) if scope.npcs.iter().any(|n| &n.id == npc) => {
            out.npcs.insert(npc.clone());
        }
        (Some(_), Some(_)) => out.skip("npc", &key, "unknown_npc"),
        _ => out.skip("npc", &key, "cell"),
    }
}

fn entry_row(scope: KnowledgeScope<'_>, row: &EntryRow, out: &mut CheckedKnowledge) {
    let decl = row.fact.as_deref().and_then(|key| scope.facts.iter().find(|f| f.key == key));
    if let Some(decl) = decl.filter(|d| d.kind == FactType::String) {
        out.governed.insert(decl.key.clone());
    }
    let key = [&row.id];
    let (Some(_), Some(id), Some(fact), Some(body)) = (&row.dialogue, &row.id, &row.fact, &row.body) else {
        return out.skip("entry", &key, "cell");
    };
    let fault = if !is_ir_id(id) {
        Some("entry_id")
    } else if decl.is_none() {
        Some("undeclared_fact")
    } else if decl.is_some_and(|d| d.kind != FactType::String) {
        Some("fact_type")
    } else if body.chars().count() > MAX_FACT_STRING_CHARS || one_line(body).is_err() {
        Some("entry_text")
    } else {
        None
    };
    match fault {
        Some(fault) => out.skip("entry", &key, fault),
        None => {
            out.entries.insert(id.clone(), KnownEntry { fact: fact.clone(), body: body.clone() });
        }
    }
}

fn knows_row(row: &KnowsRow, out: &mut CheckedKnowledge) {
    let key = [&row.npc, &row.entry];
    let (Some(_), Some(npc), Some(entry), Some(rank)) = (&row.dialogue, &row.npc, &row.entry, row.rank) else {
        return out.skip("npc_knows", &key, "cell");
    };
    if !out.npcs.contains(npc) {
        out.skip("npc_knows", &key, "dangling_npc");
    } else if !out.entries.contains_key(entry) {
        out.skip("npc_knows", &key, "dangling_entry");
    } else if let Ok(rank) = u32::try_from(rank) {
        out.knows.insert((npc.clone(), entry.clone()), rank);
    } else {
        out.skip("npc_knows", &key, "rank");
    }
}
