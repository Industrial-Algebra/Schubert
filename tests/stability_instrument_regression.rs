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

/// One registered class and the codimension of its partition. The oracle
/// derives its threshold itself — `codimension / (k · (n − k))` — so no
/// expected value is ever read back from the code under test.
#[derive(Clone, Copy)]
struct Class {
    id: &'static str,
    partition: &'static [usize],
    codimension: usize,
}

const fn class(id: &'static str, partition: &'static [usize], codimension: usize) -> Class {
    Class {
        id,
        partition,
        codimension,
    }
}

/// A composition to check: what each side is granted (in grant order), the
/// capability each side consumes, and whether one principal stands on both
/// sides.
struct Composition {
    what: String,
    grassmannian: (usize, usize),
    classes: Vec<Class>,
    a: Vec<&'static str>,
    b: Vec<&'static str>,
    a_output: &'static str,
    b_input: &'static str,
    /// One principal is composed with itself: `a` and `b` are then the same
    /// grants.
    solo: bool,
}

/// A diagram as the oracle states it: at each trust level, the ids stable
/// there and the ids not — each list in the namespace's grant order, the
/// order the book promises for a report's rows.
type LabelledRows = Vec<(f64, Vec<String>, Vec<String>)>;

/// The rows a sound producer must emit for `(id, threshold)` pairs given
/// in grant order: the opening sample at `0.0` — the limit just above
/// zero — then one row per distinct positive threshold.
fn oracle_rows(namespace: &[(String, f64)]) -> LabelledRows {
    let mut levels: Vec<f64> = namespace.iter().map(|(_, t)| *t).collect();
    levels.sort_by(f64::total_cmp);
    levels.dedup();
    if levels.first().is_none_or(|t| *t > 0.0) {
        levels.insert(0, 0.0);
    }
    levels
        .into_iter()
        .map(|t| {
            (
                t,
                namespace
                    .iter()
                    .filter(|(_, x)| *x <= t)
                    .map(|(id, _)| id.clone())
                    .collect(),
                namespace
                    .iter()
                    .filter(|(_, x)| *x > t)
                    .map(|(id, _)| id.clone())
                    .collect(),
            )
        })
        .collect()
}

fn labelled_rows(report: &StabilityReport) -> LabelledRows {
    report
        .phase_diagram
        .iter()
        .map(|row| {
            (
                row.trust_level.value(),
                row.stable_capabilities.clone(),
                row.unstable_capabilities.clone(),
            )
        })
        .collect()
}

fn ids_of(namespace: &[(String, f64)]) -> Vec<&str> {
    namespace.iter().map(|(id, _)| id.as_str()).collect()
}

/// The raw walls a report must list for `grants`, as `(id, trust)`: one
/// per distinct granted capability whose class has nonzero dimension, at
/// `codimension / (dimension − codimension)` — the ratio in the class's
/// own dimension, which is what the `walls` field documents. Which walls
/// there are is compared without regard to order — both sides sorted by id
/// — and their order is asserted separately: ascending by trust, as the
/// field documents.
fn oracle_walls(grants: &[&str], classes: &[Class], dimension: usize) -> Vec<(String, f64)> {
    let mut ids: Vec<&str> = grants.to_vec();
    ids.sort_unstable();
    ids.dedup();
    ids.into_iter()
        .filter_map(|id| {
            let codimension = classes
                .iter()
                .find(|class| class.id == id)
                .unwrap()
                .codimension;
            (codimension < dimension).then(|| {
                (
                    id.to_string(),
                    codimension as f64 / (dimension - codimension) as f64,
                )
            })
        })
        .collect()
}

fn sorted_walls(report: &StabilityReport) -> Vec<(String, f64)> {
    let mut walls: Vec<(String, f64)> = report
        .walls
        .iter()
        .map(|wall| (wall.destabilized_class.to_string(), wall.trust_level))
        .collect();
    walls.sort_by(|x, y| x.0.cmp(&y.0));
    walls
}

