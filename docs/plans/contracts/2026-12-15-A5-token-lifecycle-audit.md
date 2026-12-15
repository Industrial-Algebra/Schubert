# Contract: A5 — Token-lifecycle audit events

**Date:** 2026-12-15
**Branch:** `feature/A5-token-lifecycle-audit` (off `develop` @ `7f9a0fc`)
**Sprint item:** Workstream A, item A5 (`docs/plans/2026-09-14-v0.6.0-sprint-plan.md`)
**Record:** ADR-0004 (`docs/adr/0004-token-lifecycle-audit.md`, written by this unit)

## Unit / Depends on / Followed by

- **Unit:** A5 — token-lifecycle audit hooks.
- **Depends on:** A1 (`VerifiedGrant`, PR #64, merged), A3 (partition validation, PR #63, merged).
- **Followed by:** A6 (tsukoshi parity — no wire change here, so A6 needs nothing from this unit).

## Goal

`audit.rs` records access *decisions* and is blind to the token layer: a grant
is issued, refused by policy, denied as expired, or tombstoned, and nothing is
recorded. This unit makes the components that decide those transitions offer
each one to an injected sink, with the same two rules the decision audit
already keeps: the outcome is decided first, and a failing sink changes
nothing. With no sink installed, nothing is built, offered, or changed.

## Claims this contract rests on (each read at its definition site)

1. `AuditSink` is `#[cfg(feature = "std")]`, synchronous, and returns
   `crate::error::Result<()>` (`src/audit.rs:69–80`).
2. The controller offers the decision **after** computing it and discards the
   sink's result (`let _ = sink.record(...)`), under `cfg(feature = "std")`
   (`src/controller.rs:321–331`).
3. `CapabilityIssuer::issue_grant_with_options` is the only place a grant is
   signed (`src/crypto.rs:262–309`); `issue_grant` and
   `issue_grant_with_expiry` delegate to it.
4. `issue_grant_under_policy` is the only production caller of
   `GrantPolicy::may_issue` (`src/crypto.rs:995`); every other caller is a
   unit test (`src/crypto.rs:2135, 2157, 2173, 2186`).
5. `GrantVerifier::verify` delegates to `verify_at` (`src/crypto.rs:747–753`),
   so one hook on `verify_at` covers both.
6. `verify_at` checks wire limits, then partitions, then the signature, then
   expiry (`src/crypto.rs:766–783`) — an `Expired` error implies the
   signature verified.
7. `CrdtState` derives `Debug, Clone` (`src/crdt.rs:128`); `is_grant_revoked`
   is defined at `src/crdt.rs:265` and has no callers outside tests.
8. `CapabilityIssuer` and `GrantVerifier` derive `Debug` (`src/crypto.rs:120`,
   `:710`); `CapabilityVerifier` shares the literal `Ok(Self { verifying_key })`
   with `GrantVerifier::new` (`src/crypto.rs:337` and `:731`).
9. `now_millis()` is `pub(crate)` (`src/principal.rs:165`).
10. CI's wasm job runs `cargo check --target wasm32-unknown-unknown
    --no-default-features` and `--features wasm` (`.github/workflows/ci.yml:158,
    :161`) — the `std`-feature-off configuration is a gate. `crdt.rs` is
    compiled there; `crypto.rs` is not.
11. `SchubertError` is not `#[non_exhaustive]`; this unit adds no variant.
12. `GrantPolicy::may_issue` fails only with `GrantDeniedByPolicy { principal,
    capability }`, `capability` being the first refused id, or the first
    requested id, or `""` for an empty request by an absent principal
    (`src/crypto.rs:936–967`).

## Files

Create:

- `src/audit.rs` — extend (additions only, plus two fields on `InMemoryAudit`
  and one paragraph of module docs).
- `src/crypto.rs` — extend (one field each on `CapabilityIssuer` and
  `GrantVerifier`; one builder each; hooks in `issue_grant_with_options`,
  `GrantVerifier::verify_at`, `issue_grant_under_policy`).
- `src/crdt.rs` — extend (one field on `CrdtState`, one builder, hooks in
  `revoke_grant` and `is_grant_revoked`).
- `tests/token_lifecycle_audit.rs` — new.
- `docs/adr/0004-token-lifecycle-audit.md` — new.
- `book/src/api/audit.md`, `book/src/api/crypto.md`, `book/src/guide/crdt.md`
  — extend.
- `CHANGELOG.md` — one bullet.

Out of bounds: `src/controller.rs`, `src/error.rs`, `src/axum.rs`, `src/wasm.rs`,
`schubert-tsukoshi/`, `Cargo.toml`, `Cargo.lock`, every other file.

## Contracts

Run `cargo fmt --all` after the edits; where a block below is not already in
rustfmt style, rustfmt wins. When prose and a Contract disagree, the Contract
wins.

### C1 — `src/audit.rs`

**C1.1** Module docs: insert this paragraph after the line
`//! This ensures audit cannot become a denial-of-service vector.` (before the
`//! # Implementing a Sink` heading):

```rust
//! The token layer reports its own lifecycle the same way. A component built
//! with a [`TokenAuditSink`] — an issuer, a grant verifier, or the grant CRDT —
//! offers every transition it decides to the sink as a [`TokenEvent`]: issued,
//! denied (expired or invalid), refused by policy, revoked, and every
//! tombstone check. There too the outcome is decided first, and a failing sink
//! changes nothing.
```

**C1.2** Imports: insert directly after `use crate::principal::PrincipalId;`:

```rust
#[cfg(feature = "std")]
use crate::principal::now_millis;
#[cfg(feature = "std")]
use std::sync::Arc;
```

**C1.3** `InMemoryAudit` — replace the struct definition with:

```rust
#[derive(Debug, Default)]
pub struct InMemoryAudit {
    #[cfg(feature = "std")]
    records: std::sync::Mutex<Vec<DecisionRecord>>,
    #[cfg(not(feature = "std"))]
    records: alloc::vec::Vec<DecisionRecord>,
    /// Token-lifecycle events, in the order they were recorded.
    #[cfg(feature = "std")]
    token_events: std::sync::Mutex<Vec<TokenEvent>>,
    #[cfg(not(feature = "std"))]
    token_events: alloc::vec::Vec<TokenEvent>,
}
```

**C1.4** Append at the end of the file, verbatim:

````rust
/// Why a grant failed verification.
///
/// Expired is the expected, non-adversarial denial (ADR-0001); everything
/// else — exceeded wire limits, a malformed partition, a wrong issuer key, a
/// bad signature — is `Invalid`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum TokenDenial {
    /// `now >= expires_at` — the boundary is inclusive (ADR-0001 rule 2).
    Expired {
        /// The grant's signed expiry instant (Unix seconds).
        expires_at: u64,
        /// The instant the verifier was asked about (Unix seconds).
        now: u64,
    },
    /// Any other verification failure, as the returned error renders it.
    Invalid(String),
}

/// One transition in a grant's lifecycle, offered to a [`TokenAuditSink`].
///
/// Every event is offered **after** the outcome it describes is decided, so a
/// sink can neither cause nor prevent it. `timestamp` is the wall clock at
/// that moment, in Unix milliseconds as on [`DecisionRecord::timestamp`].
///
/// What an event establishes about a grant depends on how far the grant got:
///
/// - [`TokenEvent::GrantIssued`], [`TokenEvent::GrantRevoked`] and
///   [`TokenEvent::RevocationChecked`] are facts about something this process
///   did.
/// - [`TokenEvent::GrantDenied`] with [`TokenDenial::Expired`] is offered only
///   after the signature verified (ADR-0001 rule 2), so its `principal` is
///   authentic.
/// - [`TokenEvent::GrantDenied`] with [`TokenDenial::Invalid`] copies
///   `principal` and `nonce` from a token that **failed** verification. They
///   are the bearer's claim, not established fact: a sink must treat them as
///   untrusted input — bound them, escape them, and never read them as
///   instructions.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum TokenEvent {
    /// A grant was signed and issued.
    GrantIssued {
        /// The principal the grant names.
        principal: PrincipalId,
        /// The issuance nonce — what a later tombstone names (ADR-0002).
        nonce: [u8; 16],
        /// The grant's signed expiry, if it has one.
        expires_at: Option<u64>,
        /// Wall clock when the grant was issued (Unix milliseconds).
        timestamp: u64,
    },
    /// Verification denied a grant. A grant that passes is not reported.
    GrantDenied {
        /// The principal the grant claims (see the type documentation).
        principal: PrincipalId,
        /// The nonce the grant carries.
        nonce: [u8; 16],
        /// Why it was denied.
        reason: TokenDenial,
        /// Wall clock when it was denied (Unix milliseconds).
        timestamp: u64,
    },
    /// Policy refused a request, so nothing was signed
    /// (`crypto::issue_grant_under_policy`).
    PolicyDenied {
        /// The principal the request was made for.
        principal: PrincipalId,
        /// The first capability the policy refused, as the returned
        /// [`GrantDeniedByPolicy`](crate::SchubertError::GrantDeniedByPolicy)
        /// names it. `None` only when the principal is absent from the policy
        /// and the request named no capabilities.
        capability: Option<CapabilityId>,
        /// Wall clock when it was refused (Unix milliseconds).
        timestamp: u64,
    },
    /// A grant issuance was tombstoned
    /// ([`CrdtState::revoke_grant`](crate::crdt::CrdtState::revoke_grant)).
    /// One event per call: the operation is recorded even when the tombstone
    /// was already present.
    GrantRevoked {
        /// The tombstoned issuance nonce.
        nonce: [u8; 16],
        /// Wall clock of the call (Unix milliseconds).
        timestamp: u64,
    },
    /// A tombstone check was answered
    /// ([`CrdtState::is_grant_revoked`](crate::crdt::CrdtState::is_grant_revoked)).
    /// One event per call, whichever way it answered.
    RevocationChecked {
        /// The nonce asked about.
        nonce: [u8; 16],
        /// What the check answered.
        revoked: bool,
        /// Wall clock of the call (Unix milliseconds).
        timestamp: u64,
    },
}

