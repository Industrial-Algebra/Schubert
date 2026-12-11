// Copyright (C) 2026 Industrial Algebra
// SPDX-License-Identifier: Apache-2.0

//! Regression tests for the Roadmap #17 instrument (threshold semantics).
//!
//! Each `defect_*` test pins a behaviour the pre-0.6.0 instrument got wrong:
//! stability labelled by grant order rather than by class, phase diagrams
//! flat in trust, and an additivity verdict that compared the engine with
//! itself. The `additivity_*` tests pin what replaced them — a prediction
//! built from the constituents, checked by inclusion–exclusion, and a
//! detector proven able to fire.

use schubert::stability::{
    decompose_composed_stability, is_stable_at, stability_threshold, AdditiveDecomposition,
    StabilityReport,
};
use schubert::{
    analyze_composed_stability, analyze_stability, stable_capabilities_at, AccessController,
    Capability, CapabilityId, CapabilityKind, PrincipalId, SchubertError, TrustLevel,
};

/// Controller on Gr(2,4) with the given `(id, partition)` capabilities
/// registered in order, all `ReadLike`.
fn controller(caps: &[(&str, &[usize])]) -> schubert::Result<AccessController> {
    let mut acl = AccessController::new(2, 4)?;
    for (id, partition) in caps {
        acl.register_capability(Capability::new(
            CapabilityId::new(*id)?,
            *id,
            partition.to_vec(),
            CapabilityKind::ReadLike,
        ))?;
    }
    Ok(acl)
}

/// A principal holding `caps`, granted in the given order.
fn holder(acl: &mut AccessController, name: &str, caps: &[&str]) -> schubert::Result<PrincipalId> {
    let id = PrincipalId::new(name)?;
    acl.create_principal(id.clone())?;
    for cap in caps {
        acl.grant(&id, cap)?;
    }
    Ok(id)
}

/// Breakpoint trust levels of a report, in diagram order.
fn trusts(report: &StabilityReport) -> Vec<f64> {
    report
        .phase_diagram
        .iter()
        .map(|bp| bp.trust_level.value())
        .collect()
}

/// Stable count at each breakpoint of a report, in diagram order.
fn counts(report: &StabilityReport) -> Vec<usize> {
    report
        .phase_diagram
        .iter()
        .map(|bp| bp.stable_capabilities.len())
        .collect()
}

/// Trust levels of a decomposition.
fn trusts_of(decomposition: &AdditiveDecomposition) -> Vec<f64> {
    decomposition
        .trust_levels
        .iter()
        .map(|t| t.value())
        .collect()
}

/// A = {handoff(1), audit(2), sign(1,1)}, B = {handoff(1), sign(1,1), deep(2,1)},
/// interface `handoff → handoff`. Retained: A′ = {audit, sign},
/// B′ = {sign, deep}, shared = {sign}, C = {audit, sign, deep}.
fn overlapping_fixture() -> schubert::Result<(AccessController, PrincipalId, PrincipalId)> {
    let mut acl = controller(&[
        ("handoff", &[1]),
        ("audit", &[2]),
        ("sign", &[1, 1]),
        ("deep", &[2, 1]),
    ])?;
    let alice = holder(&mut acl, "alice", &["handoff", "audit", "sign"])?;
    let bob = holder(&mut acl, "bob", &["handoff", "sign", "deep"])?;
    Ok((acl, alice, bob))
}

#[test]
fn threshold_is_the_codimension_fraction() {
    // Gr(2,4): dimension 2 · (4 − 2) = 4.
    assert_eq!(stability_threshold((2, 4), &[]).unwrap().value(), 0.0);
    assert_eq!(stability_threshold((2, 4), &[1]).unwrap().value(), 0.25);
    assert_eq!(stability_threshold((2, 4), &[2]).unwrap().value(), 0.5);
    assert_eq!(stability_threshold((2, 4), &[1, 1]).unwrap().value(), 0.5);
    assert_eq!(stability_threshold((2, 4), &[2, 1]).unwrap().value(), 0.75);
    assert_eq!(stability_threshold((2, 4), &[2, 2]).unwrap().value(), 1.0);
    // Gr(3,6): dimension 3 · 3 = 9.
    assert_eq!(
        stability_threshold((3, 6), &[1]).unwrap().value(),
        1.0 / 9.0
    );
    assert_eq!(
        stability_threshold((3, 6), &[3, 2, 1]).unwrap().value(),
        6.0 / 9.0
    );
}

#[test]
fn threshold_rejects_invalid_input() {
    assert!(matches!(
        stability_threshold((0, 4), &[1]),
        Err(SchubertError::InvalidGrassmannian { k: 0, n: 4, .. })
    ));
    assert!(matches!(
        stability_threshold((2, 2), &[1]),
        Err(SchubertError::InvalidGrassmannian { k: 2, n: 2, .. })
    ));
    assert!(matches!(
        stability_threshold((3, 2), &[1]),
        Err(SchubertError::InvalidGrassmannian { k: 3, n: 2, .. })
    ));
    assert!(matches!(
        stability_threshold((2, 1), &[1]),
        Err(SchubertError::InvalidGrassmannian { k: 2, n: 1, .. })
    ));
    // A part wider than the box, an increasing partition, too many parts.
    assert!(matches!(
        stability_threshold((2, 4), &[3]),
        Err(SchubertError::InvalidPartition { partition, k: 2, n: 4, .. })
            if partition == vec![3]
    ));
    assert!(matches!(
        stability_threshold((2, 4), &[1, 2]),
        Err(SchubertError::InvalidPartition { partition, k: 2, n: 4, .. })
            if partition == vec![1, 2]
    ));
    assert!(matches!(
        stability_threshold((2, 4), &[1, 1, 1]),
        Err(SchubertError::InvalidPartition { partition, k: 2, n: 4, .. })
            if partition == vec![1, 1, 1]
    ));
    // k · (n − k) does not fit in a usize.
    assert!(matches!(
        stability_threshold((2, usize::MAX), &[1]),
        Err(SchubertError::InvalidGrassmannian { k: 2, n, .. }) if n == usize::MAX
    ));
}

