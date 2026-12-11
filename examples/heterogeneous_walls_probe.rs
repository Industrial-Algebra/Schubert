// Copyright (C) 2026 Industrial Algebra
// SPDX-License-Identifier: Apache-2.0

//! Heterogeneous walls probe — S4 (trust×time product).
//!
//! Crosses a **time wall** (grant expiry, in cryptographic space) with a
//! **trust wall** (partition stability, in controller space) in one
//! composition harness. The verdict rests on threshold semantics and a
//! prediction built from the constituents (inclusion–exclusion), not on the
//! engine comparing itself with itself.
//!
//! The seam under test: the expiring capability `temp_sign` shares partition
//! λ=\[2\] (threshold 1/2) with the permanent capability `audit`. When
//! `temp_sign` dies, the composed breakpoint at 1/2 must survive (`audit`
//! holds it); the stable count is then one lower at 1/2 and at every higher
//! breakpoint — wherever `temp_sign` was stable. A moved breakpoint or a
//! failed prediction is an implementation defect — report it.
//!
//! Semantic bridge (ADR-0001): expired grant ⇒ capability dead ⇒ principal
//! rebuilt without it. `verify_at` instruments the time wall; a second
//! controller rebuild instruments the simulated revocation. No engine or API
//! changes.
//!
//! The claim is checked before it is reported: the breakpoint set is
//! unchanged, both slices are additive, and the counts are compared across
//! the cliff. A failed check is reported as `DEFECT`, and the probe exits
//! with an error.
//!
//! Run:
//! ```text
//! cargo run --example heterogeneous_walls_probe --features crypto
//! ```

#[cfg(not(test))]
use schubert::crypto::{CapabilityIssuer, GrantVerifier};
use schubert::stability::{analyze_composed_stability, ComposedStabilityReport};
#[cfg(not(test))]
use schubert::SchubertError;
use schubert::{AccessController, Capability, CapabilityId, CapabilityKind, PrincipalId};

/// Build the fixed S4 scenario controller.
///
/// Registers the four capabilities in contract order, creates `wall-a`
/// (grants `read`, `temp_sign` iff `with_temp_sign`, `audit`) and `wall-b`
/// (grants `read`, `manage`).
fn build_controller(with_temp_sign: bool) -> schubert::Result<AccessController> {
    let mut acl = AccessController::new(2, 4)?;

    let caps: [(String, Vec<usize>, CapabilityKind); 4] = [
        ("read".into(), vec![1], CapabilityKind::ReadLike),
        ("temp_sign".into(), vec![2], CapabilityKind::WriteLike),
        ("audit".into(), vec![2], CapabilityKind::ReadLike),
        ("manage".into(), vec![2, 1], CapabilityKind::WriteLike),
    ];
    for (id, partition, kind) in &caps {
        acl.register_capability(Capability::new(
            CapabilityId::new(id.clone()).expect("valid id"),
            id.clone(),
            partition.clone(),
            *kind,
        ))?;
    }

    let pa = acl.create_principal(PrincipalId::new("wall-a").expect("valid id"))?;
    let pb = acl.create_principal(PrincipalId::new("wall-b").expect("valid id"))?;

    acl.grant(&pa, "read")?;
    if with_temp_sign {
        acl.grant(&pa, "temp_sign")?;
    }
    acl.grant(&pa, "audit")?;

    acl.grant(&pb, "read")?;
    acl.grant(&pb, "manage")?;

    Ok(acl)
}

/// The class of the expiring capability, `[2]` on `Gr(2,4)`: its threshold,
/// and so the breakpoint from which its death lowers the stable count.
const EXPIRING_THRESHOLD: f64 = 0.5;

/// Composed breakpoint trust levels, ascending.
fn breakpoint_values(report: &ComposedStabilityReport) -> Vec<f64> {
    let mut values: Vec<f64> = report
        .phase_diagram_composed
        .phase_diagram
        .iter()
        .map(|bp| bp.trust_level.value())
        .collect();
    values.sort_by(|a, b| a.total_cmp(b));
    values
}

/// Stable count at each composed breakpoint, in the order of
/// [`breakpoint_values`].
fn breakpoint_counts(report: &ComposedStabilityReport) -> Vec<usize> {
    let mut counts: Vec<(f64, usize)> = report
        .phase_diagram_composed
        .phase_diagram
        .iter()
        .map(|bp| (bp.trust_level.value(), bp.stable_capabilities.len()))
        .collect();
    counts.sort_by(|a, b| a.0.total_cmp(&b.0));
    counts.into_iter().map(|(_, count)| count).collect()
}

/// What the two slices establish about the claim this probe makes.
#[derive(Debug, PartialEq)]
enum Outcome {
    /// The claim holds: the breakpoint set is unchanged, both slices are
    /// additive, the stable count is the same below `1/2`, and exactly one
    /// lower at `1/2` and at every higher breakpoint.
    Superposed,
    /// The claim does not hold; says which part.
    Defect(String),
}

/// Check the claim against the two slices. Nothing is reported as found
/// that this does not compare.
fn classify(pre: &ComposedStabilityReport, post: &ComposedStabilityReport) -> Outcome {
    let (pre_bps, post_bps) = (breakpoint_values(pre), breakpoint_values(post));
    if pre_bps != post_bps {
        return Outcome::Defect(format!(
            "the breakpoint set moved across the cliff: {pre_bps:?} before, {post_bps:?} after"
        ));
    }
    if !pre.is_additive || !post.is_additive {
        return Outcome::Defect(
            "a composed diagram deviates from the prediction built from its constituents".into(),
        );
    }
    for ((trust, before), after) in pre_bps
        .iter()
        .zip(breakpoint_counts(pre))
        .zip(breakpoint_counts(post))
    {
        let expected = if *trust >= EXPIRING_THRESHOLD {
            let Some(one_fewer) = before.checked_sub(1) else {
                return Outcome::Defect(format!(
                    "at trust {trust}: nothing is stable before the cliff, so the expiring \
                     capability is not what the count lost"
                ));
            };
            one_fewer
        } else {
            before
        };
        if after != expected {
            return Outcome::Defect(format!(
                "at trust {trust}: stable count {before} before the cliff, {after} after; \
                 expected {expected}"
            ));
        }
    }
    Outcome::Superposed
}

