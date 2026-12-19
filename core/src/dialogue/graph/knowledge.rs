//! A dialogue's `knowledge` file, read once per load (ADR 18.12.26h §3, §6):
//! opened, read, checked with C0's validator and closed inside [`open`], so
//! the run holds only the checked rows and never a handle. Called at the two
//! places a document is opened, and never under the dialogue map's lock.

use std::sync::Arc;

use lingara_dialogue_ir::Document;
use lingara_dialogue_ir::knowledge::{CheckedKnowledge, Knowledge, KnowledgeFault, KnowledgeScope, check_rows, check_tables};

use crate::dialogue::graph::{Step, log};
use crate::knowledge::{KnowledgeSource, SourceFault};
use crate::limits::KNOWLEDGE_ROWS_MAX;
use crate::types::{KnowledgeOutcome, LogLevel};

/// What one load read: the steps it emits first, and the knowledge the run
/// holds when the file was good.
#[derive(Default)]
pub(crate) struct Read {
    pub steps: Vec<Step>,
    pub knowledge: Option<Arc<CheckedKnowledge>>,
}

/// The document's `knowledge` member and the scope its rows are checked
/// over; `None` for a document without one.
pub(crate) fn reference(doc: &Document) -> Option<(&Knowledge, KnowledgeScope<'_>)> {
    match doc {
        Document::Static(ir) => ir.knowledge.as_ref().map(|k| (k, KnowledgeScope::from(ir))),
        Document::Procedural(doc) => doc.knowledge.as_ref().map(|k| (k, KnowledgeScope::from(doc))),
    }
}

/// Reads `doc`'s file through `source`. A document without `knowledge`
/// reads nothing and emits nothing; one with it emits one
/// `DialogueKnowledge` step, then the first row faults as `warn` lines.
pub(crate) fn open(source: &dyn KnowledgeSource, doc: &Document) -> Read {
    let Some((reference, scope)) = reference(doc) else { return Read::default() };
    read(source, reference, scope)
}

/// [`open`] over a reference and its scope, for a kind [`reference`] does
/// not cover (an adaptive document passes its base's, §7).
pub(crate) fn read(source: &dyn KnowledgeSource, reference: &Knowledge, scope: KnowledgeScope<'_>) -> Read {
    let database = reference.database.clone();
    let step = |outcome, skipped, detail| Step::Knowledge { database: database.clone(), outcome, skipped, detail };
    let raw = match source.read(&reference.database, scope.id) {
        Ok(raw) => raw,
        Err(fault) => {
            let (outcome, detail) = outcome_of(fault);
            return Read { steps: vec![step(outcome, 0, detail)], knowledge: None };
        }
    };
    if let Err(fault) = check_tables(&raw.tables, raw.schema_row.as_deref()) {
        return Read { steps: vec![step(KnowledgeOutcome::Invalid, 0, Some(describe(&fault)))], knowledge: None };
    }
    let checked = check_rows(scope, raw.rows);
    let skipped = u32::try_from(checked.skipped).unwrap_or(u32::MAX);
    let mut steps = vec![step(KnowledgeOutcome::Loaded, skipped, None)];
    steps.extend(checked.faults.iter().map(|f| {
        log(LogLevel::Warn, format!("knowledge `{database}` skipped a `{}` row ({}): {}", f.table, f.key, f.fault))
    }));
    Read { steps, knowledge: Some(Arc::new(checked)) }
}

fn outcome_of(fault: SourceFault) -> (KnowledgeOutcome, Option<String>) {
    match fault {
        SourceFault::NoDirectory => (KnowledgeOutcome::NoDirectory, None),
        SourceFault::Unsupported => (KnowledgeOutcome::Unsupported, None),
        SourceFault::Missing => (KnowledgeOutcome::Missing, None),
        SourceFault::Unreadable(why) => (KnowledgeOutcome::Invalid, Some(why)),
        SourceFault::TooManyRows(table) => {
            (KnowledgeOutcome::Invalid, Some(format!("`{table}` holds more than {KNOWLEDGE_ROWS_MAX} rows for this dialogue")))
        }
    }
}

#[cfg(test)]
impl crate::dialogue::Dialogues {
    /// Whether the dialogue map's lock is held now: a test's proof that a
    /// read ran outside it (AC8). Here, a child of `dialogue`, so it reaches
    /// the private map without widening it.
    pub(crate) fn locked(&self) -> bool {
        self.map.try_lock().is_err()
    }
}

fn describe(fault: &KnowledgeFault) -> String {
    match fault {
        KnowledgeFault::Table { table, column: None } => format!("the table `{table}` is missing"),
        KnowledgeFault::Table { table, column: Some(column) } => format!("the column `{table}.{column}` is not as knowledge.v1 declares it"),
        KnowledgeFault::Version => "lingara_meta's `schema` row is not `knowledge.v1`".to_owned(),
    }
}