impl TokenEvent {
    /// The wall clock of the event, in Unix milliseconds, whichever
    /// transition it records.
    ///
    /// # Examples
    ///
    /// ```
    /// use schubert::audit::{InMemoryAudit, TokenEvent};
    /// use schubert::crdt::CrdtState;
    /// use std::sync::Arc;
    ///
    /// let audit = Arc::new(InMemoryAudit::new());
    /// let state = CrdtState::new(2, 4)?.with_token_audit_sink(audit.clone());
    /// state.is_grant_revoked(&[4u8; 16]);
    ///
    /// let events = audit.token_events();
    /// assert_eq!(events.len(), 1);
    /// assert!(events[0].timestamp() > 0);
    /// # Ok::<(), schubert::SchubertError>(())
    /// ```
    pub fn timestamp(&self) -> u64 {
        match self {
            Self::GrantIssued { timestamp, .. }
            | Self::GrantDenied { timestamp, .. }
            | Self::PolicyDenied { timestamp, .. }
            | Self::GrantRevoked { timestamp, .. }
            | Self::RevocationChecked { timestamp, .. } => *timestamp,
        }
    }
}

/// A sink for token-lifecycle events ([`TokenEvent`]).
///
/// The token-layer counterpart of [`AuditSink`], under the same two rules:
/// the trait is synchronous, and a failing sink never changes an outcome. The
/// caller decides first, offers the event, and discards any error.
///
/// Install one with `with_token_audit_sink` on the audited component — an
/// issuer, a grant verifier, or a grant CRDT. Components can share one sink
/// (pass the same `Arc`), which is how a single trail records a grant's whole
/// lifecycle.
///
/// Requires the `std` feature.
///
/// # Examples
///
/// ```
/// use schubert::audit::{InMemoryAudit, TokenAuditSink, TokenEvent};
/// use schubert::crdt::CrdtState;
/// use std::sync::Arc;
///
/// let audit = Arc::new(InMemoryAudit::new());
/// let mut state = CrdtState::new(2, 4)?.with_token_audit_sink(audit.clone());
///
/// let nonce = [7u8; 16];
/// assert!(!state.is_grant_revoked(&nonce));
/// state.revoke_grant(nonce, "node-a", 0)?;
/// assert!(state.is_grant_revoked(&nonce));
///
/// // The calls happened in this order, so that is the order recorded.
/// let labels: Vec<String> = audit
///     .token_events()
///     .iter()
///     .map(|event| match event {
///         TokenEvent::RevocationChecked { revoked, .. } => format!("checked={revoked}"),
///         TokenEvent::GrantRevoked { .. } => "revoked".to_string(),
///         other => panic!("unexpected event {other:?}"),
///     })
///     .collect();
/// assert_eq!(labels, ["checked=false", "revoked", "checked=true"]);
/// # Ok::<(), schubert::SchubertError>(())
/// ```
#[cfg(feature = "std")]
pub trait TokenAuditSink: Send + Sync {
    /// Record a token-lifecycle event.
    ///
    /// Errors are discarded and never reach the caller — the outcome the
    /// event describes has already been decided.
    fn record(&self, event: &TokenEvent) -> Result<()>;
}

/// The sink an audited component holds: some [`TokenAuditSink`], or none.
///
/// Clones share the sink. `Debug` says whether one is installed and never
/// prints what it holds.
#[cfg(feature = "std")]
#[derive(Clone, Default)]
pub(crate) struct TokenAuditHook(Option<Arc<dyn TokenAuditSink>>);

#[cfg(feature = "std")]
impl std::fmt::Debug for TokenAuditHook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TokenAuditHook")
            .field("installed", &self.0.is_some())
            .finish()
    }
}

#[cfg(feature = "std")]
impl TokenAuditHook {
    /// A hook holding `sink`.
    pub(crate) fn new(sink: Arc<dyn TokenAuditSink>) -> Self {
        Self(Some(sink))
    }
}

/// Offer one event to the installed sink, fail-open.
///
/// The event is built — timestamp included — only when a sink is installed.
/// A sink's error is discarded: the caller has already decided its outcome.
#[cfg(feature = "std")]
pub(crate) fn emit_token_event(hook: &TokenAuditHook, event: impl FnOnce(u64) -> TokenEvent) {
    if let Some(sink) = &hook.0 {
        let _ = sink.record(&event(now_millis()));
    }
}

#[cfg(feature = "std")]
impl InMemoryAudit {
    /// Return every token-lifecycle event recorded, in order.
    pub fn token_events(&self) -> Vec<TokenEvent> {
        self.token_events.lock().unwrap().clone()
    }
}

#[cfg(not(feature = "std"))]
impl InMemoryAudit {
    /// Return every token-lifecycle event recorded, in order (no_std).
    pub fn token_events(&self) -> alloc::vec::Vec<TokenEvent> {
        self.token_events.clone()
    }
}

#[cfg(feature = "std")]
impl TokenAuditSink for InMemoryAudit {
    fn record(&self, event: &TokenEvent) -> Result<()> {
        self.token_events.lock().unwrap().push(event.clone());
        Ok(())
    }
}
````

### C2 — `src/crypto.rs`

**C2.1** Imports: insert directly after
`use std::time::{SystemTime, UNIX_EPOCH};`:

```rust
#[cfg(feature = "std")]
use crate::audit::{emit_token_event, TokenAuditHook, TokenAuditSink, TokenDenial, TokenEvent};
#[cfg(feature = "std")]
use std::sync::Arc;
```

**C2.2** `CapabilityIssuer` — replace the struct definition with:

```rust
#[derive(Debug)]
pub struct CapabilityIssuer {
    signing_key: SigningKey,
    /// Token-lifecycle events are offered here, when a sink is installed.
    #[cfg(feature = "std")]
    token_audit: TokenAuditHook,
}
```

**C2.3** Each of the three constructors `generate`, `from_key`, `from_seed`
contains the literal `Self { signing_key }`. Replace **all three** with:

```rust
        Self {
            signing_key,
            #[cfg(feature = "std")]
            token_audit: TokenAuditHook::default(),
        }
```

**C2.4** Insert this block immediately before the line
`/// A verifier of cryptographic capability tokens.` (it starts the
`CapabilityVerifier` docs):

````rust
#[cfg(feature = "std")]
impl CapabilityIssuer {
    /// Install the sink that receives this issuer's token-lifecycle events.
    ///
    /// Every grant the issuer signs is reported as a
    /// [`GrantIssued`](crate::audit::TokenEvent::GrantIssued) event, and
    /// every policy refusal in `issue_grant_under_policy` as a
    /// [`PolicyDenied`](crate::audit::TokenEvent::PolicyDenied) event.
    /// A failing sink never changes what is issued.
    ///
    /// # Examples
    ///
    /// ```
    /// use schubert::audit::{InMemoryAudit, TokenEvent};
    /// use schubert::crypto::{CapabilityIssuer, GrantOptions};
    /// use schubert::{CapabilityId, PrincipalId};
    /// use std::sync::Arc;
    ///
    /// let audit = Arc::new(InMemoryAudit::new());
    /// let issuer = CapabilityIssuer::from_seed([9u8; 32]).with_token_audit_sink(audit.clone());
    /// let caps = [(CapabilityId::new("read")?, vec![1])];
    /// let options = GrantOptions { expires_at: Some(100), ..GrantOptions::with_nonce([7u8; 16]) };
    ///
    /// let _grant = issuer.issue_grant_with_options(PrincipalId::new("alice")?, &caps, options)?;
    ///
    /// let events = audit.token_events();
    /// let [TokenEvent::GrantIssued { principal, nonce, expires_at, .. }] = &events[..] else {
    ///     panic!("expected one GrantIssued, got {events:?}");
    /// };
    /// assert_eq!((principal.as_str(), *nonce, *expires_at), ("alice", [7u8; 16], Some(100)));
    /// # Ok::<(), schubert::SchubertError>(())
    /// ```
    pub fn with_token_audit_sink(mut self, sink: Arc<dyn TokenAuditSink>) -> Self {
        self.token_audit = TokenAuditHook::new(sink);
        self
    }
}
````


**C2.5** `issue_grant_with_options` — replace its final statement (from
`Ok(GrantToken {` through the closing `})` of that statement and the `}` that
ends the `impl` block) with:

```rust
        let token = GrantToken {
            principal,
            capabilities: entries,
            nonce: options.nonce,
            expires_at: options.expires_at,
            issuer_key: key_bytes.to_vec(),
            signature: signature.to_bytes().to_vec(),
        };
        #[cfg(feature = "std")]
        emit_token_event(
            &self.token_audit,
            |timestamp| TokenEvent::GrantIssued {
                principal: token.principal.clone(),
                nonce: token.nonce,
                expires_at: token.expires_at,
                timestamp,
            },
        );
        Ok(token)
    }
}
```