/// Every field of a single-principal report against the oracle.
fn check_report(
    what: &str,
    report: &StabilityReport,
    principal: &PrincipalId,
    grants: &[&str],
    classes: &[Class],
    dimension: usize,
) {
    assert_eq!(report.principal, *principal, "{what}: principal");
    assert_eq!(
        report.total_capabilities,
        grants.len(),
        "{what}: total capabilities"
    );
    let namespace: Vec<(String, f64)> = grants
        .iter()
        .map(|id| {
            let codimension = classes
                .iter()
                .find(|class| class.id == *id)
                .unwrap()
                .codimension;
            ((*id).to_string(), codimension as f64 / dimension as f64)
        })
        .collect();
    assert_eq!(
        labelled_rows(report),
        oracle_rows(&namespace),
        "{what}: rows"
    );
    assert_eq!(
        sorted_walls(report),
        oracle_walls(grants, classes, dimension),
        "{what}: raw walls"
    );
    // … listed in ascending trust order; the order among walls at one
    // trust level is not specified.
    let trusts: Vec<f64> = report.walls.iter().map(|wall| wall.trust_level).collect();
    assert!(
        trusts
            .windows(2)
            .all(|pair| pair[0].total_cmp(&pair[1]) != std::cmp::Ordering::Greater),
        "{what}: raw walls ascend by trust: {trusts:?}"
    );
}

