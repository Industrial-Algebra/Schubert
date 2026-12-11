// Copyright (C) 2026 Industrial Algebra
// SPDX-License-Identifier: Apache-2.0

//! Wall-crossing composition probe (Roadmap #17).
//!
//! Runs `analyze_composed_stability` over a family of operadic compositions
//! and reports, for each, whether the composed phase diagram `P_C` is the
//! additive combination of the constituents' *retained* capabilities:
//!
//! > Is `P_C = P_A′ + P_B′ − P_shared`?
//!
//! Under per-capability stability it is — a theorem rather than a
//! measurement. The law does not read on two count staircases alone: the
//! same pair of retained count diagrams composes to a different `P_C`
//! depending on which capabilities the two sides share. It reads on the
//! *labelled* retained diagrams — equivalently, on both retained count
//! diagrams and their shared count diagram — and the probe prints all
//! three. It checks the identity case by case (the decomposition behind
//! each verdict) instead of assuming it. Where `is_additive` fails,
//! the deviating trust levels (`non_additive_breakpoints`) name an
//! implementation defect; genuine emergence is a claim about an
//! interaction-aware law and is tested with
//! `AdditiveDecomposition::deviating_against`.
//!
//! Each case's verdict is checked here against its own decomposition. A
//! failed check is reported as `DEFECT`, and the probe exits with an error.
//!
//! Run:
//! ```text
//! cargo run --example wall_crossing_probe
//! ```

use schubert::stability::{
    analyze_composed_stability, decompose_composed_stability, AdditiveDecomposition,
    ComposedStabilityReport,
};
#[cfg(not(test))]
use schubert::SchubertError;
use schubert::{AccessController, Capability, CapabilityId, CapabilityKind, PrincipalId};

/// A composition case: two principals, a shared interface, and a label.
struct Case<'a> {
    label: &'a str,
    a_caps: &'a [(&'a str, &'a [usize])],
    b_caps: &'a [(&'a str, &'a [usize])],
    interface: &'a str,
}

/// Capability ladder on Gr(2,4): distinct codimensions => distinct thresholds.
fn capabilities() -> [(String, Vec<usize>, CapabilityKind); 4] {
    [
        ("read".into(), vec![1], CapabilityKind::ReadLike),
        ("write".into(), vec![2], CapabilityKind::WriteLike),
        ("manage".into(), vec![2, 1], CapabilityKind::WriteLike),
        ("admin".into(), vec![2, 2], CapabilityKind::AdminLike),
    ]
}

/// A family of compositions: simple handoff, mixed grants, admin gluing.
/// Each case runs on a fresh controller so principals never collide.
fn cases() -> [Case<'static>; 4] {
    [
        Case {
            label: "read -> write handoff",
            a_caps: &[("manage", &[2, 1])],
            b_caps: &[("admin", &[2, 2])],
            interface: "read",
        },
        Case {
            label: "disjoint retained caps",
            a_caps: &[("write", &[2])],
            b_caps: &[("manage", &[2, 1])],
            interface: "read",
        },
        Case {
            label: "overlapping retained caps",
            a_caps: &[("read", &[1]), ("write", &[2])],
            b_caps: &[("read", &[1])],
            interface: "write",
        },
        Case {
            label: "admin gluing",
            a_caps: &[],
            b_caps: &[("read", &[1])],
            interface: "admin",
        },
    ]
}

/// Run one case on a fresh controller: the report, and the decomposition
/// behind its verdict.
fn run(case: &Case) -> schubert::Result<(ComposedStabilityReport, AdditiveDecomposition)> {
    // Gr(2,4) — the standard policy space; fresh per case.
    let mut acl = AccessController::new(2, 4)?;
    for (id, partition, kind) in &capabilities() {
        acl.register_capability(Capability::new(
            CapabilityId::new(id.clone())?,
            id.clone(),
            partition.clone(),
            *kind,
        ))?;
    }

    let pa = acl.create_principal(PrincipalId::new("probe-a")?)?;
    let pb = acl.create_principal(PrincipalId::new("probe-b")?)?;

    // A holds the interface (as output) plus its retained set; B holds
    // the interface (as input) plus its retained set.
    let mut granted_a: Vec<&str> = vec![case.interface];
    for (id, _) in case.a_caps {
        if !granted_a.contains(id) {
            granted_a.push(*id);
        }
    }
    for id in granted_a {
        acl.grant(&pa, id)?;
    }
    let mut granted_b: Vec<&str> = vec![case.interface];
    for (id, _) in case.b_caps {
        if !granted_b.contains(id) {
            granted_b.push(*id);
        }
    }
    for id in granted_b {
        acl.grant(&pb, id)?;
    }

    let report = analyze_composed_stability(&acl, &pa, case.interface, &pb, case.interface)?;
    let decomposition =
        decompose_composed_stability(&acl, &pa, case.interface, &pb, case.interface)?;
    Ok((report, decomposition))
}