(The `impl CapabilityIssuer` block then ends there, as before.)

**C2.6** `GrantVerifier` — replace the struct definition with:

```rust
#[derive(Debug)]
pub struct GrantVerifier {
    verifying_key: VerifyingKey,
    /// Token-lifecycle events are offered here, when a sink is installed.
    #[cfg(feature = "std")]
    token_audit: TokenAuditHook,
}
```

**C2.7** `GrantVerifier::new` ends with `Ok(Self { verifying_key })`. That
literal also appears in `CapabilityVerifier::new` — replace **only** the one
in `GrantVerifier::new` (the `new` directly above the doc line
`/// Validate wire lengths and partitions, then check the signature and expiry (ADR-0001).`)
with:

```rust
        Ok(Self {
            verifying_key,
            #[cfg(feature = "std")]
            token_audit: TokenAuditHook::default(),
        })
```

**C2.8** `GrantVerifier::verify_at` — rename the existing function to
`check_grant`, make it private, and give it this doc comment; its body is
unchanged:

```rust
    /// The verification proper: wire lengths, partitions, signature, then
    /// expiry (ADR-0001 rule 2). [`verify_at`](Self::verify_at) wraps this to
    /// audit denials.
    fn check_grant(&self, grant: &GrantToken, now_unix: u64) -> Result<VerifiedGrant> {
```

and insert this new `verify_at` immediately before it:

```rust
    /// Verify a grant at an explicit Unix time and return an owned [`VerifiedGrant`].
    ///
    /// Verification order: wire lengths, partitions, signature, then expiry (ADR-0001 rule 2). A grant
    /// is expired the instant `now_unix >= expires_at` — **the boundary is
    /// inclusive**. Clock-skew tolerance is the verifier's concern, not the
    /// token's (rule 3): near trust boundaries, callers may widen `now_unix`
    /// or pre/post-pad before calling.
    ///
    /// Every denial is offered to the installed token-audit sink as a
    /// [`GrantDenied`](crate::audit::TokenEvent::GrantDenied) event; a grant
    /// that passes is not reported.
    ///
    /// # Errors
    ///
    /// Same as [`verify`](Self::verify).
    pub fn verify_at(&self, grant: &GrantToken, now_unix: u64) -> Result<VerifiedGrant> {
        let verified = self.check_grant(grant, now_unix);
        #[cfg(feature = "std")]
        if let Err(error) = &verified {
            emit_token_event(
                &self.token_audit,
                |timestamp| TokenEvent::GrantDenied {
                    principal: grant.principal.clone(),
                    nonce: grant.nonce,
                    reason: match error {
                        SchubertError::GrantExpired { expires_at, now } => {
                            TokenDenial::Expired { expires_at: *expires_at, now: *now }
                        }
                        other => TokenDenial::Invalid(other.to_string()),
                    },
                    timestamp,
                },
            );
        }
        verified
    }
```

(The old `verify_at` doc comment is replaced by the two above: do not leave
two doc comments on one item.)

**C2.9** The comment `// Policy → issuance linkage — #20.3` is preceded by a
`// ---------------------------------------------------------------------------`
rule line. Insert this block, followed by one blank line, immediately above
that rule line:

````rust
#[cfg(feature = "std")]
impl GrantVerifier {
    /// Install the sink that receives this verifier's token-lifecycle events.
    ///
    /// Every grant that fails [`verify`](Self::verify) or
    /// [`verify_at`](Self::verify_at) is reported as a
    /// [`GrantDenied`](crate::audit::TokenEvent::GrantDenied) event, expired
    /// or invalid. A grant that passes is not reported, and a failing
    /// sink never changes a verdict.
    ///
    /// # Examples
    ///
    /// ```
    /// use schubert::audit::{InMemoryAudit, TokenDenial, TokenEvent};
    /// use schubert::crypto::{CapabilityIssuer, GrantOptions, GrantVerifier};
    /// use schubert::{CapabilityId, PrincipalId};
    /// use std::sync::Arc;
    ///
    /// let issuer = CapabilityIssuer::from_seed([9u8; 32]);
    /// let audit = Arc::new(InMemoryAudit::new());
    /// let verifier = GrantVerifier::new(issuer.public_key())?.with_token_audit_sink(audit.clone());
    /// let caps = [(CapabilityId::new("read")?, vec![1])];
    /// let expiring = GrantOptions { expires_at: Some(100), ..GrantOptions::with_nonce([7u8; 16]) };
    /// let grant = issuer.issue_grant_with_options(PrincipalId::new("alice")?, &caps, expiring)?;
    ///
    /// // Before the expiry there is nothing to report.
    /// verifier.verify_at(&grant, 99)?;
    /// assert!(audit.token_events().is_empty());
    ///
    /// // At it: the caller still gets the error, and the sink gets one event.
    /// let error = verifier.verify_at(&grant, 250).unwrap_err();
    /// assert!(matches!(error, schubert::SchubertError::GrantExpired { expires_at: 100, now: 250 }));
    /// let events = audit.token_events();
    /// let [TokenEvent::GrantDenied { principal, nonce, reason, .. }] = &events[..] else {
    ///     panic!("expected one GrantDenied, got {events:?}");
    /// };
    /// assert_eq!((principal.as_str(), *nonce), ("alice", [7u8; 16]));
    /// assert_eq!(*reason, TokenDenial::Expired { expires_at: 100, now: 250 });
    /// # Ok::<(), schubert::SchubertError>(())
    /// ```
    pub fn with_token_audit_sink(mut self, sink: Arc<dyn TokenAuditSink>) -> Self {
        self.token_audit = TokenAuditHook::new(sink);
        self
    }
}
````

**C2.10** In `mod policy_issuance`, insert directly after
`use crate::error::{Result, SchubertError};`:

```rust
    #[cfg(feature = "std")]
    use crate::audit::{emit_token_event, TokenEvent};
```

**C2.11** In `mod policy_issuance`, `issue_grant_under_policy` — replace its
body (the two statements `policy.may_issue(&principal, capabilities)?;` and
`issuer.issue_grant_with_options(principal, capabilities, options)`) with:

```rust
        match policy.may_issue(&principal, capabilities) {
            Ok(()) => {}
            Err(SchubertError::GrantDeniedByPolicy { principal: denied, capability }) => {
                #[cfg(feature = "std")]
                emit_token_event(
                    &issuer.token_audit,
                    |timestamp| TokenEvent::PolicyDenied {
                        principal: principal.clone(),
                        capability: capabilities
                            .iter()
                            .find(|(id, _)| id.as_str() == capability)
                            .map(|(id, _)| id.clone()),
                        timestamp,
                    },
                );
                return Err(SchubertError::GrantDeniedByPolicy {
                    principal: denied,
                    capability,
                });
            }
            Err(other) => return Err(other),
        }
        issuer.issue_grant_with_options(principal, capabilities, options)
```

and add to that function's doc comment, after the `# Errors` paragraph, the
sentence: `A refusal is offered to the issuer's token-audit sink as a
`TokenEvent::PolicyDenied`.`

### C3 — `src/crdt.rs`

**C3.1** Imports: insert directly after the closing `};` of
`use crate::{ error::{Result, SchubertError}, AccessDecision, CapabilityId, PrincipalId, };`:

```rust
#[cfg(feature = "std")]
use crate::audit::{emit_token_event, TokenAuditHook, TokenAuditSink, TokenEvent};
#[cfg(feature = "std")]
use std::sync::Arc;
```

**C3.2** `CrdtState` — replace the field

```rust
    revoked_grants: HashSet<[u8; 16]>,
}
```

