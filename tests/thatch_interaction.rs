// SPDX-License-Identifier: Apache-2.0
#![cfg(feature = "thatch")]
use schubert::stability::{analyze_composed_stability_with_interaction, StrataInteractionReport};
use schubert::{
    AccessController, Capability, CapabilityId, CapabilityKind, PrincipalId, Result, TrustLevel,
};

fn report(
    k: usize,
    n: usize,
    hand: &[usize],
    caps: &[(&str, &[usize])],
    side_a: &[&str],
    side_b: &[&str],
) -> Result<StrataInteractionReport> {
    let mut acl = AccessController::new(k, n)?;
    for &(id, p) in std::iter::once(&("hand", hand)).chain(caps) {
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
    let r = report(
        2,
        4,
        &[1],
        &[("row", &[2]), ("col", &[1, 1])],
        &["row"],
        &["col"],
    )?;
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
fn large_box_join() -> Result<()> {
    let r = report(
        8,
        16,
        &[1],
        &[("row", &[2]), ("col", &[1, 1])],
        &["row"],
        &["col"],
    )?;
    assert_eq!(r.join_interactions[0].join_partition, [2, 1]);
    Ok(())
}

#[test]
fn padded_join_is_trimmed() -> Result<()> {
    let r = report(
        3,
        6,
        &[1],
        &[("row", &[2, 0, 0]), ("col", &[1, 1, 0])],
        &["row"],
        &["col"],
    )?;
    assert_eq!(r.join_interactions[0].join_partition, [2, 1]);
    Ok(())
}

#[test]
fn unequal_activation_and_existing_join_level() -> Result<()> {
    let r = report(
        2,
        5,
        &[1],
        &[("row", &[3]), ("col", &[1, 1]), ("join", &[3, 1])],
        &["row"],
        &["col", "join"],
    )?;
    assert_eq!(r.join_interactions[0].activation_threshold, TrustLevel(0.5));
    assert_eq!(r.trust_levels.len(), 4);
    assert_eq!(r.trust_levels, [0., 1. / 3., 0.5, 2. / 3.].map(TrustLevel));
    assert_eq!(r.unresolved_interactions, [0, 0, 1, 0]);
    Ok(())
}

#[test]
fn join_only_level_uses_predecessor_count() -> Result<()> {
    let r = report(
        2,
        4,
        &[1],
        &[("row", &[2]), ("col", &[1, 1]), ("point", &[2, 2])],
        &["row"],
        &["col", "point"],
    )?;
    assert_eq!(r.trust_levels, [0., 0.5, 0.75, 1.].map(TrustLevel));
    assert_eq!(r.additive_counts, [0, 2, 2, 3]);
    assert_eq!(r.unresolved_interactions, [0, 1, 0, 0]);
    assert_eq!(r.interaction_adjusted, [0, 1, 2, 3]);
    assert_eq!(r.non_additive_breakpoints, [TrustLevel(0.5)]);
    Ok(())
}

#[test]
fn consumed_interfaces_do_not_interact() -> Result<()> {
    // Each interface [3] is incomparable with, and over budget against,
    // the opposite retained [2,2]. The shared retained ID skips its self-pair.
    let r = report(2, 5, &[3], &[("keep", &[2, 2])], &["keep"], &["keep"])?;
    assert!(r.join_interactions.is_empty());
    assert!(r.budget_interferences.is_empty());
    Ok(())
}

#[test]
fn excess_unresolved_pairs_floor_at_zero() -> Result<()> {
    let r = report(
        2,
        4,
        &[1],
        &[
            ("a", &[2]),
            ("b", &[2]),
            ("c", &[2]),
            ("x", &[1, 1]),
            ("y", &[1, 1]),
        ],
        &["a", "b", "c"],
        &["x", "y"],
    )?;
    assert_eq!(r.trust_levels, [0., 0.5, 0.75].map(TrustLevel));
    assert_eq!(r.additive_counts, [0, 5, 5]);
    assert_eq!(r.unresolved_interactions, [0, 6, 0]);
    assert_eq!(r.interaction_adjusted, [0, 0, 5]);
    Ok(())
}

#[test]
fn comparable_and_shared_pairs() -> Result<()> {
    let r = report(
        2,
        4,
        &[1],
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
        2,
        5,
        &[1],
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
