//! D2's restore check for an adaptive run's saved progress (ADR 18.12.26d):
//! A0 makes the model's types `deny_unknown_fields` but exports no check
//! against a document, so this is the core's, against `NpcModel::start`. It
//! guards the budget and the model's shape, not its arithmetic: a model no
//! sequence of steps could reach still passes, because the step's constants
//! are A0's. Such a model can change which beats the planner prefers, never
//! how many plans the run asks.

use lingara_dialogue_ir::AdaptiveDialogue;
use lingara_dialogue_ir::adaptive::NpcModel;
use lingara_dialogue_ir::limits::{MAX_AGENDA, SCORE_SCALE};

/// D2's restore check against `NpcModel::start`: the model's shape and the
/// budget, not its arithmetic (A0's step constants stay A0's).
pub(super) fn checked(doc: &AdaptiveDialogue, model: &NpcModel, shifts: u8, met: &[String]) -> Result<(), String> {
    let start = NpcModel::start(doc);
    let drives = &start.drives;
    let same_drives = model.drives.len() == drives.len() && model.drives.iter().zip(drives).all(|(d, s)| d.id == s.id && d.base == s.base);
    if !same_drives {
        return Err("its drives are not the document's, in order, with their bases".into());
    }
    if model.drives.iter().any(|d| d.score > SCORE_SCALE || (d.settled && d.score > 0)) {
        return Err(format!("a drive scores over {SCORE_SCALE}, or a settled drive above 0"));
    }
    if !model.topics.iter().map(|t| &t.id).eq(start.topics.iter().map(|t| &t.id)) {
        return Err("its topics are not the document's, in order".into());
    }
    agendas(model)?;
    let budget = doc.adaptive.adapt.budget(doc.base.procedural.termination.max_beats);
    if shifts > budget {
        return Err(format!("{shifts} shifts is over the budget of {budget}"));
    }
    let declared = |id: &String| doc.base.procedural.goals.iter().any(|g| &g.id == id);
    if !met.iter().all(declared) || repeats(met) {
        return Err("`met` holds an undeclared or repeated goal".into());
    }
    Ok(())
}

/// `agenda` and `carried`: at most `MAX_AGENDA` drive ids each, each once;
/// the agenda only unsettled drives scoring above 0.
fn agendas(model: &NpcModel) -> Result<(), String> {
    let drive = |id: &String| model.drives.iter().find(|d| &d.id == id);
    for list in [&model.agenda, &model.carried] {
        if list.len() > MAX_AGENDA || repeats(list) || !list.iter().all(|id| drive(id).is_some()) {
            return Err(format!("an agenda holds more than {MAX_AGENDA}, an unknown drive or a repeat"));
        }
    }
    if model.agenda.iter().filter_map(drive).any(|d| d.settled || d.score == 0) {
        return Err("the agenda holds a settled or zero-scored drive".into());
    }
    Ok(())
}

fn repeats(ids: &[String]) -> bool {
    ids.iter().enumerate().any(|(i, id)| ids[..i].contains(id))
}