(the last field, then the struct's closing brace) with:

```rust
    revoked_grants: HashSet<[u8; 16]>,
    /// Token-lifecycle events are offered here, when a sink is installed.
    #[cfg(feature = "std")]
    token_audit: TokenAuditHook,
}
```

**C3.3** In `CrdtState::new`, replace `revoked_grants: HashSet::new(),` with:

```rust
            revoked_grants: HashSet::new(),
            #[cfg(feature = "std")]
            token_audit: TokenAuditHook::default(),
```

**C3.4** In `revoke_grant`, replace the two statements

```rust
        self.version.increment(node_id);
        self.revoked_grants.insert(nonce);
        Ok(())
```

with:

```rust
        self.version.increment(node_id);
        self.revoked_grants.insert(nonce);
        #[cfg(feature = "std")]
        emit_token_event(
            &self.token_audit,
            |timestamp| TokenEvent::GrantRevoked { nonce, timestamp },
        );
        Ok(())
```

**C3.5** Replace the whole `is_grant_revoked` function (doc comment included)
with:

````rust
    /// Has this specific grant issuance been tombstoned? (ADR-0002.)
    ///
    /// Composes as the third OR-branch of the access predicate (ADR-0001
    /// rule 5, extended): access = valid signature ∧ not expired ∧
    /// **not tombstoned** ∧ not blanket-revoked.
    ///
    /// Each call is offered to the installed token-audit sink as a
    /// [`RevocationChecked`](crate::audit::TokenEvent::RevocationChecked)
    /// event, whichever way it answered.
    pub fn is_grant_revoked(&self, nonce: &[u8; 16]) -> bool {
        let revoked = self.revoked_grants.contains(nonce);
        #[cfg(feature = "std")]
        emit_token_event(
            &self.token_audit,
            |timestamp| TokenEvent::RevocationChecked {
                nonce: *nonce,
                revoked,
                timestamp,
            },
        );
        revoked
    }
````

**C3.6** Insert this block immediately before the `#[cfg(test)]` line that
begins `mod tests` (the last item in `src/crdt.rs`):

````rust
#[cfg(feature = "std")]
impl CrdtState {
    /// Install the sink that receives this state's token-lifecycle events.
    ///
    /// Every [`revoke_grant`](Self::revoke_grant) call is reported as a
    /// [`GrantRevoked`](crate::audit::TokenEvent::GrantRevoked) event, and
    /// every [`is_grant_revoked`](Self::is_grant_revoked) call as a
    /// [`RevocationChecked`](crate::audit::TokenEvent::RevocationChecked) event.
    /// A failing sink changes neither. Clones of the state share the sink.
    ///
    /// # Examples
    ///
    /// ```
    /// use schubert::audit::{InMemoryAudit, TokenEvent};
    /// use schubert::crdt::CrdtState;
    /// use std::sync::Arc;
    ///
    /// let audit = Arc::new(InMemoryAudit::new());
    /// let state = CrdtState::new(2, 4)?.with_token_audit_sink(audit.clone());
    ///
    /// // A clone keeps the sink.
    /// assert!(!state.clone().is_grant_revoked(&[4u8; 16]));
    /// let events = audit.token_events();
    /// assert!(matches!(
    ///     &events[..],
    ///     [TokenEvent::RevocationChecked { nonce, revoked: false, .. }] if *nonce == [4u8; 16]
    /// ));
    /// # Ok::<(), schubert::SchubertError>(())
    /// ```
    pub fn with_token_audit_sink(mut self, sink: Arc<dyn TokenAuditSink>) -> Self {
        self.token_audit = TokenAuditHook::new(sink);
        self
    }
}
````

### C4 — `tests/token_lifecycle_audit.rs` (new, verbatim)

````rust
// Copyright (C) 2026 Industrial Algebra
// SPDX-License-Identifier: Apache-2.0

//! Token-lifecycle audit events (sprint item A5, ADR-0004).
//!
//! Every assertion goes through the public interface: a component built with
//! an `Arc<InMemoryAudit>` (or the failing sink), the operation, then the
//! recorded events — every field of every event, including its timestamp.

#![cfg(all(feature = "crypto", feature = "std"))]

use schubert::audit::{InMemoryAudit, TokenAuditSink, TokenDenial, TokenEvent};
use schubert::crypto::{CapabilityIssuer, GrantOptions, GrantToken, GrantVerifier};
use schubert::crdt::CrdtState;
use schubert::{CapabilityId, PrincipalId, SchubertError};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

fn millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock after epoch")
        .as_millis() as u64
}

fn id(text: &str) -> CapabilityId {
    CapabilityId::new(text).expect("valid capability id")
}

fn alice() -> PrincipalId {
    PrincipalId::new("alice").expect("valid principal id")
}

fn mallory() -> PrincipalId {
    PrincipalId::new("mallory").expect("valid principal id")
}

fn options(nonce: u8, expires_at: Option<u64>) -> GrantOptions {
    GrantOptions {
        expires_at,
        nonce: [nonce; 16],
    }
}

fn read() -> (CapabilityId, Vec<usize>) {
    (id("read"), vec![1])
}

/// The only event, which must be a `GrantIssued`.
fn only_issued(events: &[TokenEvent]) -> &TokenEvent {
    assert_eq!(events.len(), 1, "expected exactly one event, got {events:?}");
    assert!(
        matches!(events[0], TokenEvent::GrantIssued { .. }),
        "expected GrantIssued, got {:?}",
        events[0]
    );
    &events[0]
}

/// A sink that is down: it counts what it is offered and refuses everything.
struct FailingSink {
    offered: AtomicUsize,
}

impl TokenAuditSink for FailingSink {
    fn record(&self, _event: &TokenEvent) -> schubert::Result<()> {
        self.offered.fetch_add(1, Ordering::SeqCst);
        Err(SchubertError::Generic("sink down".into()))
    }
}

#[test]
fn grant_issuance_is_reported_with_the_token_fields() {
    let audit = Arc::new(InMemoryAudit::new());
    let issuer = CapabilityIssuer::from_seed([9u8; 32]).with_token_audit_sink(audit.clone());

    let before = millis();
    let token = issuer
        .issue_grant_with_options(alice(), &[read()], options(7, Some(100)))
        .expect("issued");
    let after = millis();

    let events = audit.token_events();
    assert_eq!(events.len(), 1);
    let TokenEvent::GrantIssued { principal, nonce, expires_at, timestamp } = &events[0] else {
        panic!("expected GrantIssued, got {:?}", events[0]);
    };
    assert_eq!(principal, &alice());
    assert_eq!(*nonce, token.nonce);
    assert_eq!(*nonce, [7u8; 16]);
    assert_eq!(*expires_at, Some(100));
    assert_eq!(*expires_at, token.expires_at);
    assert!(before <= *timestamp && *timestamp <= after, "timestamp {timestamp}");
    assert_eq!(events[0].timestamp(), *timestamp);
}

#[test]
fn every_grant_issuance_path_reports_exactly_one_event() {
    fn trail(issue: impl FnOnce(&CapabilityIssuer) -> GrantToken) -> (GrantToken, Vec<TokenEvent>) {
        let audit = Arc::new(InMemoryAudit::new());
        let issuer = CapabilityIssuer::from_seed([1u8; 32]).with_token_audit_sink(audit.clone());
        let token = issue(&issuer);
        (token, audit.token_events())
    }

    let plain = trail(|issuer| issuer.issue_grant(alice(), &[read()]).expect("issued"));
    let expiring = trail(|issuer| {
        issuer
            .issue_grant_with_expiry(alice(), &[read()], 100)
            .expect("issued")
    });
    let nonce_fixed = trail(|issuer| {
        issuer
            .issue_grant_with_options(alice(), &[read()], GrantOptions::with_nonce([3u8; 16]))
            .expect("issued")
    });

    for (token, events) in [&plain, &expiring, &nonce_fixed] {
        let TokenEvent::GrantIssued { principal, nonce, expires_at, .. } = only_issued(events) else {
            panic!("expected GrantIssued, got {events:?}");
        };
        assert_eq!(principal, &alice());
        assert_eq!(*nonce, token.nonce);
        assert_eq!(*expires_at, token.expires_at);
    }
    let TokenEvent::GrantIssued { expires_at, .. } = &plain.1[0] else {
        panic!("expected GrantIssued");
    };
    assert_eq!(*expires_at, None);
    let TokenEvent::GrantIssued { expires_at, .. } = &expiring.1[0] else {
        panic!("expected GrantIssued");
    };
    assert_eq!(*expires_at, Some(100));
}

#[test]
fn a_refused_issuance_reports_nothing() {
    let audit = Arc::new(InMemoryAudit::new());
    let issuer = CapabilityIssuer::from_seed([9u8; 32]).with_token_audit_sink(audit.clone());
    let oversized = "x".repeat(65_536);

    // Every way issuance can refuse: two malformed partitions, and each of
    // the three wire limits. None may be reported as an issuance.
    let refusals = [
        issuer.issue_grant(alice(), &[read(), (id("bad"), vec![300])]),
        issuer.issue_grant(alice(), &[read(), (id("bad"), vec![1, 2])]),
        issuer.issue_grant(
            PrincipalId::new(oversized.clone()).expect("valid id"),
            &[read()],
        ),
        issuer.issue_grant(alice(), &vec![read(); 65_536]),
        issuer.issue_grant(
            mallory(),
            &[(CapabilityId::new(oversized).expect("valid id"), vec![1])],
        ),
    ];

    for (refused, what) in refusals.iter().zip([
        "a partition out of range",
        "a partition that is not weakly decreasing",
        "a 65,536-byte principal",
        "65,536 capabilities",
        "a 65,536-byte capability id",
    ]) {
        assert!(refused.is_err(), "{what} must be refused");
    }
    assert!(matches!(refusals[0], Err(SchubertError::InvalidGrantPartition { .. })));
    assert!(matches!(refusals[1], Err(SchubertError::InvalidGrantPartition { .. })));
    for refused in &refusals[2..] {
        assert!(matches!(refused, Err(SchubertError::CryptoVerificationFailed(_))));
    }
    assert!(audit.token_events().is_empty());
}

#[test]
fn an_expired_grant_is_reported_once_with_both_instants() {
    let issuer = CapabilityIssuer::from_seed([9u8; 32]);
    let audit = Arc::new(InMemoryAudit::new());
    let verifier = GrantVerifier::new(issuer.public_key())
        .expect("valid key")
        .with_token_audit_sink(audit.clone());
    let token = issuer
        .issue_grant_with_options(alice(), &[read()], options(7, Some(100)))
        .expect("issued");

    let before = millis();
    let error = verifier.verify_at(&token, 250).unwrap_err();
    let after = millis();

    assert!(matches!(error, SchubertError::GrantExpired { expires_at: 100, now: 250 }));
    let events = audit.token_events();
    assert_eq!(events.len(), 1);
    let TokenEvent::GrantDenied { principal, nonce, reason, timestamp } = &events[0] else {
        panic!("expected GrantDenied, got {:?}", events[0]);
    };
    assert_eq!(principal, &alice());
    assert_eq!(*nonce, [7u8; 16]);
    assert_eq!(*reason, TokenDenial::Expired { expires_at: 100, now: 250 });
    assert!(before <= *timestamp && *timestamp <= after, "timestamp {timestamp}");
    assert_eq!(events[0].timestamp(), *timestamp);
}

