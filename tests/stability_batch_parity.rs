// Copyright (C) 2026 Industrial Algebra
// SPDX-License-Identifier: Apache-2.0

//! `AccessController::stability_batch` must label stability exactly as the
//! sequential `analyze_stability` does — pre-0.6.0 it carried its own copy
//! of the grant-order labelling defect.
#![cfg(feature = "parallel")]

use schubert::stability::StabilityReport;
use schubert::{
    analyze_stability, AccessController, Capability, CapabilityId, CapabilityKind, PrincipalId,
    TrustLevel,
};

/// Point class first, then `deep` (3/4), then `read` (1/4): grant order is
/// the reverse of threshold order.
fn fixture() -> (AccessController, PrincipalId) {
    let mut acl = AccessController::new(2, 4).unwrap();
    for (id, partition) in [
        ("point", vec![2, 2]),
        ("deep", vec![2, 1]),
        ("read", vec![1]),
    ] {
        acl.register_capability(Capability::new(
            CapabilityId::new(id).unwrap(),
            id,
            partition,
            CapabilityKind::ReadLike,
        ))
        .unwrap();
    }
    let p = PrincipalId::new("p").unwrap();
    acl.create_principal(p.clone()).unwrap();
    for cap in ["point", "deep", "read"] {
        acl.grant(&p, cap).unwrap();
    }
    (acl, p)
}

fn same_report(a: &StabilityReport, b: &StabilityReport) -> bool {
    a.principal == b.principal
        && a.total_capabilities == b.total_capabilities
        && a.walls.len() == b.walls.len()
        && a.walls.iter().zip(&b.walls).all(|(x, y)| {
            x.destabilized_class.to_string() == y.destabilized_class.to_string()
                && x.trust_level == y.trust_level
                && x.direction == y.direction
                && x.count_change == y.count_change
        })
        && a.phase_diagram.len() == b.phase_diagram.len()
        && a.phase_diagram.iter().zip(&b.phase_diagram).all(|(x, y)| {
            x.trust_level == y.trust_level
                && x.stable_capabilities == y.stable_capabilities
                && x.unstable_capabilities == y.unstable_capabilities
        })
}

#[test]
fn batch_report_matches_the_sequential_report() {
    let (acl, p) = fixture();
    let sequential = analyze_stability(&acl, &p).unwrap();
    let batch: StabilityReport = acl
        .stability_batch(std::slice::from_ref(&p))
        .remove(0)
        .unwrap();

    assert!(same_report(&sequential, &batch));
}

#[test]
fn batch_labels_are_truthful() {
    let (acl, p) = fixture();
    let mut reports = acl.stability_batch(&[p]);
    let batch = reports.remove(0).unwrap();
    let stable_at = |trust: f64| {
        batch
            .phase_diagram
            .iter()
            .find(|bp| bp.trust_level == TrustLevel::new(trust))
            .map(|bp| bp.stable_capabilities.clone())
    };

    assert_eq!(stable_at(0.25), Some(vec!["read".to_string()]));
    assert_eq!(
        stable_at(0.75),
        Some(vec!["deep".to_string(), "read".to_string()])
    );
    assert_eq!(stable_at(0.5), None);
}

#[test]
fn batch_rejects_an_out_of_box_partition() {
    let mut acl = AccessController::new(2, 4).unwrap();
    acl.register_capability(Capability::new(
        CapabilityId::new("weird").unwrap(),
        "weird",
        vec![2, 2, 1],
        CapabilityKind::ReadLike,
    ))
    .unwrap();
    let p = PrincipalId::new("p").unwrap();
    acl.create_principal(p.clone()).unwrap();
    acl.grant(&p, "weird").unwrap();

    let mut reports = acl.stability_batch(std::slice::from_ref(&p));
    assert!(matches!(
        reports.remove(0),
        Err(schubert::SchubertError::InvalidPartition { k: 2, n: 4, .. })
    ));
}
