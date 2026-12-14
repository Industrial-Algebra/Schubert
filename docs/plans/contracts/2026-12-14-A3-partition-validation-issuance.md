# Contract: A3 — Partition Validation at Issuance

**Date:** 2026-12-14
**Branch:** `feature/A3-partition-validation-issuance` (off `develop` @ `c3e7f93`)
**Sprint item:** Workstream A, item A3 (`docs/plans/2026-09-14-v0.6.0-sprint-plan.md`)

## Goal

Close the three-widths landmine in `src/crypto.rs`: `GrantCapability.partition` is `Vec<usize>`, while both `grant_signing_message` and `GrantToken::to_bytes` cast `partition.len() as u8` and `part as u8`. Today, passing `vec![300]` silently signs `[44]` while keeping `[300]` in memory, and non-monotonic partitions like `[1, 2]` are accepted.

Validate every partition **before signing** in `issue_grant_with_options` (which backs `issue_grant`, `issue_grant_with_expiry`, and `issue_grant_with_options`), and validate partitions in `GrantVerifier::verify` / `verify_at` and `GrantToken::from_bytes` so `verify`, `may`, and wire serialization always agree.

## Specification

1. **Error variant** (`src/error.rs`, disclosed in `CHANGELOG.md`):
   - `SchubertError::InvalidGrantPartition { partition: Vec<usize>, reason: String }` with `#[error("invalid grant partition {partition:?}: {reason}")]`.
2. **Validation helper** (`validate_grant_partition(partition: &[usize]) -> Result<()>` in `src/crypto.rs`):
   - Length fits `u8`: `partition.len() <= u8::MAX as usize` (max 255 parts).
   - Every component fits `u8`: `part <= u8::MAX as usize` (each part `<= 255`).
   - Weakly decreasing (monotonic): `partition.windows(2).all(|w| w[0] >= w[1])`.
   - Empty partition `[]` and trailing zeros (e.g. `[2, 0]`) remain valid (weakly decreasing and within `u8`).
3. **Wire-format safety**:
   - In `issue_grant_with_options`: call `validate_grant_partition(partition)` for every capability before sorting/signing.
   - In `GrantVerifier::verify_at` (which `verify` delegates to): validate every `cap.partition` in `grant.capabilities` before signature verification (returning `InvalidGrantPartition` on malformed in-memory tokens so a hand-mutated token with `[300]` cannot verify against a `[44]` signature).
   - In `GrantToken::from_bytes`: validate every decoded `cap.partition` (monotonicity) so non-monotonic wire bytes are rejected on decode.
   - In `grant_signing_message` and `GrantToken::to_bytes`: use `u8::try_from` (or validated values) — no silent truncation; if `to_bytes` is called on a hand-constructed invalid `GrantToken`, keep `to_bytes` signature unchanged (`Vec<u8>`) or document that `to_bytes` assumes validated partitions (do NOT break `to_bytes(&self) -> Vec<u8>` signature).
4. **Tests** (in `src/crypto.rs` / `tests/`):
   - `[300]` rejected by `issue_grant`, `issue_grant_with_expiry`, `issue_grant_with_options` with `Err(SchubertError::InvalidGrantPartition { .. })`.
   - `[256]` rejected; `[255]` accepted.
   - Length 256 (`vec![1; 256]`) rejected; length 255 (`vec![1; 255]`) accepted.
   - Non-monotonic `[1, 2]` and `[2, 1, 2]` rejected; `[2, 1]`, `[2, 2]`, `[2, 0]`, `[]` accepted.
   - Forgery/truncation resistance: issue valid `[44]` token, mutate in-memory `token.capabilities[0].partition = vec![300]` → `verify()` rejects with `InvalidGrantPartition` (never accepts `[300]` against `[44]` signature!).
   - `GrantToken::from_bytes` rejects hand-crafted wire bytes containing a non-monotonic partition `[1, 2]`.
   - `may` / `verify` / `to_bytes` / `from_bytes` round-trip agreement on valid boundary partitions (`[255]`, `vec![1; 255]`, `[]`).
5. **Docs**:
   - Update rustdoc on `issue_grant`, `issue_grant_with_expiry`, `issue_grant_with_options`, `GrantVerifier::verify`, `GrantVerifier::verify_at`, `GrantToken::from_bytes`.
   - Update `CHANGELOG.md` under `[Unreleased]` (noting the new `SchubertError::InvalidGrantPartition` variant).

## Gates
- `cargo fmt --all --check`
- `cargo clippy --all-targets -- -D warnings`, `--features crypto`, `--all-features`
- `cargo test --locked`, `--features crypto`, `--all-features`
- `RUSTDOCFLAGS="-D warnings" cargo doc --all-features --no-deps`
- `mdbook build`