/// A threshold is an `f64` fraction. Past 2^53 the codimension and the
/// dimension are no longer exactly representable, and casting before
/// dividing rounded a non-point class up to `1.0` — the point class's
/// threshold. Such a Grassmannian is rejected rather than mis-measured.
#[cfg(target_pointer_width = "64")]
#[test]
fn threshold_rejects_dimensions_beyond_f64_precision() {
    // dimension 2^53 + 1, codimension 2^53: the exact quotient is below 1.
    assert!(matches!(
        stability_threshold((1, 9_007_199_254_740_994), &[9_007_199_254_740_992]),
        Err(SchubertError::InvalidGrassmannian { k: 1, n, .. })
            if n == 9_007_199_254_740_994
    ));
    // 2^53 itself is exactly representable and stays accepted.
    let exact = stability_threshold((1, 9_007_199_254_740_993), &[9_007_199_254_740_991]).unwrap();
    assert_eq!(
        exact.value(),
        9_007_199_254_740_991.0 / 9_007_199_254_740_992.0
    );
    assert!(exact.value() < 1.0);
}

#[test]
fn stability_is_inclusive_at_the_threshold_and_absent_at_zero_trust() {
    let sign = stability_threshold((2, 4), &[1, 1]).unwrap();
    assert!(!is_stable_at(TrustLevel::NONE, sign));
    assert!(!is_stable_at(TrustLevel::new(0.5 - 1e-9), sign));
    assert!(is_stable_at(TrustLevel::new(0.5), sign));
    assert!(is_stable_at(TrustLevel::FULL, sign));

    let identity = stability_threshold((2, 4), &[]).unwrap();
    assert!(!is_stable_at(TrustLevel::NONE, identity));
    assert!(is_stable_at(TrustLevel::new(1e-9), identity));

    let point = stability_threshold((2, 4), &[2, 2]).unwrap();
    assert!(!is_stable_at(TrustLevel::new(1.0 - 1e-9), point));
    assert!(is_stable_at(TrustLevel::FULL, point));
}

/// `TrustLevel`'s tuple field is public, so a caller can leave the `[0, 1]`
/// domain the constructor clamps finite values to. Outside it the
/// predicate compares the raw value as-is: above `FULL` every
/// positive-dimension class is stable, and a NaN or negative trust
/// stabilizes nothing.
#[test]
fn raw_trust_outside_the_unit_interval_is_compared_as_is() {
    let point = stability_threshold((2, 4), &[2, 2]).unwrap();
    assert!(is_stable_at(TrustLevel(3.0), point));
    assert!(is_stable_at(TrustLevel(f64::INFINITY), point));
    assert!(!is_stable_at(TrustLevel(f64::NAN), point));
    assert!(!is_stable_at(TrustLevel(-1.0), point));
    // The comparison is literal on both sides. Against every threshold
    // `stability_threshold` can return (all at most `FULL`) a clamped trust
    // would answer the same; only a raw threshold above `FULL` tells
    // "compared as-is" apart from "clamped first".
    assert!(is_stable_at(TrustLevel(3.5), TrustLevel(3.5)));
    assert!(!is_stable_at(TrustLevel(3.0), TrustLevel(3.5)));
}

/// A class held on a Grassmannian past the precision bound
/// [`stability_threshold`] accepts is measured nowhere: every analysis
/// function names [`SchubertError::InvalidGrassmannian`] — not a partition
/// error, and not a panic.
#[cfg(target_pointer_width = "64")]
#[test]
fn analysis_functions_name_the_dimension_bound() {
    let n = (1usize << 53) + 2;
    let mut acl = AccessController::new(1, n).unwrap();
    acl.register_capability(Capability::new(
        CapabilityId::new("huge").unwrap(),
        "huge",
        vec![1usize << 53],
        CapabilityKind::ReadLike,
    ))
    .unwrap();
    let who = acl
        .create_principal(PrincipalId::new("who").unwrap())
        .unwrap();
    acl.grant(&who, "huge").unwrap();

    fn names_the_bound<T>(result: Result<T, SchubertError>) -> bool {
        matches!(
            result,
            Err(SchubertError::InvalidGrassmannian { k: 1, n, .. }) if n == (1usize << 53) + 2
        )
    }
    assert!(names_the_bound(analyze_stability(&acl, &who)));
    assert!(names_the_bound(stable_capabilities_at(
        &acl,
        &who,
        TrustLevel::FULL
    )));
}

/// The measurement is namespace arithmetic; a principal id is only a label
/// on the report. An id the constructor rejects is still reachable through
/// `Deserialize`, and must not turn the decomposition into an error — a
/// review round briefly made it one, by reading the measured side off a
/// report built under a synthesized (validated) id.
#[cfg(feature = "serde")]
#[test]
fn decomposition_does_not_depend_on_the_composed_label() {
    let mut acl = controller(&[("handoff", &[1])]).unwrap();
    let alice = deserialized::principal("a\0");
    let bob = PrincipalId::new("bob").unwrap();
    acl.create_principal(alice.clone()).unwrap();
    acl.create_principal(bob.clone()).unwrap();
    for holder in [&alice, &bob] {
        acl.grant(holder, "handoff").unwrap();
    }
    // The composition is well-formed …
    schubert::composition::compose(&acl, &alice, "handoff", &bob, "handoff").unwrap();
    // … so is its decomposition: the interface is consumed on both sides
    // and nothing is retained.
    let d = decompose_composed_stability(&acl, &alice, "handoff", &bob, "handoff").unwrap();
    assert_eq!(d.composed, vec![0]);
    assert_eq!(d.predicted, vec![0]);
    assert!(d.deviating.is_empty());
}

