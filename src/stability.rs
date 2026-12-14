// Copyright (C) 2026 Industrial Algebra
// SPDX-License-Identifier: Apache-2.0

//! Wall-crossing stability analysis.
//!
//! In geometric access control, capabilities have varying sensitivity to
//! trust degradation: the higher a capability's codimension, the more trust
//! it needs to be stable. [`stability_threshold`] computes exactly where
//! each capability turns on.
//!
//! # Mathematical Background
//!
//! A capability indexed by the partition λ on `Gr(k, n)` has **codimension**
//! `|λ| = Σ λᵢ` and lives on a Grassmannian of dimension `k · (n − k)`. Its
//! stability **threshold** is the codimension fraction
//!
//! ```text
//! threshold(λ) = |λ| / (k · (n − k))
//! ```
//!
//! and it is **stable** at trust `t` iff `t > 0` and `t ≥ threshold(λ)`
//! ([`is_stable_at`]). Every threshold lies in the unit interval, so the
//! identity class is stable at every positive trust, the point class from
//! [`TrustLevel::FULL`] upward, and nothing is stable at exactly
//! [`TrustLevel::NONE`].
//!
//! A capability turns on at its threshold. The **raw walls** that a
//! [`StabilityReport`] also lists are another quantity, in another unit:
//! the `amari_enumerative` wall-crossing engine lists one wall per
//! distinct capability of nonzero class dimension, at `codim(λ) / dim(λ)`
//! — a ratio in the class's own dimension, not the ambient one, and none
//! for the point class. On `Gr(2, 4)` the class `[1]` turns on at `1/4` and
//! has its raw wall at `1/3`.
//!
//! The **phase diagram** is the piecewise-constant, non-decreasing function
//! mapping trust levels to counts of stable capabilities. It steps at the
//! distinct thresholds present in a namespace. A report samples it at those
//! thresholds and once more at `0.0`: that opening row is the limit just
//! above zero trust — which says how many classes are stable at every
//! positive trust, none being stable at exactly zero — and is not a step.
//! A principal holding only the class `[1]` on `Gr(2, 4)` therefore gets
//! two rows, at `0.0` and at `1/4`.
//!
//! # Additivity
//!
//! Stability is per-capability, so for a composition `C = A ∘_S B` the
//! composed diagram is fixed by inclusion–exclusion — a theorem, not a
//! measurement. [`analyze_composed_stability`] checks it;
//! [`decompose_composed_stability`] exposes the arithmetic, and
//! [`AdditiveDecomposition::deviating_against`] tests any rival law.
//!
//! # Practical Use
//!
//! Stability analysis answers: "If I only trust this principal to degree
//! t, which of their capabilities should I still honor?" Lower-codimension
//! capabilities are stable at lower trust than higher-codimension ones.

use crate::controller::AccessController;
use crate::error::{Result, SchubertError};
use crate::principal::PrincipalId;
#[cfg(feature = "thatch")]
pub use crate::stability_interaction::{
    analyze_composed_stability_with_interaction, BudgetInterference, JoinInteraction,
    StrataInteractionReport,
};
use amari_enumerative::{Namespace, Wall, WallCrossingEngine};

/// Trust level from 0.0 (no trust) to 1.0 (full trust).
///
/// Every [threshold](stability_threshold) lies in that interval, so at
/// `FULL` (1.0) every capability is stable and at exactly `NONE` (0.0)
/// none is. Between them each capability turns on at its threshold, so as
/// trust decreases, higher-codimension capabilities become unstable first.
///
/// [`TrustLevel::new`] clamps finite values into the unit interval (a NaN
/// passes through). The tuple field is public, so a value outside it can
/// be constructed; such a trust is then compared as-is by
/// [`is_stable_at`].
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TrustLevel(pub f64);

impl TrustLevel {
    /// Full trust — all capabilities are stable.
    pub const FULL: Self = Self(1.0);
    /// No trust — no capabilities are stable.
    pub const NONE: Self = Self(0.0);

    /// Create a trust level, clamping finite values to `[0.0, 1.0]`.
    ///
    /// A NaN is its own clamp and passes through unchanged; it then meets
    /// no threshold ([`is_stable_at`] is `false` for it).
    pub fn new(value: f64) -> Self {
        Self(value.clamp(0.0, 1.0))
    }
    /// Return the inner f64 value.
    pub fn value(&self) -> f64 {
        self.0
    }
}

impl Default for TrustLevel {
    fn default() -> Self {
        Self::FULL
    }
}

/// The trust threshold of a Schubert class: its codimension as a fraction
/// of the Grassmannian's dimension.
///
/// For `grassmannian == (k, n)` (ambient `n`) the threshold of `partition`
/// is `|partition| / (k · (n − k))`. A capability is stable at trust `t`
/// exactly when `t > 0` and `t ≥` its threshold ([`is_stable_at`]). The
/// threshold is `0.0` for the identity class — stable at every positive
/// trust, never at exactly zero — `1.0` for the point class (stable from
/// [`TrustLevel::FULL`] upward; see [`is_stable_at`] for a raw trust
/// beyond it), and strictly between otherwise; equal codimensions share a
/// threshold.
///
/// # Examples
///
/// ```
/// use schubert::stability::stability_threshold;
///
/// # fn main() -> schubert::Result<()> {
/// // Gr(2,4) has dimension 2 · (4 − 2) = 4.
/// assert_eq!(stability_threshold((2, 4), &[])?.value(), 0.0);
/// assert_eq!(stability_threshold((2, 4), &[1])?.value(), 0.25);
/// assert_eq!(stability_threshold((2, 4), &[2, 1])?.value(), 0.75);
/// // The point class: stable from full trust upward.
/// assert_eq!(stability_threshold((2, 4), &[2, 2])?.value(), 1.0);
/// # Ok(())
/// # }
/// ```
///
/// # Errors
///
/// Returns [`SchubertError::InvalidGrassmannian`] unless `k ≥ 1`, `n ≥ 2`
/// and `k < n` (the domain [`AccessController::new`] enforces) and
/// `k · (n − k)` fits in a `usize` and is at most 2^53; and
/// [`SchubertError::InvalidPartition`] unless `partition` has at most `k`
/// parts, each at most `n − k`, weakly decreasing.
///
/// The 2^53 bound is conservative: it guarantees both operands of the
/// division are exact `f64` integers, so the quotient is correctly
/// rounded. Past it the casts alone can round a non-point class's
/// codimension up to its dimension — the point class's `1.0` — although a
/// dimension whose quotient is still exact (2^54 with codimension 2^53) is
/// refused too. On a 32-bit target the `usize` bound is the tighter one.
pub fn stability_threshold(
    grassmannian: (usize, usize),
    partition: &[usize],
) -> Result<TrustLevel> {
    let (k, n) = grassmannian;
    if k == 0 || n < 2 || k >= n {
        return Err(SchubertError::InvalidGrassmannian {
            k,
            n,
            reason: "require k ≥ 1, n ≥ 2, k < n".into(),
        });
    }
    let slack = n - k;
    let fits_box = partition.len() <= k
        && partition.iter().all(|&part| part <= slack)
        && partition.windows(2).all(|pair| pair[0] >= pair[1]);
    if !fits_box {
        return Err(SchubertError::InvalidPartition {
            partition: partition.to_vec(),
            k,
            n,
            reason: "require at most k parts, each at most n − k, weakly decreasing".into(),
        });
    }
    let Some(dimension) = k.checked_mul(slack) else {
        return Err(SchubertError::InvalidGrassmannian {
            k,
            n,
            reason: "k · (n − k) must be representable as a usize".into(),
        });
    };
    // A threshold is an `f64` fraction. Past 2^53 the operands stop being
    // exactly representable, and the casts alone can round a non-point
    // class up to the point class's `1.0`. Conservative: an exact quotient
    // with inexact operands is refused too.
    if dimension as u128 > 1_u128 << 53 {
        return Err(SchubertError::InvalidGrassmannian {
            k,
            n,
            reason: "k · (n − k) must be at most 2^53 for a representable threshold".into(),
        });
    }
    // Fits the box, so the codimension is at most `dimension`: no overflow.
    let codimension: usize = partition.iter().sum();
    Ok(TrustLevel::new(codimension as f64 / dimension as f64))
}

