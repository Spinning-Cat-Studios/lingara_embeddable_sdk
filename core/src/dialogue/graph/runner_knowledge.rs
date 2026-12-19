//! The runner's hold on a dialogue's `knowledge` file (ADR 18.12.26h §3):
//! set once when a load opens the run, read per turn by the value rule
//! (`facts.rs`) and by nothing else, so no predicate ever sees an entry.

use std::sync::Arc;

use lingara_dialogue_ir::knowledge::CheckedKnowledge;

use super::GraphState;

impl GraphState {
    /// Holds the knowledge a load read, or none.
    pub fn hold_knowledge(&mut self, knowledge: Option<Arc<CheckedKnowledge>>) {
        self.knowledge = knowledge;
    }

    pub fn knowledge(&self) -> Option<&CheckedKnowledge> {
        self.knowledge.as_deref()
    }
}