/// Check one composition end to end against an oracle computed here:
/// every field of every value the two calls return.
fn check(composition: &Composition) {
    let Composition {
        what,
        grassmannian,
        classes,
        a,
        b,
        a_output,
        b_input,
        solo,
    } = composition;
    let (k, n) = *grassmannian;
    let dimension = k * (n - k);

    let mut acl = AccessController::new(k, n).unwrap();
    for class in classes {
        acl.register_capability(Capability::new(
            CapabilityId::new(class.id).unwrap(),
            class.id,
            class.partition.to_vec(),
            CapabilityKind::ReadLike,
        ))
        .unwrap();
    }
    let (alice, bob) = if *solo {
        assert_eq!(a, b, "{what}: one principal has one grant list");
        let one = holder(&mut acl, "solo", a).unwrap();
        (one.clone(), one)
    } else {
        (
            holder(&mut acl, "alice", a).unwrap(),
            holder(&mut acl, "bob", b).unwrap(),
        )
    };

    // The oracle: each held class turns on at `codimension / dimension`.
    let turn_on = |id: &str| {
        classes
            .iter()
            .find(|class| class.id == id)
            .unwrap()
            .codimension as f64
            / dimension as f64
    };
    let namespace_of = |grants: &[&str]| -> Vec<(String, f64)> {
        grants
            .iter()
            .map(|id| ((*id).to_string(), turn_on(id)))
            .collect()
    };
    let all_a = namespace_of(a);
    let all_b = namespace_of(b);
    // Each side's interface capability is consumed: A loses its output, B
    // its input.
    let side_a: Vec<(String, f64)> = all_a
        .iter()
        .filter(|(id, _)| id != a_output)
        .cloned()
        .collect();
    let side_b: Vec<(String, f64)> = all_b
        .iter()
        .filter(|(id, _)| id != b_input)
        .cloned()
        .collect();
    // The composed namespace is `A′ ∪ B′`, by id — A's retained grants in
    // A's grant order, then B's in B's, which is also the order of the
    // composed rows.
    let mut composed = side_a.clone();
    for (id, threshold) in &side_b {
        if !composed.iter().any(|(other, _)| other == id) {
            composed.push((id.clone(), *threshold));
        }
    }
    let shared: Vec<(String, f64)> = side_a
        .iter()
        .filter(|(id, _)| side_b.iter().any(|(other, _)| other == id))
        .cloned()
        .collect();
    let met = |namespace: &[(String, f64)], trust: f64| {
        namespace.iter().filter(|(_, t)| *t <= trust).count()
    };

    let report = analyze_composed_stability(&acl, &alice, a_output, &bob, b_input).unwrap();
    let d = decompose_composed_stability(&acl, &alice, a_output, &bob, b_input).unwrap();

    // 1. Which principals, which interface, what degree.
    assert_eq!(report.principal_a, alice, "{what}: principal A");
    assert_eq!(report.principal_b, bob, "{what}: principal B");
    assert_eq!(
        report.interface.output, *a_output,
        "{what}: consumed output"
    );
    assert_eq!(report.interface.input, *b_input, "{what}: consumed input");
    // Every composition in these families has degree 1. The `compose` unit
    // tests pin that for `[1]` with `[1]` and for `[2]` with `[1, 1]`.
    assert_eq!(report.composition_multiplicity, 1, "{what}: multiplicity");
    assert_eq!(
        d.composition_multiplicity, 1,
        "{what}: multiplicity, decomposed"
    );

    // 2. Every field of the three diagrams.
    check_report(
        &format!("{what} | A"),
        &report.phase_diagram_a,
        &alice,
        a,
        classes,
        dimension,
    );
    check_report(
        &format!("{what} | B"),
        &report.phase_diagram_b,
        &bob,
        b,
        classes,
        dimension,
    );
    let composed_label = PrincipalId::new(format!("composed({alice} ∘ {bob})")).unwrap();
    check_report(
        &format!("{what} | composed"),
        &report.phase_diagram_composed,
        &composed_label,
        &ids_of(&composed),
        classes,
        dimension,
    );

    // 3. `stable_capabilities_at` names the stable ids, in grant order. It
    // answers a point query, where nothing is stable at exactly zero — the
    // opening row at `0.0` is the limit just above zero, not that query.
    // It is asked at every row and at the floats adjacent to every positive
    // row: a capability turns on at its threshold, not one ULP sooner. The
    // trust is passed raw, through the public tuple field, so the float
    // above `FULL` reaches the comparison instead of being clamped to it.
    for (principal, grants) in [(&alice, a), (&bob, b)] {
        let stable_at = |trust: f64| -> Vec<String> {
            grants
                .iter()
                .filter(|id| trust > 0.0 && turn_on(id) <= trust)
                .map(|id| (*id).to_string())
                .collect()
        };
        let mut queries: Vec<f64> = Vec::new();
        for (trust, _, _) in oracle_rows(&namespace_of(grants)) {
            queries.push(trust);
            if trust > 0.0 {
                queries.push(trust.next_down());
                queries.push(trust.next_up());
            }
        }
        for trust in queries {
            assert_eq!(
                stable_capabilities_at(&acl, principal, TrustLevel(trust)).unwrap(),
                stable_at(trust),
                "{what}: stable at {trust}"
            );
        }
    }

    // 4. The decomposition, vector by vector.
    let composed_rows = oracle_rows(&composed);
    let levels: Vec<f64> = composed_rows.iter().map(|(trust, _, _)| *trust).collect();
    let count_of = |namespace: &[(String, f64)]| {
        levels
            .iter()
            .map(|trust| met(namespace, *trust))
            .collect::<Vec<usize>>()
    };
    let expected_a = count_of(&side_a);
    let expected_b = count_of(&side_b);
    let expected_shared = count_of(&shared);
    let expected_composed = count_of(&composed);
    let expected_predicted: Vec<usize> = expected_a
        .iter()
        .zip(&expected_b)
        .zip(&expected_shared)
        .map(|((x, y), s)| x + y - s)
        .collect();
    assert_eq!(trusts_of(&d), levels, "{what}: compared levels");
    assert_eq!(d.retained_a, expected_a, "{what}: retained A");
    assert_eq!(d.retained_b, expected_b, "{what}: retained B");
    assert_eq!(d.shared, expected_shared, "{what}: shared");
    assert_eq!(d.predicted, expected_predicted, "{what}: predicted");
    assert_eq!(d.composed, expected_composed, "{what}: measured");
    assert!(d.deviating.is_empty(), "{what}: deviations");

    // 5. The measured counts are read off the returned rows, at every
    // compared level …
    for (trust, expected) in d.trust_levels.iter().zip(&expected_composed) {
        assert_eq!(
            rows_in_force(&report.phase_diagram_composed, *trust),
            *expected,
            "{what}: in force at {}",
            trust.value()
        );
    }
    // … and strictly between levels as well …
    for pair in levels.windows(2) {
        let trust = (pair[0] + pair[1]) / 2.0;
        assert_eq!(
            rows_in_force(&report.phase_diagram_composed, TrustLevel::new(trust)),
            met(&composed, trust),
            "{what}: in force at {trust}"
        );
    }

    // 6. … and the verdict and its rival law agree with them.
    assert!(report.is_additive, "{what}: verdict");
    assert!(
        report.non_additive_breakpoints.is_empty(),
        "{what}: named deviations"
    );
    assert!(
        d.deviating_against(&expected_predicted).unwrap().is_empty(),
        "{what}: the additive law does not deviate"
    );
    let one_more: Vec<usize> = expected_composed.iter().map(|count| count + 1).collect();
    let named: Vec<f64> = d
        .deviating_against(&one_more)
        .unwrap()
        .iter()
        .map(|t| t.value())
        .collect();
    assert_eq!(
        named, levels,
        "{what}: a law one too high everywhere is named everywhere"
    );
}