/// Stability under threshold semantics: does `trust` meet `threshold`?
///
/// Stable iff trust is strictly positive and at least the threshold, so a
/// capability is stable *from its threshold upward* (the threshold itself
/// counts), the identity class is stable at every positive trust, and
/// nothing is stable at exactly [`TrustLevel::NONE`].
///
/// Defined for every [`TrustLevel`], including one built through the
/// public tuple field with a value outside the unit interval: both sides
/// are compared literally, so above [`TrustLevel::FULL`] every
/// positive-dimension class is stable, and a NaN or negative trust
/// stabilizes nothing.
///
/// # Examples
///
/// ```
/// use schubert::stability::{is_stable_at, stability_threshold, TrustLevel};
///
/// # fn main() -> schubert::Result<()> {
/// let sign = stability_threshold((2, 4), &[1, 1])?; // codimension fraction 1/2
/// assert!(!is_stable_at(TrustLevel::new(0.49), sign));
/// assert!(is_stable_at(TrustLevel::new(0.5), sign)); // inclusive at the threshold
/// assert!(is_stable_at(TrustLevel::FULL, sign));
/// assert!(!is_stable_at(TrustLevel::NONE, sign));
/// # Ok(())
/// # }
/// ```
#[must_use]
pub fn is_stable_at(trust: TrustLevel, threshold: TrustLevel) -> bool {
    trust.value() > 0.0 && trust.value() >= threshold.value()
}

/// A breakpoint in the stability phase diagram.
///
/// At each breakpoint, the set of stable capabilities changes as
/// one or more capabilities reach their [threshold](stability_threshold).
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct StabilityBreakpoint {
    /// The trust level at which this transition occurs.
    pub trust_level: TrustLevel,
    /// Capability IDs that remain stable above this threshold, in grant
    /// order.
    pub stable_capabilities: Vec<String>,
    /// Complement of `stable_capabilities` at this row, in grant order:
    /// the capability IDs whose stability threshold is above this trust level.
    pub unstable_capabilities: Vec<String>,
}

/// Complete stability analysis for a principal.
///
/// Contains the phase diagram (the rows where the stable set changes, plus
/// the opening sample), the engine's raw walls (one per distinct capability
/// of nonzero class dimension — see [`StabilityReport::walls`]), and the
/// total number of capabilities analyzed.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct StabilityReport {
    /// The principal analyzed.
    pub principal: PrincipalId,
    /// Breakpoints in ascending trust order, opening at trust `0.0`.
    ///
    /// Each entry is in force from its trust level up to the next, and its
    /// `unstable_capabilities` are the complement of its
    /// `stable_capabilities`. The opening entry is the limit just above
    /// zero trust (nothing is stable at exactly zero). A namespace with no
    /// positive threshold — empty, or only the identity class — has that
    /// single entry.
    pub phase_diagram: Vec<StabilityBreakpoint>,
    /// The raw `amari_enumerative::WallCrossingEngine` walls: one per
    /// distinct capability — by id, so two capabilities indexed by the same
    /// class get a wall each, and one granted twice gets one — for every
    /// class of nonzero dimension (the point class has none), at the ratio
    /// `codim(λ) / dim(λ)` of the class's own dimension — not the ambient
    /// `n` — a different unit from the diagram, which counts under
    /// [`stability_threshold`]. The identity class's wall sits at `0.0`.
    /// The walls are listed in ascending trust order, as the engine lists
    /// them; the order among walls at one trust level is not specified.
    #[cfg_attr(feature = "serde", serde(skip, default))]
    pub walls: Vec<Wall>,
    /// Total capabilities held by the principal.
    pub total_capabilities: usize,
}

/// Analyze the stability of a principal's capabilities.
///
/// Computes the wall-crossing phase diagram: at what trust levels do
/// capabilities become unstable? Returns a [`StabilityReport`] with
/// the full diagram and the raw walls.
///
/// # Example
///
/// ```
/// use schubert::{AccessController, Capability, CapabilityId, CapabilityKind, PrincipalId, analyze_stability, TrustLevel};
///
/// let mut acl = AccessController::new(2, 4)?;
/// acl.register_capability(Capability::new(
///     CapabilityId::new("read").expect("valid id"), "Read", vec![1], CapabilityKind::ReadLike,
/// ))?;
/// acl.register_capability(Capability::new(
///     CapabilityId::new("write").expect("valid id"), "Write", vec![2], CapabilityKind::WriteLike,
/// ))?;
///
/// let alice = acl.create_principal(PrincipalId::new("alice").expect("valid id"))?;
/// acl.grant(&alice, "read")?;
/// acl.grant(&alice, "write")?;
///
/// let report = analyze_stability(&acl, &alice)?;
/// // report.phase_diagram — the opening sample, then each trust level where stability changes
/// // report.walls — the engine's raw walls, one per distinct capability
/// //                of nonzero class dimension
/// # Ok::<(), schubert::SchubertError>(())
/// ```
///
/// # Errors
///
/// Returns [`SchubertError::PrincipalNotFound`] if the principal does not
/// exist, [`SchubertError::InvalidPartition`] for a held class that does
/// not fit the Grassmannian, and [`SchubertError::InvalidGrassmannian`]
/// when its dimension is outside the bounds [`stability_threshold`]
/// accepts.
pub fn analyze_stability(
    acl: &AccessController,
    principal_id: &PrincipalId,
) -> Result<StabilityReport> {
    let principal = acl
        .principal(principal_id)
        .ok_or_else(|| SchubertError::PrincipalNotFound(principal_id.to_string()))?;

    build_stability_report(principal_id, &principal.namespace)
}

/// Build a [`StabilityReport`] for a namespace under threshold semantics.
///
/// Shared by [`analyze_stability`], [`analyze_composed_stability`] and
/// `AccessController::stability_batch`, so every report labels stability
/// the same way: a capability is listed stable at a breakpoint iff its
/// [threshold](stability_threshold) is met there. A capability held more
/// than once counts once, and every held class is validated before the raw
/// engine sees it.
///
/// # Errors
///
/// Returns the [`stability_threshold`] error for any held class that does
/// not fit the namespace's Grassmannian, or whose Grassmannian's dimension
/// is outside the bounds that function accepts.
pub(crate) fn build_stability_report(
    principal_id: &PrincipalId,
    namespace: &Namespace,
) -> Result<StabilityReport> {
    Ok(namespace_diagram(namespace, phase_diagram_breakpoints)?.labelled(principal_id.clone()))
}

/// Everything in a [`StabilityReport`] that depends on the held namespace
/// alone — the report without its principal. Measuring takes no id, so the
/// composed diagram can be taken before any label for it exists; in
/// [`analyze_composed_stability`] it is labelled first and measured last,
/// on the rows that are returned.
struct NamespaceDiagram {
    phase_diagram: Vec<StabilityBreakpoint>,
    walls: Vec<Wall>,
    /// Distinct capabilities held — all the thresholds are still needed
    /// for. The verdict never reads a threshold: it measures rows, walls
    /// and this count being all a report is made of.
    total_capabilities: usize,
}

/// Produces a namespace's phase-diagram rows from its thresholds. A plain
/// function, so a test can drive the whole composition path with a drifted
/// producer and check that the verdict is about the rows it returns.
type RowProducer = fn(&[(String, TrustLevel)]) -> Vec<StabilityBreakpoint>;

impl NamespaceDiagram {
    /// The [`StabilityReport`] for this diagram under `principal` — the one
    /// place a label is attached.
    fn labelled(self, principal: PrincipalId) -> StabilityReport {
        StabilityReport {
            principal,
            phase_diagram: self.phase_diagram,
            walls: self.walls,
            total_capabilities: self.total_capabilities,
        }
    }
}

/// # Errors
///
/// Returns the [`stability_threshold`] error for any held class that does
/// not fit the namespace's Grassmannian, or whose Grassmannian's dimension
/// is outside the bounds that function accepts.
fn namespace_diagram(namespace: &Namespace, produce: RowProducer) -> Result<NamespaceDiagram> {
    let thresholds = namespace_thresholds(namespace)?;
    let mut walls = WallCrossingEngine::new(namespace.grassmannian).compute_walls(namespace);
    // One wall per distinct capability, whatever duplicates the namespace holds.
    let mut seen = std::collections::HashSet::new();
    walls.retain(|wall| seen.insert(wall.destabilized_class.to_string()));
    Ok(NamespaceDiagram {
        phase_diagram: produce(&thresholds),
        walls,
        total_capabilities: thresholds.len(),
    })
}

/// Each distinct held capability's `(id, threshold)`, in namespace (grant)
/// order — one granted more than once is listed once, at its first
/// occurrence.
///
/// # Errors
///
/// Returns the [`stability_threshold`] error — for a class that does not
/// fit the namespace's Grassmannian, or a Grassmannian whose dimension is
/// outside the bounds that function accepts.
fn namespace_thresholds(namespace: &Namespace) -> Result<Vec<(String, TrustLevel)>> {
    let mut thresholds: Vec<(String, TrustLevel)> = Vec::new();
    for cap in &namespace.capabilities {
        let class = &cap.schubert_class;
        let id = cap.id.to_string();
        if thresholds.iter().any(|(seen, _)| *seen == id) {
            continue;
        }
        let threshold = stability_threshold(class.grassmannian_dim, &class.partition)?;
        thresholds.push((id, threshold));
    }
    Ok(thresholds)
}