/// Stable capability IDs on the last row at or below `trust`.
fn in_force(report: &schubert::stability::StabilityReport, trust: f64) -> &[String] {
    report
        .phase_diagram
        .iter()
        .rev()
        .find(|row| row.trust_level.value() <= trust)
        .map_or(&[], |row| row.stable_capabilities.as_slice())
}

/// The claim, checked: the decomposition is this report's — its trust
/// levels span the union of all three diagrams, and at each its measured count
/// is what those rows hold — and its verdict is the report's, deviations
/// included, level for level.
fn agrees(report: &ComposedStabilityReport, decomposition: &AdditiveDecomposition) -> bool {
    let mut grid = vec![0.0];
    grid.extend(
        report
            .phase_diagram_composed
            .phase_diagram
            .iter()
            .map(|row| row.trust_level.value()),
    );
    // The constituent reports include the consumed interface. Only transitions
    // in the retained views A′ and B′ supply comparison levels.
    for (side, consumed) in [
        (&report.phase_diagram_a, &report.interface.output),
        (&report.phase_diagram_b, &report.interface.input),
    ] {
        let mut previous: &[String] = &[];
        for row in &side.phase_diagram {
            if row
                .stable_capabilities
                .iter()
                .filter(|id| *id != consumed)
                .ne(previous.iter().filter(|id| *id != consumed))
            {
                grid.push(row.trust_level.value());
            }
            previous = &row.stable_capabilities;
        }
    }
    grid.sort_by(f64::total_cmp);
    grid.dedup();
    let levels_match = decomposition
        .trust_levels
        .iter()
        .map(|t| t.value())
        .eq(grid);
    let d = decomposition;
    if [
        &d.retained_a,
        &d.retained_b,
        &d.shared,
        &d.predicted,
        &d.composed,
    ]
    .iter()
    .any(|counts| counts.len() != d.trust_levels.len())
    {
        return false;
    }
    let counts_match = d.trust_levels.iter().enumerate().all(|(i, trust)| {
        let t = trust.value();
        let a = in_force(&report.phase_diagram_a, t)
            .iter()
            .filter(|id| **id != report.interface.output);
        let b = in_force(&report.phase_diagram_b, t)
            .iter()
            .filter(|id| **id != report.interface.input);
        let shared = a
            .clone()
            .filter(|id| b.clone().any(|other| other == *id))
            .count();
        let (a, b) = (a.count(), b.count());
        (
            d.retained_a[i],
            d.retained_b[i],
            d.shared[i],
            d.predicted[i],
            d.composed[i],
        ) == (
            a,
            b,
            shared,
            a + b - shared,
            in_force(&report.phase_diagram_composed, t).len(),
        )
    });
    let deviations = d
        .trust_levels
        .iter()
        .enumerate()
        .filter(|(i, _)| d.predicted[*i] != d.composed[*i])
        .map(|(_, t)| t.value());
    let deviations_match = deviations.clone().eq(d.deviating.iter().map(|t| t.value()))
        && deviations.eq(report.non_additive_breakpoints.iter().map(|t| t.value()));
    levels_match
        && counts_match
        && deviations_match
        && decomposition.composition_multiplicity == report.composition_multiplicity
        && report.is_additive == (decomposition.predicted == decomposition.composed)
}