/// The trust-wall half of the probe: the composed report on each side of
/// the cliff. The post-cliff controller is rebuilt without `temp_sign`
/// (ADR-0001's semantic bridge: an expired grant is a dead capability).
fn probe() -> schubert::Result<(ComposedStabilityReport, ComposedStabilityReport)> {
    let pa = PrincipalId::new("wall-a")?;
    let pb = PrincipalId::new("wall-b")?;
    let acl_pre = build_controller(true)?;
    let report_pre = analyze_composed_stability(&acl_pre, &pa, "read", &pb, "read")?;
    let acl_post = build_controller(false)?;
    let report_post = analyze_composed_stability(&acl_post, &pa, "read", &pb, "read")?;
    Ok((report_pre, report_post))
}

/// The time-wall half: an expiring grant in cryptographic space.
#[cfg(not(test))]
fn time_wall() -> schubert::Result<()> {
    let issuer = CapabilityIssuer::generate();
    let verifier = GrantVerifier::new(issuer.public_key())?;
    let pa = PrincipalId::new("wall-a")?;

    let grant =
        issuer.issue_grant_with_expiry(pa, &[(CapabilityId::new("temp_sign")?, vec![2])], 1000)?;

    let valid = verifier.verify_at(&grant, 999);
    println!("Time wall: verify_at(temp_sign grant, now=999) -> {valid:?}");
    assert!(valid.is_ok(), "grant must be valid before expiry");

    let expired = verifier.verify_at(&grant, 1000);
    println!("Time wall: verify_at(temp_sign grant, now=1000) -> {expired:?}");
    assert!(
        matches!(expired, Err(SchubertError::GrantExpired { .. })),
        "verify_at is inclusive: now >= expires_at kills the grant"
    );
    Ok(())
}

#[cfg(not(test))]
fn main() -> schubert::Result<()> {
    time_wall()?;

    let (report_pre, report_post) = probe()?;

    println!("\nHeterogeneous walls probe — Thatch S4 (Gr(2,4))");
    println!("{}", "=".repeat(64));
    for (label, report, note) in [
        ("pre-cliff ", &report_pre, "temp_sign alive"),
        ("post-cliff", &report_post, "temp_sign dead"),
    ] {
        println!(
            "\n[{label}] {note}\n  composed caps: {} | additive: {} | breakpoints: {:?}",
            report.phase_diagram_composed.total_capabilities,
            report.is_additive,
            breakpoint_values(report),
        );
    }

    println!("\n{}", "-".repeat(64));
    // The verdict needs both halves: the prediction built from the
    // constituents must hold, and the wall positions must superpose.
    match classify(&report_pre, &report_post) {
        Outcome::Superposed => {
            println!("WALLS SUPERPOSE — the λ=[2] wall survives temp_sign's death via");
            println!("audit: the composed breakpoint set is unchanged across the time cliff.");
            println!("\nRESULT: trust×time product is additive — the composed λ=[2] wall");
            println!("(threshold 1/2) is held by audit, not by the expiring grant; the stable");
            println!("count is one lower at 1/2 and at every higher breakpoint.");
            println!("Checked: both slices additive, and the counts compared across the cliff.");
        }
        Outcome::Defect(reason) => {
            println!("\nRESULT: DEFECT — {reason}.");
            println!("Under threshold semantics that is an implementation defect; report it.");
            return Err(SchubertError::Generic(reason));
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use schubert::stability::StabilityBreakpoint;
    use schubert::TrustLevel;

    /// The claim holds on the scenario as built.
    #[test]
    fn the_scenario_superposes() {
        let (pre, post) = probe().expect("scenario");
        assert_eq!(classify(&pre, &post), Outcome::Superposed);
        assert_eq!(breakpoint_values(&pre), vec![0.0, 0.5, 0.75]);
        assert_eq!(breakpoint_counts(&pre), vec![0, 2, 3]);
        assert_eq!(breakpoint_counts(&post), vec![0, 1, 2]);
    }

    /// A post-cliff slice that lost nothing is a defect: the probe says so
    /// instead of reporting a drop it never saw.
    #[test]
    fn a_slice_that_lost_nothing_is_a_defect() {
        let (pre, _) = probe().expect("scenario");
        assert_eq!(
            classify(&pre, &pre),
            Outcome::Defect(
                "at trust 0.5: stable count 2 before the cliff, 2 after; expected 1".into()
            )
        );
    }

    /// A moved breakpoint set is named before any count is compared.
    #[test]
    fn moved_breakpoints_are_a_defect() {
        let (pre, post) = probe().expect("scenario");
        let mut moved = post.clone();
        moved
            .phase_diagram_composed
            .phase_diagram
            .push(StabilityBreakpoint {
                trust_level: TrustLevel::new(0.9),
                stable_capabilities: vec![],
                unstable_capabilities: vec![],
            });
        assert!(matches!(
            classify(&pre, &moved),
            Outcome::Defect(reason) if reason.starts_with("the breakpoint set moved")
        ));
    }
}