/// Trust levels to evaluate: zero, then every distinct positive threshold.
fn sample_points(thresholds: &[(String, TrustLevel)]) -> Vec<f64> {
    let mut samples: Vec<f64> = vec![0.0];
    samples.extend(
        thresholds
            .iter()
            .map(|(_, t)| t.value())
            .filter(|t| *t > 0.0),
    );
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    samples.dedup();
    samples
}

/// The stable count in force at a phase-diagram entry.
///
/// Entries are left-closed — in force from their trust level up to the
/// next — so the opening entry at zero trust counts every zero-threshold
/// capability (the limit just above zero), although nothing is stable at
/// exactly [`TrustLevel::NONE`].
fn stable_count_at_entry(thresholds: &[(String, TrustLevel)], trust: f64) -> usize {
    thresholds
        .iter()
        .filter(|(_, t)| t.value() <= trust)
        .count()
}

/// The phase-diagram breakpoints, ascending by trust.
fn phase_diagram_breakpoints(thresholds: &[(String, TrustLevel)]) -> Vec<StabilityBreakpoint> {
    let mut breakpoints = Vec::new();
    let mut previous: Option<usize> = None;
    for trust in sample_points(thresholds) {
        let count = stable_count_at_entry(thresholds, trust);
        if previous == Some(count) {
            continue;
        }
        previous = Some(count);
        breakpoints.push(StabilityBreakpoint {
            trust_level: TrustLevel::new(trust),
            stable_capabilities: thresholds
                .iter()
                .filter(|(_, t)| t.value() <= trust)
                .map(|(id, _)| id.clone())
                .collect(),
            unstable_capabilities: thresholds
                .iter()
                .filter(|(_, t)| t.value() > trust)
                .map(|(id, _)| id.clone())
                .collect(),
        });
    }
    breakpoints
}

/// Get the capabilities that are stable at a given trust level.
///
/// Returns the ids of the principal's capabilities whose
/// [threshold](stability_threshold) is met at `trust`, in grant order.
/// Higher-codimension capabilities turn on only at higher trust, so this
/// set shrinks as trust is degraded; it is empty at exactly
/// [`TrustLevel::NONE`].
///
/// # Example
///
/// ```
/// # use schubert::{AccessController, Capability, CapabilityId, CapabilityKind, PrincipalId, stable_capabilities_at, TrustLevel};
/// # let mut acl = AccessController::new(2, 4)?;
/// # acl.register_capability(Capability::new(CapabilityId::new("read")?, "", vec![1], CapabilityKind::ReadLike))?;
/// # acl.register_capability(Capability::new(CapabilityId::new("sign")?, "", vec![2], CapabilityKind::WriteLike))?;
/// # let p = acl.create_principal(PrincipalId::new("p")?)?;
/// # acl.grant(&p, "read")?;
/// # acl.grant(&p, "sign")?;
/// // read has codimension 1 of 4 (threshold 0.25); sign has 2 of 4 (0.5).
/// assert_eq!(stable_capabilities_at(&acl, &p, TrustLevel::new(0.3))?, ["read"]);
/// assert_eq!(stable_capabilities_at(&acl, &p, TrustLevel::new(0.5))?, ["read", "sign"]);
/// assert_eq!(stable_capabilities_at(&acl, &p, TrustLevel::NONE)?, Vec::<String>::new());
/// # Ok::<(), schubert::SchubertError>(())
/// ```
///
/// # Errors
///
/// Returns [`SchubertError::PrincipalNotFound`] if the principal does not
/// exist, and the [`stability_threshold`] errors —
/// [`SchubertError::InvalidPartition`] for a held class that does not fit
/// the Grassmannian, [`SchubertError::InvalidGrassmannian`] when its
/// dimension is outside the bounds that function accepts.
pub fn stable_capabilities_at(
    acl: &AccessController,
    principal_id: &PrincipalId,
    trust: TrustLevel,
) -> Result<Vec<String>> {
    let principal = acl
        .principal(principal_id)
        .ok_or_else(|| SchubertError::PrincipalNotFound(principal_id.to_string()))?;

    Ok(namespace_thresholds(&principal.namespace)?
        .into_iter()
        .filter(|(_, threshold)| is_stable_at(trust, *threshold))
        .map(|(id, _)| id)
        .collect())
}

/// Capabilities forming the operadic interface of a composition `A ∘_S B`.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct InterfaceCapabilities {
    /// Principal A's output capability (consumed by the composition).
    pub output: String,
    /// Principal B's input capability (consumed by the composition).
    pub input: String,
}

/// Wall-crossing stability analysis of an operadic composition `A ∘_S B`.
///
/// Computes the phase diagrams of the constituents (`P_A`, `P_B`) and of the
/// composed principal `C` (`P_C`), then tests whether `P_C` is the *additive*
/// combination of the constituents' retained-capability diagrams. This is the
/// empirical form of the Kontsevich–Soibelman-type question (Roadmap #17):
///
/// > Given the interface consumed, is `P_C` the additive combination
/// > `P_A′ + P_B′ − P_shared` of the labelled retained diagrams?
///
/// It is the *retained* diagrams, for the interface chosen, that determine
/// `P_C` — not the constituents' standalone diagrams. The same two
/// principals can compose to a different `P_C` under a different
/// interface, and the same pair of retained count diagrams can compose to
/// a different `P_C` according to which capabilities the two sides share.
///
/// Under per-capability stability the relation is a theorem —
/// inclusion–exclusion over the retained constituents — so `is_additive`
/// guards the engine against implementation drift. Emergence is a claim
/// about an interaction-aware law: the wall-crossing analogue of a BPS
/// bound state whose spectrum is not the union of its parts, tested with
/// [`AdditiveDecomposition::deviating_against`].
///
/// The composed principal `C` is synthesized from the *retained* capabilities
/// (each principal's non-interface capabilities); the access controller is not
/// mutated.
///
/// # Example
///
/// ```
/// use schubert::{AccessController, Capability, CapabilityId, CapabilityKind, PrincipalId, analyze_composed_stability};
///
/// let mut acl = AccessController::new(2, 4)?;
/// acl.register_capability(Capability::new(CapabilityId::new("handoff").expect("valid id"), "Handoff", vec![1], CapabilityKind::ReadLike))?;
/// acl.register_capability(Capability::new(CapabilityId::new("audit").expect("valid id"), "Audit", vec![2], CapabilityKind::WriteLike))?;
/// acl.register_capability(Capability::new(CapabilityId::new("sign").expect("valid id"), "Sign", vec![1, 1], CapabilityKind::ReadLike))?;
///
/// let alice = acl.create_principal(PrincipalId::new("alice").expect("valid id"))?; // outputs handoff, retains audit
/// acl.grant(&alice, "handoff")?;
/// acl.grant(&alice, "audit")?;
/// let bob = acl.create_principal(PrincipalId::new("bob").expect("valid id"))?; // inputs handoff, retains sign
/// acl.grant(&bob, "handoff")?;
/// acl.grant(&bob, "sign")?;
///
/// let report = analyze_composed_stability(&acl, &alice, "handoff", &bob, "handoff")?;
/// // C retains audit + sign. `is_additive` holds iff the composed diagram
/// // equals `A′ + B′ − shared` at every trust level compared.
/// assert_eq!(report.phase_diagram_composed.total_capabilities, 2);
/// assert_eq!(report.is_additive, report.non_additive_breakpoints.is_empty());
/// # Ok::<(), schubert::SchubertError>(())
/// ```
///
/// # Errors
///
/// Returns the same errors as [`compose`](crate::composition::compose) (principal
/// or capability lookup, composability). Returns [`SchubertError::Enumerative`]
/// if the composed namespace cannot be built.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ComposedStabilityReport {
    /// The left constituent (`A`).
    pub principal_a: PrincipalId,
    /// The right constituent (`B`).
    pub principal_b: PrincipalId,
    /// The consumed interface capabilities.
    pub interface: InterfaceCapabilities,
    /// Pushforward degree of the composition (from
    /// [`compose`](crate::composition::compose)).
    pub composition_multiplicity: u64,
    /// Phase diagram of `A` (all its capabilities).
    pub phase_diagram_a: StabilityReport,
    /// Phase diagram of `B` (all its capabilities).
    pub phase_diagram_b: StabilityReport,
    /// Phase diagram of the composed principal `C = A ∘_S B`, whose
    /// `principal` is the synthesized label `composed(<A> ∘ <B>)`. Its rows
    /// list A's retained capabilities in A's grant order, then B's in B's.
    pub phase_diagram_composed: StabilityReport,
    /// `true` iff `P_C` equals the additive prediction
    /// `retained_A + retained_B − shared` at every trust level compared —
    /// the grid plus each entry of `phase_diagram_composed` (see
    /// [`AdditiveDecomposition`]). The verdict is computed on that diagram
    /// as returned: the report is assembled first and nothing alters its
    /// rows afterwards.
    ///
    /// For a well-formed diagram — trust levels in `[0, 1]` in ascending
    /// order, as this crate emits — agreement at those points is agreement
    /// of the two count staircases over the whole of `[0, 1]`. A row at
    /// `0.0` is read as the limit just above zero; before a first row above
    /// zero a diagram counts nothing. The verdict compares counts only: it
    /// does not validate ids, labels, or the structure of the entries. A
    /// row outside `[0, 1]` is compared at its raw value; only the label
    /// published for it is clamped into the unit interval — so two such
    /// rows can share one label, and one that agrees is not named.
    ///
    /// Stability is per-capability, so by inclusion–exclusion this is a
    /// theorem: the flag guards the engine against implementation drift.
    /// A `false` reading here is a defect to report, not emergence;
    /// emergence is a claim about an interaction-aware law, tested with
    /// [`AdditiveDecomposition::deviating_against`].
    pub is_additive: bool,
    /// Distinct trust levels at which `P_C` deviates from the additive
    /// prediction. Empty iff `is_additive`.
    pub non_additive_breakpoints: Vec<TrustLevel>,
}

