# Contract B3-A — #17 Instrument Repair (threshold semantics)

**Provenance:** v0.6.0 sprint plan, Workstream B → B3. Grounding B3 on
2026-12-10 found the Roadmap #17 instrument could not measure what it
claimed (three stacked defects, each reproduced with a throwaway probe on
`develop` @ `de58668`). Operator decisions (2026-12-10): count under
**threshold semantics**, with the threshold as the **codimension fraction**
`|λ| / (k · (n − k))`; package as two PRs — this repair first, the Thatch
interaction term on top.

**Revision r2 (contract review, round 1 → NEEDS-REVISION).** Every finding
below was reproduced before adoption. Amended: R10 passed `&str` to a
`String` error field (would not compile); an R11 assertion forgot the
lowest-threshold capability; `AccessController::grant` accepts duplicates and
`Namespace::revoke` removes one copy, so the instrument now counts
**distinct** capabilities, the retained view removes **every** copy of a
consumed capability, and duplicates are pinned in both orientations;
threshold arithmetic is checked; classes are validated before the raw amari
engine sees them (registration accepts an out-of-box partition such as
`[2,2,1]` on Gr(2,4), which then panicked in `4 − 5`); the comparison grid
is the union of every side's breakpoints; a pure assembler seam makes the
comparison testable against an independently wrong measurement;
`deviating_against` validates the public measured side too; batch parity
compares full wall data without a `cloned-ref-to-slice-refs` lint; prose that
still called a false verdict "emergence" is replaced; the new
`SchubertError` variant is disclosed; examples use `?`.

**Revision r3 (contract review, round 2 → NEEDS-REVISION).** The composed
analysis validated only the *retained* views — after the interface
capability was removed — so an out-of-box class used as the interface was
never validated, and `compose` (which reaches amari arithmetic) ran before
any validation. Both original namespaces are now validated first, on both
composition APIs. The comparison grid moved into a production helper
(`composition_grid`) so its test exercises the real union; the
`trust_levels` doc and the `InvalidStabilityLaw` doc/message now describe
what the code does; the S4 probe's remaining "emergence" paragraph, the
"stable from … upward" summaries (positive trust), and the CHANGELOG's
separation of the three instrument defects from the two additional fixes
are corrected.

**Revision r4 (contract review, round 3 → NEEDS-REVISION).** Both
principals are now resolved before either namespace is validated, so an
unknown principal is reported as such even when the other holds an invalid
class; the tests pin valid-A/invalid-B and invalid-A/unknown-B. The round-3
finding that `compose` overflows on an absurd Grassmannian was reproduced
and is REJECTED for this contract, with reason: it is a pre-existing panic
in the public `compose`, not an out-of-box class, and its guard belongs in
`compose`/amari as its own unit (see *Out of scope*).

**Branch:** `fix/17-instrument-repair` (already checked out; do NOT run any
git commands — no branches, no commits, no staging).

**Out of bounds:** `Cargo.toml`, `Cargo.lock`, the `amari` crates, every file
not listed under *Files*.

---

## Mission

Make the #17 instrument able to fail, and make its labels true.

1. **Threshold semantics.** A capability indexed by λ on `Gr(k, n)` is
   stable at trust `t` iff `t > 0` and `t ≥ |λ| / (k · (n − k))`.
2. **Truthful labels.** `StabilityBreakpoint` labels and
   `stable_capabilities_at` report the *actually stable* capabilities — not
   the first *N* granted, where *N* was the count (the pre-0.6.0 defect, in
   `src/stability.rs` **and** duplicated in `AccessController::stability_batch`).
3. **A real prediction.** `analyze_composed_stability` must predict the
   composed diagram from the *constituents* —
   `P_C = P_A′ + P_B′ − P_shared` — never from the composed namespace itself.
4. **Falsifiability.** `AdditiveDecomposition::deviating_against(law)` lets
   any candidate law be tested against the measured diagram.
5. **Distinct, validated classes.** A capability granted twice is one
   capability. Every held class is validated before the raw engine sees it,
   so an out-of-box partition is an error, never a panic.

Everything below is verbatim. Where prose and a Contract disagree, the
Contract wins.

---

## Files

### EDIT `src/stability.rs` — anchors R1 … R12
### EDIT `src/controller.rs` — one function body
### EDIT `src/error.rs` — one variant
### EDIT `src/lib.rs` — one `pub use`
### NEW `tests/stability_instrument_regression.rs`
### NEW `tests/stability_batch_parity.rs`
### EDIT `tests/heterogeneous_walls_regression.rs` — three anchors + two tests
### EDIT `examples/wall_crossing_probe.rs` — full replacement
### EDIT `examples/heterogeneous_walls_probe.rs` — two anchors
### EDIT `book/src/api/stability.md` — full replacement
### EDIT `book/src/concepts/trust.md` — two anchors
### EDIT `docs/ROADMAP.md` — one paragraph
### EDIT `CHANGELOG.md` — one new section

---

## Contracts

### R1 — `src/stability.rs`: module documentation

REPLACE the whole module doc block — from the line `//! Wall-crossing stability analysis.`
through the line `//! higher-codimension ones (AdminLike).`, inclusive — WITH:

~~~~rust
//! Wall-crossing stability analysis.
//!
//! In geometric access control, capabilities have varying sensitivity to
//! trust degradation: the higher a capability's codimension, the more trust
//! it needs to be stable. The wall-crossing engine computes exactly where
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
//! ([`is_stable_at`]). The identity class is stable at every positive trust;
//! the point class is stable exactly at [`TrustLevel::FULL`]; nothing is
//! stable at exactly [`TrustLevel::NONE`]. A **wall** is the trust level
//! where a capability's stability turns on.
//!
//! The **phase diagram** is the piecewise-constant, non-decreasing function
//! mapping trust levels to counts of stable capabilities. Its breakpoints
//! are the distinct thresholds present in a namespace.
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
~~~~

### R2 — `src/stability.rs`: `TrustLevel` documentation

REPLACE:

~~~~rust
/// Trust level from 0.0 (no trust) to 1.0 (full trust).
///
/// At `FULL` (1.0), all capabilities are stable. As trust decreases,
/// higher-codimension capabilities become unstable first.
~~~~

WITH:

~~~~rust
/// Trust level from 0.0 (no trust) to 1.0 (full trust).
///
/// At `FULL` (1.0) every capability is stable; at exactly `NONE` (0.0)
/// none is. Between them each capability turns on at its
/// [threshold](stability_threshold), so as trust decreases,
/// higher-codimension capabilities become unstable first.
~~~~

### R3 — `src/stability.rs`: INSERT the threshold and the predicate

DIRECTLY AFTER this block (it currently ends the `impl Default for TrustLevel`):

~~~~rust
impl Default for TrustLevel {
    fn default() -> Self {
        Self::FULL
    }
}
~~~~

INSERT (keep one blank line on each side):