/// Feed a newtype struct the way a real deserializer would — through
/// `Deserialize`, not `PrincipalId::new` — so an id the constructor rejects
/// is reachable, as it is to any downstream caller.
#[cfg(feature = "serde")]
mod deserialized {
    use serde::de::{Deserializer, Visitor};
    use serde::Deserialize;

    use schubert::PrincipalId;

    /// A newtype whose inner value is deserialized directly from `S`.
    struct Newtype<S>(S);

    impl<'de, S: Deserializer<'de>> Deserializer<'de> for Newtype<S> {
        type Error = S::Error;

        fn deserialize_any<V: Visitor<'de>>(self, _visitor: V) -> Result<V::Value, Self::Error> {
            Err(serde::de::Error::custom(
                "only newtype structs are supported",
            ))
        }

        fn deserialize_newtype_struct<V: Visitor<'de>>(
            self,
            _name: &'static str,
            visitor: V,
        ) -> Result<V::Value, Self::Error> {
            visitor.visit_newtype_struct(self.0)
        }

        serde::forward_to_deserialize_any! {
            bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes
            byte_buf option unit unit_struct seq tuple tuple_struct map struct enum
            identifier ignored_any
        }
    }

    /// A `PrincipalId` carrying text the constructor rejects.
    pub(super) fn principal(id: &str) -> PrincipalId {
        PrincipalId::deserialize(Newtype(serde::de::value::StrDeserializer::<
            serde::de::value::Error,
        >::new(id)))
        .expect("a newtype struct deserializes from its inner value")
    }
}

/// Raw walls are per capability, not per Schubert class: two capabilities
/// indexed by the same class get a wall each, and one granted twice still
/// gets a single wall.
#[test]
fn raw_walls_are_one_per_distinct_capability() {
    let mut acl = controller(&[("one", &[2]), ("two", &[2])]).unwrap();
    let p = holder(&mut acl, "p", &["one", "two", "one"]).unwrap();
    let report = analyze_stability(&acl, &p).unwrap();

    let mut walled: Vec<String> = report
        .walls
        .iter()
        .map(|wall| wall.destabilized_class.to_string())
        .collect();
    walled.sort();
    assert_eq!(walled, vec!["one", "two"]);
    // Class (2) has codimension 2 and its own dimension 2: the wall sits at 2/2.
    assert!(report.walls.iter().all(|wall| wall.trust_level == 1.0));
    assert_eq!(report.total_capabilities, 2);
}

/// Review round 4: every fixture in this file lived on Gr(2,4), whose
/// thresholds are quarters — exact even after a trip through `f32`. On
/// Gr(2,5) the threshold of `(2)` is `2/6`, which is not, and this pins the
/// public contract between the two halves of the instrument on it: the rows
/// a report returns are the rows its verdict measured. With the point class
/// retained the composed diagram also ends in a row at exactly `FULL` — a
/// row a filter applied after the verdict could drop without a test
/// noticing (review round 5).
#[test]
fn returned_rows_match_the_verdict_at_a_non_binary_threshold() {
    let mut acl = AccessController::new(2, 5).unwrap();
    for (id, partition) in [
        ("handoff", vec![1]),
        ("audit", vec![2]),
        ("deep", vec![2, 1]),
        ("point", vec![3, 3]),
    ] {
        acl.register_capability(Capability::new(
            CapabilityId::new(id).unwrap(),
            id,
            partition,
            CapabilityKind::ReadLike,
        ))
        .unwrap();
    }
    let alice = holder(&mut acl, "alice", &["handoff", "audit"]).unwrap();
    let bob = holder(&mut acl, "bob", &["handoff", "deep", "point"]).unwrap();

    let audit = stability_threshold((2, 5), &[2]).unwrap();
    let deep = stability_threshold((2, 5), &[2, 1]).unwrap();
    assert_eq!(audit.value(), 2.0 / 6.0);
    assert_ne!(audit.value() as f32 as f64, audit.value());
    assert_eq!(
        stability_threshold((2, 5), &[3, 3]).unwrap(),
        TrustLevel::FULL
    );

    let report = analyze_composed_stability(&acl, &alice, "handoff", &bob, "handoff").unwrap();
    let d = decompose_composed_stability(&acl, &alice, "handoff", &bob, "handoff").unwrap();

    // The returned composed rows are exactly the thresholds, at `f64` precision.
    let rows: Vec<TrustLevel> = report
        .phase_diagram_composed
        .phase_diagram
        .iter()
        .map(|row| row.trust_level)
        .collect();
    assert_eq!(rows, vec![TrustLevel::NONE, audit, deep, TrustLevel::FULL]);
    // Every returned row was compared …
    for row in &rows {
        assert!(
            d.trust_levels.contains(row),
            "row at {} not compared",
            row.value()
        );
    }
    // … and the measured counts are the in-force counts of those rows.
    for (trust, measured) in d.trust_levels.iter().zip(&d.composed) {
        let in_force = report
            .phase_diagram_composed
            .phase_diagram
            .iter()
            .rev()
            .find(|row| row.trust_level <= *trust)
            .map(|row| row.stable_capabilities.len())
            .unwrap_or(0);
        assert_eq!(in_force, *measured, "at trust {}", trust.value());
    }
    // At full trust all three retained capabilities are in force in the
    // returned rows — the point class included.
    assert_eq!(
        rows_in_force(&report.phase_diagram_composed, TrustLevel::FULL),
        3
    );
    assert_eq!(d.composed.last(), Some(&3));
    assert!(report.is_additive);
    assert_eq!(report.is_additive, d.deviating.is_empty());
    assert_eq!(report.non_additive_breakpoints, d.deviating);
}