/// Analyze the wall-crossing stability of an operadic composition.
///
/// See [`ComposedStabilityReport`] for the semantics of each field and the
/// Roadmap #17 question this instrument probes.
///
/// # Errors
///
/// Returns the same errors as [`compose`](crate::composition::compose)
/// (principal or capability lookup, composability),
/// [`SchubertError::InvalidPartition`] if a held class of either principal
/// does not fit the Grassmannian,
/// [`SchubertError::InvalidGrassmannian`] when its dimension is outside
/// the bounds [`stability_threshold`] accepts,
/// [`SchubertError::InvalidPrincipalId`] for the synthesized `composed(…)`
/// label, and [`SchubertError::Enumerative`] if the composed namespace
/// cannot be built.
pub fn analyze_composed_stability(
    acl: &AccessController,
    principal_a: &PrincipalId,
    output_cap: &str,
    principal_b: &PrincipalId,
    input_cap: &str,
) -> Result<ComposedStabilityReport> {
    analyze_composed(
        acl,
        principal_a,
        output_cap,
        principal_b,
        input_cap,
        phase_diagram_breakpoints,
    )
}

/// [`analyze_composed_stability`] with the composed diagram's rows produced
/// by `produce`: the seam a test uses to drive the whole composition path
/// with a drifted producer, and check that the verdict is about the rows it
/// returns.
fn analyze_composed(
    acl: &AccessController,
    principal_a: &PrincipalId,
    output_cap: &str,
    principal_b: &PrincipalId,
    input_cap: &str,
    produce: RowProducer,
) -> Result<ComposedStabilityReport> {
    let sides = composition_sides(acl, principal_a, output_cap, principal_b, input_cap)?;
    let report_a = analyze_stability(acl, principal_a)?;
    let report_b = analyze_stability(acl, principal_b)?;
    // Only the label needs an id, so only here can one be rejected.
    let phase_diagram_composed = namespace_diagram(&sides.composed, produce)?
        .labelled(composed_principal_id(principal_a, principal_b)?);
    // Measured last, on the rows that are about to be returned: nothing runs
    // after the verdict that could change them.
    let decomposition = measure(
        sides.multiplicity,
        &sides.retained_a,
        &sides.retained_b,
        &phase_diagram_composed.phase_diagram,
    )?;

    Ok(ComposedStabilityReport {
        principal_a: principal_a.clone(),
        principal_b: principal_b.clone(),
        interface: InterfaceCapabilities {
            output: output_cap.to_string(),
            input: input_cap.to_string(),
        },
        composition_multiplicity: decomposition.composition_multiplicity,
        phase_diagram_a: report_a,
        phase_diagram_b: report_b,
        phase_diagram_composed,
        is_additive: decomposition.deviating.is_empty(),
        non_additive_breakpoints: decomposition.deviating,
    })
}

/// The additive decomposition of a composed phase diagram (Roadmap #17).
///
/// For `C = A ∘_S B` with retained views `A′ = A \ {output}` and
/// `B′ = B \ {input}`, stability is per-capability, so the composed count
/// is fixed by inclusion–exclusion:
///
/// ```text
/// P_C(t) = P_A′(t) + P_B′(t) − P_shared(t),   shared = A′ ∩ B′
/// ```
///
/// `predicted` is that formula evaluated from the *constituents*; `composed`
/// is measured on the composed namespace; `deviating` lists where they
/// disagree. Under per-capability stability the identity is a theorem, so
/// `deviating` is empty by right — a non-empty list is an implementation
/// defect, not emergence. A genuine emergence claim needs an
/// interaction-aware law; test any candidate with
/// [`deviating_against`](Self::deviating_against).
///
/// Parallel vectors: element `i` of every count vector is the value at
/// `trust_levels[i]`, under the phase-diagram convention (each entry in
/// force from its trust level up to the next; the opening entry at `0.0`
/// is the limit just above zero).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AdditiveDecomposition {
    /// Pushforward degree of the composition (from
    /// [`compose`](crate::composition::compose)).
    pub composition_multiplicity: u64,
    /// Trust levels evaluated, ascending: a synthetic opening sample at
    /// `0.0` (the limit just above zero trust — a sample, not a threshold),
    /// then the distinct positive thresholds from both retained sides —
    /// where the prediction can change — plus every entry of the returned
    /// composed diagram — where the measurement can. An entry off the grid
    /// deviates only if the counts differ there. When the instrument is
    /// sound the diagram's entries are a subset of the grid, the synthetic
    /// opening sample included. Only the published labels are clamped into
    /// the unit interval; the comparison uses each sample as it stands.
    pub trust_levels: Vec<TrustLevel>,
    /// Stable count of `A′` at each trust level.
    pub retained_a: Vec<usize>,
    /// Stable count of `B′` at each trust level.
    pub retained_b: Vec<usize>,
    /// Stable count of `A′ ∩ B′` at each trust level.
    pub shared: Vec<usize>,
    /// `retained_a + retained_b − shared` at each trust level.
    pub predicted: Vec<usize>,
    /// Stable count measured on the composed namespace at each trust level.
    pub composed: Vec<usize>,
    /// Trust levels where `predicted ≠ composed`. Empty iff additive.
    pub deviating: Vec<TrustLevel>,
}

impl AdditiveDecomposition {
    /// Trust levels where a candidate law disagrees with the measured
    /// composed count.
    ///
    /// `law[i]` is the predicted stable count at `self.trust_levels[i]`.
    /// The result is the deviation list of `self` under that law: empty
    /// exactly when `law` agrees with the measured `composed` at every
    /// trust level. It is recomputed from the public `composed` on every
    /// call, not cached. This is the falsifiable core of the instrument:
    /// for a decomposition left as returned, supplying the additive vector
    /// (`self.predicted`) yields `self.deviating` (empty iff the measurement
    /// is additive), and any other law has its failures named.
    ///
    /// # Errors
    ///
    /// Returns [`SchubertError::InvalidStabilityLaw`] unless `law` — and
    /// the public `self.composed` — have exactly one entry per trust level.
    ///
    /// # Examples
    ///
    /// ```
    /// use schubert::stability::decompose_composed_stability;
    /// use schubert::{AccessController, Capability, CapabilityId, CapabilityKind, PrincipalId, TrustLevel};
    ///
    /// # fn main() -> schubert::Result<()> {
    /// let mut acl = AccessController::new(2, 4)?;
    /// for (id, partition) in [("handoff", vec![1]), ("audit", vec![2]), ("sign", vec![1, 1])] {
    ///     acl.register_capability(Capability::new(
    ///         CapabilityId::new(id)?, id, partition, CapabilityKind::ReadLike))?;
    /// }
    /// let alice = acl.create_principal(PrincipalId::new("alice")?)?;
    /// let bob = acl.create_principal(PrincipalId::new("bob")?)?;
    /// for cap in ["handoff", "audit"] { acl.grant(&alice, cap)?; }
    /// for cap in ["handoff", "audit", "sign"] { acl.grant(&bob, cap)?; }
    ///
    /// let d = decompose_composed_stability(&acl, &alice, "handoff", &bob, "handoff")?;
    /// // On a sound measurement the additive law does not deviate …
    /// assert!(d.deviating_against(&d.predicted)?.is_empty());
    /// // … but a law that forgets the shared capability does.
    /// let naive: Vec<usize> = d.retained_a.iter().zip(&d.retained_b).map(|(a, b)| a + b).collect();
    /// assert_eq!(d.deviating_against(&naive)?, vec![TrustLevel::new(0.5)]);
    /// # Ok(())
    /// # }
    /// ```
    pub fn deviating_against(&self, law: &[usize]) -> Result<Vec<TrustLevel>> {
        let expected = self.trust_levels.len();
        // The measured side is public data: it can be malformed too, and a
        // short `composed` would silently truncate the comparison.
        let got = if law.len() != expected {
            law.len()
        } else {
            self.composed.len()
        };
        if got != expected {
            return Err(SchubertError::InvalidStabilityLaw { expected, got });
        }
        Ok(self
            .trust_levels
            .iter()
            .zip(law.iter().zip(&self.composed))
            .filter(|(_, (predicted, composed))| predicted != composed)
            .map(|(trust, _)| *trust)
            .collect())
    }
}