~~~~rust
/// The trust threshold of a Schubert class: its codimension as a fraction
/// of the Grassmannian's dimension.
///
/// For `grassmannian == (k, n)` (ambient `n`) the threshold of `partition`
/// is `|partition| / (k · (n − k))`. A capability is stable at trust `t`
/// exactly when `t > 0` and `t ≥` its threshold ([`is_stable_at`]). The
/// threshold is `0.0` for the identity class — stable at every positive
/// trust, never at exactly zero — `1.0` for the point class, and strictly
/// between otherwise; equal codimensions share a threshold.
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
/// // The point class is stable exactly at full trust.
/// assert_eq!(stability_threshold((2, 4), &[2, 2])?.value(), 1.0);
/// # Ok(())
/// # }
/// ```
///
/// # Errors
///
/// Returns [`SchubertError::InvalidGrassmannian`] unless `k ≥ 1`, `n ≥ 2`
/// and `k < n` (the domain [`AccessController::new`] enforces) and
/// `k · (n − k)` is representable, and [`SchubertError::InvalidPartition`]
/// unless `partition` has at most `k` parts, each at most `n − k`, weakly
/// decreasing.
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
    // Fits the box, so the codimension is at most `dimension`: no overflow.
    let codimension: usize = partition.iter().sum();
    Ok(TrustLevel::new(codimension as f64 / dimension as f64))
}

/// Stability under threshold semantics: does `trust` meet `threshold`?
///
/// Stable iff trust is strictly positive and at least the threshold, so a
/// capability is stable *from its threshold upward* (the wall itself
/// counts), the identity class is stable at every positive trust, and
/// nothing is stable at exactly [`TrustLevel::NONE`].
///
/// # Examples
///
/// ```
/// use schubert::stability::{is_stable_at, stability_threshold, TrustLevel};
///
/// # fn main() -> schubert::Result<()> {
/// let sign = stability_threshold((2, 4), &[1, 1])?; // codimension fraction 1/2
/// assert!(!is_stable_at(TrustLevel::new(0.49), sign));
/// assert!(is_stable_at(TrustLevel::new(0.5), sign)); // inclusive at the wall
/// assert!(is_stable_at(TrustLevel::FULL, sign));
/// assert!(!is_stable_at(TrustLevel::NONE, sign));
/// # Ok(())
/// # }
/// ```
#[must_use]
pub fn is_stable_at(trust: TrustLevel, threshold: TrustLevel) -> bool {
    trust.value() > 0.0 && trust.value() >= threshold.value()
}
~~~~

### R4 — `src/stability.rs`: `StabilityReport` field docs

REPLACE the single line `    /// Breakpoints in descending trust order.` WITH:

~~~~rust
    /// Breakpoints in ascending trust order, opening at trust `0.0`.
    ///
    /// Each entry is in force from its trust level up to the next; the
    /// opening entry is the limit just above zero trust.
~~~~

REPLACE the single line `    /// Individual walls detected for each capability.` WITH:

~~~~rust
    /// The raw `amari_enumerative::WallCrossingEngine` walls, at `codim/dim`
    /// — a different unit from the diagram, which counts under
    /// [`stability_threshold`]. Per capability: none for the point class.
~~~~

### R5 — `src/stability.rs`: import line

REPLACE:

~~~~rust
use amari_enumerative::{CapabilityId, Namespace, StabilityCondition, Wall, WallCrossingEngine};
~~~~

WITH:

~~~~rust
use amari_enumerative::{Namespace, Wall, WallCrossingEngine};
~~~~

### R6 — `src/stability.rs`: `analyze_stability` body

REPLACE:

~~~~rust
    let engine = WallCrossingEngine::new(acl.grassmannian());
    let walls = engine.compute_walls(&principal.namespace);
    let diagram = engine.phase_diagram(&principal.namespace);

    Ok(build_stability_report(
        principal_id,
        &principal.namespace,
        principal.capability_count(),
        walls,
        diagram,
    ))
}
~~~~

WITH:

~~~~rust
    build_stability_report(principal_id, &principal.namespace)
}
~~~~

### R7 — `src/stability.rs`: REPLACE the whole `build_stability_report` function

REPLACE everything from the line `/// Build a [`StabilityReport`] from a namespace and its computed walls/diagram.`
through the function's closing `}`. That closing brace is followed by one
blank line and then the doc line
`/// Get the capabilities that remain stable at a given trust level.` — keep
that blank line and everything after it. REPLACE WITH:

~~~~rust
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
/// not fit the namespace's Grassmannian.
pub(crate) fn build_stability_report(
    principal_id: &PrincipalId,
    namespace: &Namespace,
) -> Result<StabilityReport> {
    let thresholds = namespace_thresholds(namespace)?;
    let mut walls = WallCrossingEngine::new(namespace.grassmannian).compute_walls(namespace);
    // One wall per distinct capability, whatever duplicates the namespace holds.
    let mut seen = std::collections::HashSet::new();
    walls.retain(|wall| seen.insert(wall.destabilized_class.to_string()));
    Ok(StabilityReport {
        principal: principal_id.clone(),
        phase_diagram: phase_diagram_breakpoints(&thresholds),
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
/// Returns the [`stability_threshold`] error for a class that does not fit
/// the namespace's Grassmannian.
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
    thresholds.iter().filter(|(_, t)| t.value() <= trust).count()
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
~~~~

### R8 — `src/stability.rs`: REPLACE the whole `stable_capabilities_at` function

REPLACE everything from the line `/// Get the capabilities that remain stable at a given trust level.`
through that function's closing `}`. That closing brace is followed by one
blank line and then the full line
``/// Capabilities forming the operadic interface of a composition `A ∘_S B`.``
— keep that blank line and everything after it. REPLACE WITH:

~~~~rust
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
/// exist, and the [`stability_threshold`] error for a held class that does
/// not fit the Grassmannian.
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
~~~~

### R9 — `src/stability.rs`: `ComposedStabilityReport` field docs

REPLACE:

~~~~rust
    /// `true` iff `P_C` equals the additive prediction from the constituents'
    /// retained capabilities (the KS-type relation holds; no emergence detected).
    pub is_additive: bool,
    /// Distinct trust levels at which `P_C` deviates from the additive
    /// prediction. Empty iff `is_additive`. These are the emergence signatures.
    pub non_additive_breakpoints: Vec<TrustLevel>,
~~~~

WITH:

~~~~rust
    /// `true` iff `P_C` equals the additive prediction
    /// `retained_A + retained_B − shared` at every breakpoint (see
    /// [`AdditiveDecomposition`]).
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
~~~~

### R9b — `src/stability.rs`: the type-level "emergence" claim

REPLACE:

~~~~rust
/// Where the relation holds (`is_additive`), composition is *predictable*.
/// Where it fails, the composed system exhibits **emergence**: stable-capability
/// counts not derivable from the constituents — the wall-crossing analogue of a
/// BPS bound state whose spectrum is not the union of its parts.
~~~~

WITH:

~~~~rust
/// Under per-capability stability the relation is a theorem —
/// inclusion–exclusion over the retained constituents — so `is_additive`
/// guards the engine against implementation drift. Emergence is a claim
/// about an interaction-aware law: the wall-crossing analogue of a BPS
/// bound state whose spectrum is not the union of its parts, tested with
/// [`AdditiveDecomposition::deviating_against`].
~~~~

### R10 — `src/stability.rs`: `analyze_composed_stability` body + new items

REPLACE everything between the line `) -> Result<ComposedStabilityReport> {`
and the line `/// Clone a namespace with one capability removed (the retained view).`
— i.e. the whole current function body, its closing `}`, and the blank line —
WITH (new body, closing `}`, blank line, then the new items):

~~~~rust
    let decomposition = decompose(acl, principal_a, output_cap, principal_b, input_cap)?;
    let report_a = analyze_stability(acl, principal_a)?;
    let report_b = analyze_stability(acl, principal_b)?;

    let (composed_ns, _, _) =
        composition_namespaces(acl, principal_a, principal_b, output_cap, input_cap)?;

    let composed_id = composed_principal_id(principal_a, principal_b)?;
    let phase_diagram_composed = build_stability_report(&composed_id, &composed_ns)?;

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
    /// Trust levels evaluated, ascending: zero plus the distinct positive
    /// thresholds from both retained sides and the composed side.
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
    /// This is the falsifiable core of the instrument: supply the additive
    /// vector (`self.predicted`) and no trust level deviates; supply any
    /// other law and its failures are named.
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
    /// // The additive law itself never deviates …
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
/// Returns the same errors as [`analyze_composed_stability`].
pub fn decompose_composed_stability(
    acl: &AccessController,
    principal_a: &PrincipalId,
    output_cap: &str,
    principal_b: &PrincipalId,
    input_cap: &str,
) -> Result<AdditiveDecomposition> {
    decompose(acl, principal_a, output_cap, principal_b, input_cap)
}

/// The arithmetic behind [`analyze_composed_stability`].
fn decompose(
    acl: &AccessController,
    principal_a: &PrincipalId,
    output_cap: &str,
    principal_b: &PrincipalId,
    input_cap: &str,
) -> Result<AdditiveDecomposition> {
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
    let (composed_ns, a_retained, b_retained) =
        composition_namespaces(acl, principal_a, principal_b, output_cap, input_cap)?;

    let a_thresholds = namespace_thresholds(&a_retained)?;
    let b_thresholds = namespace_thresholds(&b_retained)?;
    let composed_thresholds = namespace_thresholds(&composed_ns)?;
    // shared = A′ ∩ B′, by capability id.
    let shared_thresholds: Vec<(String, TrustLevel)> = a_thresholds
        .iter()
        .filter(|(id, _)| b_thresholds.iter().any(|(other, _)| other == id))
        .cloned()
        .collect();

    let samples = composition_grid(&a_thresholds, &b_thresholds, &composed_thresholds);
    let trust_levels: Vec<TrustLevel> = samples.iter().map(|t| TrustLevel::new(*t)).collect();
    let retained_a: Vec<usize> = samples
        .iter()
        .map(|t| stable_count_at_entry(&a_thresholds, *t))
        .collect();
    let retained_b: Vec<usize> = samples
        .iter()
        .map(|t| stable_count_at_entry(&b_thresholds, *t))
        .collect();
    let shared: Vec<usize> = samples
        .iter()
        .map(|t| stable_count_at_entry(&shared_thresholds, *t))
        .collect();
    let composed: Vec<usize> = samples
        .iter()
        .map(|t| stable_count_at_entry(&composed_thresholds, *t))
        .collect();
    assemble_decomposition(
        composition.multiplicity,
        trust_levels,
        retained_a,
        retained_b,
        shared,
        composed,
    )
}

/// Trust levels to compare on: zero plus every distinct positive threshold
/// from both retained sides and the composed side. The grid belongs to no
/// single side, so a side that lost a capability cannot hide the difference.
fn composition_grid(
    retained_a: &[(String, TrustLevel)],
    retained_b: &[(String, TrustLevel)],
    composed: &[(String, TrustLevel)],
) -> Vec<f64> {
    let grid: Vec<(String, TrustLevel)> = retained_a
        .iter()
        .chain(retained_b)
        .chain(composed)
        .cloned()
        .collect();
    sample_points(&grid)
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
fn principal_namespace<'a>(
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
fn composed_principal_id(principal_a: &PrincipalId, principal_b: &PrincipalId) -> Result<PrincipalId> {
    PrincipalId::new(format!(
        "composed({} ∘ {})",
        principal_a.as_str(),
        principal_b.as_str()
    ))
}
~~~~

### R11 — `src/stability.rs`: unit tests (insert; keep the four existing tests untouched)

The `mod tests` block currently ENDS with:

~~~~rust
        assert!(report.is_additive, "overlap must not read as emergence");
        assert!(report.non_additive_breakpoints.is_empty());
    }
}
~~~~

REPLACE that exact block WITH the same block plus five tests before the
final `}`:

~~~~rust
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
        assert!(stability_threshold((0, 4), &[1]).is_err());
        assert!(stability_threshold((2, 2), &[1]).is_err());
        assert!(stability_threshold(g, &[3]).is_err());
        assert!(stability_threshold(g, &[1, 2]).is_err());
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
        assert_eq!(report.phase_diagram[0].stable_capabilities, Vec::<String>::new());
        assert_eq!(
            report.phase_diagram[1].stable_capabilities,
            vec!["handoff".to_string()]
        );
        assert_eq!(
            report.phase_diagram[2].stable_capabilities,
            vec!["audit".to_string(), "sign".to_string(), "handoff".to_string()]
        );
        assert_eq!(report.phase_diagram[2].unstable_capabilities, Vec::<String>::new());
    }

    #[test]
    fn grid_is_the_union_of_every_side() {
        // Each side holds a threshold no other side has.
        let a = [("deep".to_string(), TrustLevel::new(0.75))];
        let b = [("audit".to_string(), TrustLevel::new(0.5))];
        let composed = [("read".to_string(), TrustLevel::new(0.25))];
        assert_eq!(
            composition_grid(&a, &b, &composed),
            vec![0.0, 0.25, 0.5, 0.75]
        );
    }

    #[test]
    fn assembler_reports_an_independently_wrong_measurement() {
        // A′ = {audit, sign} (both 1/2), B′ = {sign, deep} (1/2, 3/4),
        // shared = {sign} — and a measured composed diagram that lost `deep`.
        let d = assemble_decomposition(
            1,
            vec![0.0, 0.5, 0.75].into_iter().map(TrustLevel::new).collect(),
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
~~~~

### R12 — `src/stability.rs`: REPLACE the whole `retained_namespace` function

`Namespace::revoke` removes a single entry, so with a duplicate grant the
retained view kept a copy of the consumed capability.

REPLACE:

~~~~rust
/// Clone a namespace with one capability removed (the retained view).
fn retained_namespace(namespace: &Namespace, remove_cap: &str) -> Namespace {
    let mut ns = namespace.clone();
    let cid = CapabilityId::new(remove_cap);
    let _ = ns.revoke(&cid);
    ns
}
~~~~

WITH:

~~~~rust
/// Clone a namespace with every copy of `remove_cap` removed (the retained
/// view). `Namespace::revoke` removes a single entry, which would leave a
/// duplicate grant behind.
fn retained_namespace(namespace: &Namespace, remove_cap: &str) -> Namespace {
    let mut ns = namespace.clone();
    ns.capabilities.retain(|cap| cap.id.to_string() != remove_cap);
    ns
}
~~~~

---

### C1 — `src/controller.rs`: `stability_batch` (under `#[cfg(feature = "parallel")]`)

REPLACE the doc comment + whole function — from the line `    /// Analyze stability for multiple principals in parallel.`
through the function's closing `    }`. That closing brace is followed by one
blank line and then the line `    /// Compose multiple principal pairs in parallel.`
— keep that blank line and everything after it. REPLACE WITH:

~~~~rust
    /// Analyze stability for multiple principals in parallel.
    ///
    /// Returns one `StabilityReport` per principal, identical to what
    /// [`analyze_stability`](crate::analyze_stability) returns sequentially.
    #[cfg(feature = "parallel")]
    pub fn stability_batch(
        &self,
        principal_ids: &[PrincipalId],
    ) -> Vec<Result<crate::stability::StabilityReport>> {
        principal_ids
            .par_iter()
            .map(|pid| {
                let principal = self
                    .principals
                    .get(pid)
                    .ok_or_else(|| SchubertError::PrincipalNotFound(pid.to_string()))?;

                crate::stability::build_stability_report(pid, &principal.namespace)
            })
            .collect()
    }
~~~~

The duplicated labelling block (`use std::collections::HashSet;` … the whole
`filter_map` … the `StabilityReport { … }` literal) disappears with it.

### C2 — `src/error.rs`: one variant

INSERT directly after the closing `    },` of the `RateLimitExceeded` variant
(it is the last variant before the enum's closing `}`):

~~~~rust

    /// A stability vector has the wrong shape.
    ///
    /// [`AdditiveDecomposition::deviating_against`](crate::AdditiveDecomposition::deviating_against)
    /// needs exactly one count per trust level — from the supplied law and
    /// from the decomposition's own measured counts alike.
    #[error("stability vectors need {expected} entries, one per trust level; found {got}")]
    InvalidStabilityLaw {
        /// Number of trust levels in the decomposition.
        expected: usize,
        /// Entries in the offending vector.
        got: usize,
    },
~~~~

### C3 — `src/lib.rs`: re-exports

REPLACE:

~~~~rust
pub use stability::{
    analyze_composed_stability, analyze_stability, stable_capabilities_at, ComposedStabilityReport,
    InterfaceCapabilities, StabilityBreakpoint, StabilityReport, TrustLevel,
};
~~~~

WITH:

~~~~rust
pub use stability::{
    analyze_composed_stability, analyze_stability, decompose_composed_stability, is_stable_at,
    stable_capabilities_at, stability_threshold, AdditiveDecomposition,
    ComposedStabilityReport, InterfaceCapabilities, StabilityBreakpoint, StabilityReport,
    TrustLevel,
};
~~~~

(Afterwards run `cargo fmt --all`; its line wrapping wins.)

---

### NEW `tests/stability_instrument_regression.rs` — full content

~~~~rust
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
fn holder(
    acl: &mut AccessController,
    name: &str,
    caps: &[&str],
) -> schubert::Result<PrincipalId> {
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
    decomposition.trust_levels.iter().map(|t| t.value()).collect()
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
    assert_eq!(stability_threshold((3, 6), &[1]).unwrap().value(), 1.0 / 9.0);
    assert_eq!(stability_threshold((3, 6), &[3, 2, 1]).unwrap().value(), 6.0 / 9.0);
}

#[test]
fn threshold_rejects_invalid_input() {
    assert!(matches!(
        stability_threshold((0, 4), &[1]),
        Err(SchubertError::InvalidGrassmannian { k: 0, n: 4, .. })
    ));
    assert!(stability_threshold((2, 2), &[1]).is_err());
    assert!(stability_threshold((3, 2), &[1]).is_err());
    assert!(stability_threshold((2, 1), &[1]).is_err());
    // A part wider than the box, an increasing partition, too many parts.
    assert!(matches!(
        stability_threshold((2, 4), &[3]),
        Err(SchubertError::InvalidPartition { partition, k: 2, n: 4, .. })
            if partition == vec![3]
    ));
    assert!(stability_threshold((2, 4), &[1, 2]).is_err());
    assert!(stability_threshold((2, 4), &[1, 1, 1]).is_err());
    // k · (n − k) does not fit in a usize.
    assert!(matches!(
        stability_threshold((2, usize::MAX), &[1]),
        Err(SchubertError::InvalidGrassmannian { k: 2, n, .. }) if n == usize::MAX
    ));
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
    let mut acl = controller(&[
        ("point", &[2, 2]),
        ("read", &[1]),
        ("deep", &[2, 1]),
    ])
    .unwrap();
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

    assert_eq!(stable_capabilities_at(&acl, &p, TrustLevel::FULL).unwrap().len(), 5);
    assert_eq!(stable_capabilities_at(&acl, &p, TrustLevel::NONE).unwrap().len(), 0);
}

/// `walls` is the raw amari engine view (documented as a different unit):
/// one wall per positive-dimension capability, none for the point class.
#[test]
fn walls_field_is_the_raw_engine_view() {
    let mut acl = controller(&[("read", &[1]), ("sign", &[1, 1]), ("admin", &[2, 2])]).unwrap();
    let p = holder(&mut acl, "p", &["read", "sign", "admin"]).unwrap();
    let report = analyze_stability(&acl, &p).unwrap();

    let mut ids: Vec<String> = report.walls.iter().map(|w| w.destabilized_class.to_string()).collect();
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
    assert_eq!(report.phase_diagram[1].unstable_capabilities, Vec::<String>::new());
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
        vec![TrustLevel::new(0.0), TrustLevel::new(0.5), TrustLevel::new(0.75)]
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
        Err(SchubertError::InvalidStabilityLaw { expected: 3, got: 0 })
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
~~~~

> `[CORRECTED 2026-12-11 — PR #61 review round 8]` The doc comment quoted
> above overstates the old behaviour and is kept only as planned. Evaluated in
> floating point, the window did not read the same at every positive trust
> (on `Gr(2,4)` a sole `[1]` was unstable at `1e-20` and stable at `0.25`);
> what it did was enforce no per-capability threshold. The shipped comment
> says "one plateau" on ordinary inputs.

---

### NEW `tests/stability_batch_parity.rs` — full content

~~~~rust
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
    for (id, partition) in [("point", vec![2, 2]), ("deep", vec![2, 1]), ("read", vec![1])] {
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
    let batch: StabilityReport = acl.stability_batch(std::slice::from_ref(&p)).remove(0).unwrap();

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
    assert_eq!(stable_at(0.75), Some(vec!["deep".to_string(), "read".to_string()]));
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
~~~~

---

### S1 — `tests/heterogeneous_walls_regression.rs` (feature `crypto`)

**(a) Import.** REPLACE:

~~~~rust
use schubert::stability::{analyze_composed_stability, ComposedStabilityReport};
~~~~

WITH:

~~~~rust
use schubert::stability::{
    analyze_composed_stability, decompose_composed_stability, ComposedStabilityReport,
};
~~~~

**(b) Module doc.** REPLACE:

~~~~rust
//! Regression tests for the heterogeneous walls probe (Thatch probe S4).
//!
//! Pins the trust×time product baseline: the expiring capability `temp_sign`
//! shares partition λ=[2] with the permanent capability `audit`. When
//! `temp_sign` dies at the time wall, the composed breakpoint set must not
//! move, because `audit` still holds the λ=[2] wall. A deviation would be
//! heterogeneous emergence — a finding, not a bug.
~~~~

WITH:

~~~~rust
//! Regression tests for the heterogeneous walls probe (S4).
//!
//! Pins the trust×time product: the expiring capability `temp_sign` shares
//! partition λ=[2] (threshold 1/2) with the permanent capability `audit`.
//! When `temp_sign` dies at the time wall, the composed breakpoint set must
//! not move, because `audit` still holds the λ=[2] wall — only the stable
//! count there drops. The verdict rests on threshold semantics and a
//! prediction built from the constituents (inclusion–exclusion), not on the
//! engine comparing itself with itself.
~~~~

**(c) Strengthen `walls_superpose_across_time_cliff`.** REPLACE:

~~~~rust
    assert_eq!(
        breakpoint_values(&report_pre),
        breakpoint_values(&report_post),
        "the λ=[2] wall must survive temp_sign's death via audit"
    );
~~~~

WITH:

~~~~rust
    assert_eq!(
        breakpoint_values(&report_pre),
        breakpoint_values(&report_post),
        "the λ=[2] wall must survive temp_sign's death via audit"
    );
    // λ=[2] has codimension 2 of 4; λ=[2,1] has 3 of 4.
    assert_eq!(breakpoint_values(&report_pre), vec![0.0, 0.5, 0.75]);
~~~~

**(d) Append** (keep the existing final test `ks_additivity_holds_in_both_slices`
untouched) at the end of the file:

~~~~rust

/// Stable count at each composed breakpoint, in diagram order.
fn breakpoint_counts(report: &ComposedStabilityReport) -> Vec<usize> {
    report
        .phase_diagram_composed
        .phase_diagram
        .iter()
        .map(|bp| bp.stable_capabilities.len())
        .collect()
}

#[test]
fn cliff_changes_counts_not_breakpoints() {
    let acl_pre = build_controller(true).expect("controller");
    let acl_post = build_controller(false).expect("controller");
    let pa = PrincipalId::new("wall-a").expect("valid id");
    let pb = PrincipalId::new("wall-b").expect("valid id");

    let report_pre =
        analyze_composed_stability(&acl_pre, &pa, "read", &pb, "read").expect("pre analysis");
    let report_post =
        analyze_composed_stability(&acl_post, &pa, "read", &pb, "read").expect("post analysis");

    // Pre: {temp_sign, audit} turn on at 1/2, {manage} at 3/4.
    assert_eq!(breakpoint_counts(&report_pre), vec![0, 2, 3]);
    // Post: temp_sign is gone; audit alone holds the 1/2 breakpoint.
    assert_eq!(breakpoint_counts(&report_post), vec![0, 1, 2]);
}

#[test]
fn additivity_is_inclusion_exclusion_in_both_slices() {
    let acl_pre = build_controller(true).expect("controller");
    let acl_post = build_controller(false).expect("controller");
    let pa = PrincipalId::new("wall-a").expect("valid id");
    let pb = PrincipalId::new("wall-b").expect("valid id");

    let d_pre =
        decompose_composed_stability(&acl_pre, &pa, "read", &pb, "read").expect("pre decomposition");
    assert_eq!(d_pre.retained_a, vec![0, 2, 2]);
    assert_eq!(d_pre.retained_b, vec![0, 0, 1]);
    assert_eq!(d_pre.shared, vec![0, 0, 0]);
    assert_eq!(d_pre.predicted, vec![0, 2, 3]);
    assert_eq!(d_pre.composed, vec![0, 2, 3]);
    assert!(d_pre.deviating.is_empty());

    let d_post = decompose_composed_stability(&acl_post, &pa, "read", &pb, "read")
        .expect("post decomposition");
    assert_eq!(d_post.retained_a, vec![0, 1, 1]);
    assert_eq!(d_post.retained_b, vec![0, 0, 1]);
    assert_eq!(d_post.shared, vec![0, 0, 0]);
    assert_eq!(d_post.predicted, vec![0, 1, 2]);
    assert_eq!(d_post.composed, vec![0, 1, 2]);
    assert!(d_post.deviating.is_empty());
}
~~~~

---

### E1 — `examples/wall_crossing_probe.rs` — REPLACE THE WHOLE FILE

~~~~rust
// Copyright (C) 2026 Industrial Algebra
// SPDX-License-Identifier: Apache-2.0

//! Wall-crossing composition probe (Roadmap #17).
//!
//! Runs `analyze_composed_stability` over a family of operadic compositions
//! and reports, for each, whether the composed phase diagram `P_C` is the
//! additive combination of the constituents' retained capabilities:
//!
//! > Is `P_C` determined by `P_A` and `P_B`?
//!
//! Under per-capability stability it is — by inclusion–exclusion,
//! `P_C = P_A′ + P_B′ − P_shared`, a theorem rather than a measurement. The
//! probe checks that identity case by case (the decomposition behind each
//! verdict is printed) instead of assuming it. Where `is_additive` fails,
//! the deviating trust levels (`non_additive_breakpoints`) name an
//! implementation defect; genuine emergence is a claim about an
//! interaction-aware law and is tested with
//! `AdditiveDecomposition::deviating_against`.
//!
//! Run:
//! ```text
//! cargo run --example wall_crossing_probe
//! ```

use schubert::stability::{analyze_composed_stability, decompose_composed_stability};
use schubert::{AccessController, Capability, CapabilityId, CapabilityKind, PrincipalId};

/// A composition case: two principals, a shared interface, and a label.
struct Case<'a> {
    label: &'a str,
    a_caps: &'a [(&'a str, &'a [usize])],
    b_caps: &'a [(&'a str, &'a [usize])],
    interface: &'a str,
}

fn main() -> schubert::Result<()> {
    // Capability ladder on Gr(2,4): distinct codimensions => distinct thresholds.
    let caps: [(String, Vec<usize>, CapabilityKind); 4] = [
        ("read".into(), vec![1], CapabilityKind::ReadLike),
        ("write".into(), vec![2], CapabilityKind::WriteLike),
        ("manage".into(), vec![2, 1], CapabilityKind::WriteLike),
        ("admin".into(), vec![2, 2], CapabilityKind::AdminLike),
    ];

    // A family of compositions: simple handoff, mixed grants, admin gluing.
    // Each case runs on a fresh controller so principals never collide.
    let cases = [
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
    ];

    println!("Wall-crossing composition probe — Roadmap #17 (Gr(2,4))");
    println!("{}", "=".repeat(64));

    let mut any_deviating = false;
    for (i, case) in cases.iter().enumerate() {
        // Gr(2,4) — the standard policy space; fresh per case.
        let mut acl = AccessController::new(2, 4)?;
        for (id, partition, kind) in &caps {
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
                granted_a.push(id);
            }
        }
        for id in granted_a {
            acl.grant(&pa, id)?;
        }
        let mut granted_b: Vec<&str> = vec![case.interface];
        for (id, _) in case.b_caps {
            if !granted_b.contains(id) {
                granted_b.push(id);
            }
        }
        for id in granted_b {
            acl.grant(&pb, id)?;
        }

        let report =
            analyze_composed_stability(&acl, &pa, case.interface, &pb, case.interface)?;
        let decomposition =
            decompose_composed_stability(&acl, &pa, case.interface, &pb, case.interface)?;

        let verdict = if report.is_additive {
            "ADDITIVE (P_C = P_A' + P_B' - P_shared)"
        } else {
            any_deviating = true;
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
    }

    println!("\n{}", "-".repeat(64));
    if any_deviating {
        println!("RESULT: non-additivity detected — under per-capability stability");
        println!("this is an implementation defect. Report the breakpoints above.");
    } else {
        println!("RESULT: all compositions additive — under per-capability stability");
        println!("this is inclusion–exclusion (a theorem), checked here from the");
        println!("constituents rather than assumed. Emergence would need an");
        println!("interaction-aware law; test one with deviating_against().");
    }

    Ok(())
}
~~~~

---

### E2 — `examples/heterogeneous_walls_probe.rs` — two anchors

**(a) Doc.** REPLACE:

~~~~rust
//! Heterogeneous walls probe — Thatch probe S4 (trust×time product).
//!
//! The first instrument that crosses a **time wall** (grant expiry, in
//! cryptographic space) with a **trust wall** (partition stability, in
//! controller space) in one composition harness. It extends the Roadmap #50
//! baseline ("all compositions additive — walls are per-capability") from the
//! pure-trust axis to the trust×time product.
//!
//! The seam under test: the expiring capability `temp_sign` shares partition
//! λ=[2] with the permanent capability `audit`. Under per-capability walls the
//! λ=[2] wall position in the composed diagram must survive `temp_sign`'s
//! death (`audit` holds it). If the breakpoint set changes beyond the
//! predictable capability-removal, that is heterogeneous emergence — a
//! *finding*, not a bug.
~~~~

WITH:

~~~~rust
//! Heterogeneous walls probe — S4 (trust×time product).
//!
//! Crosses a **time wall** (grant expiry, in cryptographic space) with a
//! **trust wall** (partition stability, in controller space) in one
//! composition harness. The verdict rests on threshold semantics and a
//! prediction built from the constituents (inclusion–exclusion), not on the
//! engine comparing itself with itself.
//!
//! The seam under test: the expiring capability `temp_sign` shares partition
//! λ=[2] (threshold 1/2) with the permanent capability `audit`. When
//! `temp_sign` dies, the composed breakpoint at 1/2 must survive (`audit`
//! holds it) and only the stable count there may drop. A moved breakpoint or
//! a failed prediction is an implementation defect — report it.
~~~~

**(b) Verdict blocks.** At the end of `main` there are two consecutive
`if pre_bps == post_bps { … } else { … }` blocks separated by one blank
line (the second prints the `RESULT:` lines). REPLACE both blocks and the
blank line between them — from the first `    if pre_bps == post_bps {`
through the closing `    }` of the second — WITH:

~~~~rust
    if pre_bps == post_bps {
        println!("WALLS SUPERPOSE — the λ=[2] wall survives temp_sign's death via");
        println!("audit; the composed breakpoint set is unchanged across the time cliff.");
    } else {
        println!("BREAKPOINTS MOVED across the time cliff — report both sets.");
        println!("  pre-cliff  breakpoints: {:?}", pre_bps);
        println!("  post-cliff breakpoints: {:?}", post_bps);
    }

    // The verdict needs both halves: the prediction built from the
    // constituents must hold, and the wall positions must superpose.
    let additive = report_pre.is_additive && report_post.is_additive;
    if !additive {
        println!("\nRESULT: NON-ADDITIVE — a composed diagram deviates from the");
        println!("prediction built from its constituents. Under per-capability stability");
        println!("that is an implementation defect; report the breakpoints above.");
    } else if pre_bps == post_bps {
        println!("\nRESULT: trust×time product is additive — the composed λ=[2] wall");
        println!("(threshold 1/2) is unchanged by temp_sign's death; it is held by audit,");
        println!("not by the expiring grant, and only the stable count there drops.");
        println!("Checked by inclusion–exclusion from the constituents.");
    } else {
        println!("\nRESULT: additive, but the breakpoint set moved across the cliff —");
        println!("report both sets above; that is the finding.");
    }
~~~~

---

### D1 — `book/src/api/stability.md` — REPLACE THE WHOLE FILE

~~~~markdown
# Stability Analysis

Wall-crossing analysis of capability stability under trust degradation.

## Threshold semantics

A capability indexed by the partition λ on `Gr(k, n)` has codimension `|λ|`
and turns on at the **codimension fraction**:

```text
threshold(λ) = |λ| / (k · (n − k))
```

It is stable at trust `t` iff `t > 0` and `t ≥ threshold(λ)` — stable *from*
its threshold upward, the wall itself included. The identity class is stable
at every positive trust, the point class exactly at full trust, and nothing
at exactly zero trust.

On `Gr(2,4)`:

| λ | codimension | threshold |
|---|---|---|
| `(1)` | 1 | 0.25 |
| `(2)`, `(1,1)` | 2 | 0.5 |
| `(2,1)` | 3 | 0.75 |
| `(2,2)` | 4 | 1.0 |

## stability_threshold / is_stable_at

```rust
use schubert::stability::{is_stable_at, stability_threshold, TrustLevel};

let sign = stability_threshold((2, 4), &[1, 1])?; // 0.5
assert!(is_stable_at(TrustLevel::new(0.5), sign)); // inclusive at the wall
assert!(!is_stable_at(TrustLevel::new(0.49), sign));
```

`stability_threshold` validates its inputs: `InvalidGrassmannian` unless
`k ≥ 1`, `n ≥ 2`, `k < n`; `InvalidPartition` unless the partition has at
most `k` parts, each at most `n − k`, weakly decreasing.

## analyze_stability

```rust
use schubert::analyze_stability;

let report = analyze_stability(&acl, &principal)?;
```

```rust
pub struct StabilityReport {
    pub principal: PrincipalId,
    /// Ascending by trust. Each entry is in force from its trust level up
    /// to the next; the opening entry at 0.0 is the limit just above zero
    /// (nothing is stable at exactly zero).
    pub phase_diagram: Vec<StabilityBreakpoint>,
    /// The raw amari engine walls, at codim/dim — a different unit.
    pub walls: Vec<Wall>,
    pub total_capabilities: usize,
}

pub struct StabilityBreakpoint {
    pub trust_level: TrustLevel,
    /// Capabilities whose threshold is met here, in grant order.
    pub stable_capabilities: Vec<String>,
    /// The rest.
    pub unstable_capabilities: Vec<String>,
}
```

## stable_capabilities_at

```rust
let stable = stable_capabilities_at(&acl, &principal, TrustLevel::new(0.5))?;
```

Returns the ids of the principal's capabilities whose threshold is met, in
grant order — empty at exactly `TrustLevel::NONE`.

## Batch (parallel feature)

`AccessController::stability_batch(&[principal_ids])` returns the same
reports as `analyze_stability`, computed in parallel.

## Composed stability and additivity (Roadmap #17)

For an operadic composition `C = A ∘_S B` (see
[composition](./composition.md)) with retained views `A′ = A \ {output}` and
`B′ = B \ {input}`, stability is per-capability, so the composed diagram is
fixed by inclusion–exclusion:

```text
P_C(t) = P_A′(t) + P_B′(t) − P_shared(t),   shared = A′ ∩ B′
```

That is a **theorem**, not a measurement. `analyze_composed_stability`
checks it and reports `is_additive`; `decompose_composed_stability` returns
the per-trust-level arithmetic:

```rust
use schubert::stability::{analyze_composed_stability, decompose_composed_stability};

let report = analyze_composed_stability(&acl, &alice, "handoff", &bob, "handoff")?;
let d = decompose_composed_stability(&acl, &alice, "handoff", &bob, "handoff")?;

assert!(report.is_additive);          // checked from the constituents, not assumed
assert_eq!(d.predicted, d.composed);  // inclusion–exclusion holds

// Test a rival law against the measured composed diagram:
let naive: Vec<usize> = d.retained_a.iter().zip(&d.retained_b).map(|(a, b)| a + b).collect();
let deviations = d.deviating_against(&naive)?; // where that law fails
```

A `false` `is_additive` is an implementation defect to report. Emergence is a
claim about an interaction-aware law — the remaining #17 work — and
`deviating_against` is how such a law is tested.
~~~~

---

### D2 — `book/src/concepts/trust.md` — two anchors

REPLACE:

~~~~rust
// report.phase_diagram — breakpoints where stability changes
// report.walls — individual stability walls per capability
// report.most_sensitive — which capability degrades first
~~~~

WITH:

~~~~rust
// report.phase_diagram — breakpoints where stability changes (ascending trust)
// stable_capabilities_at(&acl, &principal, trust)? — the ids still stable at `trust`
// report.walls — the raw amari engine walls (a different unit: codim/dim)
~~~~

REPLACE:

~~~~markdown
A **phase diagram** shows how many configurations are available at each trust level.
As trust drops, capabilities cross stability walls — higher-codimension (AdminLike)
capabilities cross first.
~~~~

WITH:

~~~~markdown
A **phase diagram** shows how many capabilities are stable at each trust level.
A capability is stable at any positive trust from its threshold
`|λ| / (k · (n − k))` upward, so as trust drops, higher-codimension
capabilities become unstable first.
~~~~

---

### D3 — `docs/ROADMAP.md` — #17, first paragraph

REPLACE:

~~~~markdown
**v0.5.0 instrumentation:** `analyze_composed_stability` (probe; landed) + the
`wall_crossing_probe` example (sweep). Measured baseline under the current
engine: **additive** — walls are per-capability, and overlapping retained
capabilities are deduplicated in the baseline (union semantics). An
interaction-aware engine is what would produce genuine non-additivity.
~~~~

WITH:

~~~~markdown
**v0.5.0 instrumentation:** `analyze_composed_stability` (probe; landed) + the
`wall_crossing_probe` example (sweep).

**v0.6.0 instrument repair.** The v0.5.0 "measured baseline: additive"
carried no information — three stacked defects, each fixed and
regression-pinned (`tests/stability_instrument_regression.rs`): the
additivity test compared the engine's count on the composed namespace with
the same count on the same namespace; the phase-window condition kept every
positive-dimension class stable at every positive trust (one plateau); and
breakpoint labels were a prefix of the grant list rather than the stable
set. Under threshold semantics (stable at positive trust from `|λ| / (k·(n−k))`
upward) the
phase diagram is a real staircase, and additivity is a **theorem** —
per-capability stability makes `P_C = P_A′ + P_B′ − P_shared`
inclusion–exclusion, which `AdditiveDecomposition` checks from the
constituents and exposes through `deviating_against(law)` for testing rival
laws. Genuine non-additivity requires an interaction-aware engine; that is
the remaining #17 work.
~~~~

---

### D4 — `CHANGELOG.md` — new section

INSERT directly after the line `# Changelog` (and its blank line), before
`## [0.5.0] — 2026-08-20`:

~~~~markdown
## [0.6.0] — Unreleased

### Fixed

- **#17 instrument repair** — the wall-crossing instrument could not measure
  what it claimed. Three stacked defects, each now regression-pinned in
  `tests/stability_instrument_regression.rs`:
  - **The additivity verdict was a self-comparison.**
    `analyze_composed_stability` predicted with the stable count of the
    *composed* namespace, so `is_additive` was `true` by construction and
    `non_additive_breakpoints` could never populate. The prediction is now
    built from the constituents — `P_A′ + P_B′ − P_shared` — and checked
    against the composed diagram.
  - **Phase diagrams were flat in trust.** The phase-window condition kept
    every positive-dimension class stable at every positive trust. Counts now
    follow **threshold semantics**: a capability is stable at positive trust
    from `|λ| / (k·(n−k))` upward (inclusive).
  - **Stability labels followed grant order.** `StabilityBreakpoint` labels
    and `stable_capabilities_at` returned the first *N* granted capabilities,
    where *N* was the stable count — also in
    `AccessController::stability_batch`, which carried its own copy. They now
    report the capabilities whose threshold is met.
- **Stability reports counted a capability once per grant.**
  `AccessController::grant` accepts the same capability twice; reports now
  count a capability once, and the retained view of a composition drops
  every copy of the consumed interface capability (`Namespace::revoke`
  removes only one).
- **Stability analysis panicked on an out-of-box class.** Registration
  accepts a class such as `[2, 2, 1]` on `Gr(2,4)` (more than `k` parts);
  stability analysis then underflowed inside the engine. Every analysis
  path — single, composed, batch — now returns `InvalidPartition`. The
  registry itself still accepts such a class — a separate fix.

### Changed

- Phase diagrams that were a single plateau are now staircases, and the
  opening entry sits at trust `0.0` (the limit just above zero). The point
  class is stable exactly at full trust; nothing is stable at exactly zero
  trust. `StabilityReport.walls` remains the raw amari engine view (walls at
  `codim/dim`), a different unit from the diagram's thresholds.

### Added

- `stability_threshold(grassmannian, partition)` and
  `is_stable_at(trust, threshold)` — the threshold semantics as public, pure
  functions.
- `decompose_composed_stability` → `AdditiveDecomposition`: the
  per-trust-level arithmetic behind `is_additive`, with
  `deviating_against(law)` to test any candidate stability law against the
  measured composed diagram (new `SchubertError::InvalidStabilityLaw` for a
  mis-shaped law or measured vector). `SchubertError` is not `#[non_exhaustive]` and gains a
  variant: a downstream exhaustive `match` needs the new arm — the compiler
  points at it, by design.
~~~~

> `[CORRECTED 2026-12-11 — PR #61 review round 8]` The flat-diagram sentence
> quoted above is kept only as planned; see the note on the
> `defect_flat_diagram_phase_diagram_is_trust_dependent` doc comment. The
> shipped CHANGELOG says the phase-window condition enforced no
> per-capability threshold and gave one plateau on ordinary inputs.

---

## Tests (write first; every assertion enumerated above)

TDD: write the failing tests before the implementation. The complete list,
by file:

- `tests/stability_instrument_regression.rs` (21): `threshold_is_the_codimension_fraction`,
  `threshold_rejects_invalid_input`,
  `stability_is_inclusive_at_the_threshold_and_absent_at_zero_trust`,
  `defect_positional_labels_stable_capabilities_at_is_truthful`,
  `defect_positional_labels_report_labels_follow_the_class`,
  `defect_flat_diagram_phase_diagram_is_trust_dependent`,
  `equal_codimensions_share_one_breakpoint`, `full_trust_stabilizes_every_capability`,
  `walls_field_is_the_raw_engine_view`, `identity_class_opens_the_diagram`,
  `out_of_box_partition_errors_instead_of_panicking`,
  `composed_analysis_rejects_an_out_of_box_interface_class`,
  `composition_analysis_reports_lookup_errors_before_validation`,
  `duplicate_grants_are_counted_once_in_the_report`,
  `defect_self_comparison_prediction_is_inclusion_exclusion`,
  `additivity_detector_fires_on_a_false_law`,
  `additivity_detector_rejects_a_mis_shaped_law`,
  `additivity_comparison_is_independent_of_the_measurement`,
  `additivity_disjoint_retained_sets_have_no_overlap_term`,
  `duplicate_grants_do_not_break_the_set_law`,
  `duplicate_interface_grant_leaves_no_retained_copy`.
- `tests/stability_batch_parity.rs` (3, feature `parallel`):
  `batch_report_matches_the_sequential_report`, `batch_labels_are_truthful`,
  `batch_rejects_an_out_of_box_partition`.
- `tests/heterogeneous_walls_regression.rs` (feature `crypto`): +2 —
  `cliff_changes_counts_not_breakpoints`,
  `additivity_is_inclusion_exclusion_in_both_slices`; the six existing
  tests keep their names and assertions (one gains an extra assert).
- `src/stability.rs` unit (5): `threshold_is_the_codimension_fraction`,
  `stability_is_inclusive_at_the_threshold_and_absent_at_zero_trust`,
  `diagram_opens_at_zero_and_labels_follow_the_class`,
  `grid_is_the_union_of_every_side`,
  `assembler_reports_an_independently_wrong_measurement`; the four existing
  unit tests are untouched.
- Doc tests (3 new): `stability_threshold`, `is_stable_at`,
  `AdditiveDecomposition::deviating_against`; `stable_capabilities_at`'s
  doc test is replaced by the one in R8.

No existing assertion is deleted or weakened.

## Constraints

- No new dependencies. `thatch` is **not** a dependency of this PR.
- Do not touch the `amari` crates: `compute_walls` / `is_stable` keep their
  behaviour; Schubert counts on its own side.
- License header (`// SPDX-License-Identifier: Apache-2.0`) stays first in
  every `.rs` file (after the copyright line).
- No `unwrap`/`expect`/`panic!` outside `#[cfg(test)]` modules and tests.
- No `_ =>` wildcard arms; no `String` errors.
- Additive-only API except for the behaviour fixes named in *Mission*: no
  existing public item is removed or renamed; no field is added to
  `ComposedStabilityReport`.
- **Run NO git commands.**

## Completion (run all; pipe through the filters; all must be green / zero)

```bash
cargo fmt --all && cargo fmt --all --check && echo FMT-OK
cargo test 2>&1 | grep -E 'test result|FAILED|error(\[|:)' | tail -25
cargo test --features parallel 2>&1 | grep -E 'test result|FAILED|error(\[|:)' | tail -12
cargo test --features crypto 2>&1 | grep -E 'test result|FAILED|error(\[|:)' | tail -12
cargo test --all-features 2>&1 | grep -E 'test result|FAILED|error(\[|:)' | tail -20
cargo clippy --all-targets -- -D warnings 2>&1 | tail -5
cargo clippy --all-targets --all-features -- -D warnings 2>&1 | tail -5
RUSTDOCFLAGS="-D warnings" cargo doc --all-features --no-deps 2>&1 | tail -5
cargo run -q --example wall_crossing_probe 2>&1 | tail -12
cargo run -q --example heterogeneous_walls_probe --features crypto 2>&1 | tail -6
```

Expected totals (`passed` summed over every `test result` line): default
**128** (99 + 21 + 5 unit + 3 doc), `--all-features` **272** (238 + 21 + 5
+ 3 + 3 batch + 2 S4). Both clippy runs print no `error`/`warning`; the doc
run prints none. Report the actual numbers — a mismatch is a finding, not
something to fix by editing a test.

## Out of scope

- Any Thatch dependency or interaction term (the next PR).
- Changing `amari_enumerative` (`is_stable`, `compute_walls`, the phase
  window) — an upstream inconsistency to file separately.
- Arithmetic overflow inside `composition::compose` for absurd Grassmannians:
  on `Gr(1, usize::MAX)` two individually valid classes overflow amari's
  `lambda.size() + mu.size()` — a pre-existing panic in the public
  `compose`, independent of this repair. The guard belongs in
  `compose`/amari as its own unit.
- The controller root causes: `AccessController::grant` does not reject a
  duplicate grant (`SchubertError::CapabilityAlreadyGranted` exists and is
  never raised), `revoke` removes a single entry, and `register_capability`
  delegates to amari's permissive validation. This PR makes the instrument
  robust to all three; fixing them is its own unit.
- `TrustLevel`'s `[0, 1]` clamp, `FULL`/`NONE`, serde shapes of existing
  types, the "Trust Sensitivity by Kind" section of `trust.md`.
- `README.md` release-notes text for v0.5.0 (historical; the CHANGELOG
  entry above carries the correction).

> `[SCOPE ADDITION 2026-12-11 — operator decision, PR #61 review round 9]`
> One further pre-existing `compose` defect is fixed **in this PR**, unlike
> the overflow above. `compose` passed each interface's position in its
> principal's grant list where amari's `composition_multiplicity` indexes the
> lists of *marked* outputs and inputs — one entry each — so `multiplicity`
> read 0 whenever an interface was not its principal's first grant. This
> repair adds `composition_multiplicity` to two public types, which is why
> it ships with that one-line fix and a regression test
> (`multiplicity_does_not_depend_on_grant_order`) rather than publishing a
> known-wrong value. Everything else in this list stands.