/// The count a report's rows put in force at `trust`: that of its last row
/// at or below, or zero before the first row.
fn rows_in_force(report: &StabilityReport, trust: TrustLevel) -> usize {
    report
        .phase_diagram
        .iter()
        .rev()
        .find(|row| row.trust_level <= trust)
        .map_or(0, |row| row.stable_capabilities.len())
}

/// A composition that retains nothing still returns its diagram — the one
/// opening row at trust `0.0`, with nothing stable — under an additive
/// verdict. (Review round 5: clearing that row passed the whole suite.)
#[test]
fn an_empty_composition_keeps_its_opening_row() {
    let mut acl = controller(&[("handoff", &[1])]).unwrap();
    let alice = holder(&mut acl, "alice", &["handoff"]).unwrap();
    let bob = holder(&mut acl, "bob", &["handoff"]).unwrap();

    let report = analyze_composed_stability(&acl, &alice, "handoff", &bob, "handoff").unwrap();
    let rows: Vec<(f64, usize)> = report
        .phase_diagram_composed
        .phase_diagram
        .iter()
        .map(|row| (row.trust_level.value(), row.stable_capabilities.len()))
        .collect();
    assert_eq!(rows, vec![(0.0, 0)]);
    assert_eq!(report.phase_diagram_composed.total_capabilities, 0);
    assert!(report.is_additive);
    assert!(report.non_additive_breakpoints.is_empty());
}

/// The rows a sound diagram has for `thresholds`: one at the synthetic
/// opening sample `0.0` and one per distinct positive threshold, each
/// counting the thresholds met there. Computed here, not by the crate.
fn sound_rows(thresholds: &[TrustLevel]) -> Vec<(f64, usize)> {
    let mut levels: Vec<f64> = vec![0.0];
    levels.extend(thresholds.iter().map(|t| t.value()).filter(|t| *t > 0.0));
    levels.sort_by(|a, b| a.partial_cmp(b).unwrap());
    levels.dedup();
    levels
        .into_iter()
        .map(|t| (t, thresholds.iter().filter(|x| x.value() <= t).count()))
        .collect()
}

/// Review round 6: every composed fixture so far opened on an *empty* row.
/// With the identity class retained the composed diagram opens on a
/// populated one — stable from every positive trust — and a filter that
/// dropped it after the verdict passed the whole suite. The rows, the
/// decomposition and the verdict are pinned together on it.
#[test]
fn a_populated_opening_row_survives_the_verdict() {
    let mut acl = controller(&[("hand", &[1]), ("unit", &[]), ("audit", &[2])]).unwrap();
    let alice = holder(&mut acl, "alice", &["hand", "unit"]).unwrap();
    let bob = holder(&mut acl, "bob", &["hand", "audit"]).unwrap();

    // Retained: the identity class and `(2)` — thresholds 0 and 1/2.
    let unit = stability_threshold((2, 4), &[]).unwrap();
    let audit = stability_threshold((2, 4), &[2]).unwrap();
    let report = analyze_composed_stability(&acl, &alice, "hand", &bob, "hand").unwrap();
    let d = decompose_composed_stability(&acl, &alice, "hand", &bob, "hand").unwrap();

    let summary: Vec<(f64, usize)> = report
        .phase_diagram_composed
        .phase_diagram
        .iter()
        .map(|row| (row.trust_level.value(), row.stable_capabilities.len()))
        .collect();
    assert_eq!(summary, sound_rows(&[unit, audit]));
    assert_eq!(summary, vec![(0.0, 1), (0.5, 2)]);
    // The opening row is the limit just above zero: at any positive trust
    // below 1/2 the identity class is already in force.
    assert_eq!(
        rows_in_force(&report.phase_diagram_composed, TrustLevel::new(0.125)),
        1
    );
    // Compared from that limit upward — and additive.
    let levels: Vec<f64> = d.trust_levels.iter().map(|t| t.value()).collect();
    assert_eq!(levels, vec![0.0, 0.5]);
    assert_eq!(d.composed, vec![1, 2]);
    assert_eq!(d.predicted, vec![1, 2]);
    assert!(report.is_additive);
    assert!(report.non_additive_breakpoints.is_empty());
}

/// The classes a generated family of compositions is built from, on
/// Gr(2,5): every threshold from the identity class to the point class, and
/// two capabilities that share one (`mid` and `twin`).
const FAMILY: &[(&str, &[usize])] = &[
    ("unit", &[]),      // 0
    ("low", &[1]),      // 1/6
    ("mid", &[2]),      // 2/6
    ("twin", &[1, 1]),  // 2/6 — `mid`'s threshold, another capability
    ("deep", &[2, 1]),  // 3/6
    ("point", &[3, 3]), // 6/6
];