/// Decompose a composition's phase diagram against the additive law.
///
/// Same inputs as [`analyze_composed_stability`]; returns the
/// per-trust-level arithmetic behind its `is_additive` verdict as an
/// [`AdditiveDecomposition`], so the prediction can be inspected and rival
/// laws tested with
/// [`deviating_against`](AdditiveDecomposition::deviating_against).
///
/// # Errors
///
/// Returns the same errors as [`analyze_composed_stability`], except
/// [`SchubertError::InvalidPrincipalId`]: no `composed(…)` label is
/// synthesized here.
///
/// # Examples
///
/// ```
/// use schubert::stability::{analyze_composed_stability, decompose_composed_stability};
/// # use schubert::{AccessController, Capability, CapabilityId, CapabilityKind, PrincipalId};
/// # fn main() -> schubert::Result<()> {
/// # let mut acl = AccessController::new(2, 4)?;
/// # for (id, partition) in [("handoff", vec![1]), ("audit", vec![2]), ("deep", vec![2, 1])] {
/// #     acl.register_capability(Capability::new(
/// #         CapabilityId::new(id)?, id, partition, CapabilityKind::ReadLike))?;
/// # }
/// # let alice = acl.create_principal(PrincipalId::new("alice")?)?;
/// # let bob = acl.create_principal(PrincipalId::new("bob")?)?;
/// # for cap in ["handoff", "audit"] { acl.grant(&alice, cap)?; }
/// # for cap in ["handoff", "deep"] { acl.grant(&bob, cap)?; }
/// let report = analyze_composed_stability(&acl, &alice, "handoff", &bob, "handoff")?;
/// let d = decompose_composed_stability(&acl, &alice, "handoff", &bob, "handoff")?;
/// // The measured side is the diagram `report` returns, sampled at every
/// // trust level in `trust_levels`.
/// assert_eq!(d.composed, vec![0, 1, 2]);
/// assert_eq!(d.predicted, vec![0, 1, 2]);
/// assert!(report.is_additive);
/// # Ok(())
/// # }
/// ```
pub fn decompose_composed_stability(
    acl: &AccessController,
    principal_a: &PrincipalId,
    output_cap: &str,
    principal_b: &PrincipalId,
    input_cap: &str,
) -> Result<AdditiveDecomposition> {
    let sides = composition_sides(acl, principal_a, output_cap, principal_b, input_cap)?;
    // No report is returned here, so nothing follows the verdict: the
    // diagram's own rows are the measured side.
    let diagram = namespace_diagram(&sides.composed, phase_diagram_breakpoints)?;
    measure(
        sides.multiplicity,
        &sides.retained_a,
        &sides.retained_b,
        &diagram.phase_diagram,
    )
}

/// Everything a verdict needs besides the composed diagram itself.
struct CompositionSides {
    /// Pushforward degree of the composition.
    multiplicity: u64,
    /// Each distinct capability with its threshold in `A′ = A \ {output}`.
    retained_a: Vec<(String, TrustLevel)>,
    /// Each distinct capability with its threshold in `B′ = B \ {input}`.
    retained_b: Vec<(String, TrustLevel)>,
    /// The composed namespace `C = A′ ∪ B′`.
    composed: Namespace,
}

/// Resolve and validate a composition: its degree, the two retained sides
/// and the composed namespace.
///
/// # Errors
///
/// Returns the same errors as [`compose`](crate::composition::compose)
/// (principal or capability lookup, composability),
/// [`SchubertError::InvalidPartition`] if a held class of either principal
/// does not fit the Grassmannian, and
/// [`SchubertError::InvalidGrassmannian`] when its dimension is outside
/// the bounds [`stability_threshold`] accepts.
fn composition_sides(
    acl: &AccessController,
    principal_a: &PrincipalId,
    output_cap: &str,
    principal_b: &PrincipalId,
    input_cap: &str,
) -> Result<CompositionSides> {
    // Resolve both principals first, so an unknown one is reported as such
    // even if the other holds an invalid class; then validate both ORIGINAL
    // namespaces before anything touches the raw engine — `compose` reaches
    // amari arithmetic, and the retained views never see an invalid
    // interface class.
    let namespace_a = principal_namespace(acl, principal_a)?;
    let namespace_b = principal_namespace(acl, principal_b)?;
    validate_namespace(namespace_a)?;
    validate_namespace(namespace_b)?;
    let composition =
        crate::composition::compose(acl, principal_a, output_cap, principal_b, input_cap)?;
    let (composed, a_retained, b_retained) =
        composition_namespaces(acl, principal_a, principal_b, output_cap, input_cap)?;

    Ok(CompositionSides {
        multiplicity: composition.multiplicity,
        retained_a: namespace_thresholds(&a_retained)?,
        retained_b: namespace_thresholds(&b_retained)?,
        composed,
    })
}

/// The verdict path: measure a composed diagram's `rows` against the
/// additive law of the two retained sides. Everything it reads arrives as
/// an argument, so a unit test can hand it rows that step off the grid — as
/// a drifted producer would emit them.
///
/// # Errors
///
/// Returns [`SchubertError::InvalidStabilityLaw`] only if the vectors
/// assembled here differ in length, which they cannot by construction.
fn measure(
    composition_multiplicity: u64,
    retained_a: &[(String, TrustLevel)],
    retained_b: &[(String, TrustLevel)],
    rows: &[StabilityBreakpoint],
) -> Result<AdditiveDecomposition> {
    // shared = A′ ∩ B′, by capability id.
    let shared: Vec<(String, TrustLevel)> = retained_a
        .iter()
        .filter(|(id, _)| retained_b.iter().any(|(other, _)| other == id))
        .cloned()
        .collect();
    // Compare on the grid and at every step the returned diagram takes, so
    // a deviation off the grid cannot be stepped over.
    let samples = comparison_grid(composition_grid(retained_a, retained_b), rows);
    let trust_levels: Vec<TrustLevel> = samples.iter().map(|t| TrustLevel::new(*t)).collect();
    let retained_a_counts: Vec<usize> = samples
        .iter()
        .map(|t| stable_count_at_entry(retained_a, *t))
        .collect();
    let retained_b_counts: Vec<usize> = samples
        .iter()
        .map(|t| stable_count_at_entry(retained_b, *t))
        .collect();
    let shared_counts: Vec<usize> = samples
        .iter()
        .map(|t| stable_count_at_entry(&shared, *t))
        .collect();
    // The measured side is the returned diagram itself — not a second
    // count model running beside it.
    let measured: Vec<usize> = samples.iter().map(|t| count_in_force(rows, *t)).collect();
    assemble_decomposition(
        composition_multiplicity,
        trust_levels,
        retained_a_counts,
        retained_b_counts,
        shared_counts,
        measured,
    )
}

/// Where the predicted staircase can change: a synthetic opening sample at
/// `0.0` — the limit just above zero trust, where every zero-threshold
/// capability already counts; a sample, not a threshold — then every
/// distinct positive threshold from both retained sides. The grid belongs
/// to no single side, so a side that lost a capability cannot hide the
/// difference.
/// Where the measured staircase can change is the returned diagram's own
/// rows, which [`comparison_grid`] adds — the composed namespace is
/// `A′ ∪ B′`, so its thresholds are already all here.
fn composition_grid(
    retained_a: &[(String, TrustLevel)],
    retained_b: &[(String, TrustLevel)],
) -> Vec<f64> {
    let grid: Vec<(String, TrustLevel)> = retained_a.iter().chain(retained_b).cloned().collect();
    sample_points(&grid)
}

/// Trust levels to compare on: the [`composition_grid`] plus every entry
/// of the diagram returned for `C`, ascending and deduplicated. An entry
/// off the grid is compared like any other point: it deviates only if the
/// counts differ there, and one that restores agreement does not — but a
/// deviation at such an entry cannot be stepped over. When the instrument
/// is sound the returned entries are a subset of the grid.
fn comparison_grid(grid: Vec<f64>, composed_diagram: &[StabilityBreakpoint]) -> Vec<f64> {
    let mut samples = grid;
    samples.extend(
        composed_diagram
            .iter()
            .map(|breakpoint| breakpoint.trust_level.value()),
    );
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    samples.dedup();
    samples
}

/// The stable count a phase diagram's `rows` put in force at `trust`: that
/// of the last row at or below `trust`, or zero before the first row. A row
/// at `0.0` is the limit just above zero; a first row above zero is read
/// as-is, not as that limit.
fn count_in_force(rows: &[StabilityBreakpoint], trust: f64) -> usize {
    rows.iter()
        .rev()
        .find(|row| row.trust_level.value() <= trust)
        .map_or(0, |row| row.stable_capabilities.len())
}