/// Two bits per class of a pool — held by A, held by B — least significant
/// class first.
fn held_by(code: usize, len: usize) -> (Vec<bool>, Vec<bool>) {
    let mut by_a = Vec::with_capacity(len);
    let mut by_b = Vec::with_capacity(len);
    for i in 0..len {
        by_a.push((code >> (2 * i)) & 1 == 1);
        by_b.push((code >> (2 * i)) & 2 == 2);
    }
    (by_a, by_b)
}

/// `lead`, then the held classes of `pool` — in pool order, or reversed.
/// Grant order is whatever this says, not threshold order and not the same
/// for both sides: a report must keep the order it was given.
fn grants(
    lead: &[&'static str],
    pool: &[Class],
    held: &[bool],
    forward: bool,
) -> Vec<&'static str> {
    let mut grants = lead.to_vec();
    let order: Vec<usize> = if forward {
        (0..pool.len()).collect()
    } else {
        (0..pool.len()).rev().collect()
    };
    grants.extend(order.into_iter().filter(|i| held[*i]).map(|i| pool[i].id));
    grants
}

/// The classes the same-interface family is built from, on Gr(2,5). Both
/// sides consume `hand`; each of these six is then retained by A only, by B
/// only, by both, or by neither. Thresholds 0, 1/6, 2/6 (twice), 3/6 and
/// 6/6 — 4/6 and 5/6 belong to the second family.
const FAMILY: &[Class] = &[
    class("unit", &[], 0),
    class("low", &[1], 1),
    class("mid", &[2], 2),
    class("twin", &[1, 1], 2), // `mid`'s threshold, another capability
    class("deep", &[2, 1], 3),
    class("point", &[3, 3], 6),
];

/// Review round 7: two shape-specific filters — one clearing a diagram
/// made of the identity class alone, one dropping every step below 1/4 —
/// compiled and passed every fixture. So not another fixture: every
/// composition of a family, each checked against an oracle computed here.
/// `4^6` compositions, covering every staircase these thresholds can form,
/// with and without overlap between the sides.
#[test]
fn every_composition_of_a_family_matches_an_independent_oracle() {
    let mut classes = vec![class("hand", &[1], 1)];
    classes.extend(FAMILY.iter().copied());

    for assignment in 0..4usize.pow(FAMILY.len() as u32) {
        let (by_a, by_b) = held_by(assignment, FAMILY.len());
        check(&Composition {
            what: format!("same-interface family, assignment {assignment}"),
            grassmannian: (2, 5),
            classes: classes.clone(),
            a: grants(&["hand"], FAMILY, &by_a, false),
            b: grants(&["hand"], FAMILY, &by_b, true),
            a_output: "hand",
            b_input: "hand",
            solo: false,
        });
    }
}

/// A space of the second family: the Grassmannian, the classes both sides
/// always hold, and the pool its compositions are drawn from.
struct Space {
    grassmannian: (usize, usize),
    pinned: Vec<Class>,
    pool: Vec<Class>,
}

