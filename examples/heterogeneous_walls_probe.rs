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

use schubert::crypto::{CapabilityIssuer, GrantVerifier};
use schubert::stability::{analyze_composed_stability, ComposedStabilityReport};
use schubert::SchubertError;
use schubert::{AccessController, Capability, CapabilityId, CapabilityKind, PrincipalId};

/// The two capabilities of class `[2]` on `Gr(2,4)`: the one that expires,
/// and the one that outlives it.
const EXPIRING: &str = "temp_sign";
const PERMANENT: &str = "audit";
/// Their threshold, and the breakpoint this probe follows across the cliff.
const EXPIRING_THRESHOLD: f64 = 0.5;

/// Build the S4 scenario controller: the four capabilities in contract
/// order, `wall-a` holding `read` and then `held`, and `wall-b` holding
/// `read` and `manage`.
fn build_controller(held: &[&str]) -> schubert::Result<AccessController> {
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
    for cap in held {
        acl.grant(&pa, cap)?;
    }

    acl.grant(&pb, "read")?;
    acl.grant(&pb, "manage")?;

    Ok(acl)
}

/// One slice of the cliff: the composed report for a `wall-a` holding
/// `held` beyond the interface. `wall-a` is the left constituent,
/// `wall-b` the right, composed `read → read`.
fn slice(held: &[&str]) -> schubert::Result<ComposedStabilityReport> {
    let acl = build_controller(held)?;
    let pa = PrincipalId::new("wall-a")?;
    let pb = PrincipalId::new("wall-b")?;
    analyze_composed_stability(&acl, &pa, "read", &pb, "read")
}

/// The two slices: before the cliff, both capabilities of class `[2]`
/// held; after it, the expiring one gone (ADR-0001's semantic bridge: an
/// expired grant is a dead capability).
fn probe() -> schubert::Result<(ComposedStabilityReport, ComposedStabilityReport)> {
    Ok((slice(&[EXPIRING, PERMANENT])?, slice(&[PERMANENT])?))
}

/// Composed breakpoint trust levels, ascending.
#[cfg(not(test))]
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

/// The composed rows a report lists, as `(trust, stable ids)`.
fn rows(report: &ComposedStabilityReport) -> Vec<(f64, Vec<String>)> {
    report
        .phase_diagram_composed
        .phase_diagram
        .iter()
        .map(|row| (row.trust_level.value(), row.stable_capabilities.clone()))
        .collect()
}

/// The composed rows the scenario calls for when `wall-a` holds `held` of
/// the two class-`[2]` capabilities: nothing stable just above zero, the
/// held ones from `1/2`, and those plus `manage` from `3/4` — A's
/// capabilities in A's grant order, then B's.
fn expected_rows(held: &[&str]) -> Vec<(f64, Vec<String>)> {
    let at_half: Vec<String> = held.iter().map(|id| id.to_string()).collect();
    let at_three_quarters: Vec<String> = at_half
        .iter()
        .cloned()
        .chain(["manage".to_string()])
        .collect();
    vec![
        (0.0, vec![]),
        (EXPIRING_THRESHOLD, at_half),
        (0.75, at_three_quarters),
    ]
}

/// What the two slices establish about the claim this probe makes.
#[derive(Debug, PartialEq)]
enum Outcome {
    /// The claim holds. Each slice shows exactly the rows the scenario
    /// calls for — so the `1/2` breakpoint is present on both sides of the
    /// cliff, and held after it by the permanent capability alone — and
    /// each slice is additive.
    Superposed,
    /// The claim does not hold; says which part, and what was seen.
    Defect(String),
}

/// Check the claim against the two slices, by their rows. Nothing is
/// reported as found that this does not compare.
fn classify(pre: &ComposedStabilityReport, post: &ComposedStabilityReport) -> Outcome {
    let slices = [
        ("pre-cliff", pre, expected_rows(&[EXPIRING, PERMANENT])),
        ("post-cliff", post, expected_rows(&[PERMANENT])),
    ];
    for (label, report, expected) in slices {
        let seen = rows(report);
        if seen != expected {
            return Outcome::Defect(format!(
                "the {label} composed rows are {seen:?}; the scenario calls for {expected:?}"
            ));
        }
        if !report.is_additive {
            return Outcome::Defect(format!(
                "the {label} composed diagram deviates from the prediction built from its \
                 constituents"
            ));
        }
    }
    Outcome::Superposed
}

#[derive(Debug)]
struct ExpiredEntitlement {
    principal: PrincipalId,
    capability: CapabilityId,
    partition: Vec<usize>,
}

fn classify_expiry(
    expired: &ExpiredEntitlement,
    pre: &ComposedStabilityReport,
    post: &ComposedStabilityReport,
) -> Outcome {
    if expired.principal.as_str() != "wall-a"
        || expired.capability.as_str() != EXPIRING
        || expired.partition != [2]
    {
        return Outcome::Defect(format!(
            "the verified entitlement was {expired:?}, not (wall-a, {EXPIRING}, [2])"
        ));
    }
    classify(pre, post)
}

