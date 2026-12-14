# Stability Analysis

Wall-crossing analysis of capability stability under trust degradation.

## Strata interactions

With the optional `thatch` feature, call `schubert::stability::analyze_composed_stability_with_interaction` with the same controller, principals, and interface IDs as `analyze_composed_stability`. Its `base` report and additive decomposition are unchanged. The extended trust grid also samples each incomparable retained pair’s join threshold. From joint activation until that threshold (exclusive), subtract one per unresolved pair from the additive count, stopping at zero.

For example, `[2]` and `[1,1]` on `Gr(2,4)` both activate at `0.5`. Their join `[2,1]` activates at `0.75`: the join-stratum model predicts one stable capability at `0.5` where the per-capability engine measures two. This is a predicted interaction deficit, not measured non-additivity. At `0.75` both counts are two. `non_additive_breakpoints` lists the sampled levels with a deficit. Separately, `budget_interferences` lists meeting pairs whose combined codimension exceeds the variety dimension; these records alone do not change counts. Both pair lists follow A’s grant order, then B’s, and omit self-pairs.

## Threshold semantics

A capability indexed by the partition λ on `Gr(k, n)` has codimension `|λ|`
and turns on at the **codimension fraction**:

```text
threshold(λ) = |λ| / (k · (n − k))
```

It is stable at trust `t` iff `t > 0` and `t ≥ threshold(λ)` — stable *from*
its threshold upward, the wall itself included. Every threshold lies in the
unit interval: the identity class is stable at every positive trust, the point
class from full trust upward, and nothing at exactly zero trust.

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
`k ≥ 1`, `n ≥ 2`, `k < n` and `k · (n − k)` fits in a `usize` and is at most
2^53; `InvalidPartition` unless the partition has at most `k` parts, each at
most `n − k`, weakly decreasing. The 2^53 bound is conservative — it
guarantees both operands of the division are exact `f64` integers, so the
quotient is correctly rounded; past it the casts alone could round a
non-point class up to the point class's `1.0`. A dimension whose quotient is
still exact (2^54 with codimension 2^53) is refused too, and on a 32-bit
target the `usize` bound is the tighter one.

Every analysis function returns those errors for a held class: the
`InvalidPartition` above for one that does not fit, and `InvalidGrassmannian`
on such a Grassmannian. `analyze_composed_stability` and
`decompose_composed_stability` validate both principals before composing.

`TrustLevel`'s tuple field is public: a raw value outside `[0, 1]` is
compared literally by `is_stable_at`, on both sides — above `FULL` every
positive-dimension class is stable, and a NaN or negative trust stabilizes
nothing. `TrustLevel::new` clamps finite values and passes NaN through.

## analyze_stability

```rust
use schubert::analyze_stability;

let report = analyze_stability(&acl, &principal)?;
```

```rust
pub struct StabilityReport {
    pub principal: PrincipalId,
    /// One opening entry at 0.0 plus one per distinct positive threshold,
    /// ascending by trust. Each entry is in force from its trust level up
    /// to the next, and `unstable_capabilities` is the complement of
    /// `stable_capabilities`. The opening entry is the limit just above
    /// zero (nothing is stable at exactly zero); with no positive threshold
    /// — empty, or identity-only — it is the only entry.
    pub phase_diagram: Vec<StabilityBreakpoint>,
    /// The raw amari engine walls: one per distinct capability (by id, not
    /// by class) of nonzero class dimension — none for the point class — in
    /// ascending order of trust level (ties unspecified), at the ratio
    /// codim(λ) / dim(λ) of the class's own dimension, a different unit
    /// from the thresholds above.
    pub walls: Vec<Wall>,
    pub total_capabilities: usize,
}

pub struct StabilityBreakpoint {
    pub trust_level: TrustLevel,
    /// Capabilities whose threshold is met here, in grant order (on a
    /// composed diagram, A's retained capabilities precede B's, each side
    /// in its own grant order).
    pub stable_capabilities: Vec<String>,
    /// The rest, in the same order.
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
reports as `analyze_stability`, computed in parallel — one
`Result<StabilityReport>` per id, in input order, errors included.

## Composed stability and additivity (Roadmap #17)

For an operadic composition `C = A ∘_S B` (see
[composition](./composition.md)) with retained views `A′ = A \ {output}` and
`B′ = B \ {input}`, stability is per-capability, so the composed diagram is
fixed by inclusion–exclusion:

```text
P_C(t) = P_A′(t) + P_B′(t) − P_shared(t),   shared = A′ ∩ B′
```

That is a **theorem**, not a measurement. `analyze_composed_stability`
checks it — against the diagram it returns, at every trust level of the
decomposition: the grid plus each of that diagram's entries — and reports
`is_additive`; `decompose_composed_stability` returns the per-trust-level
arithmetic:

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
