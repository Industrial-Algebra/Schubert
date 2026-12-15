# Contract: A1 — `VerifiedGrant` Proof Type

**Date:** 2026-12-14
**Branch:** `feature/A1-verified-grant` (off `develop` @ `11ab327`)
**Sprint item:** Workstream A, item A1 (`docs/plans/2026-09-14-v0.6.0-sprint-plan.md`)

## Goal

Eliminate the "calling `may` without `verify`" bug class at compile time by introducing `VerifiedGrant` — an opaque proof-carrying wrapper that can only be constructed by `GrantVerifier::verify` or `GrantVerifier::verify_at`, and exposing `VerifiedGrant::may(&self, cap_partition: &[usize]) -> bool`.

## Specification

1. **`VerifiedGrant` type** (`src/crypto.rs`, re-exported from `schubert::crypto::VerifiedGrant`):
   - `#[derive(Debug, Clone, PartialEq, Eq)]`
   - `pub struct VerifiedGrant { token: GrantToken }` — private `token` field so external callers cannot construct or mutate a `VerifiedGrant` without verification.
   - Read-only accessors:
     - `pub fn may(&self, cap_partition: &[usize]) -> bool` — geometric containment (`partitions_le(cap_partition, &cap.partition)`).
     - `pub fn principal(&self) -> &PrincipalId`
     - `pub fn capabilities(&self) -> &[GrantCapability]`
     - `pub fn nonce(&self) -> &[u8; 16]`
     - `pub fn expires_at(&self) -> Option<u64>`
     - `pub fn issuer_key(&self) -> &[u8]`
     - `pub fn token(&self) -> &GrantToken`
     - `pub fn into_token(self) -> GrantToken`
2. **`GrantVerifier` methods**:
   - `pub fn verify(&self, grant: &GrantToken) -> Result<VerifiedGrant>`
   - `pub fn verify_at(&self, grant: &GrantToken, now_unix: u64) -> Result<VerifiedGrant>`
   - `#[deprecated(since = "0.6.0", note = "verify the grant first and call VerifiedGrant::may instead")]`
     `pub fn may(&self, grant: &GrantToken, cap_partition: &[usize]) -> bool` — kept for back-compat; internal tests/examples/modules updated to use `VerifiedGrant::may` (except a dedicated deprecation-compat test with `#[allow(deprecated)]`).
3. **Compile-fail doc test**:
   - A `compile_fail` doc test on `VerifiedGrant` demonstrating that an unverified `GrantToken` cannot be passed where `&VerifiedGrant` is required, nor can `VerifiedGrant { token }` be constructed directly outside `schubert::crypto`.
4. **Tests**:
   - `verify` and `verify_at` return `Ok(VerifiedGrant)` on valid tokens; `verified.may(...)` agrees with geometric containment (`[2]` implies `[1]`, `[1]` does not imply `[2]`, etc.).
   - Accessors (`principal`, `capabilities`, `nonce`, `expires_at`, `issuer_key`, `token`, `into_token`) match the verified `GrantToken`.
   - Mutating the original `GrantToken` after `verify` does NOT affect the returned `VerifiedGrant` (owned snapshot).
   - Deprecated `GrantVerifier::may` still works under `#[allow(deprecated)]` and agrees with `VerifiedGrant::may`.
   - Zero deprecation warnings across the crate, examples, and tests (`cargo clippy --all-targets --all-features -- -D warnings`).
5. **Docs**:
   - Update rustdoc on `VerifiedGrant`, `GrantVerifier::verify`, `GrantVerifier::verify_at`, `GrantVerifier::may`.
   - Update `book/src/api/crypto.md` and `CHANGELOG.md` under `[Unreleased]`.

## Gates
- `cargo fmt --all --check`
- `cargo clippy --all-targets -- -D warnings`, `--features crypto`, `--all-features`
- `cargo test --locked`, `--features crypto`, `--all-features` (including doc tests / compile-fail)
- `RUSTDOCFLAGS="-D warnings" cargo doc --all-features --no-deps`
- `mdbook build`