#[cfg(not(test))]
fn main() -> schubert::Result<()> {
    println!("Wall-crossing composition probe — Roadmap #17 (Gr(2,4))");
    println!("{}", "=".repeat(64));

    for (i, case) in cases().iter().enumerate() {
        let (report, decomposition) = run(case)?;

        let verdict = if report.is_additive {
            "ADDITIVE (P_C = P_A' + P_B' - P_shared)"
        } else {
            "NON-ADDITIVE (implementation defect — see breakpoints)"
        };
        println!(
            "\n[{}] {}\n  multiplicity: {} | composed caps: {} | {}",
            i + 1,
            case.label,
            report.composition_multiplicity,
            report.phase_diagram_composed.total_capabilities,
            verdict,
        );
        let trust: Vec<f64> = decomposition
            .trust_levels
            .iter()
            .map(|t| t.value())
            .collect();
        println!(
            "  trust {:?} | A' {:?} + B' {:?} - shared {:?} = predicted {:?} | composed {:?}",
            trust,
            decomposition.retained_a,
            decomposition.retained_b,
            decomposition.shared,
            decomposition.predicted,
            decomposition.composed,
        );
        for bp in &report.non_additive_breakpoints {
            println!("    deviates at trust level {:.3}", bp.value());
        }
        if !agrees(&report, &decomposition) {
            let reason = format!(
                "{}: the report's verdict and the decomposition behind it disagree",
                case.label
            );
            println!("\nRESULT: DEFECT — {reason}.");
            return Err(SchubertError::Generic(reason));
        }
        if !report.is_additive {
            let reason = format!(
                "{}: additivity theorem failed at trust levels {:?}",
                case.label, report.non_additive_breakpoints
            );
            println!("\nRESULT: DEFECT — {reason}.");
            return Err(SchubertError::Generic(reason));
        }
    }

    println!("\n{}", "-".repeat(64));
    println!("RESULT: all compositions additive — under per-capability stability");
    println!("this is inclusion–exclusion (a theorem). Each verdict was checked against");
    println!("its own decomposition here: predicted equals composed, nothing deviates.");
    println!("Emergence would need an interaction-aware law; test one with deviating_against().");

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use schubert::TrustLevel;

    /// Every case is additive, and its decomposition is its own.
    #[test]
    fn every_case_agrees_with_its_decomposition() {
        for case in cases() {
            let (report, decomposition) = run(&case).expect("case");
            assert!(report.is_additive, "{}", case.label);
            assert!(agrees(&report, &decomposition), "{}", case.label);
        }
    }

    /// A verdict that contradicts its decomposition is caught.
    #[test]
    fn a_verdict_contradicting_its_decomposition_is_caught() {
        let (report, decomposition) = run(&cases()[0]).expect("case");
        let mut tampered = report;
        tampered.is_additive = false;
        assert!(!agrees(&tampered, &decomposition));
    }

    /// Another case's decomposition is not this report's, whatever its
    /// flags say: the levels and the counts differ.
    #[test]
    fn another_cases_decomposition_disagrees() {
        let (report, _) = run(&cases()[0]).expect("case");
        let (_, other) = run(&cases()[2]).expect("case");
        assert!(!agrees(&report, &other));
    }

    #[test]
    fn equal_totals_do_not_imply_equal_constituents() {
        let (report, _) = run(&cases()[2]).expect("case");
        let (_, other) = run(&cases()[3]).expect("case");
        assert!(!agrees(&report, &other));
    }

    #[test]
    fn truncated_counts_disagree() {
        let (report, mut d) = run(&cases()[0]).expect("case");
        d.composed.pop();
        d.predicted.pop();
        assert!(!agrees(&report, &d));
    }

    #[test]
    fn matching_but_misplaced_deviations_disagree() {
        let (mut report, mut d) = run(&cases()[0]).expect("case");
        report.is_additive = false;
        d.composed[1] += 1;
        report.phase_diagram_composed.phase_diagram[1]
            .stable_capabilities
            .push("extra".into());
        report.non_additive_breakpoints = vec![TrustLevel::new(1.0)];
        d.deviating = report.non_additive_breakpoints.clone();
        assert!(!agrees(&report, &d));
    }

    #[test]
    fn missing_composed_row_agrees_on_non_additivity() {
        let (mut report, mut d) = run(&cases()[0]).expect("case");
        let i = d
            .trust_levels
            .iter()
            .position(|t| t.value() == 0.75)
            .expect("constituent level");
        report
            .phase_diagram_composed
            .phase_diagram
            .retain(|row| row.trust_level.value() != 0.75);
        d.composed[i] = d.composed[i - 1];
        assert_ne!(d.composed[i], d.predicted[i]);
        report.is_additive = false;
        report.non_additive_breakpoints = vec![TrustLevel::new(0.75)];
        d.deviating = report.non_additive_breakpoints.clone();
        assert!(agrees(&report, &d));
    }

    /// Measured counts must be what the report's rows hold.
    #[test]
    fn counts_the_rows_do_not_hold_disagree() {
        let (report, mut decomposition) = run(&cases()[0]).expect("case");
        decomposition.composed[1] += 1;
        decomposition.predicted = decomposition.composed.clone();
        assert!(!agrees(&report, &decomposition));
    }

    /// Deviations must be the same levels — not merely both empty, or both
    /// non-empty.
    #[test]
    fn different_deviation_levels_disagree() {
        let (mut report, mut decomposition) = run(&cases()[0]).expect("case");
        report.is_additive = false;
        report.non_additive_breakpoints = vec![TrustLevel::new(0.75)];
        decomposition.deviating = vec![TrustLevel::new(1.0)];
        decomposition.predicted = decomposition.composed.clone();
        decomposition.predicted[0] += 1;
        assert!(!agrees(&report, &decomposition));
    }
}