/// An expired grant, a verifier over `issuer`'s key, and the trail they share.
fn expired_setup() -> (GrantToken, GrantVerifier, Arc<InMemoryAudit>) {
    let issuer = CapabilityIssuer::from_seed([9u8; 32]);
    let audit = Arc::new(InMemoryAudit::new());
    let verifier = GrantVerifier::new(issuer.public_key())
        .expect("valid key")
        .with_token_audit_sink(audit.clone());
    let token = issuer
        .issue_grant_with_options(alice(), &[read()], options(7, Some(100)))
        .expect("issued");
    (token, verifier, audit)
}

#[test]
fn every_other_denial_is_reported_as_invalid_with_the_error_text() {
    // The verifier under test is always the honest issuer's; only the grant varies.
    let honest = CapabilityIssuer::from_seed([9u8; 32]).public_key();
    let cases: Vec<(GrantToken, Vec<u8>)> = vec![
        // A grant signed by another issuer, presented to the honest verifier.
        (
            CapabilityIssuer::from_seed([8u8; 32])
                .issue_grant(alice(), &[read()])
                .expect("issued"),
            honest.clone(),
        ),
        // A corrupted signature.
        {
            let (mut token, _, _) = expired_setup();
            token.signature[0] ^= 1;
            (token, honest.clone())
        },
        // A partition that is out of range.
        {
            let (mut token, _, _) = expired_setup();
            token.capabilities[0].partition = vec![300];
            (token, honest.clone())
        },
        // A partition that is not weakly decreasing.
        {
            let (mut token, _, _) = expired_setup();
            token.capabilities[0].partition = vec![1, 2];
            (token, honest)
        },
    ];

    for (token, public_key) in &cases {
        let audit = Arc::new(InMemoryAudit::new());
        let verifier = GrantVerifier::new(public_key.clone())
            .expect("valid key")
            .with_token_audit_sink(audit.clone());

        let error = verifier.verify_at(token, 0).expect_err("denied");
        assert!(!matches!(error, SchubertError::GrantExpired { .. }));

        let events = audit.token_events();
        assert_eq!(events.len(), 1);
        let TokenEvent::GrantDenied { principal, nonce, reason, .. } = &events[0] else {
            panic!("expected GrantDenied, got {:?}", events[0]);
        };
        assert_eq!(principal, &token.principal);
        assert_eq!(*nonce, token.nonce);
        assert_eq!(*reason, TokenDenial::Invalid(error.to_string()));
    }
}

#[test]
fn verify_reports_once_not_twice() {
    let (token, verifier, audit) = expired_setup();

    let error = verifier.verify(&token).expect_err("expired");

    let SchubertError::GrantExpired { expires_at, now } = &error else {
        panic!("expected GrantExpired, got {error:?}");
    };
    assert_eq!(*expires_at, 100);
    assert!(*now >= 100);
    assert_eq!(audit.token_events().len(), 1);
}

#[test]
fn a_passing_grant_is_not_reported() {
    let issuer = CapabilityIssuer::from_seed([9u8; 32]);
    let audit = Arc::new(InMemoryAudit::new());
    let verifier = GrantVerifier::new(issuer.public_key())
        .expect("valid key")
        .with_token_audit_sink(audit.clone());
    let token = issuer
        .issue_grant_with_options(alice(), &[read()], options(7, None))
        .expect("issued");

    let verified = verifier.verify_at(&token, 99).expect("valid");
    assert_eq!(verified.token(), &token);
    verifier.verify(&token).expect("valid");

    assert!(audit.token_events().is_empty());
}

#[test]
fn a_denial_reports_the_claimed_principal_of_an_unverified_token() {
    let (mut token, verifier, audit) = expired_setup();
    token.principal = mallory();

    verifier.verify_at(&token, 0).expect_err("signature no longer matches");

    let events = audit.token_events();
    assert_eq!(events.len(), 1);
    let TokenEvent::GrantDenied { principal, nonce, reason, .. } = &events[0] else {
        panic!("expected GrantDenied, got {:?}", events[0]);
    };
    assert_eq!(principal, &mallory());
    assert_eq!(*nonce, [7u8; 16]);
    assert!(matches!(reason, TokenDenial::Invalid(_)));
}

#[cfg(feature = "policy")]
fn link_policy() -> schubert::policy::PolicyConfig {
    schubert::policy::PolicyConfig::from_toml(
        r#"
[grassmannian]
k = 2
n = 4

[capabilities.read]
partition = [1]
kind = "ReadLike"
label = "Read"

[capabilities.write]
partition = [2]
kind = "WriteLike"
label = "Write"

[principals.alice]
grants = ["read", "write"]

[principals.bob]
grants = ["read"]
"#,
    )
    .expect("valid policy")
}

#[cfg(feature = "policy")]
fn under_policy(
    issuer: &CapabilityIssuer,
    principal: PrincipalId,
    capabilities: &[(CapabilityId, Vec<usize>)],
) -> schubert::Result<GrantToken> {
    let policy = schubert::crypto::GrantPolicy::from_policy(&link_policy()).expect("valid policy");
    schubert::crypto::issue_grant_under_policy(
        issuer,
        &policy,
        principal,
        capabilities,
        GrantOptions::default(),
    )
}

#[cfg(feature = "policy")]
#[test]
fn policy_refusal_is_reported_with_the_refused_capability_and_signs_nothing() {
    let audit = Arc::new(InMemoryAudit::new());
    let issuer = CapabilityIssuer::from_seed([9u8; 32]).with_token_audit_sink(audit.clone());

    let before = millis();
    let refused = under_policy(&issuer, alice(), &[read(), (id("manage"), vec![2])]);
    let after = millis();

    assert!(matches!(
        refused,
        Err(SchubertError::GrantDeniedByPolicy { ref principal, ref capability })
            if principal == "alice" && capability == "manage"
    ));
    let events = audit.token_events();
    assert_eq!(events.len(), 1);
    let TokenEvent::PolicyDenied { principal, capability, timestamp } = &events[0] else {
        panic!("expected PolicyDenied, got {:?}", events[0]);
    };
    assert_eq!(principal, &alice());
    assert_eq!(*capability, Some(id("manage")));
    assert!(before <= *timestamp && *timestamp <= after, "timestamp {timestamp}");
    assert_eq!(events[0].timestamp(), *timestamp);
}

#[test]
#[cfg(feature = "policy")]
fn policy_refusal_for_an_absent_principal_names_the_first_requested_capability() {
    let audit = Arc::new(InMemoryAudit::new());
    let issuer = CapabilityIssuer::from_seed([9u8; 32]).with_token_audit_sink(audit.clone());

    let refused = under_policy(&issuer, mallory(), &[read(), (id("write"), vec![2])]);

    assert!(matches!(
        refused,
        Err(SchubertError::GrantDeniedByPolicy { ref principal, ref capability })
            if principal == "mallory" && capability == "read"
    ));
    let events = audit.token_events();
    assert_eq!(events.len(), 1);
    let TokenEvent::PolicyDenied { principal, capability, .. } = &events[0] else {
        panic!("expected PolicyDenied, got {:?}", events[0]);
    };
    assert_eq!(principal, &mallory());
    assert_eq!(*capability, Some(id("read")));
}

#[cfg(feature = "policy")]
#[test]
fn policy_refusal_for_an_absent_principal_and_an_empty_request_has_no_capability() {
    let audit = Arc::new(InMemoryAudit::new());
    let issuer = CapabilityIssuer::from_seed([9u8; 32]).with_token_audit_sink(audit.clone());

    let refused = under_policy(&issuer, mallory(), &[]);

    assert!(matches!(
        refused,
        Err(SchubertError::GrantDeniedByPolicy { ref principal, ref capability })
            if principal == "mallory" && capability.is_empty()
    ));
    let events = audit.token_events();
    assert_eq!(events.len(), 1);
    let TokenEvent::PolicyDenied { principal, capability, .. } = &events[0] else {
        panic!("expected PolicyDenied, got {:?}", events[0]);
    };
    assert_eq!(principal, &mallory());
    assert_eq!(*capability, None);
}

#[cfg(feature = "policy")]
#[test]
fn a_successful_policy_issuance_reports_only_the_grant() {
    let audit = Arc::new(InMemoryAudit::new());
    let issuer = CapabilityIssuer::from_seed([9u8; 32]).with_token_audit_sink(audit.clone());

    let token = under_policy(&issuer, alice(), &[read()]).expect("entitled");

    let events = audit.token_events();
    let TokenEvent::GrantIssued { principal, nonce, expires_at, .. } = only_issued(&events)
    else {
        panic!("expected GrantIssued");
    };
    assert_eq!(principal, &alice());
    assert_eq!(*nonce, token.nonce);
    assert_eq!(*expires_at, None);
}

#[test]
fn revoking_reports_once_per_call_even_when_already_tombstoned() {
    let audit = Arc::new(InMemoryAudit::new());
    let mut state = CrdtState::new(2, 4).expect("valid").with_token_audit_sink(audit.clone());
    let nonce = [4u8; 16];

    let before = millis();
    state.revoke_grant(nonce, "node-a", 0).expect("revoked");
    let after = millis();

    let events = audit.token_events();
    assert_eq!(events.len(), 1);
    let TokenEvent::GrantRevoked { nonce: seen, timestamp } = &events[0] else {
        panic!("expected GrantRevoked, got {:?}", events[0]);
    };
    assert_eq!(*seen, nonce);
    assert!(before <= *timestamp && *timestamp <= after, "timestamp {timestamp}");
    assert_eq!(events[0].timestamp(), *timestamp);

    state.revoke_grant(nonce, "node-a", 0).expect("still fine");
    assert!(state.is_grant_revoked(&nonce));

    let events = audit.token_events();
    assert_eq!(events.len(), 3);
    assert!(matches!(events[1], TokenEvent::GrantRevoked { nonce, .. } if nonce == [4u8; 16]));
    assert!(matches!(events[2], TokenEvent::RevocationChecked { nonce, revoked: true, .. } if nonce == [4u8; 16]));
}

