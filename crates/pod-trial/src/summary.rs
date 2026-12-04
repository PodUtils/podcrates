//! The cells of a summary, from the manifest and all the trials. The runner
//! writes them; the validator computes them again and compares.

use std::collections::BTreeMap;

use crate::manifest::Manifest;
use crate::record::{Cell, Status, Trial};
use crate::stats;

/// One cell for each case of `m`, in its order, from `trials`. A measured
/// case reads each of its trials, not the first `n_ok`: one trial that is
/// not ok makes the cell `failed`. The cases of one oracle group that give
/// more than one checksum are each `failed`.
pub fn cells(m: &Manifest, trials: &[Trial]) -> Vec<Cell> {
    let disagree = oracle_faults(m, trials);
    m.cases
        .iter()
        .map(|case| {
            let mut cell = Cell {
                case: case.id.clone(),
                status: case.status,
                reason: case.reason.clone(),
                n: 0,
                n_ok: 0,
                wall_ns: None,
                metrics: BTreeMap::new(),
            };
            if !case.runs() {
                return cell;
            }
            cell.n = m.runs;
            let mine: Vec<&Trial> = trials.iter().filter(|t| t.case == case.id).collect();
            let ok: Vec<&Trial> = mine.iter().copied().filter(|t| t.ok).collect();
            cell.n_ok = ok.len() as u32;
            let walls: Vec<f64> = ok.iter().filter_map(|t| t.trial.as_ref()).map(|s| s.wall_ns as f64).collect();
            cell.wall_ns = stats::of(&walls);
            let names: std::collections::BTreeSet<&String> = ok.iter().flat_map(|t| t.metrics.keys()).collect();
            for name in names {
                let values: Vec<f64> = ok.iter().filter_map(|t| t.metrics.get(name).copied()).collect();
                if let Some(s) = stats::of(&values) {
                    cell.metrics.insert(name.clone(), s);
                }
            }
            let first_fault = (1..=m.runs).find_map(|run| match mine.iter().find(|t| t.run == run) {
                None => Some(format!("run {run}: no trial")),
                Some(t) if !t.ok => Some(format!("run {run}: {}", t.reason.clone().unwrap_or_else(|| "not ok".into()))),
                Some(_) => None,
            });
            let oracle = case.oracle.as_ref().and_then(|g| disagree.get(g)).cloned();
            match first_fault.or(oracle) {
                Some(why) => {
                    cell.status = Status::Failed;
                    cell.reason = Some(why);
                }
                None => {
                    cell.status = Status::Measured;
                    cell.reason = None;
                }
            }
            cell
        })
        .collect()
}

/// The oracle groups whose ok trials give more than one checksum, each
/// with the words of the fault.
fn oracle_faults(m: &Manifest, trials: &[Trial]) -> BTreeMap<String, String> {
    let mut seen: BTreeMap<&str, BTreeMap<&str, Vec<String>>> = BTreeMap::new();
    for t in trials.iter().filter(|t| t.ok) {
        let (Some(group), Some(sum)) = (m.case(&t.case).and_then(|c| c.oracle.as_deref()), t.checksum.as_deref())
        else {
            continue;
        };
        let by_sum = seen.entry(group).or_default().entry(sum).or_default();
        if !by_sum.contains(&t.case) {
            by_sum.push(t.case.clone());
        }
    }
    seen.into_iter()
        .filter(|(_, by_sum)| by_sum.len() > 1)
        .map(|(group, by_sum)| {
            let parts: Vec<String> =
                by_sum.iter().map(|(sum, cases)| format!("{} gives {sum}", cases.join(", "))).collect();
            (group.to_string(), format!("the oracle group {group} disagrees: {}", parts.join("; ")))
        })
        .collect()
}