/// Check one composition end to end against an oracle computed here:
/// the rows a sound diagram must have, and inclusion–exclusion over the
/// retained capabilities — never the crate's own counting.
fn check_composition(
    grassmannian: (usize, usize),
    classes: &[(&str, &[usize])],
    a: &[&str],
    b: &[&str],
    interface: &str,
    what: &str,
) {
    let mut acl = AccessController::new(grassmannian.0, grassmannian.1).unwrap();
    for (id, partition) in classes {
        let (id, partition): (&str, &[usize]) = (*id, *partition);
        acl.register_capability(Capability::new(
            CapabilityId::new(id).unwrap(),
            id,
            partition.to_vec(),
            CapabilityKind::ReadLike,
        ))
        .unwrap();
    }
    let alice = holder(&mut acl, "alice", a).unwrap();
    let bob = holder(&mut acl, "bob", b).unwrap();

    // The oracle: thresholds straight from the public constructor, and
    // what each side retains.
    let thresholds: Vec<(&str, TrustLevel)> = classes
        .iter()
        .map(|(id, partition)| (*id, stability_threshold(grassmannian, partition).unwrap()))
        .collect();
    let retained = |caps: &[&str]| -> Vec<(String, TrustLevel)> {
        caps.iter()
            .filter(|id| **id != interface)
            .map(|id| {
                (
                    (*id).to_string(),
                    thresholds.iter().find(|(cid, _)| *cid == *id).unwrap().1,
                )
            })
            .collect()
    };
    let side_a = retained(a);
    let side_b = retained(b);
    // The composed namespace is `A′ ∪ B′`, by capability id.
    let mut composed: Vec<(String, TrustLevel)> = side_a.clone();
    for (id, threshold) in &side_b {
        if !composed.iter().any(|(other, _)| other == id) {
            composed.push((id.clone(), *threshold));
        }
    }
    let shared: Vec<(String, TrustLevel)> = side_a
        .iter()
        .filter(|(id, _)| side_b.iter().any(|(other, _)| other == id))
        .cloned()
        .collect();
    let met = |side: &[(String, TrustLevel)], trust: f64| {
        side.iter().filter(|(_, t)| t.value() <= trust).count()
    };

    let report = analyze_composed_stability(&acl, &alice, interface, &bob, interface).unwrap();
    let d = decompose_composed_stability(&acl, &alice, interface, &bob, interface).unwrap();

    // The returned rows are exactly a sound diagram's …
    let composed_thresholds: Vec<TrustLevel> = composed.iter().map(|(_, t)| *t).collect();
    let oracle_rows = sound_rows(&composed_thresholds);
    let summary: Vec<(f64, usize)> = report
        .phase_diagram_composed
        .phase_diagram
        .iter()
        .map(|row| (row.trust_level.value(), row.stable_capabilities.len()))
        .collect();
    assert_eq!(summary, oracle_rows, "{what}: returned rows");
    assert_eq!(
        report.phase_diagram_composed.total_capabilities,
        composed.len(),
        "{what}: total capabilities"
    );

    // … the counts are read off those rows at every compared level, and
    // agree with the oracle and with inclusion–exclusion …
    let levels: Vec<f64> = oracle_rows.iter().map(|(trust, _)| *trust).collect();
    assert_eq!(
        d.trust_levels.iter().map(|t| t.value()).collect::<Vec<_>>(),
        levels,
        "{what}: compared levels"
    );
    for (i, trust) in d.trust_levels.iter().enumerate() {
        let t = trust.value();
        assert_eq!(
            rows_in_force(&report.phase_diagram_composed, *trust),
            d.composed[i],
            "{what}: in force at {t}"
        );
        assert_eq!(d.composed[i], met(&composed, t), "{what}: measured at {t}");
        assert_eq!(
            d.predicted[i],
            met(&side_a, t) + met(&side_b, t) - met(&shared, t),
            "{what}: predicted at {t}"
        );
    }
    // … including strictly between rows, where nothing else had looked.
    for pair in levels.windows(2) {
        let t = (pair[0] + pair[1]) / 2.0;
        assert_eq!(
            rows_in_force(&report.phase_diagram_composed, TrustLevel::new(t)),
            met(&composed, t),
            "{what}: in force at {t}"
        );
    }
    assert!(report.is_additive, "{what}: verdict");
    assert!(
        report.non_additive_breakpoints.is_empty(),
        "{what}: deviations"
    );
}

/// Review round 7: two more shape-specific filters — one clearing a diagram
/// made of the identity class alone, one dropping every step below 1/4 —
/// compiled and passed every fixture. So not another fixture: every
/// composition of a family, each checked against an oracle computed here.
/// Each class is retained by A only, by B only, by both, or by neither —
/// `4^6` compositions, covering every staircase these thresholds can form,
/// with and without overlap between the sides.
#[test]
fn every_composition_of_a_family_matches_an_independent_oracle() {
    let mut classes: Vec<(&str, &[usize])> = vec![("hand", &[1])];
    classes.extend(FAMILY.iter().copied());

    for assignment in 0..4usize.pow(FAMILY.len() as u32) {
        let mut code = assignment;
        let mut a: Vec<&str> = vec!["hand"];
        let mut b: Vec<&str> = vec!["hand"];
        for (id, _) in FAMILY {
            match code % 4 {
                1 => a.push(id),
                2 => b.push(id),
                3 => {
                    a.push(id);
                    b.push(id);
                }
                _ => {}
            }
            code /= 4;
        }
        check_composition(
            (2, 5),
            &classes,
            &a,
            &b,
            "hand",
            &format!("assignment {assignment}"),
        );
    }
}

/// Pre-0.6.0 defect: `stable_capabilities_at` returned the first N granted
/// capabilities, where N was the stable count. Here the point class σ(2,2)
/// is granted first and is stable only at full trust; `read` is stable from
/// 0.25.
#[test]
fn defect_positional_labels_stable_capabilities_at_is_truthful() {
    let mut acl = controller(&[("point", &[2, 2]), ("read", &[1])]).unwrap();
    let p = holder(&mut acl, "p", &["point", "read"]).unwrap();

    assert_eq!(
        stable_capabilities_at(&acl, &p, TrustLevel::NONE).unwrap(),
        Vec::<String>::new()
    );
    assert_eq!(
        stable_capabilities_at(&acl, &p, TrustLevel::new(0.25)).unwrap(),
        vec!["read"]
    );
    assert_eq!(
        stable_capabilities_at(&acl, &p, TrustLevel::new(0.5)).unwrap(),
        vec!["read"]
    );
    assert_eq!(
        stable_capabilities_at(&acl, &p, TrustLevel::FULL).unwrap(),
        vec!["point", "read"]
    );
}