#[test]
fn a_tombstone_check_reports_the_answer_either_way() {
    let audit = Arc::new(InMemoryAudit::new());
    let mut state = CrdtState::new(2, 4).expect("valid").with_token_audit_sink(audit.clone());

    let before = millis();
    assert!(!state.is_grant_revoked(&[5u8; 16]));
    let after = millis();

    let events = audit.token_events();
    assert_eq!(events.len(), 1);
    let TokenEvent::RevocationChecked { nonce, revoked, timestamp } = &events[0] else {
        panic!("expected RevocationChecked, got {:?}", events[0]);
    };
    assert_eq!(*nonce, [5u8; 16]);
    assert!(!*revoked);
    assert!(before <= *timestamp && *timestamp <= after, "timestamp {timestamp}");
    assert_eq!(events[0].timestamp(), *timestamp);

    state.revoke_grant([6u8; 16], "node-a", 0).expect("revoked");
    assert!(state.is_grant_revoked(&[6u8; 16]));

    let events = audit.token_events();
    assert_eq!(events.len(), 3);
    assert!(matches!(events[2], TokenEvent::RevocationChecked { nonce, revoked: true, .. } if nonce == [6u8; 16]));
}

#[test]
fn one_sink_records_a_grant_lifecycle_in_call_order() {
    let audit = Arc::new(InMemoryAudit::new());
    let issuer = CapabilityIssuer::from_seed([9u8; 32]).with_token_audit_sink(audit.clone());
    let verifier = GrantVerifier::new(issuer.public_key())
        .expect("valid key")
        .with_token_audit_sink(audit.clone());
    let mut state = CrdtState::new(2, 4)
        .expect("valid")
        .with_token_audit_sink(audit.clone());

    let token = issuer
        .issue_grant_with_options(alice(), &[read()], options(7, Some(100)))
        .expect("issued");
    verifier.verify_at(&token, 99).expect("valid");
    state.revoke_grant(token.nonce, "node-a", 0).expect("revoked");
    assert!(state.is_grant_revoked(&token.nonce));
    verifier.verify_at(&token, 250).expect_err("expired");

    let events = audit.token_events();
    assert_eq!(events.len(), 4, "{events:?}");
    let stamps: Vec<u64> = events.iter().map(TokenEvent::timestamp).collect();
    assert!(stamps.iter().all(|stamp| *stamp > 0), "every event carries a wall clock: {stamps:?}");

    let TokenEvent::GrantIssued { principal, nonce, expires_at, timestamp } = &events[0] else {
        panic!("expected GrantIssued, got {:?}", events[0]);
    };
    assert_eq!((principal, *nonce, *expires_at), (&alice(), [7u8; 16], Some(100)));
    assert_eq!(*timestamp, stamps[0]);
    let TokenEvent::GrantRevoked { nonce, timestamp } = &events[1] else {
        panic!("expected GrantRevoked, got {:?}", events[1]);
    };
    assert_eq!(*nonce, [7u8; 16]);
    assert_eq!(*timestamp, stamps[1]);
    let TokenEvent::RevocationChecked { nonce, revoked, timestamp } = &events[2] else {
        panic!("expected RevocationChecked, got {:?}", events[2]);
    };
    assert_eq!((*nonce, *revoked), ([7u8; 16], true));
    assert_eq!(*timestamp, stamps[2]);
    let TokenEvent::GrantDenied { principal, nonce, reason, timestamp } = &events[3] else {
        panic!("expected GrantDenied, got {:?}", events[3]);
    };
    assert_eq!(principal, &alice());
    assert_eq!(*nonce, [7u8; 16]);
    assert_eq!(*reason, TokenDenial::Expired { expires_at: 100, now: 250 });
    assert_eq!(*timestamp, stamps[3]);
}

#[test]
fn a_failing_sink_changes_no_outcome() {
    let sink = Arc::new(FailingSink { offered: AtomicUsize::new(0) });
    let issuer = CapabilityIssuer::from_seed([9u8; 32]).with_token_audit_sink(sink.clone());
    let plain = CapabilityIssuer::from_seed([9u8; 32]);
    let verifier = GrantVerifier::new(issuer.public_key())
        .expect("valid key")
        .with_token_audit_sink(sink.clone());
    let mut state = CrdtState::new(2, 4)
        .expect("valid")
        .with_token_audit_sink(sink.clone());

    let token = issuer
        .issue_grant_with_options(alice(), &[read()], options(7, Some(100)))
        .expect("issuance is unaffected");
    let untouched = plain
        .issue_grant_with_options(alice(), &[read()], options(7, Some(100)))
        .expect("issued");
    assert_eq!(GrantToken::to_bytes(&token), GrantToken::to_bytes(&untouched));
    verifier.verify_at(&token, 99).expect("valid");
    assert!(matches!(
        verifier.verify_at(&token, 250),
        Err(SchubertError::GrantExpired { expires_at: 100, now: 250 })
    ));
    state.revoke_grant(token.nonce, "node-a", 0).expect("revocation is unaffected");
    assert!(state.is_grant_revoked(&token.nonce));

    let policy_refusals = usize::from(cfg!(feature = "policy"));
    #[cfg(feature = "policy")]
    assert!(matches!(
        under_policy(&issuer, mallory(), &[read()]),
        Err(SchubertError::GrantDeniedByPolicy { .. })
    ));

    // Issued, denied, revoked, checked — and, with `policy`, one refusal.
    // Every one reached the failing sink and every error was discarded.
    assert_eq!(sink.offered.load(Ordering::SeqCst), 4 + policy_refusals);
}

#[test]
fn clones_of_a_state_share_its_sink() {
    let audit = Arc::new(InMemoryAudit::new());
    let state = CrdtState::new(2, 4).expect("valid").with_token_audit_sink(audit.clone());
    let nonce = [4u8; 16];

    state.clone().revoke_grant(nonce, "node-b", 0).expect("revoked");
    assert!(!state.is_grant_revoked(&nonce));

    let events = audit.token_events();
    assert_eq!(events.len(), 2);
    assert!(matches!(events[0], TokenEvent::GrantRevoked { nonce, .. } if nonce == [4u8; 16]));
    assert!(matches!(events[1], TokenEvent::RevocationChecked { nonce, revoked: false, .. } if nonce == [4u8; 16]));
}
````

Notes on C4 (binding, they resolve the places a literal transcription could
drift):

- Attributes may be written in either order (`#[test] #[cfg(feature =
  "policy")]` or the reverse); keep them as written.
- `grant_cap`-style helpers are not used; the file defines its own.

### C5 — `docs/adr/0004-token-lifecycle-audit.md` (new, verbatim)

````markdown
# ADR-0004: Token-lifecycle audit events — offered after the outcome, fail-open

**Status:** Proposed (2026-12-15). Scope: v0.6.0 sprint item A5.
**Predecessors:** ADR-0001 (expiry; verification order), ADR-0002 (tombstones
keyed by issuance nonce).
**Consumers:** Wallace, Dominic, Ijima — any sink that must answer *which grant
was issued, refused, denied, or killed, and when*.

## Decision (proposed)

The token layer reports its lifecycle through a second, separate sink:

1. **A separate trait, `TokenAuditSink`.** `AuditSink` records access
   *decisions* — a `DecisionRecord` wrapping an `AccessDecision` — a shape
   with no honest variant for "a grant expired". A separate trait is purely
   additive: existing sinks and implementors are untouched.
2. **Five events, one per transition.** `GrantIssued` (each grant signed),
   `GrantDenied` (each failed verification — `Expired { expires_at, now }` or
   `Invalid(String)`), `PolicyDenied` (a refused request; nothing is signed),
   `GrantRevoked` (each `revoke_grant` call), `RevocationChecked` (each
   `is_grant_revoked` call, whichever way it answered).
3. **After the outcome, fail-open.** The component decides first, then offers
   the event, and discards the sink's error — the rule `audit.rs` already
   keeps for decisions. A panic inside a sink is not caught: the decision
   audit does not catch one either, and `catch_unwind` would give the token
   path a guarantee the decision path lacks.
4. **Injected per component.** `with_token_audit_sink` on `CapabilityIssuer`,
   `GrantVerifier` and `CrdtState`. No global or thread-local sink: the
   dependency is explicit and testable, and passing one `Arc` to several
   components yields a single trail.
5. **An event asserts only what was established.** `Expired` is raised only
   after the signature verified (ADR-0001 rule 2), so its `principal` is
   authentic. `Invalid` copies `principal` and `nonce` from a token that
   failed verification: they are the bearer's claim. Sinks treat them as
   untrusted input — bounded, escaped, never read as instructions.

## What is deliberately not reported

- **A grant that passes verification.** Use is audited where access is
  decided; a per-request event would be noise at the hot path.
- **`CapabilityToken` (single-capability).** It has no nonce, expiry,
  tombstone, or policy path — there is no lifecycle to report.
