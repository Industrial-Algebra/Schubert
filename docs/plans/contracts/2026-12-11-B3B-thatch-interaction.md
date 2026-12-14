# Contract: B3-B — Thatch Strata Interaction Term (`feature = "thatch"`)

**Date:** 2026-12-11
**Branch:** `feature/17-thatch-interaction` (off `develop` @ `e464068`)
**Upstream dep:** `thatch = "0.1"` (crates.io, zero deps, Apache-2.0)

## Goal

Add an additive-only `thatch` feature to `schubert` that equips compositional stability analysis with two geometric interaction signals from `thatch`:

1. **Join-stratum interaction law (S0 / closure poset):** predicts an interaction deficit relative to the additive engine when two retained capabilities from `A'` and `B'` have incomparable Schubert partitions whose meet `Ω_λ ∩ Ω_μ = Ω_{λ∨μ}` lies strictly deeper in the closure poset (`|λ ∨ μ| / (k·m) > max(thr(λ), thr(μ))`).
2. **LR-budget interference metadata (S2 / Ω dictionary):** reports retained pairs `(a ∈ A', b ∈ B')` whose varieties meet (`omega_pair == Positive`) yet whose cohomological product overdraws the Littlewood–Richardson budget (`omega_composition == StructuralZero`, `|λ| + |μ| > k·m`).

Default-feature behavior of `analyze_composed_stability` and `decompose_composed_stability` is **unchanged**.

## API Surface (`#[cfg(feature = "thatch")]`)

Module `src/stability_interaction.rs`, re-exported from `schubert::stability`:

- `pub struct JoinInteraction`
  - `pub cap_a: String`
  - `pub cap_b: String`
  - `pub partition_a: Vec<usize>`
  - `pub partition_b: Vec<usize>`
  - `pub join_partition: Vec<usize>`
  - `pub activation_threshold: TrustLevel` — `max(thr(λ), thr(μ))`
  - `pub join_threshold: TrustLevel` — `|λ ∨ μ| / (k · (n - k))`
- `pub struct BudgetInterference`
  - `pub cap_a: String`
  - `pub cap_b: String`
  - `pub partition_a: Vec<usize>`
  - `pub partition_b: Vec<usize>`
  - `pub combined_codimension: usize` — `|λ| + |μ|`
  - `pub variety_dimension: usize` — `k · (n - k)`
- `pub struct StrataInteractionReport`
  - `pub base: ComposedStabilityReport`
  - `pub decomposition: AdditiveDecomposition`
  - `pub trust_levels: Vec<TrustLevel>` — sorted, deduplicated union of `decomposition.trust_levels` and all `join_threshold` values
  - `pub additive_counts: Vec<usize>` — additive count in force at each level of `trust_levels`
  - `pub unresolved_interactions: Vec<usize>` — count of `JoinInteraction`s with `is_stable_at(t, activation_threshold) && !is_stable_at(t, join_threshold)`
  - `pub interaction_adjusted: Vec<usize>` — `additive_counts[i].saturating_sub(unresolved_interactions[i])`
  - `pub non_additive_breakpoints: Vec<TrustLevel>` — levels `t` in `trust_levels` where `interaction_adjusted[i] != additive_counts[i]`
  - `pub has_non_additive_interaction: bool` — `!non_additive_breakpoints.is_empty()`
  - `pub join_interactions: Vec<JoinInteraction>` — ordered by `(A' grant order, B' grant order)`
  - `pub budget_interferences: Vec<BudgetInterference>` — ordered by `(A' grant order, B' grant order)`
- `pub fn analyze_composed_stability_with_interaction(controller: &AccessController, principal_a: &PrincipalId, a_output: &str, principal_b: &PrincipalId, b_input: &str) -> Result<StrataInteractionReport>`

## Exact Semantics

- Grassmannian: `thatch::Grassmannian::new(k, n - k)` (where `m = n - k` is slack).
- Retained capabilities: `A'` = A's grants excluding `a_output` (in A's grant order); `B'` = B's grants excluding `b_input` (in B's grant order).
- Pairs `(a, b) ∈ A' × B'` with `a.id == b.id` (shared capabilities) are skipped — a capability does not interact with itself.
- Join partition `λ ∨ μ`: componentwise `max`, trailing zeros stripped; verified by an `O(k)` in-box check (`join.fits_in(k, width)`, with `width = n - k`), without constructing the closure poset.
- `JoinInteraction` is recorded iff `thatch::pairing(&λ, &μ) == Pairing::Incomparable` and `thatch::omega_pair(&gr, &λ, &μ)? == OmegaValue::Positive`.
- `BudgetInterference` is recorded iff `thatch::omega_pair(&gr, &λ, &μ)? == OmegaValue::Positive` and `thatch::omega_composition(&gr, &λ, &μ)? == OmegaValue::StructuralZero`.
- Exhaustive `match` on `Pairing` and `OmegaValue` (no `_ =>` wildcards).
- No `unwrap()` / `expect()` / `todo!` in library code.

## Acceptance Criteria

1. `Gr(2,4)` with `A` holding `[hand:[1], row:[2]]` and `B` holding `[hand:[1], col:[1,1]]` produces 1 `JoinInteraction` (`join_partition = [2, 1]`, `activation_threshold = 0.5`, `join_threshold = 0.75`), `has_non_additive_interaction == true`, `non_additive_breakpoints == [0.5]`, `additive_counts` vs `interaction_adjusted` diverging at `0.5` (`2` vs `1`) and converging at `0.75` (`2` vs `2`). The breakpoint `[0.5]` is a model prediction: the join-stratum model predicts 1 where the per-capability engine measures 2; the engine remains additive.
2. Comparable pairs (`SameStratum`, `Stricter`, `Looser`) produce 0 `JoinInteraction`s and `has_non_additive_interaction == false`.
3. `Gr(2,4)` with `A` holding `[hand:[1], deep_a:[2,1]]` and `B` holding `[hand:[1], deep_b:[2,1]]` produces 0 `JoinInteraction`s and 1 `BudgetInterference` (`combined_codimension = 6`, `variety_dimension = 4`).
4. Gates: `cargo fmt --all --check`, both `clippy --all-targets -D warnings` configs, `RUSTDOCFLAGS="-D warnings" cargo doc --all-features --no-deps`, `mdbook build`, and tests across default, `--features thatch`, and `--all-features`.