/// The same defect in the report: breakpoint labels are the actually-stable
/// capabilities in grant order — not a prefix of the grant list.
#[test]
fn defect_positional_labels_report_labels_follow_the_class() {
    let mut acl = controller(&[("point", &[2, 2]), ("read", &[1]), ("deep", &[2, 1])]).unwrap();
    let p = holder(&mut acl, "p", &["point", "deep", "read"]).unwrap();
    let report = analyze_stability(&acl, &p).unwrap();

    assert_eq!(trusts(&report), vec![0.0, 0.25, 0.75, 1.0]);
    assert_eq!(counts(&report), vec![0, 1, 2, 3]);
    assert_eq!(report.phase_diagram[1].stable_capabilities, vec!["read"]);
    assert_eq!(
        report.phase_diagram[1].unstable_capabilities,
        vec!["point", "deep"]
    );
    assert_eq!(
        report.phase_diagram[2].stable_capabilities,
        vec!["deep", "read"]
    );
    assert_eq!(
        report.phase_diagram[3].unstable_capabilities,
        Vec::<String>::new()
    );
    assert_eq!(report.total_capabilities, 3);
}

/// Pre-0.6.0 defect: under the phase-window condition every class with
/// positive dimension was stable at every positive trust — one plateau.
/// Threshold semantics makes the diagram a staircase.
#[test]
fn defect_flat_diagram_phase_diagram_is_trust_dependent() {
    let mut acl = controller(&[("read", &[1]), ("sign", &[1, 1]), ("deep", &[2, 1])]).unwrap();
    let p = holder(&mut acl, "p", &["read", "sign", "deep"]).unwrap();
    let report = analyze_stability(&acl, &p).unwrap();

    assert_eq!(trusts(&report), vec![0.0, 0.25, 0.5, 0.75]);
    assert_eq!(counts(&report), vec![0, 1, 2, 3]);
}

#[test]
fn equal_codimensions_share_one_breakpoint() {
    let mut acl = controller(&[("write", &[2]), ("sign", &[1, 1])]).unwrap();
    let p = holder(&mut acl, "p", &["write", "sign"]).unwrap();
    let report = analyze_stability(&acl, &p).unwrap();

    assert_eq!(trusts(&report), vec![0.0, 0.5]);
    assert_eq!(counts(&report), vec![0, 2]);
}

#[test]
fn full_trust_stabilizes_every_capability() {
    let mut acl = controller(&[
        ("read", &[1]),
        ("write", &[2]),
        ("sign", &[1, 1]),
        ("manage", &[2, 1]),
        ("admin", &[2, 2]),
    ])
    .unwrap();
    let p = holder(&mut acl, "p", &["read", "write", "sign", "manage", "admin"]).unwrap();

    assert_eq!(
        stable_capabilities_at(&acl, &p, TrustLevel::FULL)
            .unwrap()
            .len(),
        5
    );
    assert_eq!(
        stable_capabilities_at(&acl, &p, TrustLevel::NONE)
            .unwrap()
            .len(),
        0
    );
}

/// `walls` is the raw amari engine view (documented as a different unit):
/// one wall per positive-dimension capability, none for the point class.
#[test]
fn walls_field_is_the_raw_engine_view() {
    let mut acl = controller(&[("read", &[1]), ("sign", &[1, 1]), ("admin", &[2, 2])]).unwrap();
    let p = holder(&mut acl, "p", &["read", "sign", "admin"]).unwrap();
    let report = analyze_stability(&acl, &p).unwrap();

    let mut ids: Vec<String> = report
        .walls
        .iter()
        .map(|w| w.destabilized_class.to_string())
        .collect();
    ids.sort();
    assert_eq!(ids, vec!["read", "sign"]);
}

/// The identity class (empty partition, threshold 0) is stable at every
/// positive trust and never at exactly zero: the report's opening entry is
/// the limit just above zero, and the query at exactly zero is empty.
#[test]
fn identity_class_opens_the_diagram() {
    let mut acl = controller(&[("unit", &[]), ("read", &[1])]).unwrap();
    let p = holder(&mut acl, "p", &["unit", "read"]).unwrap();
    let report = analyze_stability(&acl, &p).unwrap();

    assert_eq!(trusts(&report), vec![0.0, 0.25]);
    assert_eq!(counts(&report), vec![1, 2]);
    assert_eq!(report.phase_diagram[0].stable_capabilities, vec!["unit"]);
    assert_eq!(report.phase_diagram[0].unstable_capabilities, vec!["read"]);
    assert_eq!(
        report.phase_diagram[1].unstable_capabilities,
        Vec::<String>::new()
    );
    assert_eq!(
        stable_capabilities_at(&acl, &p, TrustLevel::NONE).unwrap(),
        Vec::<String>::new()
    );
    assert_eq!(
        stable_capabilities_at(&acl, &p, TrustLevel::new(1e-9)).unwrap(),
        vec!["unit"]
    );
}

/// Registration delegates validation to amari, which accepts a partition
/// with more than `k` parts; the raw engine then underflows computing its
/// dimension. The instrument must return the typed error, never panic.
#[test]
fn out_of_box_partition_errors_instead_of_panicking() {
    let mut acl = controller(&[("weird", &[2, 2, 1])]).unwrap();
    let p = holder(&mut acl, "p", &["weird"]).unwrap();

    assert!(matches!(
        analyze_stability(&acl, &p),
        Err(SchubertError::InvalidPartition { k: 2, n: 4, .. })
    ));
    assert!(matches!(
        stable_capabilities_at(&acl, &p, TrustLevel::FULL),
        Err(SchubertError::InvalidPartition { k: 2, n: 4, .. })
    ));
}