/// Return the signed entitlement from the token whose expiry was verified.
fn time_wall(
    principal: &str,
    id: &str,
    partition: Vec<usize>,
) -> schubert::Result<ExpiredEntitlement> {
    let issuer = CapabilityIssuer::generate();
    let verifier = GrantVerifier::new(issuer.public_key())?;
    let grant = issuer.issue_grant_with_expiry(
        PrincipalId::new(principal)?,
        &[(CapabilityId::new(id)?, partition)],
        1000,
    )?;

    let [entry] = grant.capabilities.as_slice() else {
        return Err(SchubertError::Generic(
            "expected a single signed capability".into(),
        ));
    };
    let signed = &entry.id;
    // Report only the verification outcome, not the bearer token.
    let valid = verifier.verify_at(&grant, 999).map(|_| ());
    println!("Time wall: verify_at({signed} grant, now=999) -> {valid:?}");
    assert!(valid.is_ok(), "grant must be valid before expiry");

    let expired = verifier.verify_at(&grant, 1000).map(|_| ());
    println!("Time wall: verify_at({signed} grant, now=1000) -> {expired:?}");
    assert!(
        matches!(expired, Err(SchubertError::GrantExpired { .. })),
        "verify_at is inclusive: now >= expires_at kills the grant"
    );
    Ok(ExpiredEntitlement {
        principal: grant.principal,
        capability: signed.clone(),
        partition: entry.partition.clone(),
    })
}

#[cfg(not(test))]
fn main() -> schubert::Result<()> {
    let expired = time_wall("wall-a", EXPIRING, vec![2])?;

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
    match classify_expiry(&expired, &report_pre, &report_post) {
        Outcome::Superposed => {
            println!("WALLS SUPERPOSE — the λ=[2] wall survives temp_sign's death via");
            println!("audit: the composed breakpoint set is unchanged across the time cliff,");
            println!("and the 1/2 row names audit alone once temp_sign is gone.");
            println!("\nRESULT: trust×time product is additive — the composed λ=[2] wall");
            println!("(threshold 1/2) is held by audit, not by the expiring grant; the stable");
            println!("count is one lower at 1/2 and at every higher breakpoint.");
            println!("Checked: each slice's rows against the scenario, and both additive.");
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

    #[test]
    fn signing_the_survivor_is_a_defect() {
        let expired = time_wall("wall-a", PERMANENT, vec![2]).expect("expiry");
        let (pre, post) = probe().expect("scenario");
        assert!(matches!(
            classify_expiry(&expired, &pre, &post),
            Outcome::Defect(_)
        ));
    }

    #[test]
    fn signing_the_wrong_principal_is_a_defect() {
        let expired = time_wall("wall-b", EXPIRING, vec![2]).expect("expiry");
        let (pre, post) = probe().expect("scenario");
        assert!(matches!(
            classify_expiry(&expired, &pre, &post),
            Outcome::Defect(_)
        ));
    }

    #[test]
    fn signing_the_wrong_partition_is_a_defect() {
        let expired = time_wall("wall-a", EXPIRING, vec![1]).expect("expiry");
        let (pre, post) = probe().expect("scenario");
        assert!(matches!(
            classify_expiry(&expired, &pre, &post),
            Outcome::Defect(_)
        ));
    }

    /// The claim holds on the scenario as built.
    #[test]
    fn the_scenario_superposes() {
        let (pre, post) = probe().expect("scenario");
        let expired = time_wall("wall-a", EXPIRING, vec![2]).expect("expiry");
        assert_eq!(classify_expiry(&expired, &pre, &post), Outcome::Superposed);
    }

    /// A post-cliff slice that lost nothing is a defect: the probe says so
    /// instead of reporting a drop it never saw.
    #[test]
    fn a_slice_that_lost_nothing_is_a_defect() {
        let (pre, _) = probe().expect("scenario");
        assert_eq!(
            classify(&pre, &pre),
            Outcome::Defect(
                "the post-cliff composed rows are [(0.0, []), (0.5, [\"temp_sign\", \"audit\"]), \
                 (0.75, [\"temp_sign\", \"audit\", \"manage\"])]; the scenario calls for \
                 [(0.0, []), (0.5, [\"audit\"]), (0.75, [\"audit\", \"manage\"])]"
                    .into()
            )
        );
    }

    /// Losing the wrong capability of the class is a defect: the wall would
    /// then be held by the capability that was supposed to expire. The
    /// counts alone cannot tell.
    #[test]
    fn the_wrong_capability_lost_is_a_defect() {
        let (pre, _) = probe().expect("scenario");
        let post = slice(&[EXPIRING]).expect("slice");
        let outcome = classify(&pre, &post);
        assert!(
            matches!(
                &outcome,
                Outcome::Defect(reason)
                    if reason.starts_with("the post-cliff composed rows are")
                        && reason.contains("[\"temp_sign\"]")
            ),
            "{outcome:?}"
        );
    }

    /// With no capability of the class there is no `1/2` wall to superpose:
    /// the probe names the rows it saw, not a wall.
    #[test]
    fn a_slice_without_the_wall_is_a_defect() {
        let pre = slice(&[]).expect("slice");
        let post = slice(&[]).expect("slice");
        let outcome = classify(&pre, &post);
        assert!(
            matches!(
                &outcome,
                Outcome::Defect(reason) if reason.starts_with("the pre-cliff composed rows are")
            ),
            "{outcome:?}"
        );
    }

    /// A slice that fails its own prediction is a defect, whatever its rows.
    #[test]
    fn a_non_additive_slice_is_a_defect() {
        let (pre, mut post) = probe().expect("scenario");
        post.is_additive = false;
        assert_eq!(
            classify(&pre, &post),
            Outcome::Defect(
                "the post-cliff composed diagram deviates from the prediction built from its \
                 constituents"
                    .into()
            )
        );
    }

    /// Rows that moved are caught by the row comparison itself.
    #[test]
    fn moved_rows_are_a_defect() {
        let (pre, mut post) = probe().expect("scenario");
        post.phase_diagram_composed.phase_diagram.remove(1);
        assert!(matches!(
            classify(&pre, &post),
            Outcome::Defect(reason) if reason.starts_with("the post-cliff composed rows are")
        ));
    }
}