- **Tombstones that arrive by `merge`.** The hook reports operations this
  process performed, not state it received.
- **`AccessController::revoke`.** Policy-level deprovisioning, not a grant
  lifecycle event; its effect appears in access decisions.

## Consequences

- With no sink installed nothing is built, offered, or changed — the
  components behave exactly as before.
- Denial events carry unverified principal strings; a sink must bound and
  escape them.
- `Debug` output of the three audited types gains a `token_audit` field that
  says only whether a sink is installed.
- `RevocationChecked` fires on every `is_grant_revoked` call; a deployment
  that polls the check at a high rate gets one event per call.
- `revoke_grant` is idempotent in state and not in audit: repeating the call
  repeats the event.
- `TokenAuditSink` requires the `std` feature, as `AuditSink` does.

## References

- `docs/plans/2026-09-14-v0.6.0-sprint-plan.md` — item A5.
- `src/audit.rs` — `TokenEvent`, `TokenDenial`, `TokenAuditSink`.
- ADR-0001 — verification order; inclusive expiry boundary.
- ADR-0002 — tombstone registry keyed by the issuance nonce.
````

### C6 — Book

**C6.1** `book/src/api/audit.md`: insert the following before the line
`## SchubertError`:

````markdown
## Token Lifecycle Events

> Added in 0.6.0 — not in published 0.5.

`AuditSink` records access *decisions*. The token layer reports its own
lifecycle through a second, separate sink, `TokenAuditSink`, installed on each
component that decides a transition:

```rust
use schubert::audit::{InMemoryAudit, TokenEvent};
use schubert::crdt::CrdtState;
use schubert::crypto::{CapabilityIssuer, GrantVerifier};
use std::sync::Arc;

let audit = Arc::new(InMemoryAudit::new());
let issuer = CapabilityIssuer::generate().with_token_audit_sink(audit.clone());
let verifier = GrantVerifier::new(issuer.public_key())?.with_token_audit_sink(audit.clone());
let state = CrdtState::new(2, 4)?.with_token_audit_sink(audit.clone());
```

| Event | Offered by | When |
|---|---|---|
| `GrantIssued` | `CapabilityIssuer` | each grant signed — `issue_grant`, `issue_grant_with_expiry`, `issue_grant_with_options`, `issue_grant_under_policy` |
| `GrantDenied` | `GrantVerifier` | each `verify` / `verify_at` that fails — `Expired { expires_at, now }` or `Invalid(String)` |
| `PolicyDenied` | `issue_grant_under_policy` | the policy refuses a request; nothing is signed |
| `GrantRevoked` | `CrdtState::revoke_grant` | each call, even if the tombstone already existed |
| `RevocationChecked` | `CrdtState::is_grant_revoked` | each call, whichever way it answered |