/// Review round 8: the first family only ever consumed the same id on both
/// sides, on one Grassmannian, with at most six retained classes — and
/// mutants keyed to a shape outside that survived. So the interface ids
/// differ (`out` consumed from A, `in` from B; either side may also hold,
/// and so retain, the other's); four spaces give thresholds with
/// denominators 4, 6, 7 and 12, most of them values `f32` cannot carry;
/// and a composition on Gr(1, 8) retains up to eight classes. Pinned
/// classes are shared by construction, so every overlap term is exercised.
fn spaces() -> Vec<Space> {
    vec![
        Space {
            grassmannian: (2, 4),
            pinned: vec![],
            pool: vec![
                class("unit", &[], 0),
                class("wide", &[2], 2),
                class("twin", &[1, 1], 2),
                class("deep", &[2, 1], 3),
                class("point", &[2, 2], 4),
            ],
        },
        Space {
            grassmannian: (2, 5),
            pinned: vec![class("high", &[3, 1], 4), class("top", &[3, 2], 5)],
            pool: vec![
                class("unit", &[], 0),
                class("twin", &[1, 1], 2),
                class("deep", &[2, 1], 3),
                class("point", &[3, 3], 6),
            ],
        },
        Space {
            grassmannian: (1, 8),
            pinned: vec![
                class("f2", &[2], 2),
                class("f4", &[4], 4),
                class("f6", &[6], 6),
                class("f7", &[7], 7),
            ],
            pool: vec![class("c3", &[3], 3), class("c5", &[5], 5)],
        },
        Space {
            grassmannian: (3, 7),
            pinned: vec![],
            pool: vec![
                class("one", &[1], 1),
                class("five", &[4, 1], 5),
                class("half", &[3, 3], 6),
                class("seven", &[4, 3], 7),
                class("eleven", &[4, 4, 3], 11),
            ],
        },
    ]
}

/// Every composition of the second family against the same oracle. For each
/// space, A always holds `out` and B always holds `in`, both hold the
/// pinned classes; two further bits say whether A also holds `in` and B
/// also holds `out`; then two bits per pooled class, as in the first
/// family.
#[test]
fn distinct_interfaces_and_other_spaces_match_an_independent_oracle() {
    for space in spaces() {
        let (k, n) = space.grassmannian;
        let mut classes = vec![class("out", &[1], 1), class("in", &[1], 1)];
        classes.extend(space.pinned.iter().copied());
        classes.extend(space.pool.iter().copied());

        for configuration in 0..4 * 4usize.pow(space.pool.len() as u32) {
            // Leading bits: A also holds B's input, B also holds A's output.
            let (a_holds_in, b_holds_out) = (configuration & 1 == 1, configuration & 2 == 2);
            let (by_a, by_b) = held_by(configuration >> 2, space.pool.len());
            // A is granted in reverse order, B forwards.
            let mut lead_a: Vec<&str> = vec!["out"];
            if a_holds_in {
                lead_a.push("in");
            }
            lead_a.extend(space.pinned.iter().rev().map(|class| class.id));
            let mut lead_b: Vec<&str> = vec!["in"];
            if b_holds_out {
                lead_b.push("out");
            }
            lead_b.extend(space.pinned.iter().map(|class| class.id));
            check(&Composition {
                what: format!("Gr({k},{n}), distinct interfaces, configuration {configuration}"),
                grassmannian: space.grassmannian,
                classes: classes.clone(),
                a: grants(&lead_a, &space.pool, &by_a, false),
                b: grants(&lead_b, &space.pool, &by_b, true),
                a_output: "out",
                b_input: "in",
                solo: false,
            });
        }
    }
}