/// The composed analysis validates both ORIGINAL namespaces before
/// composing: an out-of-box class must be caught even when it is the
/// consumed interface, which the retained views never contain.
#[test]
fn composed_analysis_rejects_an_out_of_box_interface_class() {
    let mut acl = controller(&[("weird", &[2, 2, 1])]).unwrap();
    let alice = holder(&mut acl, "alice", &["weird"]).unwrap();
    let bob = holder(&mut acl, "bob", &["weird"]).unwrap();

    assert!(matches!(
        decompose_composed_stability(&acl, &alice, "weird", &bob, "weird"),
        Err(SchubertError::InvalidPartition { k: 2, n: 4, .. })
    ));
    assert!(matches!(
        analyze_composed_stability(&acl, &alice, "weird", &bob, "weird"),
        Err(SchubertError::InvalidPartition { k: 2, n: 4, .. })
    ));

    // A valid, B invalid: B's validation is exercised in its own right.
    let mut acl = controller(&[("read", &[1]), ("weird", &[2, 2, 1])]).unwrap();
    let alice = holder(&mut acl, "alice", &["read"]).unwrap();
    let bob = holder(&mut acl, "bob", &["weird"]).unwrap();
    assert!(matches!(
        decompose_composed_stability(&acl, &alice, "read", &bob, "weird"),
        Err(SchubertError::InvalidPartition { k: 2, n: 4, .. })
    ));
    assert!(matches!(
        analyze_composed_stability(&acl, &alice, "read", &bob, "weird"),
        Err(SchubertError::InvalidPartition { k: 2, n: 4, .. })
    ));
}

/// Both principals are resolved before either is validated: an unknown
/// principal is reported as such even when the other holds an invalid class.
#[test]
fn composition_analysis_reports_lookup_errors_before_validation() {
    let mut acl = controller(&[("weird", &[2, 2, 1])]).unwrap();
    let alice = holder(&mut acl, "alice", &["weird"]).unwrap();
    let ghost = PrincipalId::new("ghost").unwrap();

    assert!(matches!(
        decompose_composed_stability(&acl, &alice, "weird", &ghost, "weird"),
        Err(SchubertError::PrincipalNotFound(name)) if name == "ghost"
    ));
    assert!(matches!(
        analyze_composed_stability(&acl, &alice, "weird", &ghost, "weird"),
        Err(SchubertError::PrincipalNotFound(name)) if name == "ghost"
    ));
}

/// `AccessController::grant` accepts the same capability twice. The report
/// counts a capability once — in the labels, the counts, and the walls.
#[test]
fn duplicate_grants_are_counted_once_in_the_report() {
    let mut acl = controller(&[("audit", &[2]), ("read", &[1])]).unwrap();
    let p = holder(&mut acl, "p", &["audit", "read", "audit"]).unwrap();
    let report = analyze_stability(&acl, &p).unwrap();

    assert_eq!(report.total_capabilities, 2);
    assert_eq!(trusts(&report), vec![0.0, 0.25, 0.5]);
    assert_eq!(counts(&report), vec![0, 1, 2]);
    assert_eq!(report.walls.len(), 2);
    assert_eq!(
        stable_capabilities_at(&acl, &p, TrustLevel::FULL).unwrap(),
        vec!["audit", "read"]
    );
}

/// Pre-0.6.0 defect: `is_additive` compared the engine's count on the
/// composed namespace with the same count on the same namespace — true by
/// construction. The prediction is now built from the constituents and is
/// inclusion–exclusion.
#[test]
fn defect_self_comparison_prediction_is_inclusion_exclusion() {
    let (acl, alice, bob) = overlapping_fixture().unwrap();
    let d = decompose_composed_stability(&acl, &alice, "handoff", &bob, "handoff").unwrap();

    assert_eq!(trusts_of(&d), vec![0.0, 0.5, 0.75]);
    assert_eq!(d.retained_a, vec![0, 2, 2]);
    assert_eq!(d.retained_b, vec![0, 1, 2]);
    assert_eq!(d.shared, vec![0, 1, 1]);
    assert_eq!(d.predicted, vec![0, 2, 3]);
    assert_eq!(d.composed, vec![0, 2, 3]);
    assert_eq!(d.deviating, Vec::<TrustLevel>::new());
    let composed = schubert::compose(&acl, &alice, "handoff", &bob, "handoff").unwrap();
    assert_eq!(d.composition_multiplicity, composed.multiplicity);

    let report = analyze_composed_stability(&acl, &alice, "handoff", &bob, "handoff").unwrap();
    assert!(report.is_additive);
    assert!(report.non_additive_breakpoints.is_empty());
    assert_eq!(trusts(&report.phase_diagram_composed), vec![0.0, 0.5, 0.75]);
    assert_eq!(counts(&report.phase_diagram_composed), vec![0, 2, 3]);
}

/// The measured side of the decomposition is the composed diagram that
/// `analyze_composed_stability` returns, sampled on the grid — not a second
/// count model running beside it.
#[test]
fn decomposition_measures_the_returned_diagram() {
    let (acl, alice, bob) = overlapping_fixture().unwrap();
    let report = analyze_composed_stability(&acl, &alice, "handoff", &bob, "handoff").unwrap();
    let d = decompose_composed_stability(&acl, &alice, "handoff", &bob, "handoff").unwrap();

    assert_eq!(d.trust_levels.len(), d.composed.len());
    for (trust, measured) in d.trust_levels.iter().zip(&d.composed) {
        let in_force = report
            .phase_diagram_composed
            .phase_diagram
            .iter()
            .rev()
            .find(|bp| bp.trust_level <= *trust)
            .map(|bp| bp.stable_capabilities.len());
        assert_eq!(Some(*measured), in_force, "at trust {}", trust.value());
    }
}

/// Falsifiability: the detector must be able to fire. A law that forgets
/// the shared capability double-counts it and is caught at every trust
/// level where it is stable; the additive law is not.
#[test]
fn additivity_detector_fires_on_a_false_law() {
    let (acl, alice, bob) = overlapping_fixture().unwrap();
    let d = decompose_composed_stability(&acl, &alice, "handoff", &bob, "handoff").unwrap();

    let naive: Vec<usize> = d
        .retained_a
        .iter()
        .zip(&d.retained_b)
        .map(|(a, b)| a + b)
        .collect();
    assert_eq!(naive, vec![0, 3, 4]);
    assert_eq!(
        d.deviating_against(&naive).unwrap(),
        vec![TrustLevel::new(0.5), TrustLevel::new(0.75)]
    );

    assert!(d.deviating_against(&d.predicted).unwrap().is_empty());
    assert_eq!(
        d.deviating_against(&[9, 9, 9]).unwrap(),
        vec![
            TrustLevel::new(0.0),
            TrustLevel::new(0.5),
            TrustLevel::new(0.75)
        ]
    );
}