/// Put the measured and the predicted sides together: the additive law
/// `retained_a + retained_b − shared`, and where it disagrees with
/// `composed`. Pure, so a unit test can feed it an independently wrong
/// measurement.
fn assemble_decomposition(
    composition_multiplicity: u64,
    trust_levels: Vec<TrustLevel>,
    retained_a: Vec<usize>,
    retained_b: Vec<usize>,
    shared: Vec<usize>,
    composed: Vec<usize>,
) -> Result<AdditiveDecomposition> {
    // Inclusion–exclusion. `shared` counts a subset of each retained side
    // (distinct ids), so the subtraction never underflows.
    let predicted: Vec<usize> = retained_a
        .iter()
        .zip(retained_b.iter().zip(&shared))
        .map(|(a, (b, s))| a + b - s)
        .collect();
    let unfinished = AdditiveDecomposition {
        composition_multiplicity,
        trust_levels,
        retained_a,
        retained_b,
        shared,
        predicted,
        composed,
        deviating: Vec::new(),
    };
    let deviating = unfinished.deviating_against(&unfinished.predicted)?;
    Ok(AdditiveDecomposition {
        deviating,
        ..unfinished
    })
}

/// The three namespaces behind a composition: `(C, A′, B′)`, where
/// `C = (A minus its output capability) ∪ (B minus its input capability)`.
fn composition_namespaces(
    acl: &AccessController,
    principal_a: &PrincipalId,
    principal_b: &PrincipalId,
    output_cap: &str,
    input_cap: &str,
) -> Result<(Namespace, Namespace, Namespace)> {
    let a_retained = retained_namespace(principal_namespace(acl, principal_a)?, output_cap);
    let b_retained = retained_namespace(principal_namespace(acl, principal_b)?, input_cap);
    let composed = merge_namespaces(&a_retained, &b_retained)?;
    Ok((composed, a_retained, b_retained))
}

/// Look up a principal's namespace.
pub(crate) fn principal_namespace<'a>(
    acl: &'a AccessController,
    principal_id: &PrincipalId,
) -> Result<&'a Namespace> {
    acl.principal(principal_id)
        .map(|principal| &principal.namespace)
        .ok_or_else(|| SchubertError::PrincipalNotFound(principal_id.to_string()))
}

/// Every held class of a namespace must fit its Grassmannian.
fn validate_namespace(namespace: &Namespace) -> Result<()> {
    namespace_thresholds(namespace).map(|_| ())
}

/// The synthesized principal standing for `A ∘ B`.
fn composed_principal_id(
    principal_a: &PrincipalId,
    principal_b: &PrincipalId,
) -> Result<PrincipalId> {
    PrincipalId::new(format!(
        "composed({} ∘ {})",
        principal_a.as_str(),
        principal_b.as_str()
    ))
}

/// Clone a namespace with every copy of `remove_cap` removed (the retained
/// view). `Namespace::revoke` removes a single entry, which would leave a
/// duplicate grant behind.
fn retained_namespace(namespace: &Namespace, remove_cap: &str) -> Namespace {
    let mut ns = namespace.clone();
    ns.capabilities
        .retain(|cap| cap.id.to_string() != remove_cap);
    ns
}

