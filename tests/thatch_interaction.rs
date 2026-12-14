// SPDX-License-Identifier: Apache-2.0
#![cfg(feature = "thatch")]
use schubert::stability::{analyze_composed_stability_with_interaction, StrataInteractionReport};
use schubert::{
    AccessController, Capability, CapabilityId, CapabilityKind, PrincipalId, Result, TrustLevel,
};

fn report(
    n: usize,
    caps: &[(&str, &[usize])],
    side_a: &[&str],
    side_b: &[&str],
) -> Result<StrataInteractionReport> {
    let mut acl = AccessController::new(2, n)?;
    for &(id, p) in std::iter::once(&("hand", &[1usize][..])).chain(caps) {
        acl.register_capability(Capability::new(
            CapabilityId::new(id)?,
            id,
            p.to_vec(),
            CapabilityKind::ReadLike,
        ))?;
    }
    let a = acl.create_principal(PrincipalId::new("a")?)?;
    let b = acl.create_principal(PrincipalId::new("b")?)?;
    for (holder, side) in [(&a, side_a), (&b, side_b)] {
        acl.grant(holder, "hand")?;
        for id in side {
            acl.grant(holder, id)?;
        }
    }
    analyze_composed_stability_with_interaction(&acl, &a, "hand", &b, "hand")
}

#[test]
fn join_opens_then_closes_a_deficit() -> Result<()> {
    let r = report(4, &[("row", &[2]), ("col", &[1, 1])], &["row"], &["col"])?;
    assert!(r.base.is_additive && r.has_non_additive_interaction);
    assert_eq!(r.join_interactions.len(), 1);
    let j = &r.join_interactions[0];
    assert_eq!(j.join_partition, [2, 1]);
    assert_eq!(
        (j.activation_threshold, j.join_threshold),
        (TrustLevel(0.5), TrustLevel(0.75))
    );
    assert_eq!(r.non_additive_breakpoints, [TrustLevel(0.5)]);
    for (level, adjusted) in [(0.5, 1), (0.75, 2)] {
        let i = r
            .trust_levels
            .iter()
            .position(|t| t.value() == level)
            .unwrap();
        assert_eq!(
            (r.additive_counts[i], r.interaction_adjusted[i]),
            (2, adjusted)
        );
    }
    Ok(())
}

#[test]
fn comparable_and_shared_pairs() -> Result<()> {
    let r = report(
        4,
        &[("deep", &[2, 1]), ("other", &[2, 1]), ("low", &[1])],
        &["deep", "low"],
        &["deep", "other", "low"],
    )?;
    assert!(r.join_interactions.is_empty() && !r.has_non_additive_interaction);
    assert_eq!(r.budget_interferences.len(), 1);
    let b = &r.budget_interferences[0];
    assert_eq!(
        (
            b.cap_a.as_str(),
            b.cap_b.as_str(),
            b.combined_codimension,
            b.variety_dimension
        ),
        ("deep", "other", 6, 4)
    );
    Ok(())
}

#[test]
fn multiple_pairs_follow_grant_order_on_larger_box() -> Result<()> {
    let r = report(
        5,
        &[("a", &[3]), ("z", &[3]), ("b", &[2, 2]), ("y", &[2, 2])],
        &["z", "a"],
        &["y", "b"],
    )?;
    let expected = [("z", "y"), ("z", "b"), ("a", "y"), ("a", "b")];
    assert_eq!(
        r.join_interactions
            .iter()
            .map(|j| (j.cap_a.as_str(), j.cap_b.as_str()))
            .collect::<Vec<_>>(),
        expected
    );
    assert_eq!(
        r.budget_interferences
            .iter()
            .map(|j| (j.cap_a.as_str(), j.cap_b.as_str()))
            .collect::<Vec<_>>(),
        expected
    );
    Ok(())
}