#[test]
fn additivity_detector_rejects_a_mis_shaped_law() {
    let (acl, alice, bob) = overlapping_fixture().unwrap();
    let d = decompose_composed_stability(&acl, &alice, "handoff", &bob, "handoff").unwrap();

    assert!(matches!(
        d.deviating_against(&[0, 3]),
        Err(SchubertError::InvalidStabilityLaw {
            expected: 3,
            got: 2
        })
    ));
}

/// The comparison is not a self-comparison: perturb the measured side
/// through its public field and the additive law is reported as deviating
/// exactly there. A malformed measured side is a typed error, not a silent
/// empty verdict.
#[test]
fn additivity_comparison_is_independent_of_the_measurement() {
    let (acl, alice, bob) = overlapping_fixture().unwrap();
    let mut d = decompose_composed_stability(&acl, &alice, "handoff", &bob, "handoff").unwrap();

    d.composed[2] = 2; // as if the engine lost `deep` above its threshold
    assert_eq!(
        d.deviating_against(&d.predicted).unwrap(),
        vec![TrustLevel::new(0.75)]
    );

    d.composed.clear();
    assert!(matches!(
        d.deviating_against(&d.predicted),
        Err(SchubertError::InvalidStabilityLaw {
            expected: 3,
            got: 0
        })
    ));
}

/// With no shared retained capability the overlap term is zero and the
/// prediction is the plain sum of the retained constituents.
#[test]
fn additivity_disjoint_retained_sets_have_no_overlap_term() {
    let mut acl = controller(&[("read", &[1]), ("audit", &[2]), ("manage", &[2, 1])]).unwrap();
    let wall_a = holder(&mut acl, "wall-a", &["read", "audit"]).unwrap();
    let wall_b = holder(&mut acl, "wall-b", &["read", "manage"]).unwrap();

    let d = decompose_composed_stability(&acl, &wall_a, "read", &wall_b, "read").unwrap();
    assert_eq!(trusts_of(&d), vec![0.0, 0.5, 0.75]);
    assert_eq!(d.retained_a, vec![0, 1, 1]);
    assert_eq!(d.retained_b, vec![0, 0, 1]);
    assert_eq!(d.shared, vec![0, 0, 0]);
    assert_eq!(d.predicted, vec![0, 1, 2]);
    assert_eq!(d.composed, vec![0, 1, 2]);
    assert!(d.deviating.is_empty());
}

/// A state reachable through the public API: `grant` accepts the same
/// capability twice. The instrument counts a capability once, so the set
/// law must survive duplicates — in either orientation.
#[test]
fn duplicate_grants_do_not_break_the_set_law() {
    // A = {handoff, audit}; B = {handoff, sign, audit, audit}.
    let mut acl = controller(&[("handoff", &[1]), ("audit", &[2]), ("sign", &[1, 1])]).unwrap();
    let alice = holder(&mut acl, "alice", &["handoff", "audit"]).unwrap();
    let bob = holder(&mut acl, "bob", &["handoff", "sign", "audit", "audit"]).unwrap();

    let d = decompose_composed_stability(&acl, &alice, "handoff", &bob, "handoff").unwrap();
    // A′ = {audit}, B′ = {sign, audit}, shared = {audit}, C = {audit, sign}.
    assert_eq!(trusts_of(&d), vec![0.0, 0.5]);
    assert_eq!(d.retained_a, vec![0, 1]);
    assert_eq!(d.retained_b, vec![0, 2]);
    assert_eq!(d.shared, vec![0, 1]);
    assert_eq!(d.predicted, vec![0, 2]);
    assert_eq!(d.composed, vec![0, 2]);
    assert!(d.deviating.is_empty());

    // The same composition with the duplicated side as A.
    let d = decompose_composed_stability(&acl, &bob, "handoff", &alice, "handoff").unwrap();
    assert_eq!(d.retained_a, vec![0, 2]);
    assert_eq!(d.retained_b, vec![0, 1]);
    assert_eq!(d.shared, vec![0, 1]);
    assert_eq!(d.predicted, vec![0, 2]);
    assert_eq!(d.composed, vec![0, 2]);
    assert!(d.deviating.is_empty());
}

/// If the consumed interface capability was granted twice, no copy of it is
/// retained: `Namespace::revoke` removes one entry, the retained view must
/// remove them all.
#[test]
fn duplicate_interface_grant_leaves_no_retained_copy() {
    let mut acl = controller(&[("handoff", &[1]), ("audit", &[2]), ("sign", &[1, 1])]).unwrap();
    let alice = holder(&mut acl, "alice", &["handoff", "handoff", "audit"]).unwrap();
    let bob = holder(&mut acl, "bob", &["handoff", "sign"]).unwrap();

    let d = decompose_composed_stability(&acl, &alice, "handoff", &bob, "handoff").unwrap();
    // A′ = {audit}, B′ = {sign}, shared = {} — handoff survives nowhere.
    assert_eq!(trusts_of(&d), vec![0.0, 0.5]);
    assert_eq!(d.retained_a, vec![0, 1]);
    assert_eq!(d.retained_b, vec![0, 1]);
    assert_eq!(d.shared, vec![0, 0]);
    assert_eq!(d.predicted, vec![0, 2]);
    assert_eq!(d.composed, vec![0, 2]);
    assert!(d.deviating.is_empty());

    let report = analyze_composed_stability(&acl, &alice, "handoff", &bob, "handoff").unwrap();
    assert_eq!(report.phase_diagram_composed.total_capabilities, 2);
    assert!(report.is_additive);
}