/// Merge two namespaces: every capability of `additions` not already in `base`.
fn merge_namespaces(base: &Namespace, additions: &Namespace) -> Result<Namespace> {
    let mut merged = base.clone();
    for cap in &additions.capabilities {
        if !merged.has_capability(&cap.id) {
            merged.grant(cap.clone()).map_err(|e| {
                SchubertError::Enumerative(amari_enumerative::EnumerativeError::SchubertError(
                    e.to_string(),
                ))
            })?;
        }
    }
    Ok(merged)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AccessController, Capability, CapabilityKind};

    fn seeded_acl() -> AccessController {
        let mut acl = AccessController::new(2, 4).unwrap();
        acl.register_capability(Capability::new(
            crate::CapabilityId::new("handoff").expect("valid id"),
            "Handoff",
            vec![1],
            CapabilityKind::ReadLike,
        ))
        .unwrap();
        acl.register_capability(Capability::new(
            crate::CapabilityId::new("audit").expect("valid id"),
            "Audit",
            vec![2],
            CapabilityKind::WriteLike,
        ))
        .unwrap();
        acl.register_capability(Capability::new(
            crate::CapabilityId::new("sign").expect("valid id"),
            "Sign",
            vec![1, 1],
            CapabilityKind::ReadLike,
        ))
        .unwrap();
        acl
    }

    #[test]
    fn composed_stability_reports_all_three_diagrams() {
        let mut acl = seeded_acl();
        let alice = acl
            .create_principal(PrincipalId::new("alice").expect("valid id"))
            .unwrap();
        let bob = acl
            .create_principal(PrincipalId::new("bob").expect("valid id"))
            .unwrap();
        acl.grant(&alice, "handoff").unwrap();
        acl.grant(&alice, "audit").unwrap();
        acl.grant(&bob, "handoff").unwrap();
        acl.grant(&bob, "sign").unwrap();

        let report = analyze_composed_stability(&acl, &alice, "handoff", &bob, "handoff").unwrap();

        assert_eq!(report.principal_a.as_str(), "alice");
        assert_eq!(report.principal_b.as_str(), "bob");
        assert_eq!(report.interface.output, "handoff");
        assert_eq!(report.interface.input, "handoff");
        // C retains audit + sign (the interface is consumed on both sides).
        assert_eq!(report.phase_diagram_composed.total_capabilities, 2);
        // multiplicity agrees with compose().
        let comp = crate::composition::compose(&acl, &alice, "handoff", &bob, "handoff").unwrap();
        assert_eq!(report.composition_multiplicity, comp.multiplicity);
        // constituent diagram agrees with analyze_stability.
        let sa = analyze_stability(&acl, &alice).unwrap();
        assert_eq!(
            report.phase_diagram_a.total_capabilities,
            sa.total_capabilities
        );
    }

    #[test]
    fn additivity_flag_is_self_consistent() {
        let mut acl = seeded_acl();
        let alice = acl
            .create_principal(PrincipalId::new("alice").expect("valid id"))
            .unwrap();
        let bob = acl
            .create_principal(PrincipalId::new("bob").expect("valid id"))
            .unwrap();
        acl.grant(&alice, "handoff").unwrap();
        acl.grant(&alice, "audit").unwrap();
        acl.grant(&bob, "handoff").unwrap();
        acl.grant(&bob, "sign").unwrap();

        let report = analyze_composed_stability(&acl, &alice, "handoff", &bob, "handoff").unwrap();
        // is_additive holds exactly when there are no emergence signatures.
        assert_eq!(
            report.is_additive,
            report.non_additive_breakpoints.is_empty()
        );
    }

    #[test]
    fn rejects_non_composable_pair() {
        let mut acl = seeded_acl();
        let alice = acl
            .create_principal(PrincipalId::new("alice").expect("valid id"))
            .unwrap();
        let bob = acl
            .create_principal(PrincipalId::new("bob").expect("valid id"))
            .unwrap();
        // alice does NOT hold the output capability -> compose() must fail.
        acl.grant(&alice, "audit").unwrap();
        acl.grant(&bob, "handoff").unwrap();

        let err = analyze_composed_stability(&acl, &alice, "handoff", &bob, "handoff");
        assert!(err.is_err());
    }

    #[test]
    fn overlapping_retained_capabilities_are_not_double_counted() {
        // Found by the wall_crossing_probe example: when a capability is
        // retained by BOTH constituents (here: both hold "audit", and the
        // interface consumes handoff/sign), C holds it once (union), so the
        // additive baseline must deduplicate too — otherwise every overlap
        // reads as false emergence.
        let mut acl = seeded_acl();
        let alice = acl
            .create_principal(PrincipalId::new("alice").expect("valid id"))
            .unwrap();
        let bob = acl
            .create_principal(PrincipalId::new("bob").expect("valid id"))
            .unwrap();
        // A: handoff (output) + audit; B: handoff (input) + audit + sign.
        acl.grant(&alice, "handoff").unwrap();
        acl.grant(&alice, "audit").unwrap();
        acl.grant(&bob, "handoff").unwrap();
        acl.grant(&bob, "audit").unwrap();
        acl.grant(&bob, "sign").unwrap();

        let report = analyze_composed_stability(&acl, &alice, "handoff", &bob, "handoff").unwrap();

        // C = union(audit, {audit, sign}) = {audit, sign} — audit counted once.
        assert_eq!(report.phase_diagram_composed.total_capabilities, 2);
        // The deduplicated baseline matches exactly: no false emergence.
        assert!(report.is_additive, "overlap must not read as emergence");
        assert!(report.non_additive_breakpoints.is_empty());
    }

    #[test]
    fn threshold_is_the_codimension_fraction() {
        let g = (2, 4);
        assert_eq!(stability_threshold(g, &[]).unwrap().value(), 0.0);
        assert_eq!(stability_threshold(g, &[1]).unwrap().value(), 0.25);
        assert_eq!(stability_threshold(g, &[2]).unwrap().value(), 0.5);
        assert_eq!(stability_threshold(g, &[1, 1]).unwrap().value(), 0.5);
        assert_eq!(stability_threshold(g, &[2, 1]).unwrap().value(), 0.75);
        assert_eq!(stability_threshold(g, &[2, 2]).unwrap().value(), 1.0);
        assert!(matches!(
            stability_threshold((0, 4), &[1]),
            Err(SchubertError::InvalidGrassmannian { k: 0, n: 4, .. })
        ));
        assert!(matches!(
            stability_threshold((2, 2), &[1]),
            Err(SchubertError::InvalidGrassmannian { .. })
        ));
        assert!(matches!(
            stability_threshold(g, &[3]),
            Err(SchubertError::InvalidPartition { .. })
        ));
        assert!(matches!(
            stability_threshold(g, &[1, 2]),
            Err(SchubertError::InvalidPartition { .. })
        ));
    }

    #[test]
    fn stability_is_inclusive_at_the_threshold_and_absent_at_zero_trust() {
        let sign = stability_threshold((2, 4), &[1, 1]).unwrap();
        assert!(!is_stable_at(TrustLevel::NONE, sign));
        assert!(!is_stable_at(TrustLevel::new(0.5 - 1e-9), sign));
        assert!(is_stable_at(TrustLevel::new(0.5), sign));
        assert!(is_stable_at(TrustLevel::FULL, sign));

        // The identity class is stable at every positive trust, never at zero.
        let identity = stability_threshold((2, 4), &[]).unwrap();
        assert!(!is_stable_at(TrustLevel::NONE, identity));
        assert!(is_stable_at(TrustLevel::new(1e-9), identity));

        // The point class is stable exactly at full trust.
        let point = stability_threshold((2, 4), &[2, 2]).unwrap();
        assert!(!is_stable_at(TrustLevel::new(1.0 - 1e-9), point));
        assert!(is_stable_at(TrustLevel::FULL, point));
    }

    #[test]
    fn diagram_opens_at_zero_and_labels_follow_the_class() {
        let mut acl = seeded_acl();
        let alice = acl
            .create_principal(PrincipalId::new("alice").expect("valid id"))
            .unwrap();
        // Granted OUT of threshold order: audit and sign (1/2) before
        // handoff (1/4). Labels must follow thresholds, not grant order.
        acl.grant(&alice, "audit").unwrap();
        acl.grant(&alice, "sign").unwrap();
        acl.grant(&alice, "handoff").unwrap();

        let report = analyze_stability(&acl, &alice).unwrap();
        let trust: Vec<f64> = report
            .phase_diagram
            .iter()
            .map(|bp| bp.trust_level.value())
            .collect();
        assert_eq!(trust, vec![0.0, 0.25, 0.5]);
        assert_eq!(
            report.phase_diagram[0].stable_capabilities,
            Vec::<String>::new()
        );
        assert_eq!(
            report.phase_diagram[1].stable_capabilities,
            vec!["handoff".to_string()]
        );
        assert_eq!(
            report.phase_diagram[2].stable_capabilities,
            vec![
                "audit".to_string(),
                "sign".to_string(),
                "handoff".to_string()
            ]
        );
        assert_eq!(
            report.phase_diagram[2].unstable_capabilities,
            Vec::<String>::new()
        );
    }

    #[test]
    fn grid_is_the_union_of_both_retained_sides() {
        // Each side holds a threshold the other lacks.
        let a = [("deep".to_string(), TrustLevel::new(0.75))];
        let b = [("audit".to_string(), TrustLevel::new(0.5))];
        assert_eq!(composition_grid(&a, &b), vec![0.0, 0.5, 0.75]);
    }

    /// The comparison grid is the union grid plus every step the returned
    /// diagram actually takes: a step off the grid is itself a deviation,
    /// and sampling only on the grid would step over it.
    #[test]
    fn comparison_grid_includes_the_returned_steps() {
        let off_grid = phase_diagram_breakpoints(&[
            ("read".to_string(), TrustLevel::new(0.45)),
            ("sign".to_string(), TrustLevel::new(0.7)),
        ]);
        let steps = |diagram: &[StabilityBreakpoint]| -> Vec<f64> {
            diagram.iter().map(|bp| bp.trust_level.value()).collect()
        };
        assert_eq!(steps(&off_grid), vec![0.0, 0.45, 0.7]);
        let grid = composition_grid(
            &[("read".to_string(), TrustLevel::new(0.5))],
            &[("sign".to_string(), TrustLevel::new(0.75))],
        );
        assert_eq!(grid, vec![0.0, 0.5, 0.75]);
        // Union, ascending, without duplicates.
        assert_eq!(
            comparison_grid(grid.clone(), &off_grid),
            vec![0.0, 0.45, 0.5, 0.7, 0.75]
        );
        // A diagram whose steps are all on the grid leaves it alone.
        let on_grid = phase_diagram_breakpoints(&[("read".to_string(), TrustLevel::new(0.5))]);
        assert_eq!(steps(&on_grid), vec![0.0, 0.5]);
        assert_eq!(comparison_grid(grid, &on_grid), vec![0.0, 0.5, 0.75]);
    }

    /// `TrustLevel::new` clamps finite values; a NaN passes through, and
    /// then meets no threshold.
    #[test]
    fn constructor_clamps_finite_values_and_passes_nan_through() {
        assert_eq!(TrustLevel::new(-1.0), TrustLevel::NONE);
        assert_eq!(TrustLevel::new(3.0), TrustLevel::FULL);
        assert!(TrustLevel::new(f64::NAN).value().is_nan());
        assert!(!is_stable_at(TrustLevel::new(f64::NAN), TrustLevel::NONE));
    }

    /// Review round 3: the union grid had been wired in at `decompose`'s call
    /// site only — dropping it there left every other test green. The
    /// verdict path now takes the diagram as its one input, and this test
    /// drives that path with a diagram that steps off the grid, as a
    /// drifted producer would emit it.
    #[test]
    fn verdict_path_sees_a_step_off_the_grid() {
        let retained_a = [("audit".to_string(), TrustLevel::new(0.5))];
        let retained_b = [("deep".to_string(), TrustLevel::new(0.75))];
        // The emitted diagram steps 0.05 early.
        let drifted = phase_diagram_breakpoints(&[
            ("audit".to_string(), TrustLevel::new(0.45)),
            ("deep".to_string(), TrustLevel::new(0.7)),
        ]);
        let d = measure(1, &retained_a, &retained_b, &drifted).unwrap();
        // Compared at the grid and at both off-grid steps.
        assert_eq!(levels(&d.trust_levels), vec![0.0, 0.45, 0.5, 0.7, 0.75]);
        assert_eq!(d.predicted, vec![0, 0, 1, 1, 2]);
        assert_eq!(d.composed, vec![0, 1, 1, 2, 2]);
        assert_eq!(levels(&d.deviating), vec![0.45, 0.7]);

        // The same sides behind a diagram that steps on the grid are additive.
        let sound = phase_diagram_breakpoints(&[
            ("audit".to_string(), TrustLevel::new(0.5)),
            ("deep".to_string(), TrustLevel::new(0.75)),
        ]);
        let d = measure(1, &retained_a, &retained_b, &sound).unwrap();
        assert_eq!(levels(&d.trust_levels), vec![0.0, 0.5, 0.75]);
        assert_eq!(d.composed, vec![0, 1, 2]);
        assert!(d.deviating.is_empty());
    }

    /// A phase-diagram row, as a drifted producer might emit it.
    fn row(trust: f64, stable: &[&str]) -> StabilityBreakpoint {
        StabilityBreakpoint {
            trust_level: TrustLevel::new(trust),
            stable_capabilities: stable.iter().map(|id| (*id).to_string()).collect(),
            unstable_capabilities: Vec::new(),
        }
    }

    /// The trust levels of a list, as plain values.
    fn levels(trusts: &[TrustLevel]) -> Vec<f64> {
        trusts.iter().map(|t| t.value()).collect()
    }

    /// A producer whose rows step 0.05 early — the drift the comparison
    /// grid exists for.
    fn early_rows(thresholds: &[(String, TrustLevel)]) -> Vec<StabilityBreakpoint> {
        let shifted: Vec<(String, TrustLevel)> = thresholds
            .iter()
            .map(|(id, t)| (id.clone(), TrustLevel::new((t.value() - 0.05).max(0.0))))
            .collect();
        phase_diagram_breakpoints(&shifted)
    }

    /// Review round 4: the verdict test covered increasing steps only, so a
    /// grid that quietly skipped decreasing rows passed the whole suite. A
    /// transient dip off the grid is a deviation like any other.
    #[test]
    fn verdict_path_sees_a_decrease_off_the_grid() {
        let retained_a = [("audit".to_string(), TrustLevel::new(0.5))];
        let retained_b = [("deep".to_string(), TrustLevel::new(0.75))];
        // Stable as predicted, except that audit drops out at 0.6 and
        // returns at 0.65.
        let dipping = vec![
            row(0.0, &[]),
            row(0.5, &["audit"]),
            row(0.6, &[]),
            row(0.65, &["audit"]),
            row(0.75, &["audit", "deep"]),
        ];
        let d = measure(1, &retained_a, &retained_b, &dipping).unwrap();
        assert_eq!(levels(&d.trust_levels), vec![0.0, 0.5, 0.6, 0.65, 0.75]);
        assert_eq!(d.predicted, vec![0, 1, 1, 1, 2]);
        assert_eq!(d.composed, vec![0, 1, 0, 1, 2]);
        assert_eq!(levels(&d.deviating), vec![0.6]);
    }

    /// Review round 4: before its first row a diagram counts nothing — that
    /// is what the verdict must read, not the thresholds, which would put
    /// the identity there. The right-limit convention belongs to a row *at*
    /// `0.0`; a diagram without one is wrong from the start.
    #[test]
    fn verdict_path_reads_nothing_before_the_first_row() {
        let retained_a = [("identity".to_string(), TrustLevel::NONE)];
        let retained_b = [("point".to_string(), TrustLevel::FULL)];
        // The opening row is emitted 0.05 late.
        let delayed = vec![row(0.05, &["identity"]), row(1.0, &["identity", "point"])];
        assert_eq!(count_in_force(&delayed, 0.0), 0);
        let d = measure(1, &retained_a, &retained_b, &delayed).unwrap();
        assert_eq!(levels(&d.trust_levels), vec![0.0, 0.05, 1.0]);
        assert_eq!(d.predicted, vec![1, 1, 2]);
        assert_eq!(d.composed, vec![0, 1, 2]);
        assert_eq!(levels(&d.deviating), vec![0.0]);
    }

    /// Review round 4: with the verdict path tested on its own, nothing tied
    /// the verdict to the rows actually returned — rounding the rows while
    /// labelling, or measuring a rebuilt diagram, both left the suite green
    /// while the returned diagram contradicted the verdict. This drives the
    /// whole composition path with a drifted producer and checks both ends.
    #[test]
    fn returned_rows_are_the_rows_the_verdict_measured() {
        let mut acl = AccessController::new(2, 4).unwrap();
        for (id, partition) in [
            ("handoff", vec![1]),
            ("audit", vec![2]),
            ("deep", vec![2, 1]),
        ] {
            acl.register_capability(Capability::new(
                crate::CapabilityId::new(id).unwrap(),
                id,
                partition,
                CapabilityKind::ReadLike,
            ))
            .unwrap();
        }
        let alice = acl
            .create_principal(crate::PrincipalId::new("alice").unwrap())
            .unwrap();
        let bob = acl
            .create_principal(crate::PrincipalId::new("bob").unwrap())
            .unwrap();
        for holder in [&alice, &bob] {
            acl.grant(holder, "handoff").unwrap();
        }
        acl.grant(&alice, "audit").unwrap();
        acl.grant(&bob, "deep").unwrap();

        let report =
            analyze_composed(&acl, &alice, "handoff", &bob, "handoff", early_rows).unwrap();
        // The rows came from the drifted producer …
        let returned: Vec<(f64, usize)> = report
            .phase_diagram_composed
            .phase_diagram
            .iter()
            .map(|row| (row.trust_level.value(), row.stable_capabilities.len()))
            .collect();
        assert_eq!(returned, vec![(0.0, 0), (0.45, 1), (0.7, 2)]);
        // … and the verdict is about exactly those rows.
        assert!(!report.is_additive);
        assert_eq!(levels(&report.non_additive_breakpoints), vec![0.45, 0.7]);
    }

    /// Gr(2,4) with `handoff:[1]`, `audit:[2]`, `deep:[2,1]`; Alice holds
    /// `handoff, audit`, Bob `handoff, deep`, so composing on `handoff`
    /// retains `audit` against `deep`.
    fn overlap_fixture() -> (AccessController, PrincipalId, PrincipalId) {
        let mut acl = AccessController::new(2, 4).unwrap();
        for (id, partition) in [
            ("handoff", vec![1]),
            ("audit", vec![2]),
            ("deep", vec![2, 1]),
        ] {
            acl.register_capability(Capability::new(
                crate::CapabilityId::new(id).unwrap(),
                id,
                partition,
                CapabilityKind::ReadLike,
            ))
            .unwrap();
        }
        let alice = acl
            .create_principal(crate::PrincipalId::new("alice").unwrap())
            .unwrap();
        let bob = acl
            .create_principal(crate::PrincipalId::new("bob").unwrap())
            .unwrap();
        for holder in [&alice, &bob] {
            acl.grant(holder, "handoff").unwrap();
        }
        acl.grant(&alice, "audit").unwrap();
        acl.grant(&bob, "deep").unwrap();
        (acl, alice, bob)
    }

    /// A producer that emits a transient dip: `audit` drops out at 0.6 and
    /// returns at 0.65, between its sound rows.
    fn dipping_rows(thresholds: &[(String, TrustLevel)]) -> Vec<StabilityBreakpoint> {
        let mut rows = phase_diagram_breakpoints(thresholds);
        let at = rows
            .iter()
            .position(|row| row.stable_capabilities.len() == 2)
            .unwrap_or(rows.len());
        rows.insert(at, row(0.6, &[]));
        rows.insert(at + 1, row(0.65, &["audit"]));
        rows
    }

    /// The count a diagram's rows put in force at `trust`, read straight off
    /// the rows — independent of how the verdict counts.
    fn in_force(rows: &[StabilityBreakpoint], trust: f64) -> usize {
        rows.iter()
            .rev()
            .find(|row| row.trust_level.value() <= trust)
            .map_or(0, |row| row.stable_capabilities.len())
    }

    /// Review round 5: a dip that only the verdict saw left the returned
    /// diagram free to drop it afterwards. The dip goes through the whole
    /// report path here, and the returned rows are checked against the
    /// verdict they carry.
    #[test]
    fn returned_rows_show_every_deviation_the_verdict_names() {
        let (acl, alice, bob) = overlap_fixture();
        let report =
            analyze_composed(&acl, &alice, "handoff", &bob, "handoff", dipping_rows).unwrap();
        let rows = &report.phase_diagram_composed.phase_diagram;
        let summary: Vec<(f64, usize)> = rows
            .iter()
            .map(|row| (row.trust_level.value(), row.stable_capabilities.len()))
            .collect();
        assert_eq!(
            summary,
            vec![(0.0, 0), (0.5, 1), (0.6, 0), (0.65, 1), (0.75, 2)]
        );
        // The verdict names the dip, and only the dip — the row at 0.65
        // restores agreement.
        assert!(!report.is_additive);
        assert_eq!(levels(&report.non_additive_breakpoints), vec![0.6]);
        // And the returned rows show it: just above 0.6 they count nothing,
        // where the constituents predict one.
        assert_eq!(in_force(rows, 0.62), 0);
        assert_eq!(in_force(rows, 0.66), 1);
    }

    /// `deviating_against` recomputes from the public `composed` on every
    /// call; it does not re-read the `deviating` the decomposition was
    /// returned with.
    #[test]
    fn rival_law_is_recomputed_not_cached() {
        let mut d = assemble_decomposition(
            1,
            vec![TrustLevel::NONE],
            vec![0],
            vec![0],
            vec![0],
            vec![0],
        )
        .unwrap();
        assert!(d.deviating.is_empty());
        d.composed[0] = 1;
        assert_eq!(
            d.deviating_against(&d.predicted).unwrap(),
            vec![TrustLevel::NONE]
        );
        assert!(d.deviating.is_empty());
    }

    #[test]
    fn assembler_reports_an_independently_wrong_measurement() {
        // A′ = {audit, sign} (both 1/2), B′ = {sign, deep} (1/2, 3/4),
        // shared = {sign} — and a measured composed diagram that lost `deep`.
        let d = assemble_decomposition(
            1,
            vec![0.0, 0.5, 0.75]
                .into_iter()
                .map(TrustLevel::new)
                .collect(),
            vec![0, 2, 2],
            vec![0, 1, 2],
            vec![0, 1, 1],
            vec![0, 2, 2],
        )
        .unwrap();
        assert_eq!(d.predicted, vec![0, 2, 3]);
        assert_eq!(d.composed, vec![0, 2, 2]);
        assert_eq!(d.deviating, vec![TrustLevel::new(0.75)]);
    }
}
