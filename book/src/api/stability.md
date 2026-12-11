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
`k ≥ 1`, `n ≥ 2`, `k < n` and `k · (n − k)` is at most 2^53 (past that the
quotient is not representable as an `f64`); `InvalidPartition` unless the
partition has at most `k` parts, each at most `n − k`, weakly decreasing.
The analysis functions return the same `InvalidPartition` for a held class
that does not fit — `analyze_composed_stability` and
`decompose_composed_stability` validate both principals before composing.

`TrustLevel`'s tuple field is public: a raw value outside `[0, 1]` is
compared as-is by `is_stable_at` — above `FULL` every positive-dimension
class is stable, and a NaN or negative trust stabilizes nothing.

## analyze_stability

```rust
use schubert::analyze_stability;

let report = analyze_stability(&acl, &principal)?;
```

```rust
pub struct StabilityReport {
    pub principal: PrincipalId,
    /// Ascending by trust. Each entry is in force from its trust level up
    /// to the next, and `unstable_capabilities` is the complement of
    /// `stable_capabilities`. The opening entry at 0.0 is the limit just
    /// above zero (nothing is stable at exactly zero). With no positive
    /// threshold — empty, or identity-only — it is the only entry.
    pub phase_diagram: Vec<StabilityBreakpoint>,
    /// The raw amari engine walls, at each class's ratio
    /// codim(λ) / dim(λ) — a different unit from the thresholds above.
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
reports as `analyze_stability`, computed in parallel — one
`Result<StabilityReport>` per id.

## Composed stability and additivity (Roadmap #17)

For an operadic composition `C = A ∘_S B` (see
[composition](./composition.md)) with retained views `A′ = A \ {output}` and
`B′ = B \ {input}`, stability is per-capability, so the composed diagram is
fixed by inclusion–exclusion:

```text
P_C(t) = P_A′(t) + P_B′(t) − P_shared(t),   shared = A′ ∩ B′
```

That is a **theorem**, not a measurement. `analyze_composed_stability`
checks it — against the diagram it returns, sampled on the decomposition's
grid — and reports `is_additive`; `decompose_composed_stability` returns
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