Three rules, the first two shared with the decision audit
([ADR-0004](https://github.com/Industrial-Algebra/Schubert/blob/develop/docs/adr/0004-token-lifecycle-audit.md)):

- **After the outcome.** A sink can neither cause nor prevent what it records.
- **Fail-open.** A sink's error is discarded; with no sink installed nothing
  is built or offered.
- **An event asserts only what was established.** `Expired` is raised only
  after the signature verified, so its `principal` is authentic. `Invalid`
  copies the `principal` from a token that failed verification — the bearer's
  claim. Treat it as untrusted input.

Not reported: grants that pass verification, single-capability `CapabilityToken`s,
tombstones that arrive by `merge`, and `AccessController::revoke`.
````

**C6.2** `book/src/api/crypto.md`: insert after the paragraph that ends
`fails verification.` (in "Verifying Tokens"):

```markdown

> Added in 0.6.0 — not in published 0.5. Every failed `verify` / `verify_at`
> is offered to the verifier's token-audit sink as a `TokenEvent::GrantDenied`
> (`Expired { expires_at, now }` or `Invalid`); a grant that passes is not
> reported. See [Token Lifecycle Events](audit.md#token-lifecycle-events).
```

**C6.3** `book/src/guide/crdt.md`: insert before the line
`Merge is **union**, so a tombstoned issuance can never be resurrected by any`:

```markdown
> Added in 0.6.0 — not in published 0.5. With a token-audit sink installed
> (`state.with_token_audit_sink(sink)`), each `revoke_grant` is reported as a
> `TokenEvent::GrantRevoked` and each `is_grant_revoked` call as a
> `TokenEvent::RevocationChecked`. See
> [Token Lifecycle Events](../api/audit.md#token-lifecycle-events).

```

### C7 — `CHANGELOG.md`

Under `## [0.6.0] — Unreleased`, in the `### Added` list, insert this bullet
as the **first** item of that list:

```markdown
- Token-lifecycle audit events (sprint item A5, ADR-0004): a new
  `audit::TokenAuditSink` receives `TokenEvent`s — `GrantIssued`,
  `GrantDenied` (expired or invalid), `PolicyDenied`, `GrantRevoked`, and
  `RevocationChecked` — from the components that decide them. Install one with
  `with_token_audit_sink` on `CapabilityIssuer`, `GrantVerifier`, or
  `CrdtState`; `InMemoryAudit` implements the new trait. Events are offered
  after the outcome and a failing sink changes nothing. With no sink installed
  nothing is built, offered, or changed.
```

## Tests

All in `tests/token_lifecycle_audit.rs` (C4), plus five doc tests (on
`TokenEvent::timestamp`, `TokenAuditSink`, and
`CrdtState::with_token_audit_sink` — which run under default features — and on
`CapabilityIssuer::with_token_audit_sink` and
`GrantVerifier::with_token_audit_sink`, which run only with `crypto`). Each
test below lists every assertion it makes; a test that
omits one is not the contract's test.

| # | Test | Gate | Asserts |
|---|---|---|---|
| T1 | `grant_issuance_is_reported_with_the_token_fields` | — | one event; it is `GrantIssued`; `principal == alice`; `nonce == token.nonce == [7;16]`; `expires_at == Some(100) == token.expires_at`; `before <= timestamp <= after`; `timestamp()` equals the field |
| T2 | `every_grant_issuance_path_reports_exactly_one_event` | — | for each of `issue_grant`, `issue_grant_with_expiry`, `issue_grant_with_options`: exactly one event, `GrantIssued`, `principal == alice`, `nonce == token.nonce`, `expires_at == token.expires_at`; `issue_grant` → `None`; `issue_grant_with_expiry(100)` → `Some(100)` |
| T3 | `a_refused_issuance_reports_nothing` | — | `issue_grant` refuses a `[300]` partition and a `[1, 2]` partition (`Err(InvalidGrantPartition { .. })`), and a 65,536-byte principal, 65,536 capabilities, and a 65,536-byte capability id (`Err(CryptoVerificationFailed(_))`); every request is `Err`; no events — one input on each of the function's four refusal paths |
| T4 | `an_expired_grant_is_reported_once_with_both_instants` | — | `verify_at(token, 250)` → `Err(GrantExpired { expires_at: 100, now: 250 })`; one event; `GrantDenied` with `principal == alice`, `nonce == [7;16]`, `reason == Expired { expires_at: 100, now: 250 }`, `before <= timestamp <= after`, `timestamp()` equals the field |
| T5 | `every_other_denial_is_reported_as_invalid_with_the_error_text` | — | for each of: foreign issuer, corrupted signature, `[300]` partition, `[1, 2]` partition: `verify_at(token, 0)` is `Err(e)` and `e` is not `GrantExpired`; one event; `GrantDenied` with `principal == token.principal`, `nonce == token.nonce`, `reason == Invalid(e.to_string())` |
| T6 | `verify_reports_once_not_twice` | — | `verify(token)` → `GrantExpired { expires_at: 100, now }` with `now >= 100`; exactly one event |
| T7 | `a_passing_grant_is_not_reported` | — | `verify_at(token, 99)` is `Ok` and `verified.token() == &token`; `verify(token)` is `Ok`; no events |
| T8 | `a_denial_reports_the_claimed_principal_of_an_unverified_token` | — | after `token.principal = mallory`: `verify_at(token, 0)` is `Err`; one event; `GrantDenied` with `principal == mallory`, `nonce == [7;16]`, `reason` is `Invalid(_)` |
| T9 | `policy_refusal_is_reported_with_the_refused_capability_and_signs_nothing` | policy | result is `Err(GrantDeniedByPolicy { principal: "alice", capability: "manage" })`; one event; `PolicyDenied` with `principal == alice`, `capability == Some("manage")`, `before <= timestamp <= after`, `timestamp()` equals the field |
| T10 | `policy_refusal_for_an_absent_principal_names_the_first_requested_capability` | policy | result is `Err(GrantDeniedByPolicy { principal: "mallory", capability: "read" })`; one event; `PolicyDenied` with `principal == mallory`, `capability == Some("read")` |
| T11 | `policy_refusal_for_an_absent_principal_and_an_empty_request_has_no_capability` | policy | result is `Err(GrantDeniedByPolicy { principal: "mallory", capability: "" })`; one event; `PolicyDenied` with `principal == mallory`, `capability == None` |
| T12 | `a_successful_policy_issuance_reports_only_the_grant` | policy | exactly one event; `GrantIssued` with `principal == alice`, `nonce == token.nonce`, `expires_at == None` |
| T13 | `revoking_reports_once_per_call_even_when_already_tombstoned` | — | first `revoke_grant` → one `GrantRevoked { nonce }` with `before <= timestamp <= after` and `timestamp()` equal to the field; second call → still `Ok`, state still reports revoked; three events: `[GrantRevoked, GrantRevoked, RevocationChecked { revoked: true }]`, all with the nonce |
| T14 | `a_tombstone_check_reports_the_answer_either_way` | — | first check → one `RevocationChecked { nonce: [5;16], revoked: false }` with `before <= timestamp <= after` and `timestamp()` equal to the field; after revoking `[6;16]` and checking it → three events, the last `RevocationChecked { nonce: [6;16], revoked: true }` |
| T15 | `one_sink_records_a_grant_lifecycle_in_call_order` | — | after issue → verify(99) → revoke → check → verify(250): exactly four events in this order — `GrantIssued { alice, [7;16], Some(100) }`, `GrantRevoked { [7;16] }`, `RevocationChecked { [7;16], true }`, `GrantDenied { alice, [7;16], Expired { 100, 250 } }`; every `timestamp()` > 0 and equal to that event's `timestamp` field |
| T16 | `a_failing_sink_changes_no_outcome` | policy optional | with a sink that refuses everything: issuance is `Ok` and byte-identical (`to_bytes`) to a sink-less issuer's; `verify_at(99)` is `Ok`; `verify_at(250)` is `Err(GrantExpired { 100, 250 })`; `revoke_grant` is `Ok`; the check answers `true`; with `policy`, the refusal is `Err(GrantDeniedByPolicy { .. })`; the sink was offered exactly `4` events (`5` with `policy`) |
| T17 | `clones_of_a_state_share_its_sink` | — | revoking on a clone records; the original still answers `false`; two events: `GrantRevoked { [4;16] }`, then `RevocationChecked { [4;16], false }` |

## Constraints

- No new dependencies; `Cargo.toml` and `Cargo.lock` untouched.
- `// SPDX-License-Identifier: Apache-2.0` header on the new `.rs` file.
- Exhaustive `match` on every enum: no `_ =>` arm in library code.
- No `unwrap`, `expect`, `panic!`, or `todo!` in library code (tests and doc
  tests may use them). The two `.lock().unwrap()` calls added to
  `InMemoryAudit` mirror its existing `records` handling exactly.
- Every new public item has a doc comment with a summary line; every new
  public fallible-or-nontrivial function has a runnable `# Examples` block.
  Doc examples that need `crypto` live on items inside `src/crypto.rs`, which
  is only compiled with that feature — nothing in `src/audit.rs` or
  `src/crdt.rs` may link to or name a `crypto` item as an intra-doc link.
- The `std`-feature-off configuration must compile: every item that names
  `TokenAuditSink`, `TokenAuditHook`, or `emit_token_event` is
  `#[cfg(feature = "std")]`, field initializers included.
- No wire-format, signature, or error-enum change. `SchubertError` gains no
  variant.
- Files out of bounds are listed under **Files**.

## Completion

Each gate is ONE self-contained call. `<attempt>` starts at `1` and advances on
every retry of that gate (a retry never overwrites the failed attempt's log).
`target/gates/` is git-ignored (`git check-ignore target/gates/a5-1/test.log`
answers 0 once the directory exists).

```bash
bash -c 'set +e; G=target/gates/a5-1; mkdir -p "$G"; cargo fmt --all > "$G/fmt.log" 2>&1 && cargo fmt --all --check >> "$G/fmt.log" 2>&1; rc=$?; tail -5 "$G/fmt.log"; echo "fmt.log exit=$rc"; exit $rc'
bash -c 'set +e; G=target/gates/a5-1; mkdir -p "$G"; cargo test > "$G/test.log" 2>&1; rc=$?; grep -E "test result|FAILED|error|skipping|ignored|Running" "$G/test.log" | tail -30; echo "test.log exit=$rc"; exit $rc'
bash -c 'set +e; G=target/gates/a5-1; mkdir -p "$G"; cargo test --features crypto > "$G/test-crypto.log" 2>&1; rc=$?; grep -E "test result|FAILED|error|skipping|ignored|Running" "$G/test-crypto.log" | tail -30; echo "test-crypto.log exit=$rc"; exit $rc'
bash -c 'set +e; G=target/gates/a5-1; mkdir -p "$G"; cargo test --features crypto,policy > "$G/test-crypto-policy.log" 2>&1; rc=$?; grep -E "test result|FAILED|error|skipping|ignored|Running" "$G/test-crypto-policy.log" | tail -30; echo "test-crypto-policy.log exit=$rc"; exit $rc'
bash -c 'set +e; G=target/gates/a5-1; mkdir -p "$G"; cargo test --all-features > "$G/test-all.log" 2>&1; rc=$?; grep -E "test result|FAILED|error|skipping|ignored|Running" "$G/test-all.log" | tail -30; echo "test-all.log exit=$rc"; exit $rc'
bash -c 'set +e; G=target/gates/a5-1; mkdir -p "$G"; cargo clippy --all-targets -- -D warnings > "$G/clippy.log" 2>&1; rc=$?; tail -5 "$G/clippy.log"; echo "clippy.log exit=$rc"; exit $rc'
bash -c 'set +e; G=target/gates/a5-1; mkdir -p "$G"; cargo clippy --all-targets --all-features -- -D warnings > "$G/clippy-all.log" 2>&1; rc=$?; tail -5 "$G/clippy-all.log"; echo "clippy-all.log exit=$rc"; exit $rc'
bash -c 'set +e; G=target/gates/a5-1; mkdir -p "$G"; cargo doc --no-deps > "$G/doc.log" 2>&1; rc=$?; echo "doc.log exit=$rc"; echo "diagnostics naming src/audit.rs: $(grep -c "src/audit.rs" "$G/doc.log")"; grep -c "^warning: unresolved link\|^warning: this URL\|^warning: redundant" "$G/doc.log" | sed "s/^/all rustdoc warnings (pre-existing ones included): /"; test $rc -eq 0 -a "$(grep -c "src/audit.rs" "$G/doc.log")" -eq 0'
bash -c 'set +e; G=target/gates/a5-1; mkdir -p "$G"; RUSTDOCFLAGS="-D warnings" cargo doc --all-features --no-deps > "$G/doc-all.log" 2>&1; rc=$?; tail -5 "$G/doc-all.log"; echo "doc-all.log exit=$rc"; exit $rc'
bash -c 'set +e; G=target/gates/a5-1; mkdir -p "$G"; cargo check --target wasm32-unknown-unknown --no-default-features > "$G/wasm-nodefault.log" 2>&1; rc=$?; tail -5 "$G/wasm-nodefault.log"; echo "wasm-nodefault.log exit=$rc"; exit $rc'
bash -c 'set +e; G=target/gates/a5-1; mkdir -p "$G"; cargo check --target wasm32-unknown-unknown --features wasm > "$G/wasm-feature.log" 2>&1; rc=$?; tail -5 "$G/wasm-feature.log"; echo "wasm-feature.log exit=$rc"; exit $rc'
bash -c 'set +e; G=target/gates/a5-1; mkdir -p "$G"; mdbook build > "$G/mdbook.log" 2>&1; rc=$?; tail -5 "$G/mdbook.log"; echo "mdbook.log exit=$rc"; exit $rc'
```

Green is each producer's own exit status, echoed on the last line — never an
empty or filtered display. One gate is deliberately not `-D warnings`:
`cargo doc --no-deps` under default features is red at `7f9a0fc` for
pre-existing reasons (about twenty unresolved links in `src/lib.rs` to
feature-gated modules, and one in `src/crdt.rs:248`), all outside this unit's
file bounds — so that gate requires exit status 0 and **zero diagnostics
naming `src/audit.rs`**, and prints the total warning count for comparison.
The all-features rustdoc gate *is* `-D warnings`: it is green at `7f9a0fc` and
must stay green. A green total is reconciled with what ran: the
`token_lifecycle_audit` target is built and run in every configuration — cargo
does not skip it — and must report **13** tests passed under `--features
crypto`, **17** under `--features crypto,policy` and `--all-features`, and
`running 0 tests` under default features (its inner
`#![cfg(all(feature = "crypto", feature = "std"))]`). No test may be reported
`ignored` that the plan does not list as ignored.

Expected counts against the `7f9a0fc` baseline, as a cross-check only (the
gate is the exit status). All five doc tests run whenever `std` is on and the
item is compiled, so each configuration gains its integration tests plus five:

| Configuration | `7f9a0fc` | With this unit | Gain |
|---|---:|---:|---|
| default | 160 | **163** | +3 doc |
| `--features crypto` | 231 | **249** | +13 integration, +5 doc |
| `--features crypto,policy` | 263 | **285** | +17 integration, +5 doc |
| `--all-features` | 338 | **360** | +17 integration, +5 doc |

Finish with: files touched, each gate's exit line and count, and any
ambiguity resolved and how.

## Out of scope

- `CapabilityToken` (single-capability) issuance and signature verification.
- An event for a grant that passes verification.
- Events for tombstones arriving through `CrdtState::merge`, for
  `AccessController::revoke`, or for controller access decisions (already
  audited through `AuditSink`).
- Catching panics inside a sink; asynchronous or buffered sinks; a global or
  thread-local default sink.
- tsukoshi parity (A6), wire or signature changes, any `SchubertError`
  variant.
- The pre-existing dead `#[cfg(not(feature = "std"))] fn record` inside the
  `#[cfg(feature = "std")] impl AuditSink for InMemoryAudit` block
  (`src/audit.rs`): never compiled; left as it is.