/// Review round 9: a principal composed with itself at distinct interfaces
/// was outside both families — they always create two principals — and a
/// mutant dropping its last composed row survived. One principal then holds
/// both interfaces, and retains each on the side that does not consume it.
/// Every subset of each family's classes, granted in reverse pool order,
/// against the same oracle — once with interfaces of class `[1]`, and once
/// on Gr(2,4) with `[2]` consumed and `[1, 1]` taken in.
#[test]
fn self_composition_matches_an_independent_oracle() {
    // The same interface id on both sides, on Gr(2,5).
    let mut classes = vec![class("hand", &[1], 1)];
    classes.extend(FAMILY.iter().copied());
    for subset in 0..1usize << FAMILY.len() {
        let held: Vec<bool> = (0..FAMILY.len())
            .map(|bit| (subset >> bit) & 1 == 1)
            .collect();
        let one = grants(&["hand"], FAMILY, &held, false);
        check(&Composition {
            what: format!("self-composition, same interface, subset {subset}"),
            grassmannian: (2, 5),
            classes: classes.clone(),
            a: one.clone(),
            b: one,
            a_output: "hand",
            b_input: "hand",
            solo: true,
        });
    }

    // Distinct interface ids, on every space of the second family.
    for space in spaces() {
        let (k, n) = space.grassmannian;
        let mut classes = vec![class("out", &[1], 1), class("in", &[1], 1)];
        classes.extend(space.pinned.iter().copied());
        classes.extend(space.pool.iter().copied());
        for subset in 0..1usize << space.pool.len() {
            let held: Vec<bool> = (0..space.pool.len())
                .map(|bit| (subset >> bit) & 1 == 1)
                .collect();
            let mut lead: Vec<&str> = vec!["out", "in"];
            lead.extend(space.pinned.iter().rev().map(|class| class.id));
            let one = grants(&lead, &space.pool, &held, false);
            check(&Composition {
                what: format!(
                    "Gr({k},{n}), self-composition, distinct interfaces, subset {subset}"
                ),
                grassmannian: space.grassmannian,
                classes: classes.clone(),
                a: one.clone(),
                b: one,
                a_output: "out",
                b_input: "in",
                solo: true,
            });
        }
    }

    // Interfaces of another shape: `[2]` consumed and `[1, 1]` taken in, on
    // Gr(2,4) — equal codimension, so the two share a row.
    let pool = spaces().remove(0).pool;
    let mut classes = vec![class("out", &[2], 2), class("in", &[1, 1], 2)];
    classes.extend(pool.iter().copied());
    for subset in 0..1usize << pool.len() {
        let held: Vec<bool> = (0..pool.len())
            .map(|bit| (subset >> bit) & 1 == 1)
            .collect();
        let one = grants(&["out", "in"], &pool, &held, false);
        check(&Composition {
            what: format!("Gr(2,4), self-composition, interfaces [2] and [1,1], subset {subset}"),
            grassmannian: (2, 4),
            classes: classes.clone(),
            a: one.clone(),
            b: one,
            a_output: "out",
            b_input: "in",
            solo: true,
        });
    }
}

/// Review round 8: rounding a threshold through `f32` inside
/// `stability_threshold` passed every test, because each expected value was
/// read back from that same function. These expectations are fractions, each
/// at a value `f32` cannot carry, compared bit for bit.
#[test]
fn stability_threshold_is_exact_where_f32_is_not() {
    let cases: [((usize, usize), &[usize], f64); 8] = [
        ((2, 5), &[1], 1.0 / 6.0),
        ((2, 5), &[3, 2], 5.0 / 6.0),
        ((1, 8), &[1], 1.0 / 7.0),
        ((1, 8), &[3], 3.0 / 7.0),
        ((3, 7), &[1], 1.0 / 12.0),
        ((3, 7), &[4, 3], 7.0 / 12.0),
        ((1, 4), &[1], 1.0 / 3.0),
        ((1, 6), &[1], 1.0 / 5.0),
    ];
    for ((k, n), partition, expected) in cases {
        let got = stability_threshold((k, n), partition).unwrap().value();
        assert_ne!(
            ((expected as f32) as f64).to_bits(),
            expected.to_bits(),
            "the fixture {expected} must be a value f32 cannot carry"
        );
        assert_eq!(
            got.to_bits(),
            expected.to_bits(),
            "threshold of {partition:?} on Gr({k}, {n})"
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

/// Pre-0.6.0 defect: under the phase-window condition no per-capability
/// threshold was enforced — on ordinary inputs one plateau, every class of
/// positive dimension stable together across the positive range. Threshold
/// semantics makes the diagram a staircase.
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
