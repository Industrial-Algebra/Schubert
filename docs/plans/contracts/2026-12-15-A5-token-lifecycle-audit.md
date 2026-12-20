# Contract: A5 — Token-lifecycle audit events

**Date:** 2026-12-15
**Branch:** `feature/A5-token-lifecycle-audit` (off `develop` @ `7f9a0fc`)
**Sprint item:** Workstream A, item A5 (`docs/plans/2026-09-14-v0.6.0-sprint-plan.md`)
**Record:** ADR-0004 (`docs/adr/0004-token-lifecycle-audit.md`, written by this unit)
**Revision:** 12. Revision 2 followed contract review round 1 (gpt-6.3-astra,
thinking high: `NEEDS-REVISION — 3 P1 / 7 P2 / 2 P3`); revision 3 round 2
(`2 P1 / 7 P2 / 4 P3`); revision 4 round 3 (`2 P1 / 5 P2 / 2 P3`); revision 5
round 4 (`2 P1 / 2 P2 / 2 P3`); revision 6 round 5 (`2 P1 / 2 P2 / 3 P3`);
revision 7 round 6 (`3 P1 / 3 P2 / 3 P3`); revision 8 round 7 (`3 P1 / 2 P2 /
3 P3`); revision 9 round 8 (`5 P1 / 4 P2 / 4 P3`); revision 10 round 9 (`2 P1 /
6 P2 / 3 P3`); revision 11 round 10 (`1 P1 / 7 P2 / 4 P3`); revision 12 round 11
(`1 P1 / 4 P2 / 5 P3`). Every finding of all eleven rounds was reproduced on
the tree
under review before it was adopted; none was rejected. What changed and why: [Revision 2 notes](#revision-2-notes),
[Revision 3 notes](#revision-3-notes), [Revision 4 notes](#revision-4-notes),
[Revision 5 notes](#revision-5-notes), [Revision 6 notes](#revision-6-notes),
[Revision 7 notes](#revision-7-notes),
[Revision 8 notes](#revision-8-notes),
[Revision 9 notes](#revision-9-notes),
[Revision 10 notes](#revision-10-notes),
[Revision 11 notes](#revision-11-notes),
[Revision 12 notes](#revision-12-notes).

## Unit / Depends on / Followed by

- **Unit:** A5 — token-lifecycle audit hooks.
- **Depends on:** A1 (`VerifiedGrant`, PR #64, merged), A3 (partition validation, PR #63, merged).
- **Followed by:** A6 (tsukoshi parity — no wire change here, so A6 needs nothing from this unit).

## Goal

`audit.rs` records access *decisions* and is blind to the token layer: a grant
is issued, refused by policy, denied as expired, or tombstoned, and nothing is
recorded. This unit makes the components that decide those transitions offer
each one to an injected sink, with the same two rules the decision audit
already keeps: the outcome is decided first, and a failing sink changes no
result. With no sink installed nothing is offered, no outcome changes, and
no event payload is built.

An event repeats text that comes from the caller — a grant's claimed
principal, a policy request — and a caller can hand the crate a grant of any
size. So every text an event carries is bounded before the event exists: whole
when the crate had already bounded it, otherwise cut to a fixed head.

## Claims this contract rests on (each read at its definition site)

1. `AuditSink` is `#[cfg(feature = "std")]`, `Send + Sync`, synchronous, and
   returns `crate::error::Result<()>` (`src/audit.rs:68–75`).
2. The controller offers the decision **after** computing it and discards the
   sink's result (`let _ = sink.record(...)`), under `cfg(feature = "std")`
   (`src/controller.rs:321–333`).
3. `CapabilityIssuer::issue_grant_with_options` is the only place a grant is
   signed (`src/crypto.rs:262–309`); `issue_grant` and
   `issue_grant_with_expiry` delegate to it.
4. `issue_grant_under_policy` is the only production caller of
   `GrantPolicy::may_issue` (`src/crypto.rs:995`); every other caller is a
   unit test (`src/crypto.rs:2135, 2157, 2173, 2186`).
5. **Corrected in revision 2.** `GrantVerifier::verify` reads the system
   clock, applies `?` to a clock failure, and only then calls `verify_at`
   (`src/crypto.rs:747–753`). A clock failure therefore returns `Err`
   without reaching `verify_at`: a hook on `verify_at` alone does not report
   it.
6. `verify_at` checks wire limits, then partitions, then the signature, then
   expiry (`src/crypto.rs:766–820`). `GrantExpired` is returned only after the
   signature verified; every other `Err` is returned before that.
7. `CrdtState` derives `Debug, Clone` (`src/crdt.rs:128`); `is_grant_revoked`
   is defined at `src/crdt.rs:265` and has no callers outside tests.
8. `CapabilityIssuer` and `GrantVerifier` derive `Debug` (`src/crypto.rs:120`,
   `:710`); `CapabilityVerifier` shares the literal `Ok(Self { verifying_key })`
   with `GrantVerifier::new` (`src/crypto.rs:337` and `:731`).
9. `now_millis()` is `pub(crate)` (`src/principal.rs:165`) and returns **0**
   when it has no reading: on wasm32, without `std`, or when the system clock
   is before the Unix epoch (`src/principal.rs:172`, `:176`).
10. CI's wasm job runs `cargo check --target wasm32-unknown-unknown
    --no-default-features` and `--features wasm` (`.github/workflows/ci.yml:158,
    :161`) — the `std`-feature-off configuration is a gate. `crdt.rs` is
    compiled there; `crypto.rs` is not.
11. `SchubertError` is not `#[non_exhaustive]` and has 25 variants
    (`src/error.rs:17–…`), none feature-gated; this unit adds none.
12. `GrantPolicy::may_issue` fails only with `GrantDeniedByPolicy { principal,
    capability }`, `capability` being the first refused id, or the first
    requested id, or `""` for an empty request by an absent principal
    (`src/crypto.rs:936–967`).
13. `InMemoryAudit::records` takes its lock with `.lock().unwrap()`
    (`src/audit.rs:99`). This unit adds no such call.
14. `GrantToken`'s fields are public (`src/crypto.rs:502`), so a caller can
    present a grant naming a principal, a capability id, a capability count,
    or a partition of any size. The wire limits are enforced by the verifier,
    not by the type — and `InvalidGrantPartition`'s `Display` prints the whole
    partition (`src/error.rs:54–57`).
15. Four doctests are `ignored` at `7f9a0fc` under `--all-features`:
    `src/axum.rs - axum::AuthPrincipal (line 49)`,
    `src/composition.rs - composition (line 22)`,
    `src/controller.rs - controller::AccessController::check_batch (line 720)`,
    and `src/lib.rs - axum (line 137)`. Under default features only the
    `composition` one runs that way.
16. `cargo doc --no-deps` under default features exits 0 at `7f9a0fc` with
    exactly 20 unresolved links: 19 in `src/lib.rs` and one to
    `crate::crypto::GrantToken` in `src/crdt.rs`. With `--no-default-features`
    it exits 0 with those 20 plus two to `AuditSink` in `src/audit.rs`.
17. `cargo test --doc --no-default-features` is red at `7f9a0fc` for a
    pre-existing reason: 16 passed, 1 failed (`src/audit.rs - audit`, the
    module example, which uses the `std`-gated sink), 1 ignored. Debt, not
    this unit's — but it must not get worse.

## Files

Create:

- `src/audit.rs` — extend (additions only, plus two fields on `InMemoryAudit`
  and one paragraph of module docs). New public items: `BoundedText`,
  `TokenDenial`, `TokenEvent`, `TokenAuditSink`.
- `src/crypto.rs` — extend. One field each on `CapabilityIssuer` and
  `GrantVerifier`; one builder each; `verify` routes through a private
  clock seam; `verify_at` wraps the old body (renamed `check_grant`) to audit
  denials; `issue_grant_under_policy` reports refusals; `may_issue`'s body is
  replaced by a behavior-identical delegation to a new private `refusal`; one
  unit test is appended to `mod tests`.
- `src/crdt.rs` — extend (one field on `CrdtState`, one builder, hooks in
  `revoke_grant` and `is_grant_revoked`).
- `tests/token_lifecycle_audit.rs` — new.
- `docs/adr/0004-token-lifecycle-audit.md` — new.
- `book/src/api/audit.md`, `book/src/api/crypto.md`, `book/src/guide/crdt.md`
  — extend.
- `CHANGELOG.md` — one bullet.

Out of bounds: `src/controller.rs`, `src/error.rs`, `src/axum.rs`, `src/wasm.rs`,
`src/lib.rs`, `schubert-tsukoshi/`, `Cargo.toml`, `Cargo.lock`, every other
file.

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
//! with a token-audit sink (`TokenAuditSink`) — an issuer, a grant verifier,
//! or the grant CRDT — offers every transition it decides to the sink as a
//! `TokenEvent`: issued, denied (expired or invalid), refused by policy,
//! revoked, and every tombstone check. There too the outcome is decided first,
//! and a failing sink changes no result.
```

`TokenAuditSink` is plain code here on purpose. The module docs are not
gated, the trait needs `std`, and an ungated intra-doc link to it would be one
of the unresolved links this unit must not add (C1.4 keeps to the same rule).

**C1.2** Imports: insert directly after `use crate::principal::PrincipalId;`:

```rust
#[cfg(feature = "std")]
use crate::principal::now_millis;
#[cfg(feature = "std")]
use std::sync::Arc;
```

**C1.3** `InMemoryAudit` — replace the struct definition with (the blank line that follows it at `7f9a0fc` stays):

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
/// Text carried by a [`TokenEvent`]: whole, or cut to a fixed bound.
///
/// Every text an event carries is one of two kinds:
///
/// - **Whole**, because the crate had already bounded it before the event
///   was built — the principal of a grant it signed, or of a grant whose
///   signature it verified.
/// - **Cut** to [`MAX_BYTES`](Self::MAX_BYTES), because nothing had bounded
///   it: the principal a *failed* grant claims, the error text of its
///   refusal, or what a policy request named. A caller can hand the crate a
///   grant or a request carrying text of any size, so the event keeps a head
///   of it and nothing more.
///
/// [`original_bytes`](Self::original_bytes) is the length of the text before
/// it was cut, so a reader can tell a five-byte name from the head of a
/// five-megabyte one; [`is_truncated`](Self::is_truncated) says which.
///
/// # Examples
///
/// ```
/// # use schubert::audit::BoundedText;
/// let whole = BoundedText::whole("alice");
/// assert_eq!((whole.text.as_str(), whole.original_bytes), ("alice", 5));
/// assert!(!whole.is_truncated());
///
/// assert_eq!(BoundedText::MAX_BYTES, 256);
/// let cut = BoundedText::head_of(&"p".repeat(296));
/// assert_eq!(cut.text.len(), 256);
/// assert_eq!(cut.original_bytes, 296);
/// assert!(cut.is_truncated());
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct BoundedText {
    /// The text kept: all of it, or its first `MAX_BYTES` bytes.
    pub text: String,
    /// The byte length of the text before any cut.
    pub original_bytes: usize,
}

impl BoundedText {
    /// The most an event keeps of a text that nothing else has bounded.
    pub const MAX_BYTES: usize = 256;

    /// Keep `text` whole — for a text the crate has already bounded.
    ///
    /// # Examples
    ///
    /// ```
    /// # use schubert::audit::BoundedText;
    /// let long = BoundedText::whole("p".repeat(300));
    /// assert_eq!(long.text.len(), 300);
    /// assert!(!long.is_truncated());
    /// ```
    pub fn whole(text: impl Into<String>) -> Self {
        let text = text.into();
        let original_bytes = text.len();
        Self { text, original_bytes }
    }

    /// Keep at most [`MAX_BYTES`](Self::MAX_BYTES) bytes of `text`, cut on a
    /// character boundary: a character that does not fit is left out whole.
    ///
    /// # Examples
    ///
    /// ```
    /// # use schubert::audit::BoundedText;
    /// // 255 one-byte characters, then a two-byte one that no longer fits.
    /// let text = format!("{}é{}", "a".repeat(255), "z".repeat(50));
    /// let cut = BoundedText::head_of(&text);
    /// assert_eq!(cut.text, "a".repeat(255));
    /// assert_eq!(cut.original_bytes, 307);
    /// ```
    pub fn head_of(text: &str) -> Self {
        Self::cut(text, Self::MAX_BYTES)
    }

    /// [`head_of`](Self::head_of) of `value` as it renders, without rendering
    /// all of it first: only the head is ever built.
    ///
    /// The result is a prefix of the rendered text. A `Display` hands its text
    /// over in pieces, and once one piece has been cut — a character that does
    /// not fit is left out whole — nothing after it is kept, whatever would
    /// still fit.
    ///
    /// Only the kept bytes are built, which presumes the `Display` streams its
    /// text instead of building it first. The errors grant verification
    /// returns do.
    ///
    /// # Examples
    ///
    /// ```
    /// # use schubert::audit::BoundedText;
    /// let rendered = BoundedText::head_of_rendered(&format_args!("{}-{}", "read", 7));
    /// assert_eq!(rendered, BoundedText::whole("read-7"));
    ///
    /// // 255 one-byte characters; then a two-byte one that does not fit; then
    /// // a piece that would. The head ends at the cut.
    /// struct Pieces<'a>(&'a [&'a str]);
    /// impl core::fmt::Display for Pieces<'_> {
    ///     fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    ///         for piece in self.0 {
    ///             f.write_str(piece)?;
    ///         }
    ///         Ok(())
    ///     }
    /// }
    /// let long = "a".repeat(255);
    /// let cut = BoundedText::head_of_rendered(&Pieces(&[&long, "é", "z"]));
    /// assert_eq!(cut.text, long);
    /// assert_eq!(cut.original_bytes, 258);
    /// ```
    pub fn head_of_rendered(value: &impl core::fmt::Display) -> Self {
        /// A writer that keeps the head of what it is given and counts the rest.
        struct Head {
            text: String,
            budget: usize,
            original_bytes: usize,
        }
        impl core::fmt::Write for Head {
            fn write_str(&mut self, piece: &str) -> core::fmt::Result {
                let kept = BoundedText::cut(piece, self.budget);
                self.text.push_str(&kept.text);
                // A cut piece ends the head. Nothing after it is kept, or the
                // head would splice together text that was never adjacent.
                if kept.is_truncated() {
                    self.budget = 0;
                } else {
                    self.budget -= kept.text.len();
                }
                self.original_bytes += kept.original_bytes;
                Ok(())
            }
        }
        let mut head = Head {
            text: String::new(),
            budget: Self::MAX_BYTES,
            original_bytes: 0,
        };
        // Writing to a string cannot fail. An error here is the value's own
        // `Display` giving up, and the head written so far is kept.
        let _ = core::fmt::write(&mut head, format_args!("{value}"));
        Self {
            text: head.text,
            original_bytes: head.original_bytes,
        }
    }

    /// Whether the original text was longer than what is kept.
    ///
    /// # Examples
    ///
    /// ```
    /// # use schubert::audit::BoundedText;
    /// assert!(!BoundedText::whole("alice").is_truncated());
    /// assert!(BoundedText::head_of(&"p".repeat(300)).is_truncated());
    /// ```
    pub fn is_truncated(&self) -> bool {
        self.original_bytes > self.text.len()
    }

    /// The first `budget` bytes of `text`, ending on a character boundary;
    /// `original_bytes` is the length of what was offered, not of what is kept.
    fn cut(text: &str, budget: usize) -> Self {
        let mut end = text.len().min(budget);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        Self {
            text: text[..end].to_owned(),
            original_bytes: text.len(),
        }
    }
}

/// Why a grant failed verification.
///
/// `Expired` is the expected, non-adversarial denial (ADR-0001); everything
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
    /// Any other verification failure. `reason` is the returned error as it
    /// renders, cut to [`BoundedText::MAX_BYTES`]: the error for a malformed
    /// grant quotes the grant, and the grant is the bearer's to size.
    Invalid {
        /// The head of the returned error's text.
        reason: BoundedText,
    },
}

/// One transition in a grant's lifecycle, offered to a token-audit sink
/// (`TokenAuditSink`).
///
/// Every event is offered **after** the outcome it describes is decided, so a
/// sink can neither cause nor prevent it. `timestamp` is the crate's reading
/// of the wall clock at that moment, in Unix milliseconds as on
/// [`DecisionRecord::timestamp`]. It is `0` when the crate has no reading —
/// on wasm32, or when the system clock is before the Unix epoch.
///
/// What an event establishes about a grant depends on how far the grant got:
///
/// - [`TokenEvent::GrantIssued`], [`TokenEvent::GrantRevoked`] and
///   [`TokenEvent::RevocationChecked`] are facts about something this process
///   did.
/// - [`TokenEvent::GrantDenied`] with [`TokenDenial::Expired`] is offered only
///   after the signature verified (ADR-0001 rule 2), so its `principal` is
///   authentic, and is carried whole.
/// - [`TokenEvent::GrantDenied`] with [`TokenDenial::Invalid`] carries the
///   `principal` a token that **failed** verification claimed, and the
///   `nonce` it carried. They are the bearer's claim, not established fact.
///   The principal is cut to [`BoundedText::MAX_BYTES`], but it is still
///   untrusted input: a sink must escape it and never read it as an
///   instruction.
/// - [`TokenEvent::PolicyDenied`] carries what the request named, equally
///   unvalidated at that point and equally cut.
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
        /// The principal the grant names: whole when `reason` is `Expired`,
        /// cut to [`BoundedText::MAX_BYTES`] otherwise (see the type
        /// documentation).
        principal: BoundedText,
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
        /// The principal the request was made for — as requested, not yet
        /// validated, cut to [`BoundedText::MAX_BYTES`].
        principal: BoundedText,
        /// The capability the returned
        /// [`GrantDeniedByPolicy`](crate::SchubertError::GrantDeniedByPolicy)
        /// names, as requested and cut to [`BoundedText::MAX_BYTES`] — an empty
        /// name included. `None` only when the request named no capabilities,
        /// which is refused only for a principal absent from the policy.
        capability: Option<BoundedText>,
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
    /// # use schubert::audit::TokenEvent;
    /// let event = TokenEvent::GrantRevoked { nonce: [7u8; 16], timestamp: 1_700_000_000_000 };
    /// assert_eq!(event.timestamp(), 1_700_000_000_000);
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
/// Fail-open is about the *result*, and only that. The call is synchronous, so
/// a slow sink delays the caller. A panic inside a sink is not caught: it
/// unwinds the caller, after whatever the operation had already done — a
/// tombstone, for instance, is already in place.
///
/// Install one with `with_token_audit_sink` on the audited component — an
/// issuer, a grant verifier, or a grant CRDT. Components can share one sink
/// (pass the same `Arc`), which is how a single trail records a grant's whole
/// lifecycle.
///
/// A sink is `Send`, `Sync`, `UnwindSafe` and `RefUnwindSafe`. The last two
/// keep the components that hold a sink `UnwindSafe` and `RefUnwindSafe`, as
/// they were before a sink could be installed; a sink without them does not
/// meet the trait. A sink that holds a bare `dyn Fn` callback is one that does
/// not: `dyn Fn` is not `UnwindSafe`. That is the price of the two bounds.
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
pub trait TokenAuditSink: Send + Sync + std::panic::UnwindSafe + std::panic::RefUnwindSafe {
    /// Record a token-lifecycle event.
    ///
    /// # Errors
    ///
    /// Whatever the sink cannot swallow itself. The caller discards it: the
    /// outcome the event describes has already been decided.
    ///
    /// # Examples
    ///
    /// ```
    /// use schubert::audit::{InMemoryAudit, TokenAuditSink, TokenEvent};
    ///
    /// let audit = InMemoryAudit::new();
    /// let event = TokenEvent::GrantRevoked { nonce: [7u8; 16], timestamp: 0 };
    /// audit.record_token(&event)?;
    /// assert_eq!(audit.token_events(), [event]);
    /// # Ok::<(), schubert::SchubertError>(())
    /// ```
    fn record_token(&self, event: &TokenEvent) -> Result<()>;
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
/// The event — timestamp included — is built only when a sink is installed:
/// the closure is not called otherwise. A sink's error is discarded; the
/// caller has already decided its outcome.
#[cfg(feature = "std")]
pub(crate) fn emit_token_event(hook: &TokenAuditHook, event: impl FnOnce(u64) -> TokenEvent) {
    if let Some(sink) = &hook.0 {
        let _ = sink.record_token(&event(now_millis()));
    }
}

#[cfg(feature = "std")]
impl InMemoryAudit {
    /// Return every token-lifecycle event recorded, in order.
    ///
    /// # Examples
    ///
    /// ```
    /// use schubert::audit::{InMemoryAudit, TokenAuditSink, TokenEvent};
    ///
    /// let audit = InMemoryAudit::new();
    /// assert!(audit.token_events().is_empty());
    /// audit.record_token(&TokenEvent::GrantRevoked { nonce: [0u8; 16], timestamp: 0 })?;
    /// assert_eq!(audit.token_events().len(), 1);
    /// # Ok::<(), schubert::SchubertError>(())
    /// ```
    pub fn token_events(&self) -> Vec<TokenEvent> {
        // A poisoned lock still holds everything recorded before the panic:
        // read through the poison rather than drop it.
        self.token_events
            .lock()
            .map(|events| events.clone())
            .unwrap_or_else(|poisoned| poisoned.into_inner().clone())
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
    fn record_token(&self, event: &TokenEvent) -> Result<()> {
        // A poisoned lock means a thread panicked while recording. Audit is
        // fail-open: this event is dropped, rather than the caller panicked at.
        if let Ok(mut events) = self.token_events.lock() {
            events.push(event.clone());
        }
        Ok(())
    }
}

#[cfg(all(test, feature = "std"))]
mod token_audit_tests {
    use super::*;

    #[test]
    fn a_poisoned_lock_still_yields_what_was_recorded() {
        let audit = InMemoryAudit::new();
        for nonce in [7u8, 9u8, 11u8] {
            audit
                .record_token(&TokenEvent::GrantRevoked {
                    nonce: [nonce; 16],
                    timestamp: u64::from(nonce),
                })
                .expect("recorded");
        }
        let before = audit.token_events();
        assert_eq!(before.len(), 3);
        assert!(before.windows(2).all(|pair| pair[0] != pair[1]));

        // Poison the lock: panic while holding it.
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _held = audit.token_events.lock().expect("not poisoned yet");
            panic!("poison the lock");
        }));
        assert!(caught.is_err());
        assert!(audit.token_events.lock().is_err(), "the lock is poisoned");

        // Everything recorded before the poison is still there, in order.
        assert_eq!(audit.token_events(), before);

        // A write after the poison is fail-open: it succeeds and changes nothing.
        audit
            .record_token(&TokenEvent::GrantRevoked {
                nonce: [13u8; 16],
                timestamp: 13,
            })
            .expect("a poisoned lock does not fail the caller");
        assert_eq!(audit.token_events(), before);
    }
}

#[cfg(test)]
mod bounded_text_tests {
    use super::BoundedText;
    use core::fmt;

    /// The doc example on `head_of_rendered` states the property with a
    /// `Display` that hands its text over in three pieces. This test holds the
    /// implementation to it, so that correctness does not depend on the shape
    /// of an example: `format_args!` merges a trailing literal into the piece
    /// before it, and an input folded that way cannot tell a splice from a
    /// prefix.
    #[test]
    fn nothing_after_a_cut_piece_is_kept_whatever_would_still_fit() {
        struct Pieces<'a>(&'a [&'a str]);
        impl fmt::Display for Pieces<'_> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                for piece in self.0 {
                    f.write_str(piece)?;
                }
                Ok(())
            }
        }

        let long = "a".repeat(255);
        let cut = BoundedText::head_of_rendered(&Pieces(&[&long, "é", "z"]));
        assert_eq!(cut.text, long);
        assert_eq!(cut.original_bytes, 258);

        // A longer tail after the cut changes nothing.
        let cut = BoundedText::head_of_rendered(&Pieces(&[&long, "é", "zz"]));
        assert_eq!(cut.text, long);
        assert_eq!(cut.original_bytes, 259);

        // And when everything fits, every piece is kept, one after the other.
        let kept = BoundedText::head_of_rendered(&Pieces(&["ab", "c"]));
        assert_eq!(kept.text, "abc");
        assert_eq!(kept.original_bytes, 3);
        assert!(!kept.is_truncated());

        // Exactly the budget is the whole text; one byte more is cut whole.
        let full = "a".repeat(256);
        let kept = BoundedText::head_of_rendered(&Pieces(&[&full]));
        assert_eq!(kept.text, full);
        assert_eq!(kept.original_bytes, 256);
        assert!(!kept.is_truncated());
        let cut = BoundedText::head_of_rendered(&Pieces(&[&full, "b"]));
        assert_eq!(cut.text, full);
        assert_eq!(cut.original_bytes, 257);

        // A two-byte character that fits is kept, and what comes after it and
        // does not fit is not — in its own piece or in the same one.
        let mut expected = "a".repeat(254);
        expected.push('é');
        let cut = BoundedText::head_of_rendered(&Pieces(&[&"a".repeat(254), "éz"]));
        assert_eq!(cut.text, expected);
        assert_eq!(cut.original_bytes, 257);
        let mut same_piece = "a".repeat(254);
        same_piece.push_str("éz");
        let cut = BoundedText::head_of(&same_piece);
        assert_eq!(cut.text, expected);
        assert_eq!(cut.original_bytes, 257);

        // The same through the writer, with more shapes of piece.
        let render = |pieces: &[&str]| BoundedText::head_of_rendered(&Pieces(pieces));

        // A whole two-byte piece that fits has its bytes taken off the budget
        // before the next piece is measured; here that next piece does not fit.
        let base = "a".repeat(254);
        let cut = render(&[&base, "é", "z"]);
        assert_eq!(cut.text, base + "é");
        assert_eq!(cut.original_bytes, 257);
        assert!(cut.is_truncated());

        // One byte less, and all three fit.
        let base = "a".repeat(253);
        let kept = render(&[&base, "é", "z"]);
        assert_eq!(kept.text, base + "éz");
        assert_eq!(kept.original_bytes, 256);
        assert!(!kept.is_truncated());

        // A piece that is partly kept ends the head, though a byte is left over
        // that a later piece would fit into.
        let base = "a".repeat(253);
        let cut = render(&[&base, "é€", "z"]);
        assert_eq!(cut.text, base + "é");
        assert_eq!(cut.original_bytes, 259);
        assert!(cut.is_truncated());

        // An empty piece is not a cut.
        let base = "a".repeat(255);
        let cut = render(&[&base, "", "ab"]);
        assert_eq!(cut.text, base + "a");
        assert_eq!(cut.original_bytes, 257);
        assert!(cut.is_truncated());

        // The cut steps back over a whole character, whatever its length: two
        // bytes into a three-byte one, three into a four-byte one.
        let mut text = "a".repeat(254);
        text.push('€');
        let cut = BoundedText::head_of(&text);
        assert_eq!(cut.text, "a".repeat(254));
        assert_eq!(cut.original_bytes, 257);
        let mut text = "a".repeat(253);
        text.push('𝄞');
        let cut = BoundedText::head_of(&text);
        assert_eq!(cut.text, "a".repeat(253));
        assert_eq!(cut.original_bytes, 257);
        let cut = render(&[&"a".repeat(254), "€", "z"]);
        assert_eq!(cut.text, "a".repeat(254));
        assert_eq!(cut.original_bytes, 258);

        // All of it in one statement, for every width of character and every
        // offset a cut can land at: the head is the longest prefix of the
        // pieces joined together that fits in the bound and ends on a
        // character boundary, and `original_bytes` is the length of the whole.
        let longest_prefix = |pieces: &[&str]| {
            let all = pieces.concat();
            let mut end = all.len().min(256);
            while !all.is_char_boundary(end) {
                end -= 1;
            }
            (all[..end].to_owned(), all.len(), end < all.len())
        };
        let check = |pieces: &[&str]| {
            let (text, original_bytes, truncated) = longest_prefix(pieces);
            let head = render(pieces);
            assert_eq!(head.text, text, "{pieces:?}");
            assert_eq!(head.original_bytes, original_bytes, "{pieces:?}");
            assert_eq!(head.is_truncated(), truncated, "{pieces:?}");
            let whole = BoundedText::head_of(&pieces.concat());
            assert_eq!(whole.text, text, "{pieces:?}");
            assert_eq!(whole.original_bytes, original_bytes, "{pieces:?}");
            assert_eq!(whole.is_truncated(), truncated, "{pieces:?}");
        };
        for (wide, width) in [("é", 2), ("€", 3), ("𝄞", 4)] {
            // The character fits exactly at the bound, then one more byte; and
            // one byte less, so that it and what follows all fit.
            let base = "a".repeat(256 - width);
            check(&[&base, wide, "z"]);
            let base = "a".repeat(255 - width);
            check(&[&base, wide, "z"]);
            // The cut lands 1, 2, ... bytes into the character, in a piece of
            // its own and after zero, one or two kept bytes of the same
            // piece, with a piece after it that would still fit in what was
            // left over, and once with an empty piece in between.
            for into in 1..width {
                for kept in 0..3 {
                    let base = "a".repeat(256 - into - kept);
                    let mut piece = "a".repeat(kept);
                    piece.push_str(wide);
                    check(&[&base, &piece, "z"]);
                    check(&[&base, &piece, "yz"]);
                    check(&[&base, &piece, "", "z"]);
                }
                // A narrower character after the one that does not fit, in
                // the same piece: still a cut, and the head still closed.
                let base = "a".repeat(256 - into);
                let mut piece = wide.to_owned();
                piece.push('a');
                check(&[&base, &piece, "z"]);
                let mut piece = "a".to_owned();
                piece.push_str(wide);
                piece.push('a');
                let base = "a".repeat(255 - into);
                check(&[&base, &piece, "yz"]);
            }
            // A cut, then an empty piece, then a piece that would fit in what
            // the cut left over: the empty piece reopens nothing.
            let full = "a".repeat(256);
            check(&[&full, wide, "", "z"]);
            for left in 1..width {
                let base = "a".repeat(256 - left);
                check(&[&base, wide, "", "z"]);
            }
            // A whole piece that mixes the character with ASCII, in either
            // order, charged by its bytes: at exact fit, and with one byte to
            // spare for the piece after it.
            let mut ascii_first = "a".to_owned();
            ascii_first.push_str(wide);
            let mut char_first = wide.to_owned();
            char_first.push('a');
            for mixed in [&ascii_first, &char_first] {
                let base = "a".repeat(255 - width);
                check(&[&base, mixed, "z"]);
                let base = "a".repeat(254 - width);
                check(&[&base, mixed, "z"]);
            }
        }
        // Empty pieces at the very start are not a cut either.
        check(&["", "a"]);
        check(&["", "", "a"]);
        check(&["", "é", "z"]);
        let full = "a".repeat(256);
        check(&["", "", &full, "z"]);

        // Two wide characters, or a wide one and an ASCII one, in a single
        // whole piece — every ordered pair from `a`, `é`, `€` and `𝄞`,
        // sixteen — charged by their bytes, at exact fit and with one and
        // two bytes to spare for the pieces after it.
        for first in ["a", "é", "€", "𝄞"] {
            for second in ["a", "é", "€", "𝄞"] {
                let piece = [first, second].concat();
                for spare in 0..3 {
                    let base = "a".repeat(256 - spare - piece.len());
                    check(&[&base, &piece, "z"]);
                    check(&[&base, &piece, "a"]);
                }
            }
        }

        // Round 11. A cut inside the first piece that is not empty — with an
        // empty piece before it and without — when that piece ends in a
        // character that does not fit, and a narrower piece follows.
        //
        // Round 12. A renderer may hand its text over one character at a
        // time — `write_char` — or mix that with `write_str`. The head must
        // not depend on which. Every named case from here on goes through
        // three renderers against the same oracle: one that writes every
        // character on its own, one that writes the even pieces so and the
        // odd pieces whole, and one the other way round — so that characters
        // follow a string, and a string follows characters, in both.
        struct Chars<'a>(&'a [&'a str], u8);
        impl fmt::Display for Chars<'_> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                for (n, piece) in self.0.iter().enumerate() {
                    let by_char = match self.1 {
                        0 => true,
                        1 => n % 2 == 0,
                        _ => n % 2 == 1,
                    };
                    if by_char {
                        for c in piece.chars() {
                            fmt::Write::write_char(f, c)?;
                        }
                    } else {
                        f.write_str(piece)?;
                    }
                }
                Ok(())
            }
        }
        let check_chars = |pieces: &[&str], modes: &[u8]| {
            let (text, original_bytes, truncated) = longest_prefix(pieces);
            for mode in modes {
                let head = BoundedText::head_of_rendered(&Chars(pieces, *mode));
                assert_eq!(head.text, text, "{pieces:?} through write_char, mode {mode}");
                assert_eq!(head.original_bytes, original_bytes, "{pieces:?} through write_char, mode {mode}");
                assert_eq!(head.is_truncated(), truncated, "{pieces:?} through write_char, mode {mode}");
            }
        };
        let both = |pieces: &[&str]| {
            check(pieces);
            check_chars(pieces, &[0, 1, 2]);
        };
        for (wide, width) in [("é", 2usize), ("€", 3), ("𝄞", 4)] {
            for spare in 0..=width + 1 {
                let mut first = "a".repeat(256 - spare);
                first.push_str(wide);
                both(&[&first, "z"]);
                both(&["", &first, "z"]);
                both(&[&first, "z", "y"]);
                both(&[&first]);
            }
            // A first piece of wide characters only, at exact fit and around
            // it, alone and with ASCII before or after the wide characters.
            for total in 248..=258 {
                let first = wide.repeat(total / width);
                both(&[&first, "z"]);
                both(&[&first, "a"]);
                both(&["", &first, "z"]);
                let mixed = [first.as_str(), "ab"].concat();
                both(&[&mixed, "z"]);
                let mixed = ["ab", first.as_str()].concat();
                both(&[&mixed, "z"]);
            }
        }
        // The original length and the length that was discarded are counted
        // in full, whatever their size: around the boundaries of eight,
        // sixteen and twenty-four bits, for each of the two — in one piece,
        // and up to 131,072 also in halves and in blocks of 128 bytes.
        for n in [
            254usize,
            255,
            256,
            257,
            511,
            512,
            513,
            65_534,
            65_535,
            65_536,
            65_537,
            65_538,
            65_791,
            65_792,
            65_793,
            131_071,
            131_072,
            16_777_215,
            16_777_216,
            16_780_671,
            16_780_672,
            16_780_673,
        ] {
            let long = "a".repeat(n);
            check(&[&long, "z"]);
            check(&["", &long]);
            check(&[&long]);
            if n > 131_072 {
                continue;
            }
            if n % 2 == 0 {
                let half = "a".repeat(n / 2);
                check(&[&half, &half, "z"]);
            }
            if n % 128 == 0 {
                let blocks: Vec<String> = (0..n / 128).map(|_| "a".repeat(128)).collect();
                let borrowed: Vec<&str> = blocks.iter().map(String::as_str).collect();
                check(&borrowed);
            }
        }
        for count in [254usize, 255, 256, 257, 300, 1_000] {
            let many = vec!["a"; count];
            check(&many);
            let mut pieces = vec![""; count];
            pieces.push("az");
            check(&pieces);
        }
        // Line endings, spaces, marks and characters that print as nothing
        // are kept as they are: alone, first, last, between, and cut at
        // every byte inside them.
        for piece in [
            "a\n",
            "a\r\n",
            "a\nb",
            "\n",
            "\r\n",
            "\n\n",
            "\t",
            "a\tb",
            "a\0b",
            "\0",
            " ",
            "a ",
            " a",
            "a\u{7f}b",
            "a\u{80}b",
            "a\u{10ffff}b",
            "é\n",
            "\n𝄞",
            "a\r",
            "\r",
            "\ra",
            "a\rb",
            "\r\r",
            "\u{feff}a",
            "a\u{feff}",
            "\u{feff}",
            "a\u{feff}b",
            "a\u{85}b",
            "a\u{3000}b",
            "a\u{200b}b",
            "e\u{301}",
            "a\u{3164}b",
        ] {
            both(&[piece, "b"]);
            both(&[piece]);
            both(&["a", piece, "b"]);
            both(&["", piece, "", "b"]);
            for into in 1..piece.len() {
                let base = "a".repeat(256 - into);
                check(&[&base, piece, "b"]);
            }
        }

        // And not case by case. Rounds 6 to 11 each added the cases the
        // round before had missed, and each time a neighbour of the new
        // cases survived the next review. So the last word is an
        // enumeration, and then a seeded walk through a wider grammar.
        // The pieces are every string of zero to three characters over `a`,
        // `é`, `€`, `𝄞` and a newline (156); the sequences are every one or
        // two such pieces, every three pieces of up to two characters over
        // the first four (21), and every three of the empty and
        // one-character pieces with a newline among them, since the rest
        // are already among the
        // triples above (91): 33,844 sequences, none repeated. Each comes
        // after each of 38 base pieces — none; 250 to 257 and 300 bytes of
        // `a`; the same nine widths in each wide character alone; and 256
        // bytes of `a` with up to one byte more than a wide character needs
        // given back to it: 251 to 256 letters, a base of 255 to 260
        // bytes. Every
        // single sequence also goes through all three `write_char`
        // renderers, and every sixty-fourth pair through the two that mix.
        // Beyond the bases, every base of exactly 255, 256 or 257 bytes
        // that mixes the three wide characters — at most four two-byte,
        // three three-byte and two four-byte characters, in that order —
        // takes each of the 156 pieces alone, and `z`, `b` and nothing.
        let strings_of = |alphabet: &[&str], max: usize| {
            let mut all = vec![String::new()];
            let mut layer = vec![String::new()];
            for _ in 0..max {
                let mut next = Vec::new();
                for stem in &layer {
                    for symbol in alphabet.iter().copied() {
                        next.push([stem.as_str(), symbol].concat());
                    }
                }
                all.extend(next.iter().cloned());
                layer = next;
            }
            all
        };
        let short = strings_of(&["a", "é", "€", "𝄞"], 2);
        let lined = strings_of(&["a", "é", "€", "𝄞", "\n"], 3);
        let tiny = strings_of(&["a", "é", "€", "𝄞", "\n"], 1);
        assert_eq!((short.len(), lined.len(), tiny.len()), (21, 156, 6));
        let mut tails: Vec<Vec<&str>> = Vec::new();
        for first in &lined {
            tails.push(vec![first.as_str()]);
            for second in &lined {
                tails.push(vec![first.as_str(), second.as_str()]);
            }
        }
        for first in &short {
            for second in &short {
                for third in &short {
                    tails.push(vec![first.as_str(), second.as_str(), third.as_str()]);
                }
            }
        }
        for first in &tiny {
            for second in &tiny {
                for third in &tiny {
                    if [first, second, third].iter().any(|piece| piece.contains('\n')) {
                        tails.push(vec![first.as_str(), second.as_str(), third.as_str()]);
                    }
                }
            }
        }
        assert_eq!(tails.len(), 33_844);
        let mut bases: Vec<Option<String>> = vec![None];
        for n in (250..=257).chain(std::iter::once(300)) {
            bases.push(Some("a".repeat(n)));
        }
        for (wide, width) in [("é", 2usize), ("€", 3), ("𝄞", 4)] {
            for count in (250 / width..=257 / width).chain(std::iter::once(300 / width)) {
                bases.push(Some(wide.repeat(count)));
            }
            for spare in 0..=width + 1 {
                let mut base = "a".repeat(256 - spare);
                base.push_str(wide);
                bases.push(Some(base));
            }
        }
        assert_eq!(bases.len(), 38);
        let mut checked = 0;
        let mut charred = 0;
        for base in &bases {
            for (n, tail) in tails.iter().enumerate() {
                let mut pieces: Vec<&str> = base.as_deref().into_iter().collect();
                pieces.extend(tail.iter().copied());
                check(&pieces);
                if tail.len() == 1 {
                    check_chars(&pieces, &[0, 1, 2]);
                    charred += 1;
                } else if tail.len() == 2 && n % 64 == 0 {
                    check_chars(&pieces, &[1, 2]);
                    charred += 1;
                }
                checked += 1;
            }
        }
        let singles: Vec<Vec<&str>> = lined.iter().map(|piece| vec![piece.as_str()]).collect();
        for twos in 0..=4usize {
            for threes in 0..=3usize {
                for fours in 0..=2usize {
                    for total in 255..=257usize {
                        let ascii = total - 2 * twos - 3 * threes - 4 * fours;
                        let base = [
                            "é".repeat(twos),
                            "€".repeat(threes),
                            "𝄞".repeat(fours),
                            "a".repeat(ascii),
                        ]
                        .concat();
                        for tail in &singles {
                            check(&[&base, tail[0]]);
                            checked += 1;
                        }
                        check(&[&base, "z"]);
                        check(&[&base, "b"]);
                        check(&[&base]);
                        checked += 3;
                    }
                }
            }
        }
        let enumerated = 38 * 33_844 + 5 * 4 * 3 * 3 * (156 + 3);
        assert_eq!(checked, enumerated);
        assert_eq!(enumerated, 1_314_692);
        assert_eq!(charred, 38 * (156 + 24_336 / 64));

        // Then a seeded walk through a wider grammar: one to three hundred
        // pieces over eighteen characters of one to four bytes — three
        // letters, a space, both line endings and a carriage return on its
        // own, a tab, a null, a byte-order mark, a control character, the
        // next-line character, an ideographic space, the first two-byte
        // code point and the last code point. Each piece is built to its
        // length exactly; the lengths run from nothing to two thousand
        // bytes, most of them short. In half of the walks the first piece
        // is one built to end within thirty-one bytes of the bound. The
        // generator is a xorshift, seeded thirty-two times; every
        // twenty-fifth walk also goes through the renderers that mix; the
        // counts are asserted.
        struct XorShift(u64);
        impl XorShift {
            fn next(&mut self) -> u64 {
                self.0 ^= self.0 << 13;
                self.0 ^= self.0 >> 7;
                self.0 ^= self.0 << 17;
                self.0
            }
            fn below(&mut self, n: u64) -> usize {
                (self.next() % n) as usize
            }
        }
        let alphabet = [
            "a",
            "b",
            "z",
            " ",
            "é",
            "€",
            "𝄞",
            "\n",
            "\r\n",
            "\t",
            "\0",
            "\u{7f}",
            "\u{80}",
            "\u{10ffff}",
            "\r",
            "\u{feff}",
            "\u{85}",
            "\u{3000}",
        ];
        assert_eq!(alphabet.len(), 18);
        let mut walked = 0;
        let mut charred_walk = 0;
        for seed in 1..=32u64 {
            let mut rng = XorShift(seed.wrapping_mul(0x0123_4567_89ab_cdef));
            for _ in 0..1_250 {
                let count = match rng.below(100) {
                    0..=69 => 1 + rng.below(5),
                    70..=95 => 6 + rng.below(35),
                    _ => 41 + rng.below(260),
                };
                let near = rng.below(2) == 0;
                let mut pieces: Vec<String> = Vec::with_capacity(count);
                for n in 0..count {
                    let length = if n == 0 && near {
                        240 + rng.below(32)
                    } else {
                        match rng.below(100) {
                            0..=14 => 0,
                            15..=64 => 1 + rng.below(4),
                            65..=96 => 5 + rng.below(296),
                            _ => 301 + rng.below(1_700),
                        }
                    };
                    let mut piece = String::with_capacity(length);
                    while piece.len() < length {
                        let c = alphabet[rng.below(18)];
                        piece.push_str(if c.len() <= length - piece.len() { c } else { "a" });
                    }
                    pieces.push(piece);
                }
                let borrowed: Vec<&str> = pieces.iter().map(String::as_str).collect();
                check(&borrowed);
                if walked % 25 == 0 {
                    check_chars(&borrowed, &[1, 2]);
                    charred_walk += 1;
                }
                walked += 1;
            }
        }
        assert_eq!(walked, 32 * 1_250);
        assert_eq!(charred_walk, 1_600);
    }
}
````

Notes on C1:

- `TokenDenial`, `TokenEvent` and `BoundedText` are not gated — they are
  types, and they exist in every configuration. Only the sink, the hook, the
  emitter and the two `std` `InMemoryAudit` impls are `#[cfg(feature = "std")]`.
- No ungated doc comment links to `TokenAuditSink`, `TokenAuditHook`,
  `AuditSink` or `emit_token_event`. Gated ones may.
- `emit_token_event` calls its closure only inside `if let Some(sink)`, and
  every hook site builds its payload inside that closure (C2.5, C2.9, C2.12,
  C3.4, C3.5). That nothing is built without a sink is a property of this
  verbatim text. No value the API returns and no event it records can show
  *that* difference; only a counting allocator can, and this contract neither
  provides nor promises one. No test claims it.
- The two new `InMemoryAudit` methods take the lock without `unwrap`: a
  poisoned lock drops the event being recorded without failing the caller,
  and still yields everything recorded before it (unit test U2, both halves).
  The existing `records` handling (premise 13) is untouched.
- `head_of_rendered`'s doc example defines a `Display` that writes three
  separate pieces. `format_args!` would not do: it merges a trailing literal
  argument into one piece, which hides the case the example exists for.
- Unit test U3 carries the same three-piece input, the case where everything
  fits, the exact-budget boundary, a multi-byte character that fits at that
  boundary, a whole multi-byte piece followed by another piece, a partly kept
  piece with a byte left over, an empty piece, a character of three and four
  bytes cut at an inner offset, and then one statement of the whole property:
  the head is the longest prefix of the pieces joined that fits in the bound
  and ends on a character boundary, and `original_bytes` is the length of
  all that was offered. That statement is checked through the writer and
  through `head_of` for characters of two, three and four bytes — at exact
  fit, one byte more, one byte less, and at every inner offset with zero, one
  or two kept bytes before the character in the same piece and a piece after
  it that would still fit in what was left over; with an empty piece between
  a cut and the piece that follows it; and with a whole piece that mixes the
  character with ASCII, in either order, at exact fit and with one byte to
  spare; with narrower characters after the one that does not fit and every
  ordered pair in one piece; from revision 11, named cases for a cut in
  the first piece that is not empty, for first pieces of wide characters,
  for lengths around the boundaries of eight, sixteen and twenty-four
  bits — the original and the discarded length each — in one piece, and up
  to 131,072 bytes in halves and in blocks; and for thirty-two pieces
  with line endings, a carriage return on its own, a byte-order mark,
  spaces, marks and characters that print as nothing, in every position and
  cut at every byte; from revision 12, every named case also through three
  renderers — one that writes each character with `write_char`, and two
  that alternate it with `write_str`, either way round; and, from
  revisions 10 to 12, with an enumeration and a seeded walk — every piece
  of zero to three characters over `a`, `é`, `€`, `𝄞` and a newline in
  sequences of one or two, every three of the pieces of up to two
  characters over the first four, and every three of the empty and
  one-character pieces with a newline among them (33,844 sequences, none
  repeated), each after each of 38 base pieces: none; 250 to 257 bytes of
  `a`, and 300; the same in each wide character alone, in steps of its
  width; and 251 to 256 letters of `a` ending in a wide character, bases
  of 255 to 260 bytes — the single sequences through all three renderers,
  every sixty-fourth pair through the two that mix; every mixed base of
  255 to 257 bytes with every single piece; 1,314,692 heads; and 40,000
  sequences of one to three hundred pieces drawn by a seeded generator
  from eighteen characters, each piece to its length exactly, every
  twenty-fifth through the renderers that mix — the counts asserted. All in
  `mod bounded_text_tests`, which needs neither `std` nor any feature (round 7
  showed the earlier cases left five mutants alive that returned wrong
  values). Round 5 showed why an example
  alone will not do: with the splice mutant B16 applied and the example's
  input folded into one `format_args!`, every gate was green.

### C2 — `src/crypto.rs`

**C2.1** Imports: insert directly after
`use std::time::{SystemTime, UNIX_EPOCH};`:

```rust
#[cfg(feature = "std")]
use crate::audit::{emit_token_event, BoundedText, TokenAuditHook, TokenAuditSink, TokenDenial, TokenEvent};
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

**C2.8** `GrantVerifier::verify` — replace its body (the six lines from
`let now = SystemTime::now()` through `self.verify_at(grant, now)`) with:

```rust
        self.verify_with_clock(grant, SystemTime::now().duration_since(UNIX_EPOCH))
```

Insert this function directly after `verify`, before the doc comment of the
old `verify_at`:

```rust
    /// [`verify`](Self::verify) with the clock reading supplied, so that a
    /// clock failure can be exercised; `Err` stands for a clock that could
    /// not be read.
    fn verify_with_clock(
        &self,
        grant: &GrantToken,
        clock: std::result::Result<std::time::Duration, std::time::SystemTimeError>,
    ) -> Result<VerifiedGrant> {
        let since_epoch = match clock {
            Ok(since_epoch) => since_epoch,
            Err(e) => {
                let error = SchubertError::CryptoVerificationFailed(format!("clock error: {e}"));
                #[cfg(feature = "std")]
                self.offer_denial(grant, &error);
                return Err(error);
            }
        };
        self.verify_at(grant, since_epoch.as_secs())
    }
```

And insert this paragraph at the end of `verify`'s doc comment, immediately
before `pub fn verify(`:

```rust
    ///
    /// Every `Err` this returns is offered to the installed token-audit sink
    /// as a [`GrantDenied`](crate::audit::TokenEvent::GrantDenied) event —
    /// expired, invalid, or a clock that could not be read. A grant that
    /// passes is not reported.
```

Why a seam: `verify` applied `?` to the clock before reaching `verify_at`
(premise 5), so a clock failure returned `Err` with no event. The failure
cannot be forced through the public interface, so `verify` hands its reading
— `Ok` or `Err` — to a private function, and C2.14 exercises the `Err` arm
directly. The wiring in `verify` is not test-observable; the verbatim text
above is what pins it. `dead_code` under `-D warnings` fails only if the seam
loses every production caller — a *complete* bypass. A *partial* bypass
(applying `?` to the clock, then passing `Ok`) is invisible to every test and
lint, and under it a clock failure is again unreported. Read that one line as
part of the contract's text, not as covered.

**C2.9** `GrantVerifier::verify_at` — rename the existing function to
`check_grant`, make it private, and give it this doc comment; its body is
unchanged:

```rust
    /// The verification proper: wire lengths, partitions, signature, then
    /// expiry (ADR-0001 rule 2). [`verify_at`](Self::verify_at) wraps this to
    /// audit denials.
    fn check_grant(&self, grant: &GrantToken, now_unix: u64) -> Result<VerifiedGrant> {
```

Insert these two items immediately before it, inside the same
`impl GrantVerifier` block:

```rust
    /// Verify a grant at an explicit Unix time and return an owned [`VerifiedGrant`].
    ///
    /// Verification order: wire lengths, partitions, signature, then expiry (ADR-0001 rule 2). A grant
    /// is expired the instant `now_unix >= expires_at` — **the boundary is
    /// inclusive**. Clock-skew tolerance is the verifier's concern, not the
    /// token's (rule 3): near trust boundaries, callers may widen `now_unix`
    /// or pre/post-pad before calling.
    ///
    /// Every `Err` this returns is offered to the installed token-audit sink
    /// as a [`GrantDenied`](crate::audit::TokenEvent::GrantDenied) event,
    /// expired or invalid. A grant that passes is not reported.
    ///
    /// # Errors
    ///
    /// Same as [`verify`](Self::verify).
    pub fn verify_at(&self, grant: &GrantToken, now_unix: u64) -> Result<VerifiedGrant> {
        let verified = self.check_grant(grant, now_unix);
        #[cfg(feature = "std")]
        if let Err(error) = &verified {
            self.offer_denial(grant, error);
        }
        verified
    }

    /// Offer the refusal of `grant` to the installed token-audit sink.
    ///
    /// Nothing — the denial's kind, the principal, the error's text — is
    /// built unless a sink is installed.
    #[cfg(feature = "std")]
    fn offer_denial(&self, grant: &GrantToken, error: &SchubertError) {
        emit_token_event(&self.token_audit, |timestamp| {
            let reason = denial_of(error);
            // An expiry refusal is raised only after the signature verified
            // (ADR-0001 rule 2): that principal is authentic and already
            // within the wire limits. Every other refusal is raised before
            // that, so its principal is only a claim — and of any size.
            let principal = match &reason {
                TokenDenial::Expired { .. } => BoundedText::whole(grant.principal.as_str()),
                TokenDenial::Invalid { .. } => BoundedText::head_of(grant.principal.as_str()),
            };
            TokenEvent::GrantDenied {
                principal,
                nonce: grant.nonce,
                reason,
                timestamp,
            }
        });
    }
```

(The old `verify_at` doc comment is replaced by `check_grant`'s: do not leave
two doc comments on one item.)

**C2.10** The comment `// Policy → issuance linkage — #20.3` is preceded by a
`// ---------------------------------------------------------------------------`
rule line. Insert this block, followed by one blank line, immediately above
that rule line:

````rust
/// Why a refused grant was refused, as a [`TokenEvent::GrantDenied`] reports it.
///
/// An expiry refusal means the signature verified, so the grant's own expiry
/// is worth reporting. Every other refusal rejected the grant
/// unauthenticated, so it is `Invalid`: nothing the grant claims about itself
/// is repeated as fact — only the error's text, bounded. The second arm names
/// every other variant of `SchubertError`, so a new one fails to compile here
/// until it is placed.
#[cfg(feature = "std")]
fn denial_of(error: &SchubertError) -> TokenDenial {
    match error {
        SchubertError::GrantExpired { expires_at, now } => TokenDenial::Expired {
            expires_at: *expires_at,
            now: *now,
        },
        SchubertError::CapabilityExists(..)
        | SchubertError::CapabilityNotFound(..)
        | SchubertError::PrincipalExists(..)
        | SchubertError::PrincipalNotFound(..)
        | SchubertError::CapabilityAlreadyGranted { .. }
        | SchubertError::CapabilityNotHeld { .. }
        | SchubertError::InvalidGrantPartition { .. }
        | SchubertError::InvalidPartition { .. }
        | SchubertError::InvalidGrassmannian { .. }
        | SchubertError::Enumerative(..)
        | SchubertError::CompositionFailed(..)
        | SchubertError::NoGrassmannianConfigured
        | SchubertError::Io(..)
        | SchubertError::Serialization(..)
        | SchubertError::PolicyParseError(..)
        | SchubertError::PolicyExportError(..)
        | SchubertError::Generic(..)
        | SchubertError::CryptoVerificationFailed(..)
        | SchubertError::InvalidPrincipalId(..)
        | SchubertError::InvalidCapabilityId(..)
        | SchubertError::InvalidVerifyingKey(..)
        | SchubertError::GrantDeniedByPolicy { .. }
        | SchubertError::RateLimitExceeded { .. }
        | SchubertError::InvalidStabilityLaw { .. } => TokenDenial::Invalid {
            reason: BoundedText::head_of_rendered(error),
        },
    }
}

#[cfg(feature = "std")]
impl GrantVerifier {
    /// Install the sink that receives this verifier's token-lifecycle events.
    ///
    /// Every grant that fails [`verify`](Self::verify) or
    /// [`verify_at`](Self::verify_at) is reported as a
    /// [`GrantDenied`](crate::audit::TokenEvent::GrantDenied) event — expired,
    /// invalid, or a clock `verify` could not read. A grant that passes is not
    /// reported, and a failing sink never changes a verdict.
    ///
    /// # Examples
    ///
    /// ```
    /// use schubert::audit::{BoundedText, InMemoryAudit, TokenDenial, TokenEvent};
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
    /// // After it — the grant expired at 100 and is asked about at 250 — the
    /// // caller still gets the error, and the sink gets one event.
    /// let error = verifier.verify_at(&grant, 250).unwrap_err();
    /// assert!(matches!(error, schubert::SchubertError::GrantExpired { expires_at: 100, now: 250 }));
    /// let events = audit.token_events();
    /// let [TokenEvent::GrantDenied { principal, nonce, reason, .. }] = &events[..] else {
    ///     panic!("expected one GrantDenied, got {events:?}");
    /// };
    /// assert_eq!(principal, &BoundedText::whole("alice"));
    /// assert_eq!(*nonce, [7u8; 16]);
    /// assert_eq!(*reason, TokenDenial::Expired { expires_at: 100, now: 250 });
    /// # Ok::<(), schubert::SchubertError>(())
    /// ```
    pub fn with_token_audit_sink(mut self, sink: Arc<dyn TokenAuditSink>) -> Self {
        self.token_audit = TokenAuditHook::new(sink);
        self
    }
}
````

**C2.11** In `mod policy_issuance`, insert directly after
`use crate::error::{Result, SchubertError};`:

```rust
    #[cfg(feature = "std")]
    use crate::audit::{emit_token_event, BoundedText, TokenEvent};
```

**C2.12** In `mod policy_issuance`, `issue_grant_under_policy` — replace its
body (the two statements `policy.may_issue(&principal, capabilities)?;` and
`issuer.issue_grant_with_options(principal, capabilities, options)`) with:

```rust
        if let Some((principal, capability)) = policy.refusal(&principal, capabilities) {
            #[cfg(feature = "std")]
            emit_token_event(
                &issuer.token_audit,
                |timestamp| TokenEvent::PolicyDenied {
                    // What the request named, before any wire validation: cut.
                    principal: BoundedText::head_of(&principal),
                    // `None` only for an empty request — refused only for a
                    // principal absent from the policy — never for an empty
                    // name: that is a capability the request did name.
                    capability: (!capabilities.is_empty())
                        .then(|| BoundedText::head_of(&capability)),
                    timestamp,
                },
            );
            return Err(SchubertError::GrantDeniedByPolicy {
                principal,
                capability,
            });
        }
        issuer.issue_grant_with_options(principal, capabilities, options)
```

and add to that function's doc comment, after the `# Errors` paragraph, the
sentence: ``A refusal is offered to the issuer's token-audit sink as a [`PolicyDenied`](crate::audit::TokenEvent::PolicyDenied) event.``

**C2.13** In `mod policy_issuance`, `GrantPolicy::may_issue` — keep its doc
comment and signature; replace its body with a delegation, and add the private
method it delegates to directly after it (inside the same `impl GrantPolicy`):

```rust
        match self.refusal(principal, capabilities) {
            None => Ok(()),
            Some((principal, capability)) => {
                Err(SchubertError::GrantDeniedByPolicy { principal, capability })
            }
        }
    }

    /// What [`may_issue`](Self::may_issue) refuses, as the `principal` and
    /// `capability` its error names; `None` when it would allow.
    fn refusal(
        &self,
        principal: &PrincipalId,
        capabilities: &[(CapabilityId, Vec<usize>)],
    ) -> Option<(String, String)> {
        let Some(entitled) = self.entitled.get(principal) else {
            return Some((
                principal.to_string(),
                capabilities
                    .first()
                    .map(|(id, _)| id.to_string())
                    .unwrap_or_default(),
            ));
        };
        for (id, partition) in capabilities {
            let ok = entitled
                .iter()
                .any(|e| &e.id == id && e.partition == *partition);
            if !ok {
                return Some((principal.to_string(), id.to_string()));
            }
        }
        None
```

(The replacement text ends inside `refusal`; the function's own closing
`    }` is the one that closed `may_issue`. `may_issue`'s public behavior is
unchanged — its existing unit tests must pass unedited — and
`issue_grant_under_policy` no longer inspects an error at all, so neither
function has a catch-all arm.)

**C2.14** In `src/crypto.rs`, append inside `mod tests` (before the `}` that
closes the module, which is the last line of the file):

```rust
    #[cfg(feature = "std")]
    #[test]
    fn a_clock_failure_is_refused_and_reported_once() {
        use crate::audit::{BoundedText, InMemoryAudit, TokenDenial, TokenEvent};
        use std::sync::Arc;

        let issuer = CapabilityIssuer::from_seed([9u8; 32]);
        let audit = Arc::new(InMemoryAudit::new());
        let verifier = GrantVerifier::new(issuer.public_key())
            .expect("valid key")
            .with_token_audit_sink(audit.clone());
        let grant = issuer
            .issue_grant(
                PrincipalId::new("alice").expect("valid principal"),
                &[(CapabilityId::new("read").expect("valid capability"), vec![1])],
            )
            .expect("issued");

        // Two fixed instants, the earlier asked about the later: an `Err` with
        // no clock read anywhere, so the same on every machine and every clock.
        let unreadable = UNIX_EPOCH
            .duration_since(UNIX_EPOCH + std::time::Duration::from_secs(1))
            .expect_err("the epoch does not come after itself");

        let error = verifier
            .verify_with_clock(&grant, Err(unreadable))
            .expect_err("a clock that cannot be read refuses the grant");
        assert!(matches!(
            error,
            SchubertError::CryptoVerificationFailed(ref text) if text.starts_with("clock error:")
        ));

        let events = audit.token_events();
        let [TokenEvent::GrantDenied { principal, nonce, reason, .. }] = &events[..] else {
            panic!("expected one GrantDenied, got {events:?}");
        };
        assert_eq!(principal, &BoundedText::head_of("alice"));
        assert_eq!(*nonce, grant.nonce);
        assert!(matches!(
            reason,
            TokenDenial::Invalid { reason }
                if reason.text.starts_with("crypto verification failed: clock error:")
                    && !reason.is_truncated()
        ));
    }
```

Notes on C2:

- `denial_of`, `offer_denial`, the two builders and the imports in C2.1 and
  C2.11 are `#[cfg(feature = "std")]`. `verify_with_clock` is not: it compiles
  without `std`, where its `offer_denial` call is compiled out and the clock
  failure is still an `Err`.
- `issue_grant(alice, &[read])`-style helpers are not used in C2.14; it is
  self-contained.
- C2.14's test is `#[cfg(feature = "std")]`. The test module of
  `src/crypto.rs` also compiles without `std` (gate 17), where the builder it
  uses does not exist.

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

use schubert::audit::{BoundedText, InMemoryAudit, TokenAuditSink, TokenDenial, TokenEvent};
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

/// What the library keeps of `text`: its head, cut on a character boundary.
fn head(text: &str) -> BoundedText {
    let mut end = text.len().min(BoundedText::MAX_BYTES);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    BoundedText {
        text: text[..end].to_owned(),
        original_bytes: text.len(),
    }
}

/// A sink that is down: it counts what it is offered and refuses everything.
struct FailingSink {
    offered: AtomicUsize,
}

impl TokenAuditSink for FailingSink {
    fn record_token(&self, _event: &TokenEvent) -> schubert::Result<()> {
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

    // Every way issuance can refuse — one input per leaf branch: three in the
    // wire-limit check, three in the partition check. None may be reported as
    // an issuance.
    let refusals = [
        issuer.issue_grant(alice(), &[read(), (id("bad"), vec![300])]),
        issuer.issue_grant(alice(), &[read(), (id("bad"), vec![1, 2])]),
        issuer.issue_grant(alice(), &[read(), (id("bad"), vec![1; 256])]),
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
        "a 256-element partition",
        "a 65,536-byte principal",
        "65,536 capabilities",
        "a 65,536-byte capability id",
    ]) {
        assert!(refused.is_err(), "{what} must be refused");
    }
    for refused in &refusals[..3] {
        assert!(matches!(refused, Err(SchubertError::InvalidGrantPartition { .. })));
    }
    for refused in &refusals[3..] {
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
    assert_eq!(principal, &BoundedText::whole("alice"));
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
fn every_other_denial_is_reported_as_invalid_with_the_bounded_error_text() {
    // The verifier under test is always the honest issuer's; only the grant
    // varies. Every grant claims an expiry of 100 and is asked about at 250:
    // an invalid grant is reported `Invalid` even once its claimed expiry has
    // passed, because it never got as far as the expiry check. One case per
    // refusal branch after the wire limits: nine in all.
    let honest = CapabilityIssuer::from_seed([9u8; 32]).public_key();
    let oversized = "x".repeat(65_536);
    let mut cases: Vec<(&str, &str, GrantToken)> = vec![(
        "a grant signed by another issuer",
        "issuer key",
        CapabilityIssuer::from_seed([8u8; 32])
            .issue_grant_with_options(alice(), &[read()], options(8, Some(100)))
            .expect("issued"),
    )];
    {
        let (mut token, _, _) = expired_setup();
        token.signature[0] ^= 1;
        cases.push(("a corrupted signature", "bad grant signature", token));
    }
    {
        let (mut token, _, _) = expired_setup();
        token.signature = vec![0u8; 10];
        cases.push((
            "a signature of the wrong length",
            "invalid grant signature length",
            token,
        ));
    }
    for (what, reason, partition) in [
        ("a partition out of range", "part exceeds 255", vec![300]),
        (
            "a partition that is not weakly decreasing",
            "parts are not weakly decreasing",
            vec![1, 2],
        ),
        ("a 256-element partition", "more than 255 parts", vec![1; 256]),
    ] {
        let (mut token, _, _) = expired_setup();
        token.capabilities[0].partition = partition;
        cases.push((what, reason, token));
    }
    {
        let (mut token, _, _) = expired_setup();
        token.principal = PrincipalId::new(oversized.clone()).expect("valid id");
        cases.push((
            "a 65,536-byte claimed principal",
            "grant principal byte length exceeds wire limit of 65535",
            token,
        ));
    }
    {
        let (mut token, _, _) = expired_setup();
        token.capabilities[0].id = CapabilityId::new(oversized.clone()).expect("valid id");
        cases.push((
            "a 65,536-byte claimed capability id",
            "grant capability ID byte length exceeds wire limit of 65535",
            token,
        ));
    }
    {
        let (mut token, _, _) = expired_setup();
        token.capabilities = vec![token.capabilities[0].clone(); 65_536];
        cases.push((
            "65,536 claimed capabilities",
            "grant capability count exceeds wire limit of 65535",
            token,
        ));
    }
    assert_eq!(cases.len(), 9);

    for (what, refused_by, token) in &cases {
        let audit = Arc::new(InMemoryAudit::new());
        let verifier = GrantVerifier::new(honest.clone())
            .expect("valid key")
            .with_token_audit_sink(audit.clone());

        let before = millis();
        let error = verifier.verify_at(token, 250).expect_err("denied");
        let after = millis();
        assert_eq!(token.expires_at, Some(100), "{what}: every case claims expiry 100");
        assert!(
            !matches!(error, SchubertError::GrantExpired { .. }),
            "{what}: asked about at 250, an invalid grant is not an expired one"
        );
        let text = error.to_string();
        assert!(text.contains(refused_by), "{what}: unexpected error {text}");
        if let SchubertError::InvalidGrantPartition { partition, .. } = &error {
            assert_eq!(partition, &token.capabilities[0].partition, "{what}");
        }

        let events = audit.token_events();
        let [TokenEvent::GrantDenied { principal, nonce, reason, timestamp }] = &events[..] else {
            panic!("{what}: expected one GrantDenied, got {events:?}");
        };
        assert_eq!(principal, &head(token.principal.as_str()), "{what}");
        assert_eq!(*nonce, token.nonce, "{what}");
        assert_eq!(*reason, TokenDenial::Invalid { reason: head(&text) }, "{what}");
        assert!(before <= *timestamp && *timestamp <= after, "{what}: timestamp {timestamp}");
        assert_eq!(events[0].timestamp(), *timestamp);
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

    let before = millis();
    let error = verifier
        .verify_at(&token, 0)
        .expect_err("signature no longer matches");
    let after = millis();

    let events = audit.token_events();
    assert_eq!(events.len(), 1);
    let [TokenEvent::GrantDenied { principal, nonce, reason, timestamp }] = &events[..] else {
        panic!("expected one GrantDenied, got {events:?}");
    };
    // Short enough to be kept whole — and still only a claim.
    assert_eq!(principal, &BoundedText::whole("mallory"));
    assert!(!principal.is_truncated());
    assert_eq!(*nonce, [7u8; 16]);
    assert_eq!(*reason, TokenDenial::Invalid { reason: head(&error.to_string()) });
    assert!(before <= *timestamp && *timestamp <= after, "timestamp {timestamp}");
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
fn policy_refusal_is_reported_with_the_refused_capability_and_reports_no_issuance() {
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
    assert_eq!(principal, &BoundedText::whole("alice"));
    assert_eq!(*capability, Some(BoundedText::whole("manage")));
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
    assert_eq!(principal, &BoundedText::whole("mallory"));
    assert_eq!(*capability, Some(BoundedText::whole("read")));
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
    assert_eq!(principal, &BoundedText::whole("mallory"));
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
    assert_eq!(principal, &BoundedText::whole("alice"));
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

#[test]
fn an_invalid_denial_carries_at_most_the_bound_of_the_claimed_principal() {
    // 255 one-byte characters, then a two-byte one that no longer fits: the
    // cut ends on the character boundary at 255.
    let claimed = format!("{}é{}", "a".repeat(255), "z".repeat(50));
    let (mut token, verifier, audit) = expired_setup();
    token.principal = PrincipalId::new(claimed.clone()).expect("valid id");

    let before = millis();
    let error = verifier
        .verify_at(&token, 0)
        .expect_err("signature no longer matches");
    let after = millis();

    let events = audit.token_events();
    let [TokenEvent::GrantDenied { principal, nonce, reason, timestamp }] = &events[..] else {
        panic!("expected one GrantDenied, got {events:?}");
    };
    assert_eq!(
        principal,
        &BoundedText {
            text: "a".repeat(255),
            original_bytes: claimed.len()
        }
    );
    assert!(principal.is_truncated());
    assert_eq!(*nonce, [7u8; 16]);
    assert_eq!(*reason, TokenDenial::Invalid { reason: head(&error.to_string()) });
    assert!(!matches!(error, SchubertError::GrantExpired { .. }));
    assert!(before <= *timestamp && *timestamp <= after, "timestamp {timestamp}");
    assert_eq!(events[0].timestamp(), *timestamp);
}

#[test]
fn an_expired_denial_carries_an_authentic_principal_whole() {
    let issuer = CapabilityIssuer::from_seed([9u8; 32]);
    let audit = Arc::new(InMemoryAudit::new());
    let verifier = GrantVerifier::new(issuer.public_key())
        .expect("valid key")
        .with_token_audit_sink(audit.clone());
    // Longer than the bound for unvalidated text, and within the wire limit:
    // the issuer signed it, so the verifier carries it whole.
    let token = issuer
        .issue_grant_with_options(
            PrincipalId::new("p".repeat(300)).expect("valid id"),
            &[read()],
            options(7, Some(100)),
        )
        .expect("issued");

    verifier.verify_at(&token, 250).expect_err("expired");

    let events = audit.token_events();
    let [TokenEvent::GrantDenied { principal, nonce, reason, .. }] = &events[..] else {
        panic!("expected one GrantDenied, got {events:?}");
    };
    assert_eq!(principal, &BoundedText::whole("p".repeat(300)));
    assert_eq!(principal.original_bytes, 300);
    assert!(!principal.is_truncated());
    assert_eq!(*nonce, [7u8; 16]);
    assert_eq!(*reason, TokenDenial::Expired { expires_at: 100, now: 250 });
}

#[test]
fn an_invalid_denial_carries_at_most_the_bound_of_the_error_text() {
    // The partition error quotes the whole partition, and this one is long.
    let (mut token, verifier, audit) = expired_setup();
    token.capabilities[0].partition = vec![1; 256];

    let error = verifier.verify_at(&token, 0).expect_err("partition too long");
    let text = error.to_string();
    assert!(matches!(error, SchubertError::InvalidGrantPartition { .. }));
    assert!(
        text.len() > BoundedText::MAX_BYTES,
        "the rendered error is {} bytes",
        text.len()
    );

    let events = audit.token_events();
    let [TokenEvent::GrantDenied { reason, .. }] = &events[..] else {
        panic!("expected one GrantDenied, got {events:?}");
    };
    let TokenDenial::Invalid { reason } = reason else {
        panic!("expected Invalid, got {reason:?}");
    };
    assert_eq!(reason.text.len(), 256);
    assert_eq!(reason.original_bytes, text.len());
    assert!(reason.is_truncated());
    assert!(text.starts_with(&reason.text));
}

#[test]
fn single_capability_issuance_is_not_reported() {
    let audit = Arc::new(InMemoryAudit::new());
    let issuer = CapabilityIssuer::from_seed([9u8; 32]).with_token_audit_sink(audit.clone());

    issuer.issue(alice(), id("read")).expect("issued");
    issuer
        .issue_batch(&[(alice(), id("read")), (mallory(), id("write"))])
        .expect("issued");

    assert!(audit.token_events().is_empty());
}

#[test]
fn tombstones_arriving_by_merge_are_not_reported() {
    let audit = Arc::new(InMemoryAudit::new());
    let mut local = CrdtState::new(2, 4)
        .expect("valid")
        .with_token_audit_sink(audit.clone());
    let mut remote = CrdtState::new(2, 4).expect("valid");
    let nonce = [4u8; 16];

    remote.revoke_grant(nonce, "node-b", 0).expect("revoked");
    assert!(!local.is_grant_revoked(&nonce));
    assert_eq!(audit.token_events().len(), 1);

    local.merge(&remote);

    assert!(local.is_grant_revoked(&nonce));
    let events = audit.token_events();
    assert!(
        matches!(
            &events[..],
            [
                TokenEvent::RevocationChecked { revoked: false, .. },
                TokenEvent::RevocationChecked { revoked: true, .. }
            ]
        ),
        "only the two checks are the local state's to report: {events:?}"
    );
}

/// A sink that panics on `GrantRevoked` and records everything else.
struct PanicOnRevoke(InMemoryAudit);

impl TokenAuditSink for PanicOnRevoke {
    fn record_token(&self, event: &TokenEvent) -> schubert::Result<()> {
        match event {
            TokenEvent::GrantRevoked { .. } => panic!("sink panicked on {event:?}"),
            TokenEvent::GrantIssued { .. }
            | TokenEvent::GrantDenied { .. }
            | TokenEvent::PolicyDenied { .. }
            | TokenEvent::RevocationChecked { .. } => self.0.record_token(event),
        }
    }
}

#[test]
fn a_revoke_stands_when_its_sink_panics() {
    let sink = Arc::new(PanicOnRevoke(InMemoryAudit::new()));
    let mut state = CrdtState::new(2, 4)
        .expect("valid")
        .with_token_audit_sink(sink.clone());
    let nonce = [4u8; 16];

    // The panic is not caught — and by then the tombstone is already in.
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        state.revoke_grant(nonce, "node-a", 0)
    }));
    assert!(caught.is_err(), "a panicking sink unwinds the caller");
    assert!(state.is_grant_revoked(&nonce));

    let events = sink.0.token_events();
    assert!(matches!(
        &events[..],
        [TokenEvent::RevocationChecked {
            nonce: seen,
            revoked: true,
            ..
        }] if *seen == nonce
    ));
}

#[test]
fn audited_components_keep_their_auto_traits_and_record_stays_unambiguous() {
    use schubert::AccessDecision;
    use schubert::audit::{AuditSink, DecisionRecord};

    // What downstream code could rely on before this unit: the three types
    // were `Send + Sync + UnwindSafe + RefUnwindSafe`. A sink field must not
    // take that away, with or without a sink installed.
    fn keeps<T: Send + Sync + std::panic::UnwindSafe + std::panic::RefUnwindSafe>() {}
    keeps::<CapabilityIssuer>();
    keeps::<GrantVerifier>();
    keeps::<CrdtState>();
    keeps::<Arc<dyn TokenAuditSink>>();

    // One `InMemoryAudit` is both sinks, and each call names exactly one method.
    let audit = InMemoryAudit::new();
    let decision = DecisionRecord {
        principal: alice(),
        capabilities: vec![id("read")],
        decision: AccessDecision::Denied,
        timestamp: 0,
    };
    let event = TokenEvent::GrantRevoked {
        nonce: [0u8; 16],
        timestamp: 0,
    };
    audit.record(&decision).expect("the decision sink is unchanged");
    audit.record_token(&event).expect("the token sink has its own name");
    let records = audit.records();
    let [record] = &records[..] else {
        panic!("expected one decision record, got {records:?}");
    };
    assert_eq!(record.principal, decision.principal);
    assert_eq!(record.capabilities, decision.capabilities);
    assert_eq!(record.decision, decision.decision);
    assert_eq!(record.timestamp, decision.timestamp);
    assert_eq!(audit.token_events(), [event]);
}

#[cfg(feature = "policy")]
#[test]
fn a_policy_denial_carries_at_most_the_bound_of_what_was_requested() {
    let audit = Arc::new(InMemoryAudit::new());
    let issuer = CapabilityIssuer::from_seed([9u8; 32]).with_token_audit_sink(audit.clone());
    // Longer than the bound, shorter than the wire limits: were the policy to
    // allow this request, the signed grant would carry both names in full.
    let long_principal = PrincipalId::new("p".repeat(300)).expect("valid id");
    let long_capability = (CapabilityId::new("c".repeat(300)).expect("valid id"), vec![1]);

    let before = millis();
    let refused = under_policy(&issuer, long_principal, &[long_capability]);
    let after = millis();

    assert!(matches!(
        &refused,
        Err(SchubertError::GrantDeniedByPolicy { principal, capability })
            if principal.len() == 300 && capability.len() == 300
    ));
    let events = audit.token_events();
    let [TokenEvent::PolicyDenied { principal, capability, timestamp }] = &events[..] else {
        panic!("expected one PolicyDenied, got {events:?}");
    };
    assert_eq!(
        (principal.text.len(), principal.original_bytes),
        (256, 300)
    );
    assert!(principal.is_truncated());
    assert_eq!(
        (capability.as_ref().map(|c| c.text.len()), capability.as_ref().map(|c| c.original_bytes)),
        (Some(256), Some(300))
    );
    assert!(capability.as_ref().is_some_and(|c| c.is_truncated()));
    assert!(before <= *timestamp && *timestamp <= after, "timestamp {timestamp}");
    assert_eq!(events[0].timestamp(), *timestamp);
}

#[cfg(feature = "policy")]
#[test]
fn a_policy_denial_for_an_empty_capability_name_still_names_it() {
    // `CapabilityId::new("")` is refused, but the id type deserializes
    // without that check (`policy` enables `serde`), so a request can carry
    // an empty name. It is still a capability the request named.
    let audit = Arc::new(InMemoryAudit::new());
    let issuer = CapabilityIssuer::from_seed([9u8; 32]).with_token_audit_sink(audit.clone());
    let unnamed: CapabilityId = serde_json::from_str("\"\"").expect("an empty id deserializes");
    assert_eq!(unnamed.as_str(), "");

    let refused = under_policy(&issuer, alice(), &[(unnamed, vec![1])]);

    assert!(matches!(
        &refused,
        Err(SchubertError::GrantDeniedByPolicy { principal, capability })
            if principal == "alice" && capability.is_empty()
    ));
    let events = audit.token_events();
    let [TokenEvent::PolicyDenied { principal, capability, .. }] = &events[..] else {
        panic!("expected one PolicyDenied, got {events:?}");
    };
    assert_eq!(principal, &BoundedText::whole("alice"));
    assert_eq!(
        capability.as_ref(),
        Some(&BoundedText {
            text: String::new(),
            original_bytes: 0
        })
    );
}

````

Notes on C4 (binding, they resolve the places a literal transcription could
drift):

- Attributes may be written in either order (`#[test] #[cfg(feature =
  "policy")]` or the reverse); keep them as written.
- `grant_cap`-style helpers are not used; the file defines its own.
- `PanicOnRevoke` is defined where it is written, between T22 and T23.
- `head` re-states the library's cut to give the tests their expected
  values. The library's own cut is pinned by the five `BoundedText` doc tests
  and by the explicit byte counts in T18, T19, T20 and T25.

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
   additive: existing sinks and implementors are untouched. Its one method is
   `record_token`, not `record`, so one type can implement both traits
   without an ambiguous call; and a sink is `UnwindSafe` and `RefUnwindSafe`,
   so the components that hold one stay so, as they were.
2. **Five events, one per transition.** `GrantIssued` (each grant signed),
   `GrantDenied` (each failed verification, a clock `verify` could not read
   included — `Expired { expires_at, now }` or `Invalid { reason }`),
   `PolicyDenied` (a refused request; nothing is signed),
   `GrantRevoked` (each `revoke_grant` call), `RevocationChecked` (each
   `is_grant_revoked` call, whichever way it answered).
3. **After the outcome, fail-open.** The component decides first, then offers
   the event, and discards the sink's error — the rule `audit.rs` already
   keeps for decisions. A panic inside a sink is not caught: the decision
   audit does not catch one either, and `catch_unwind` would give the token
   path a guarantee the decision path lacks.

   Fail-open is about the *result*. The call is synchronous — a slow sink
   delays the caller — and a panic unwinds it after whatever the operation
   had already done: a tombstone, for instance, is already in place.
4. **Injected per component.** `with_token_audit_sink` on `CapabilityIssuer`,
   `GrantVerifier` and `CrdtState`. No global or thread-local sink: the
   dependency is explicit and testable, and passing one `Arc` to several
   components yields a single trail.
5. **An event asserts only what was established.** `Expired` is raised only
   after the signature verified (ADR-0001 rule 2), so its `principal` is
   authentic. `Invalid` copies `principal` and `nonce` from a token that
   failed verification: they are the bearer's claim. Sinks treat them as
   untrusted input — escaped, never read as instructions.
6. **The crate bounds what an event repeats, before an event exists.** Text
   the crate had validated — the principal of a grant it signed, or whose
   signature it verified — is carried whole. Text it had not — a failed
   grant's claimed principal, the error text of its refusal, what a policy
   request named — is cut to 256 bytes as a `BoundedText`, which keeps the
   original length and says whether it cut.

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

- With no sink installed nothing is offered, no outcome changes, and no
  event payload is built — the components behave exactly as before. (No
  returned value or recorded event can show the last part; only
  instrumentation can, and nothing here promises it.)
- `Invalid` denials carry unverified principal strings, cut to 256 bytes by
  the crate; a sink must still escape them. `Expired` denials carry the
  authentic principal whole.
- Event timestamps come from the crate's clock and are `0` where it has no
  reading: on wasm32, or when the system clock is before the epoch.
- `Debug` output of the three audited types gains a `token_audit` field that
  says only whether a sink is installed.
- `RevocationChecked` fires on every `is_grant_revoked` call; a deployment
  that polls the check at a high rate gets one event per call.
- `revoke_grant` is idempotent in tombstone membership only. Repeating it
  repeats the event and advances the caller's version vector, as it always
  did; the audit adds no second effect.
- `TokenAuditSink` requires the `std` feature, as `AuditSink` does.
- A sink must also be `UnwindSafe` and `RefUnwindSafe`, which a sink holding
  a bare `dyn Fn` callback is not. That is what keeps the three audited types
  `UnwindSafe` and `RefUnwindSafe` with or without a sink installed.

## References

- `docs/plans/2026-09-14-v0.6.0-sprint-plan.md` — item A5.
- `src/audit.rs` — `TokenEvent`, `TokenDenial`, `BoundedText`, `TokenAuditSink`.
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
| `GrantDenied` | `GrantVerifier` | each `GrantVerifier::verify` / `verify_at` that fails — expired, invalid, or a clock `verify` could not read: `Expired { expires_at, now }` or `Invalid { reason }` |
| `PolicyDenied` | `issue_grant_under_policy` | the policy refuses a request; nothing is signed |
| `GrantRevoked` | `CrdtState::revoke_grant` | each call, even if the tombstone already existed |
| `RevocationChecked` | `CrdtState::is_grant_revoked` | each call, whichever way it answered |

Four rules, the first two shared with the decision audit
([ADR-0004](https://github.com/Industrial-Algebra/Schubert/blob/develop/docs/adr/0004-token-lifecycle-audit.md)):

- **After the outcome.** A sink can neither cause nor prevent what it records.
- **Fail-open.** A sink's error is discarded; with no sink installed nothing
  is offered. The call is synchronous, and a panic in a sink is not caught.
- **An event asserts only what was established.** `Expired` is raised only
  after the signature verified, so its `principal` is authentic. `Invalid`
  copies the `principal` from a token that failed verification — the bearer's
  claim. Treat it as untrusted input.
- **The crate bounds what an event repeats.** Validated text is carried whole;
  unvalidated text — a failed grant's claimed principal and error text, what
  a refused policy request named — comes as a `BoundedText`: at most 256
  bytes, with the original length kept.

Not reported: grants that pass verification, single-capability `CapabilityToken`s,
tombstones that arrive by `merge`, and `AccessController::revoke`.
````

**C6.2** `book/src/api/crypto.md`: insert after the paragraph that ends
`A token whose fields are altered after signing fails verification.` (in
"Verifying Tokens" — the Security Properties bullet ends in those words too;
that is not the place):

```markdown

> Added in 0.6.0 — not in published 0.5. Every grant that fails
> `GrantVerifier::verify` or `GrantVerifier::verify_at` — expired, invalid, or
> a clock `verify` could not read — is offered to the verifier's token-audit
> sink as a `TokenEvent::GrantDenied` (`Expired { expires_at, now }` or
> `Invalid { reason }`); a grant that passes is not reported. See [Token Lifecycle Events](audit.md#token-lifecycle-events).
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
  after the outcome; a failing sink changes no result (the call is
  synchronous, and a panic in a sink is not caught). Text an event repeats
  from an unvalidated grant or request is a `audit::BoundedText` — at most
  256 bytes, with the original length kept. With no sink installed nothing is
  offered.
```

## Tests

Three layers. Three unit tests sit beside the code they exercise: U2 and U3
in `src/audit.rs`, U1 in `src/crypto.rs`. U1 and U2 are there because what
they drive is private — a poisoned lock, and the clock seam. U3 holds
`head_of_rendered` to its property without depending on the shape of an
example (round 5). In `tests/token_lifecycle_audit.rs` (C4),
26 integration tests make every other assertion through the public interface.
Around them 12 doc tests: ten run under default features (nine in
`src/audit.rs`, one in `src/crdt.rs`) and two, in `src/crypto.rs`, only with
`crypto`. Six of the `audit.rs` examples need no `std` at all. Each test
below lists every assertion it makes; a test that omits one is not the
contract's test.

| # | Test | Gate | Asserts |
|---|---|---|---|
| T1 | `grant_issuance_is_reported_with_the_token_fields` | — | one event; it is `GrantIssued`; `principal == alice`; `nonce == token.nonce == [7;16]`; `expires_at == Some(100) == token.expires_at`; `before <= timestamp <= after`; `timestamp()` equals the field |
| T2 | `every_grant_issuance_path_reports_exactly_one_event` | — | for each of `issue_grant`, `issue_grant_with_expiry`, `issue_grant_with_options`: exactly one event, `GrantIssued`, `principal == alice`, `nonce == token.nonce`, `expires_at == token.expires_at`; `issue_grant` → `None`; `issue_grant_with_expiry(100)` → `Some(100)` |
| T3 | `a_refused_issuance_reports_nothing` | — | `issue_grant` refuses a `[300]` partition, a `[1, 2]` partition, and a 256-element partition (`Err(InvalidGrantPartition { .. })`), and a 65,536-byte principal, 65,536 capabilities, and a 65,536-byte capability id (`Err(CryptoVerificationFailed(_))`); all six are `Err`; no events — one input for each of the function's six leaf refusal branches (three in the wire-limit check, three in the partition check) |
| T4 | `an_expired_grant_is_reported_once_with_both_instants` | — | `verify_at(token, 250)` → `Err(GrantExpired { expires_at: 100, now: 250 })`; one event; `GrantDenied` with `principal == BoundedText::whole("alice")`, `nonce == [7;16]`, `reason == Expired { expires_at: 100, now: 250 }`, `before <= timestamp <= after`, `timestamp()` equals the field |
| T5 | `every_other_denial_is_reported_as_invalid_with_the_bounded_error_text` | — | nine invalid grants — another issuer's signature, a corrupted signature, a 10-byte signature, a `[300]` partition, a `[1, 2]` partition, a 256-element partition, a 65,536-byte claimed principal, a 65,536-byte claimed capability id, 65,536 claimed capabilities — each issued with expiry 100 (`token.expires_at == Some(100)` is asserted) and **asked about at 250**: `verify_at` is `Err(e)`, `e` is not `GrantExpired`, `e`'s text contains the fragment naming its branch (and a partition case's `e.partition` is the claimed one); one event; `GrantDenied` with `principal == head(token.principal)`, `nonce == token.nonce`, `reason == Invalid { head(e.to_string()) }`, `before <= timestamp <= after`, `timestamp()` equals the field |
| T6 | `verify_reports_once_not_twice` | — | `verify(token)` → `GrantExpired { expires_at: 100, now }` with `now >= 100`; exactly one event |
| T7 | `a_passing_grant_is_not_reported` | — | `verify_at(token, 99)` is `Ok` and `verified.token() == &token`; `verify(token)` is `Ok`; no events |
| T8 | `a_denial_reports_the_claimed_principal_of_an_unverified_token` | — | after `token.principal = mallory`: `verify_at(token, 0)` is `Err`; one event; `GrantDenied` with `principal == BoundedText::whole("mallory")` and not truncated, `nonce == [7;16]`, `reason == Invalid { head(e.to_string()) }`, `before <= timestamp <= after` |
| T9 | `policy_refusal_is_reported_with_the_refused_capability_and_reports_no_issuance` | policy | result is `Err(GrantDeniedByPolicy { principal: "alice", capability: "manage" })`; one event; `PolicyDenied` with `principal == BoundedText::whole("alice")`, `capability == Some(whole("manage"))`, `before <= timestamp <= after`, `timestamp()` equals the field |
| T10 | `policy_refusal_for_an_absent_principal_names_the_first_requested_capability` | policy | result is `Err(GrantDeniedByPolicy { principal: "mallory", capability: "read" })`; one event; `PolicyDenied` with `principal == whole("mallory")`, `capability == Some(whole("read"))` |
| T11 | `policy_refusal_for_an_absent_principal_and_an_empty_request_has_no_capability` | policy | result is `Err(GrantDeniedByPolicy { principal: "mallory", capability: "" })`; one event; `PolicyDenied` with `principal == whole("mallory")`, `capability == None` |
| T12 | `a_successful_policy_issuance_reports_only_the_grant` | policy | exactly one event; `GrantIssued` with `principal == alice`, `nonce == token.nonce`, `expires_at == None` |
| T13 | `revoking_reports_once_per_call_even_when_already_tombstoned` | — | first `revoke_grant` → one `GrantRevoked { nonce }` with `before <= timestamp <= after` and `timestamp()` equal to the field; second call → still `Ok`, state still reports revoked; three events: `[GrantRevoked, GrantRevoked, RevocationChecked { revoked: true }]`, all with the nonce |
| T14 | `a_tombstone_check_reports_the_answer_either_way` | — | first check → one `RevocationChecked { nonce: [5;16], revoked: false }` with `before <= timestamp <= after` and `timestamp()` equal to the field; after revoking `[6;16]` and checking it → three events, the last `RevocationChecked { nonce: [6;16], revoked: true }` |
| T15 | `one_sink_records_a_grant_lifecycle_in_call_order` | — | after issue → verify(99) → revoke → check → verify(250): exactly four events in this order — `GrantIssued { alice, [7;16], Some(100) }`, `GrantRevoked { [7;16] }`, `RevocationChecked { [7;16], true }`, `GrantDenied { whole("alice"), [7;16], Expired { 100, 250 } }`; every `timestamp()` > 0 and equal to that event's `timestamp` field |
| T16 | `a_failing_sink_changes_no_outcome` | policy optional | with a sink that refuses everything: issuance is `Ok` and byte-identical (`to_bytes`) to a sink-less issuer's; `verify_at(99)` is `Ok`; `verify_at(250)` is `Err(GrantExpired { 100, 250 })`; `revoke_grant` is `Ok`; the check answers `true`; with `policy`, the refusal is `Err(GrantDeniedByPolicy { .. })`; the sink was offered exactly `4` events (`5` with `policy`) |
| T17 | `clones_of_a_state_share_its_sink` | — | revoking on a clone records; the original still answers `false`; two events: `GrantRevoked { [4;16] }`, then `RevocationChecked { [4;16], false }` |
| T18 | `an_invalid_denial_carries_at_most_the_bound_of_the_claimed_principal` | — | with a claimed principal of 255 `a`s then `é` then 50 `z`s (307 bytes): `verify_at(token, 0)` is `Err` and not `GrantExpired`; one event; `GrantDenied` with `principal == { text: 255 `a`s, original_bytes: 307 }` and `is_truncated()`; `nonce == [7;16]`; `reason == Invalid { head(e.to_string()) }`; `before <= timestamp <= after`; `timestamp()` equals the field |
| T19 | `an_expired_denial_carries_an_authentic_principal_whole` | — | a signed 300-byte principal, expired: one event; `GrantDenied` with `principal == whole(300 `p`s)`, `original_bytes == 300`, not truncated, `nonce == [7;16]`, `reason == Expired { 100, 250 }` |
| T20 | `an_invalid_denial_carries_at_most_the_bound_of_the_error_text` | — | a 256-element partition: `verify_at` is `Err(InvalidGrantPartition { .. })` and its text is longer than `MAX_BYTES`; one event; `GrantDenied` whose `Invalid.reason` has `text.len() == 256` (a literal), `original_bytes == error text length`, `is_truncated()`, and is a prefix of the error text |
| T21 | `single_capability_issuance_is_not_reported` | — | `issue` and `issue_batch` both `Ok`; no events |
| T22 | `tombstones_arriving_by_merge_are_not_reported` | — | a local check before the merge → one event; after `merge` of a state holding the tombstone: the state answers `true`, and exactly two events, both `RevocationChecked` (`false`, then `true`) |
| T23 | `a_revoke_stands_when_its_sink_panics` | — | with a sink that panics on `GrantRevoked`: `catch_unwind(revoke_grant)` is `Err` (the panic propagates); the state answers `true` (the tombstone was already in); the sink recorded only that one check |
| T24 | `audited_components_keep_their_auto_traits_and_record_stays_unambiguous` | — | compiles: `CapabilityIssuer`, `GrantVerifier`, `CrdtState` and `Arc<dyn TokenAuditSink>` are each `Send + Sync + UnwindSafe + RefUnwindSafe`; one `InMemoryAudit` takes `record(&decision)` and `record_token(&event)`; exactly one decision record, equal to `decision` field for field; `token_events() == [event]` |
| T25 | `a_policy_denial_carries_at_most_the_bound_of_what_was_requested` | policy | a request naming a 300-byte principal and a 300-byte capability id: result is `Err(GrantDeniedByPolicy { .. })` with both strings 300 bytes; one event; `PolicyDenied` with `principal.text.len() == 256` (a literal), `principal.original_bytes == 300`, truncated; `capability` likewise `Some(…)` with a literal `256`; `before <= timestamp <= after`; `timestamp()` equals the field |
| U1 | `a_clock_failure_is_refused_and_reported_once` (in `src/crypto.rs`) | crypto | a clock reading taken before the epoch is `Err`; `verify_with_clock(grant, Err(..))` is `Err(CryptoVerificationFailed(text))` with `text` starting `clock error:`; one event; `GrantDenied` with `principal == head_of("alice")`, `nonce == grant.nonce`, `reason == Invalid` starting `crypto verification failed: clock error:` and not truncated |

| U2 | `a_poisoned_lock_still_yields_what_was_recorded` (in `src/audit.rs`) | — | after recording three distinct events and panicking while holding the lock: the lock is poisoned; `token_events()` returns exactly those three, in order; a further `record_token` is `Ok(())`, and what is read back afterwards is exactly what was read before it |
| U3 | `nothing_after_a_cut_piece_is_kept_whatever_would_still_fit` (in `src/audit.rs`) | — | the three-piece `Display` of the `head_of_rendered` example, as an ordinary test that needs no `std`: a cut piece leaves nothing after it, a longer tail after the cut still adds nothing; when everything fits every piece is kept; exactly the budget is the whole text; a two-byte character that fits at the boundary is kept, and what after it does not fit is not; a whole multi-byte piece has its bytes taken off the budget; a partly kept piece ends the head though a byte is left over; an empty piece is not a cut; a three- and a four-byte character are cut at an inner offset; and, against one stated oracle — the longest prefix of the pieces joined that fits in the bound and ends on a character boundary — characters of two, three and four bytes at exact fit, one byte more, one byte less, at every inner offset with a piece after it that would still fit; an empty piece after a cut reopens nothing; a whole piece that mixes widths is charged by its bytes, in either order; narrower characters after the one that does not fit; every ordered pair in one piece; a cut in the first piece that is not empty; first pieces of wide characters; lengths around the boundaries of eight, sixteen and twenty-four bits, the original and the discarded length each, in one piece, in halves and in blocks; thirty-two pieces with line endings, a carriage return on its own, a byte-order mark, spaces, marks and characters that print as nothing, every named case also through three renderers, one of them writing each character; and, from revisions 10 to 12, 1,314,692 enumerated piece sequences against the oracle and 40,000 drawn by a seeded generator |
| T26 | `a_policy_denial_for_an_empty_capability_name_still_names_it` | policy | an empty `CapabilityId` deserialized from JSON (`as_str() == ""`) is requested for `alice`: result is `Err(GrantDeniedByPolicy { principal: "alice", capability: "" })`; one event; `PolicyDenied` with `principal == whole("alice")` and `capability == Some({ text: "", original_bytes: 0 })` |

In the table, `whole(..)` and `head(..)` are `BoundedText::whole` and the
test's own re-statement of `BoundedText::head_of` (a cut on a character
boundary, with the original length) — the library's cut is pinned by the five
`BoundedText` doc tests and by the explicit numbers in T18, T19, T20 and T25.

Five guarantees are **not claimed as tested**. They are properties of the
verbatim contract text, pinned by it and by review. They differ in *why* no
test covers them, and the contract does not blur that:

- **Only instrumentation can tell them apart** — no returned value and no
  recorded event differs; a counting allocator does. These are labelled
  *pinned* in the appendix:
  - an event payload is not *built* without a sink (C1.4: the closure runs
    only inside the `if let`; every hook site builds inside the closure);
  - `GrantIssued` is offered after signing (C2.5), and a denial after its
    refusal is decided (C2.9) — a panicking sink cannot reveal either through
    a returned value or a recorded event, since the caller never gets the
    token or the error either way.
- **The input cannot be produced.** `verify` routes through the clock seam
  (C2.8), and its only input is the system clock: no test can make it fail.
  Under a failed clock the contract **records a denial and a bypass records
  none** — a difference in recorded events, which round 3 showed with a
  wrapped clock read. `dead_code` under `-D warnings` fails on a *complete*
  bypass; a *partial* one (apply `?`, then pass `Ok`) passes every test and
  lint. The wiring is covered by the verbatim text alone.
- **A property of the source, not of behaviour.** `denial_of` stays
  exhaustive rather than collapsing to a catch-all (C2.10): for the enum as
  it is, the catch-all behaves identically, and only the compiler's refusal
  of a 26th variant tells them apart.

## Constraints

- No new dependencies; `Cargo.toml` and `Cargo.lock` untouched.
- `// SPDX-License-Identifier: Apache-2.0` header on the new `.rs` file.
- Exhaustive `match` on every enum in library code: no `_ =>` arm and no
  catch-all binding arm. `denial_of` names all 25 variants of `SchubertError`;
  `issue_grant_under_policy` inspects no error.
- No `unwrap`, `expect`, `panic!`, or `todo!` in library code — tests and doc
  tests may use them. This unit adds no `.lock().unwrap()`: the new
  `InMemoryAudit` methods take the lock without one, and the existing
  `records` handling is not touched.
- Every new public item has a doc comment with a summary line; every new
  public function compiled under `std` — trait methods included — has a
  runnable `# Examples` block, and every fallible one a `# Errors` section.
  One new function is not: the `no_std` twin of `InMemoryAudit::token_events`
  carries no example of its own. Its `std` twin carries the runnable example
  for both, and a `cfg` selects between them.
- Doc examples that need `crypto` live on items inside `src/crypto.rs`, which
  is only compiled with that feature — nothing in `src/audit.rs` or
  `src/crdt.rs` may link to or name a `crypto` item as an intra-doc link.
- The `std`-feature-off configuration must compile — library and unit tests
  alike — **and its docs and doctests must not regress**: every item that
  names `TokenAuditSink`, `TokenAuditHook`, `emit_token_event`, or
  `offer_denial` is `#[cfg(feature = "std")]`, field initializers included,
  and so is every test that uses one of them. This unit adds no ungated doc
  comment that links to a `std`-gated item (the two pre-existing links to
  `AuditSink` in `src/audit.rs` are baseline and stay). Of the doctests this
  unit adds to `src/audit.rs`, the six that need no sink run without `std`;
  the three that need one sit on `std`-gated items and are not compiled
  without it.
- No wire-format, signature, or error-enum change. `SchubertError` gains no
  variant. `GrantPolicy::may_issue`'s public behavior is unchanged.
- Files out of bounds are listed under **Files**.

## Completion

Each gate is ONE self-contained call. `<attempt>` starts at `1` and advances on
every retry of that gate (a retry never overwrites the failed attempt's log).
`target/gates/` is git-ignored. Run the gates on files that carry their
real modification times: cargo trusts mtimes, and a tree restored from an
archive, or copied back with timestamps preserved, can hand a gate a binary
built from a mutant — the gate then reports the mutant's result on a tree
that is byte-identical to the contract's. After such a restore, give the
sources a new mtime or use a fresh target directory (revision 7 met this:
three gates turned red on a restored tree until the artifacts were rebuilt).

Four gates read the base commit from git — 9 and 15 to build the rustdoc
baseline, 18 for the bytes and modes to compare against, 19 for the entries
of the base to compare with the commit's. They name it by its
full object ID, `7f9a0fcf68c6da213ecb06df7f62a5c751a64a70`, with replacement
objects disabled, and fail unless it resolves to a commit: `7f9a0fc` on its
own is a name, and `git replace`, a local tag or another repository's refs
can give that name any commit (round 7). So the tree under test must sit
where git finds the repository — `GIT_DIR=/path/to/Schubert/.git` for a
`git archive | tar -x` tree — or be a clone of it. Gate 18 asks git for
nothing else: what is on disk it reads from disk. Gate 19 is the
exception: it clears those variables before its first command and runs only
at the root of a clone.

Gates 1 to 18 run on a working tree, before handoff. Gate 19 runs on a
commit, after it is made and before the PR, and takes `A5_PLAN_COMMIT` —
the commit that holds the approved contract — from the session that
commits. What the gates assume of their surroundings is stated under *What
the gates assume* below. It is a precondition, not a result.

```bash
bash -c 'set +e; G=target/gates/a5-1; mkdir -p "$G"; cargo fmt --all --check > "$G/fmt.log" 2>&1; rc=$?; tail -5 "$G/fmt.log"; echo "fmt.log exit=$rc"; exit $rc'
bash -c 'set +e; export CARGO_TERM_COLOR=never; G=target/gates/a5-1; mkdir -p "$G"; N=test; cargo test > "$G/$N.log" 2>&1; rc=$?; grep -a -E "test result|FAILED|error|skipping|ignored|Running" "$G/$N.log" | tail -40; grep -a -E "\.\.\. ignored" "$G/$N.log" > "$G/ignored.txt"; grep -a -v -x -F -e "test src/axum.rs - axum::AuthPrincipal (line 49) ... ignored" -e "test src/composition.rs - composition (line 22) ... ignored" -e "test src/controller.rs - controller::AccessController::check_batch (line 720) ... ignored" -e "test src/lib.rs - axum (line 137) ... ignored" "$G/ignored.txt" > "$G/ignored-unexpected.txt"; i=$(wc -l < "$G/ignored.txt"); u=$(wc -l < "$G/ignored-unexpected.txt"); a=$(awk "/Running tests\/token_lifecycle_audit.rs/{f=1;next} f&&/^test result/{print; exit}" "$G/$N.log"); case "$a" in "test result: ok. 0 passed; 0 failed; 0 ignored;"*) t=ok;; *) t=BAD;; esac; echo "$N.log exit=$rc; ignored=$i (baseline 1), unexpected=$u; audit target: $t (${a:-no result line})"; test $rc -eq 0 -a $u -eq 0 -a $i -eq 1 -a "$t" = ok'
bash -c 'set +e; export CARGO_TERM_COLOR=never; G=target/gates/a5-1; mkdir -p "$G"; N=test-serde; cargo test --features serde > "$G/$N.log" 2>&1; rc=$?; grep -a -E "test result|FAILED|error|skipping|ignored|Running" "$G/$N.log" | tail -40; grep -a -E "\.\.\. ignored" "$G/$N.log" > "$G/ignored.txt"; grep -a -v -x -F -e "test src/axum.rs - axum::AuthPrincipal (line 49) ... ignored" -e "test src/composition.rs - composition (line 22) ... ignored" -e "test src/controller.rs - controller::AccessController::check_batch (line 720) ... ignored" -e "test src/lib.rs - axum (line 137) ... ignored" "$G/ignored.txt" > "$G/ignored-unexpected.txt"; i=$(wc -l < "$G/ignored.txt"); u=$(wc -l < "$G/ignored-unexpected.txt"); a=$(awk "/Running tests\/token_lifecycle_audit.rs/{f=1;next} f&&/^test result/{print; exit}" "$G/$N.log"); case "$a" in "test result: ok. 0 passed; 0 failed; 0 ignored;"*) t=ok;; *) t=BAD;; esac; echo "$N.log exit=$rc; ignored=$i (baseline 1), unexpected=$u; audit target: $t (${a:-no result line})"; test $rc -eq 0 -a $u -eq 0 -a $i -eq 1 -a "$t" = ok'
bash -c 'set +e; export CARGO_TERM_COLOR=never; G=target/gates/a5-1; mkdir -p "$G"; N=test-crypto; cargo test --features crypto > "$G/$N.log" 2>&1; rc=$?; grep -a -E "test result|FAILED|error|skipping|ignored|Running" "$G/$N.log" | tail -40; grep -a -E "\.\.\. ignored" "$G/$N.log" > "$G/ignored.txt"; grep -a -v -x -F -e "test src/axum.rs - axum::AuthPrincipal (line 49) ... ignored" -e "test src/composition.rs - composition (line 22) ... ignored" -e "test src/controller.rs - controller::AccessController::check_batch (line 720) ... ignored" -e "test src/lib.rs - axum (line 137) ... ignored" "$G/ignored.txt" > "$G/ignored-unexpected.txt"; i=$(wc -l < "$G/ignored.txt"); u=$(wc -l < "$G/ignored-unexpected.txt"); a=$(awk "/Running tests\/token_lifecycle_audit.rs/{f=1;next} f&&/^test result/{print; exit}" "$G/$N.log"); case "$a" in "test result: ok. 20 passed; 0 failed; 0 ignored;"*) t=ok;; *) t=BAD;; esac; echo "$N.log exit=$rc; ignored=$i (baseline 1), unexpected=$u; audit target: $t (${a:-no result line})"; test $rc -eq 0 -a $u -eq 0 -a $i -eq 1 -a "$t" = ok'
bash -c 'set +e; export CARGO_TERM_COLOR=never; G=target/gates/a5-1; mkdir -p "$G"; N=test-crypto-policy; cargo test --features crypto,policy > "$G/$N.log" 2>&1; rc=$?; grep -a -E "test result|FAILED|error|skipping|ignored|Running" "$G/$N.log" | tail -40; grep -a -E "\.\.\. ignored" "$G/$N.log" > "$G/ignored.txt"; grep -a -v -x -F -e "test src/axum.rs - axum::AuthPrincipal (line 49) ... ignored" -e "test src/composition.rs - composition (line 22) ... ignored" -e "test src/controller.rs - controller::AccessController::check_batch (line 720) ... ignored" -e "test src/lib.rs - axum (line 137) ... ignored" "$G/ignored.txt" > "$G/ignored-unexpected.txt"; i=$(wc -l < "$G/ignored.txt"); u=$(wc -l < "$G/ignored-unexpected.txt"); a=$(awk "/Running tests\/token_lifecycle_audit.rs/{f=1;next} f&&/^test result/{print; exit}" "$G/$N.log"); case "$a" in "test result: ok. 26 passed; 0 failed; 0 ignored;"*) t=ok;; *) t=BAD;; esac; echo "$N.log exit=$rc; ignored=$i (baseline 1), unexpected=$u; audit target: $t (${a:-no result line})"; test $rc -eq 0 -a $u -eq 0 -a $i -eq 1 -a "$t" = ok'
bash -c 'set +e; export CARGO_TERM_COLOR=never; G=target/gates/a5-1; mkdir -p "$G"; N=test-all; cargo test --all-features > "$G/$N.log" 2>&1; rc=$?; grep -a -E "test result|FAILED|error|skipping|ignored|Running" "$G/$N.log" | tail -40; grep -a -E "\.\.\. ignored" "$G/$N.log" > "$G/ignored.txt"; grep -a -v -x -F -e "test src/axum.rs - axum::AuthPrincipal (line 49) ... ignored" -e "test src/composition.rs - composition (line 22) ... ignored" -e "test src/controller.rs - controller::AccessController::check_batch (line 720) ... ignored" -e "test src/lib.rs - axum (line 137) ... ignored" "$G/ignored.txt" > "$G/ignored-unexpected.txt"; i=$(wc -l < "$G/ignored.txt"); u=$(wc -l < "$G/ignored-unexpected.txt"); a=$(awk "/Running tests\/token_lifecycle_audit.rs/{f=1;next} f&&/^test result/{print; exit}" "$G/$N.log"); case "$a" in "test result: ok. 26 passed; 0 failed; 0 ignored;"*) t=ok;; *) t=BAD;; esac; echo "$N.log exit=$rc; ignored=$i (baseline 4), unexpected=$u; audit target: $t (${a:-no result line})"; test $rc -eq 0 -a $u -eq 0 -a $i -eq 4 -a "$t" = ok'
bash -c 'set +e; G=target/gates/a5-1; mkdir -p "$G"; cargo clippy --all-targets -- -D warnings > "$G/clippy.log" 2>&1; rc=$?; tail -5 "$G/clippy.log"; echo "clippy.log exit=$rc"; exit $rc'
bash -c 'set +e; G=target/gates/a5-1; mkdir -p "$G"; cargo clippy --all-targets --all-features -- -D warnings > "$G/clippy-all.log" 2>&1; rc=$?; tail -5 "$G/clippy-all.log"; echo "clippy-all.log exit=$rc"; exit $rc'
bash -c 'set +e; export CARGO_TERM_COLOR=never; G=target/gates/a5-1; mkdir -p "$G"; norm() { sed -n "/^warning: /,\$p" "$1" | sed -e "/generated [0-9][0-9]* warnings\?\$/,\$d" -e "s/^\( *--> [^:]*\):[0-9]*:[0-9]*\$/\1/" -e "/^ *[0-9][0-9]* |/{s/^ *[0-9][0-9]* |/ |/;b}" -e "/^ *| *[\^ ]*\$/d" -e "/^ *[\^][\^ ]*\$/d"; }; count() { grep -a -c "^warning: " "$1"; }; cargo doc --no-deps > "$G/doc.log" 2>&1; rc=$?; W="git --no-replace-objects"; C=7f9a0fcf68c6da213ecb06df7f62a5c751a64a70; kind=$($W cat-file -t "$C" 2>/dev/null); B=$(mktemp -d); $W archive "$C" > "$G/base.tar"; ga=$?; tar -x -C "$B" < "$G/base.tar"; (cd "$B" && cargo doc --no-deps > doc.log 2>&1); rb=$?; norm "$B/doc.log" > "$G/warns-baseline.txt"; norm "$G/doc.log" > "$G/warns.txt"; cb=$(count "$B/doc.log"); ct=$(count "$G/doc.log"); rm -rf "$B"; diff "$G/warns-baseline.txt" "$G/warns.txt"; d=$?; nb=$(wc -c < "$G/warns-baseline.txt"); echo "doc.log exit=$rc; base=$kind/$ga; rustdoc warnings: $((ct-1)), at 7f9a0fc: $((cb-1)); normalized baseline: $nb bytes; diagnostics diff exit=$d"; test $rc -eq 0 -a $ga -eq 0 -a "$kind" = commit -a $rb -eq 0 -a $d -eq 0 -a $nb -gt 0 -a $((cb-1)) -eq 20 -a $((ct-1)) -eq 20'
bash -c 'set +e; G=target/gates/a5-1; mkdir -p "$G"; RUSTDOCFLAGS="-D warnings" cargo doc --all-features --no-deps > "$G/doc-all.log" 2>&1; rc=$?; tail -5 "$G/doc-all.log"; echo "doc-all.log exit=$rc"; exit $rc'
bash -c 'set +e; G=target/gates/a5-1; mkdir -p "$G"; cargo check --target wasm32-unknown-unknown --no-default-features > "$G/wasm-nodefault.log" 2>&1; rc=$?; tail -5 "$G/wasm-nodefault.log"; echo "wasm-nodefault.log exit=$rc"; exit $rc'
bash -c 'set +e; G=target/gates/a5-1; mkdir -p "$G"; cargo check --target wasm32-unknown-unknown --features wasm > "$G/wasm-feature.log" 2>&1; rc=$?; tail -5 "$G/wasm-feature.log"; echo "wasm-feature.log exit=$rc"; exit $rc'
bash -c 'set +e; G=target/gates/a5-1; mkdir -p "$G"; mdbook build > "$G/mdbook.log" 2>&1; rc=$?; tail -5 "$G/mdbook.log"; echo "mdbook.log exit=$rc"; exit $rc'
bash -c 'set +e; export CARGO_TERM_COLOR=never; unset CARGO_ENCODED_RUSTDOCFLAGS CARGO_BUILD_RUSTDOCFLAGS CARGO_ENCODED_RUSTFLAGS; export RUSTDOCFLAGS= RUSTFLAGS= CARGO_TERM_QUIET=false RUST_TEST_NOCAPTURE=0 CARGO_UNSTABLE_PROFILE_RUSTFLAGS=false; G=target/gates/a5-1; mkdir -p "$G"; L="$G/doc-test-nodefault.log"; cargo test --doc --no-default-features > "$L" 2>&1; rc=$?; grep -a -E "^test result|\.\.\. (FAILED|ignored)" "$L"; summary=$(grep -a -E "^test result" "$L" | sed -E "s/; finished in [0-9.]+s\$//"); failed=$(grep -a -c -E "^test src/audit\.rs - audit \(line [0-9]+\) \.\.\. FAILED\$" "$L"); failed_all=$(grep -a -c -E "\.\.\. FAILED\$" "$L"); kept=$(grep -a -c -F -x "test src/composition.rs - composition (line 22) ... ignored" "$L"); ign=$(grep -a -c -E "\.\.\. ignored\$" "$L"); n1=$(grep -a -E "^test src/audit\.rs - audit \(line [0-9]+\) \.\.\. FAILED\$" "$L" | sed -n -E "s|^test src/audit\.rs - audit \(line ([0-9]+)\) \.\.\. FAILED\$|\1|p"); hdrall=$(grep -a -c -E "^---- .* stdout ----$" "$L"); n2=$(grep -a -E "^---- src/audit\.rs - audit \(line [0-9]+\) stdout ----\$" "$L" | sed -n -E "s|^---- src/audit\.rs - audit \(line ([0-9]+)\) stdout ----\$|\1|p"); same=$([ -n "$n1" ] && [ "$n1" = "$n2" ] && echo 1 || echo 0); promised=0; for t in audit::BoundedText audit::BoundedText::whole audit::BoundedText::head_of audit::BoundedText::head_of_rendered audit::BoundedText::is_truncated audit::TokenEvent::timestamp; do [ "$(grep -a -c -E "^test src/audit\.rs - $t \(line [0-9]+\) \.\.\. ok\$" "$L")" = 1 ] && promised=$((promised+1)); done; known=$(grep -a -c -F -x -- "error[E0432]: unresolved import \`schubert::audit::AuditSink\`" "$L"); ln=$(grep -a -A1 -F -x -- "error[E0432]: unresolved import \`schubert::audit::AuditSink\`" "$L" | sed -n 2p | sed -n -E "s|^ *--> src/audit\.rs:([0-9]+):[0-9]+\$|\1|p"); where=$([ -n "$ln" ] && echo 1 || echo 0); source=$(grep -a -A8 -F -x -- "error[E0432]: unresolved import \`schubert::audit::AuditSink\`" "$L" | grep -a -c -E "^ *$ln \| use schubert::audit::\{AuditSink, DecisionRecord\};\$"); panics=$(grep -a -c "panicked" "$L"); aborts=$(grep -a -c -E "^error: aborting due to" "$L"); one=$(grep -a -c -F -x "error: aborting due to 1 previous error" "$L"); errs=$(( $(grep -a -c -E "^error" "$L") - $(grep -a -c -E "^error: (aborting due to|doctest failed|test failed|[0-9]+ target)" "$L") )); echo "doc-test-nodefault.log exit=$rc; summary: $summary; lines ending FAILED=$failed_all, of which the module example=$failed; failure-block headers=$hdrall, label and header on the same line=$same; known failure: diagnostic=$known, located at src/audit.rs line [$ln]=$where, quoting its own import at that line=$source; error lines=$errs, abort lines=$aborts, of which one-error=$one, panics=$panics; lines ending ignored=$ign, of which the baseline one=$kept; promised examples passing once each=$promised/6"; test $rc -eq 101 -a "$summary" = "test result: FAILED. 22 passed; 1 failed; 1 ignored; 0 measured; 0 filtered out" -a $failed -eq 1 -a $failed_all -eq 1 -a $kept -eq 1 -a $ign -eq 1 -a $hdrall -eq 1 -a $same -eq 1 -a $promised -eq 6 -a $known -eq 1 -a $where -eq 1 -a $source -eq 1 -a $panics -eq 0 -a $aborts -eq 1 -a $one -eq 1 -a $errs -eq 1'
bash -c 'set +e; export CARGO_TERM_COLOR=never; G=target/gates/a5-1; mkdir -p "$G"; norm() { sed -n "/^warning: /,\$p" "$1" | sed -e "/generated [0-9][0-9]* warnings\?\$/,\$d" -e "s/^\( *--> [^:]*\):[0-9]*:[0-9]*\$/\1/" -e "/^ *[0-9][0-9]* |/{s/^ *[0-9][0-9]* |/ |/;b}" -e "/^ *| *[\^ ]*\$/d" -e "/^ *[\^][\^ ]*\$/d"; }; count() { grep -a -c "^warning: " "$1"; }; cargo doc --no-default-features --no-deps > "$G/doc-nodefault.log" 2>&1; rc=$?; W="git --no-replace-objects"; C=7f9a0fcf68c6da213ecb06df7f62a5c751a64a70; kind=$($W cat-file -t "$C" 2>/dev/null); B=$(mktemp -d); $W archive "$C" > "$G/base.tar"; ga=$?; tar -x -C "$B" < "$G/base.tar"; (cd "$B" && cargo doc --no-default-features --no-deps > doc.log 2>&1); rb=$?; norm "$B/doc.log" > "$G/warns-baseline-nodefault.txt"; norm "$G/doc-nodefault.log" > "$G/warns-nodefault.txt"; cb=$(count "$B/doc.log"); ct=$(count "$G/doc-nodefault.log"); rm -rf "$B"; diff "$G/warns-baseline-nodefault.txt" "$G/warns-nodefault.txt"; d=$?; nb=$(wc -c < "$G/warns-baseline-nodefault.txt"); echo "doc-nodefault.log exit=$rc; base=$kind/$ga; rustdoc warnings: $((ct-1)), at 7f9a0fc: $((cb-1)); normalized baseline: $nb bytes; diagnostics diff exit=$d"; test $rc -eq 0 -a $ga -eq 0 -a "$kind" = commit -a $rb -eq 0 -a $d -eq 0 -a $nb -gt 0 -a $((cb-1)) -eq 22 -a $((ct-1)) -eq 22'
bash -c 'set +e; G=target/gates/a5-1; mkdir -p "$G"; cargo check --no-default-features --features crypto > "$G/check-nodefault-crypto.log" 2>&1; rc=$?; tail -5 "$G/check-nodefault-crypto.log"; echo "check-nodefault-crypto.log exit=$rc"; exit $rc'
bash -c 'set +e; export CARGO_TERM_COLOR=never; G=target/gates/a5-1; mkdir -p "$G"; cargo test --no-default-features --features crypto --lib > "$G/test-nodefault-crypto-lib.log" 2>&1; rc=$?; grep -a -E "^test result|^error" "$G/test-nodefault-crypto-lib.log" | head -5; a=$(grep -a -E "^test result" "$G/test-nodefault-crypto-lib.log" | head -1); case "$a" in "test result: ok. 133 passed; 0 failed; 0 ignored;"*) t=ok;; *) t=BAD;; esac; echo "test-nodefault-crypto-lib.log exit=$rc; $t (${a:-no result line})"; test $rc -eq 0 -a "$t" = ok'
bash -c 'set +e; export GIT_OPTIONAL_LOCKS=0 LC_ALL=C; B=7f9a0fcf68c6da213ecb06df7f62a5c751a64a70; W="git --no-replace-objects"; G=target/gates/a5-1; mkdir -p "$G"; : > "$G/tree-wrong.txt"; : > "$G/tree-git.err"; kind=$($W cat-file -t "$B" 2>>"$G/tree-git.err"); gk=$?; $W ls-tree -r -z "$B" > "$G/tree-base.txt" 2>>"$G/tree-git.err"; gl=$?; $W ls-tree -r -z --name-only "$B" > "$G/tree-names0.txt" 2>>"$G/tree-git.err"; gn=$?; tr "\0" "\n" < "$G/tree-names0.txt" > "$G/tree-names.txt"; tr "\0" "\n" < "$G/tree-base.txt" > "$G/tree-entries.txt"; bo=$(grep -a -c -v "^100644 blob " "$G/tree-entries.txt"); t=$(printf "\t"); tracked=0; bad=0; while IFS= read -r -d "" e; do m=${e%% *}; r=${e#* }; r=${r#* }; s=${r%%"$t"*}; p=${e#*"$t"}; tracked=$((tracked+1)); perm=$(stat -c %a "$p" 2>>"$G/tree-git.err"); x=1; [ -n "$perm" ] && [ $(( 8#"$perm" & 8#111 )) -eq 0 ] && x=0; if [ "$m" = 100644 ] && [ -f "$p" ] && [ ! -L "$p" ] && [ $x -eq 0 ]; then case "$p" in CHANGELOG.md|book/src/api/audit.md|book/src/api/crypto.md|book/src/guide/crdt.md|src/audit.rs|src/crdt.rs|src/crypto.rs) ;; *) { $W cat-file blob "$s" > "$G/blob.tmp" 2>>"$G/tree-git.err" && cmp -s "$G/blob.tmp" "$p"; } || { echo "bytes $p" >> "$G/tree-wrong.txt"; bad=$((bad+1)); } ;; esac; else echo "$m $p" >> "$G/tree-wrong.txt"; bad=$((bad+1)); fi; done < "$G/tree-base.txt"; for p in tests/token_lifecycle_audit.rs docs/adr/0004-token-lifecycle-audit.md docs/plans/contracts/2026-12-15-A5-token-lifecycle-audit.md; do perm=$(stat -c %a "$p" 2>>"$G/tree-git.err"); x=1; [ -n "$perm" ] && [ $(( 8#"$perm" & 8#111 )) -eq 0 ] && x=0; { [ -f "$p" ] && [ ! -L "$p" ] && [ $x -eq 0 ]; } || { echo "new $p" >> "$G/tree-wrong.txt"; bad=$((bad+1)); }; done; find . \( -path ./target -o -path ./.git -o -path ./book/book \) -prune -o ! -type d -printf "%P\0" > "$G/tree-present0.txt" 2>>"$G/tree-git.err"; fr=$?; { cat "$G/tree-names.txt"; printf "%s\n" tests/token_lifecycle_audit.rs docs/adr/0004-token-lifecycle-audit.md docs/plans/contracts/2026-12-15-A5-token-lifecycle-audit.md; } | sort > "$G/expected.txt"; tr "\0" "\n" < "$G/tree-present0.txt" | sort > "$G/present.txt"; diff "$G/expected.txt" "$G/present.txt" > "$G/tree-inventory.diff"; iv=$?; printf "%s  %s\n" be33e4d115a8a2232a72a9be83812ba40031bfd173d4223bdec8c83656d815f5 CHANGELOG.md fee432df3f9a8da93c3b9e55b6b6506e4968a8df9f1a6ce6863d6c0778b19a2b book/src/api/audit.md 7f20156e9152c8a4836f8d5a9f01e49719c4fc0c93bd648dc381542cc918aa90 book/src/api/crypto.md d08f031e27e32cc8eca932bfa74e087401830322147c0a1cb0ac176946dfc99f book/src/guide/crdt.md 84480269bd6a8ca124457336e35f40a20a0725f4ae69c8513f253e6c4bfd3297 docs/adr/0004-token-lifecycle-audit.md 9839310ce8df434f921873f08c240bbe0b731c6e6976a0da7a545077d4231b33 src/audit.rs b82ee918c5f3ca835d7bda36ce24d50da3a71c3dd690c8f41b2c364e7b1b9e87 src/crdt.rs 8ba5d25db35cdaaa24f01efb477ed04a93e0fbcba0231d062836fcb0e72cb1f5 src/crypto.rs b2b5c6736894cac85aee10ce0dcb2896a1be62ca2bf9d64240104040f82f3dfc tests/token_lifecycle_audit.rs | sha256sum -c --quiet > "$G/tree-hashes.txt" 2>&1; h=$?; ge=0; [ -s "$G/tree-git.err" ] && ge=1; echo "tree against $B: base is a commit=$gk/$kind; git or tool stderr present=$ge; tracked files=$tracked (the 7 this contract rewrites are held to their digests below), wrong in bytes, type or mode=$bad, base entries not 100644 blobs=$bo; inventory diff exit=$iv (0 = exactly the tracked files, the contract and its two new files); their bytes are the contract=$h (0 = yes, 9 of 9)"; test $gk -eq 0 -a "$kind" = commit -a $gl -eq 0 -a $gn -eq 0 -a $ge -eq 0 -a $bo -eq 0 -a $tracked -eq 154 -a $bad -eq 0 -a $fr -eq 0 -a $iv -eq 0 -a $h -eq 0'
bash -c 'set +e; set -o pipefail; export GIT_OPTIONAL_LOCKS=0 LC_ALL=C GIT_NO_REPLACE_OBJECTS=1; unset GIT_DIR GIT_WORK_TREE GIT_COMMON_DIR GIT_INDEX_FILE GIT_OBJECT_DIRECTORY GIT_ALTERNATE_OBJECT_DIRECTORIES GIT_NAMESPACE GIT_GRAFT_FILE GIT_SHALLOW_FILE; B=7f9a0fcf68c6da213ecb06df7f62a5c751a64a70; g() { git --no-replace-objects "$@"; local s=$?; [ "$s" = 0 ] || printf "%s: %s\n" "$s" "$*" >> "$G/commit-git-status.txt"; return "$s"; }; W=g; P=docs/plans/contracts/2026-12-15-A5-token-lifecycle-audit.md; X="(CHANGELOG\.md|book/src/api/audit\.md|book/src/api/crypto\.md|book/src/guide/crdt\.md|src/audit\.rs|src/crdt\.rs|src/crypto\.rs)"; Y="(tests/token_lifecycle_audit\.rs|docs/adr/0004-token-lifecycle-audit\.md|docs/plans/contracts/2026-12-15-A5-token-lifecycle-audit\.md)"; G=$(pwd -P)/target/gates/a5-1; mkdir -p "$G"; : > "$G/commit-wrong.txt"; : > "$G/commit-git.err"; : > "$G/commit-git-status.txt"; ld=0; for d in "$G" "$(dirname "$G")" "$(dirname "$(dirname "$G")")"; do { [ -d "$d" ] && [ ! -L "$d" ]; } || ld=1; done; A=${A5_PLAN_COMMIT:-}; C=$($W rev-parse --verify HEAD 2>>"$G/commit-git.err"); rc=$?; ck=$($W cat-file -t "$C" 2>>"$G/commit-git.err"); kc=$?; ak=$($W cat-file -t "$A" 2>>"$G/commit-git.err"); ka=$?; bk=$($W cat-file -t "$B" 2>>"$G/commit-git.err"); kb=$?; ent() { $W ls-tree -r "$1" > "$2" 2>>"$G/commit-git.err"; }; ent "$B" "$G/commit-base.txt"; gb=$?; ent "$C" "$G/commit-head.txt"; gh=$?; cut -f2 "$G/commit-base.txt" > "$G/commit-base-paths.txt"; cut -f2 "$G/commit-head.txt" > "$G/commit-head-paths.txt"; { cat "$G/commit-base-paths.txt"; printf "%s\n" tests/token_lifecycle_audit.rs docs/adr/0004-token-lifecycle-audit.md docs/plans/contracts/2026-12-15-A5-token-lifecycle-audit.md; } | sort > "$G/commit-expected.txt"; sort "$G/commit-head-paths.txt" > "$G/commit-present.txt"; diff "$G/commit-expected.txt" "$G/commit-present.txt" > "$G/commit-paths.diff"; dp=$?; tr "\t" " " < "$G/commit-base.txt" > "$G/commit-base-spaces.txt"; tr "\t" " " < "$G/commit-head.txt" > "$G/commit-head-spaces.txt"; mo=$(grep -a -c -v "^100644 blob " "$G/commit-head.txt"); grep -a -v -E " $X$" "$G/commit-base-spaces.txt" | sort > "$G/commit-base-rest.txt"; grep -a -v -E " $X$| $Y$" "$G/commit-head-spaces.txt" | sort > "$G/commit-head-rest.txt"; diff "$G/commit-base-rest.txt" "$G/commit-head-rest.txt" > "$G/commit-rest.diff"; dr=$?; grep -a -E " $X$| $Y$" "$G/commit-head-spaces.txt" | grep -a -v -F " $P" | cut -d" " -f3- > "$G/commit-nine.txt"; n9=$(wc -l < "$G/commit-nine.txt"); $W ls-tree -r -t "$C" > "$G/commit-trees.txt" 2>>"$G/commit-git.err"; gt=$?; grep -a "^040000 tree " "$G/commit-trees.txt" | cut -f2 | sort > "$G/commit-dirs-present.txt"; : > "$G/commit-dirs-expected.txt"; while read -r p; do while [ "${p%/*}" != "$p" ]; do p=${p%/*}; printf "%s\n" "$p"; done; done < "$G/commit-expected.txt" > "$G/commit-dirs-expected.txt"; sort -u -o "$G/commit-dirs-expected.txt" "$G/commit-dirs-expected.txt"; diff "$G/commit-dirs-expected.txt" "$G/commit-dirs-present.txt" > "$G/commit-dirs.diff"; dd=$?; root=$($W rev-parse --verify "$C^{tree}" 2>>"$G/commit-git.err"); kr=$?; case "$root" in ""|*[!0-9a-f]*) kr=1;; esac; [ "${#root}" = 40 ] || kr=1; { echo "$root"; grep -a "^040000 tree " "$G/commit-trees.txt" | cut -d" " -f3 | cut -f1; } | while read -r t; do [ -n "$t" ] || continue; r=$($W ls-tree -z "$t" 2>>"$G/commit-git.err" | $W mktree -z 2>>"$G/commit-git.err") || r=""; [ "$r" = "$t" ] || echo "$t"; done > "$G/commit-noncanonical.txt"; nc=$(wc -l < "$G/commit-noncanonical.txt"); D="$G/commit-blobs"; rm -rf "$D"; mkdir -p "$D"; bad=0; while read -r s p; do mkdir -p "$D/$(dirname "$p")"; { $W cat-file blob "$s" > "$D/$p" 2>>"$G/commit-git.err" && [ -s "$D/$p" ]; } || { echo "blob $p" >> "$G/commit-wrong.txt"; bad=$((bad+1)); }; done < "$G/commit-nine.txt"; (cd "$D" && printf "%s  %s\n" be33e4d115a8a2232a72a9be83812ba40031bfd173d4223bdec8c83656d815f5 CHANGELOG.md fee432df3f9a8da93c3b9e55b6b6506e4968a8df9f1a6ce6863d6c0778b19a2b book/src/api/audit.md 7f20156e9152c8a4836f8d5a9f01e49719c4fc0c93bd648dc381542cc918aa90 book/src/api/crypto.md d08f031e27e32cc8eca932bfa74e087401830322147c0a1cb0ac176946dfc99f book/src/guide/crdt.md 84480269bd6a8ca124457336e35f40a20a0725f4ae69c8513f253e6c4bfd3297 docs/adr/0004-token-lifecycle-audit.md 9839310ce8df434f921873f08c240bbe0b731c6e6976a0da7a545077d4231b33 src/audit.rs b82ee918c5f3ca835d7bda36ce24d50da3a71c3dd690c8f41b2c364e7b1b9e87 src/crdt.rs 8ba5d25db35cdaaa24f01efb477ed04a93e0fbcba0231d062836fcb0e72cb1f5 src/crypto.rs b2b5c6736894cac85aee10ce0dcb2896a1be62ca2bf9d64240104040f82f3dfc tests/token_lifecycle_audit.rs | sha256sum -c --quiet > "$G/commit-hashes.txt" 2>&1); h9=$?; pb=$($W rev-parse --verify "$A:$P" 2>>"$G/commit-git.err"); kp=$?; cb=$($W rev-parse --verify "$C:$P" 2>>"$G/commit-git.err"); kq=$?; rt=0; R=$($W rev-parse --show-toplevel 2>>"$G/commit-git.err") || rt=1; [ "$R" = "$(pwd -P)" ] || rt=1; T="$G/checkout"; rm -rf "$T"; $W -c advice.detachedHead=false clone -q --no-hardlinks "$R" "$T" >>"$G/commit-git.err" 2>&1; cl=$?; $W -C "$T" -c advice.detachedHead=false checkout -q --detach "$C" >>"$G/commit-git.err" 2>&1; wk=$?; ch=$($W -C "$T" rev-parse --verify HEAD 2>>"$G/commit-git.err"); hc=$?; hq=0; [ "$ch" = "$C" ] || hq=1; cf=0; d="$G"; while [ "$d" != "$R" ] && [ "$d" != "/" ] && [ -n "$d" ]; do { [ -e "$d/.cargo/config.toml" ] || [ -e "$d/.cargo/config" ]; } && cf=1; d=$(dirname "$d"); done; [ "$d" = "$R" ] || cf=1; ge=0; [ -s "$G/commit-git.err" ] && ge=1; gs=$(wc -l < "$G/commit-git-status.txt"); echo "commit $C, approved plan ${A:-unset}: HEAD is a commit=$rc/$ck (status $kc), plan=$ak (status $ka), base=$bk (status $kb); tree listings=$gb $gt $gh; run from the root of the repository=$rt; path sets diff exit=$dp (0 = exactly the tracked files, the contract and its two new files); entries that are not 100644 blobs=$mo; directories beyond those of the files=$dd (diff exit); tree objects not canonical=$nc; root lookup=$kr; unchanged entries diff exit=$dr; nine digests from the blobs=$h9 (0 = yes), blobs unreadable=$bad; plan and commit resolve the contract=$kp $kq, contract blob equals the approved plan=$([ -n "$pb" ] && [ "$pb" = "$cb" ] && echo 1 || echo 0) (1 = yes); checkout at $T: clone=$cl checkout=$wk, clone HEAD is the verified commit=$hc $hq; cargo configuration between checkout and root=$cf; generated directories that are not directories=$ld; git commands that failed=$gs; git stderr present=$ge"; test -n "$A" -a $rc -eq 0 -a "$ck" = commit -a $kc -eq 0 -a "$ak" = commit -a $ka -eq 0 -a "$bk" = commit -a $kb -eq 0 -a $gb -eq 0 -a $gt -eq 0 -a $gh -eq 0 -a $rt -eq 0 -a $ge -eq 0 -a $dp -eq 0 -a $mo -eq 0 -a $dd -eq 0 -a $nc -eq 0 -a $dr -eq 0 -a $n9 -eq 9 -a $h9 -eq 0 -a $bad -eq 0 -a $kp -eq 0 -a $kq -eq 0 -a -n "$pb" -a "$pb" = "$cb" -a $cl -eq 0 -a $wk -eq 0 -a $hc -eq 0 -a $hq -eq 0 -a $cf -eq 0 -a $kr -eq 0 -a $ld -eq 0 -a $gs -eq 0'
```

Green is the **compound gate's** exit status. A producer's own status is
evidence, not the verdict: gate 14's `cargo test` exits 101 on the one known
failure and the gate is green; a test run that exits 0 with one test more
ignored is red. Each gate echoes the producer's status and its reconciliation
conditions on the last line — never an empty or filtered display. The exact
counts are properties of this revision and of the toolchain they were
verified with: `rustc 1.102.0-nightly (6181cc4f0 2026-11-28)`, the `nightly`
channel `rust-toolchain.toml` selects. The channel floats, and with it the
byte counts of the two normalised rustdoc baselines; the gates fail closed
rather than endure.

Reconciliation:

- **Ignored tests.** Exactly the four baseline doctests of premise 15 may
  report `ignored`. Each test gate fails unless **all** of these hold: the
  count of `ignored` lines equals the baseline for that configuration (1;
  4 under `--all-features`); every one of them is, as a **whole line and as
  a fixed string**, one of the four; and the audit target's own result line
  reads exactly as expected (20 or 26 passed, 0 failed, 0 ignored — 0 passed
  under default features and `serde`). Three rounds shaped that: a substring
  match let a reason quoting an allow-listed name through (round 2);
  whole-line *regexes* let `src/controllerXrs` through, because `.` is a
  wildcard (round 3); and a reason containing a NUL made `grep` treat the
  log as binary and report nothing at all (round 3), so every `grep` reads
  its log as text (`-a`) and an empty count is a failure, not a pass. The
  four lines do not move: none of the four files is edited above the
  doctest. Gate 17 holds its own configuration to the same standard: 133
  passed, 0 ignored.
- **Rustdoc.** Under default features `cargo doc --no-deps` exits 0 at
  `7f9a0fc` carrying 20 warnings, all pre-existing and all outside this
  unit's edits (premise 16). That gate therefore builds `7f9a0fc` beside the working tree and
  requires the **same diagnostics, in the same order, with line and column
  numbers removed** — so what is compared is each warning's message, its
  file, and the source line it quotes. The annotation lines rustdoc draws
  under a quoted line are dropped as whole lines, and only those: lines made
  of nothing but spaces, carets and — if present — the gutter bar. A numbered
  line is a quoted source line and is kept whole whatever it holds: the
  number is removed only after the line has been recognised as source, so a
  source line made of carets is not mistaken for an annotation. (Round 4
  moved a link to a doc line that differed from the original only by a
  trailing `^`; the normaliser stripped carets from every line, called the
  two identical, and both gates stayed green. Round 5 showed revision 5
  still deleting a numbered caret-only source line.) A new broken link fails it. So
  does a broken link that *moves to a differently worded doc line*, which a
  count or a bag of messages cannot see (round 2 moved one and a
  message-multiset gate stayed green). It does **not** catch a link whose doc
  line is reproduced verbatim on another item: nothing in the diagnostic
  names the item that owns the doc. The gate also **fails closed**. CI runs with
  `CARGO_TERM_COLOR: always`; coloured output does not begin with
  `warning:`, so the extractor produced two empty files, compared equal, and
  a planted broken link passed (round 3). The gate now forces colour off for
  both builds and requires: both builds exit 0; the baseline's warning count
  is exactly 20 (22 for `--no-default-features`); the tree's is the same; and
  the normalised baseline is non-empty. Two empty files no longer compare
  equal. The all-features rustdoc gate *is* `-D warnings`: green at
  `7f9a0fc`, and it must stay green.
- **`std`-off doctests and unit tests.** `cargo test --doc
  --no-default-features` exits 101 at `7f9a0fc` on one known failure (premise
  17). The gate requires one exact shape — 22 passed (the 16 at `7f9a0fc` plus
  the six this unit adds that need no `std`: the five `BoundedText` examples
  and `TokenEvent::timestamp`), the one known failure, 1 ignored — **and
  checks the transcript for what a transcript can testify to**:
  - exactly one line ends `... FAILED`, and it is the audit module's own
    example (`src/audit.rs - audit (line N)`), its label matched whole and
    anchored;
  - its diagnostic is exactly the baseline's —
    `error[E0432]: unresolved import `schubert::audit::AuditSink`` — once;
    the line after it is a compiler location `src/audit.rs:L:C`; within eight
    lines the compiler quotes line `L` of the file, and that line is the
    example's own import; the run aborted on exactly one error; there is no
    other error line; and the word `panicked` appears nowhere. A program's
    printed output is not a compiler diagnostic: round 6 made a *panicking*
    doctest print the E0432 line and the gate accepted it, and a second
    `compile_error!` beside the genuine failure;
  - exactly one line ends `... ignored`, and it is `composition (line 22)`;
  - each of the six new examples passes under its own name, exactly once.
  The gate owns its environment. It unsets `CARGO_ENCODED_RUSTDOCFLAGS`,
  `CARGO_BUILD_RUSTDOCFLAGS` and `CARGO_ENCODED_RUSTFLAGS`; it sets
  `RUSTDOCFLAGS` and `RUSTFLAGS` to the empty string, `RUST_TEST_NOCAPTURE`
  to `0`, `CARGO_TERM_QUIET` to `false`, the colour to `never`, and
  `CARGO_UNSTABLE_PROFILE_RUSTFLAGS` to `false`. What that buys, as this
  cargo behaves, source by source (round 11 found the earlier statement too
  broad):
  - for the flag arrays, `rustflags` and `rustdocflags`, a variable that is
    set outranks every configuration file and every `--config` argument;
  - for the terminal, `term.quiet` and its colour, it outranks a
    configuration file, and a `--config` argument outranks it;
  - an ordinary `[env]` entry, from a file or from `--config`, never
    overrides a variable that is already set; one with `force = true`
    overrides it for the processes cargo starts — a doctest that reads such
    a variable is affected, while cargo's own reading of `RUSTDOCFLAGS` is
    not;
  - profile-specific rustflags — the nightly `[unstable] profile-rustflags`
    — are outranked by none of it: round 11 enabled them in a file and the
    audit example compiled without `std`, 23 passed. The gate switches the
    feature off, so a file that sets them is rejected by cargo itself, with
    the file named.
  So no configuration file can add a rustdoc flag or a rust flag, pass
  `--nocapture` to the doctests, quiet the terminal or colour the lines. A
  `--config` argument on cargo's own command line would still outrank the
  terminal pins, could force an `[env]` entry, and could switch
  profile-specific rustflags on again (observed, through a wrapper) — and
  it takes a replaced `cargo` to add one, which *What the gates assume*
  rules out. Revision 10
  unset `CARGO_TERM_QUIET` and `RUST_TEST_NOCAPTURE` and said that no
  environment outranks a file's `term.quiet` or its `rustflags`; round 10
  showed that setting the variable outranks each; revision 11 said the
  command line outranked every pin but the flag arrays, and round 11 showed
  that an `[env]` entry there does not. Inherited, those settings ran a
  test's name and its output together, passed `--nocapture` or a terser
  format to the doctests, or dropped the `test … ok` lines; each made the
  faithful tree fail the gate (rounds 7, 8 and 9) — closed, but falsely.
  Other inherited settings the reviewer tried (`RUST_BACKTRACE`,
  `RUST_TEST_THREADS`, `--show-output`, `LC_ALL=C`) leave the gate green.
  A runner is not pinned: a file's `runner` is outranked by
  `CARGO_TARGET_<triple>_RUNNER`, which the gate does not set; it is under
  *What the gates assume*.
  Round 7 also fed the gate seventeen synthetic transcripts. Its gate
  accepted five besides the faithful one. Four are now rejected — a second
  line ending `... ignored`, a failure line without the `test ` prefix, the
  word `panicked` split across lines, a quote at any line number — and so
  is the fifth: its failure-block header reads `program stdout:` where cargo
  writes `---- src/audit.rs - audit (line N) stdout ----`, and the gate now
  requires exactly one such header, on the same line `N` as the failure's
  label. What no parser can refuse is a transcript byte-identical to the
  faithful one; on a tree that passes gate 18 such a transcript is cargo's
  own.
  What the gate does not do is match the *source* of those examples. Rounds
  4, 5 and 6 each added a source check to it and each round the reviewer
  substituted the example anyway. A transcript line is evidence of
  behaviour, never of provenance. Provenance is gate 18's, and it is exact.
  With the bytes fixed by gate 18, what gate 14 adds is that the pinned
  examples actually ran under this toolchain.
  `cargo test --no-default-features --features crypto --lib` is green at
  `7f9a0fc` with 132 passed and has to show exactly 133: those 132 and U3.
  The unit tests of `src/crypto.rs` compile without `std`, so a test there
  that needs a sink breaks the configuration (gate 17; revision 2 did
  exactly that), and one marked `ignore` only without `std` would otherwise
  hide in it (revision 3's gate 17 did not look).
- **The tree is the contract (gate 18).** Git is asked one question and the
  filesystem every other. From git, by full object ID with replacement
  disabled: the mode, the blob ID and the path of every file tracked at
  `7f9a0fc` (154, all of them ordinary non-executable files, and the gate
  requires that of the base). From disk, for each tracked path: a regular
  file, not a symlink; no execute bit set for owner, group or others, read
  from the mode itself (`stat -c %a`), not from whether the current user
  may run it; and — for the 147 files this contract does not rewrite — bytes
  equal to the base blob, written to a file first so that git's exit status
  and `cmp`'s are both required. The seven tracked files it does rewrite
  (`CHANGELOG.md`, the three book pages, `src/audit.rs`, `src/crdt.rs`,
  `src/crypto.rs`) are held to the digests below instead, because their
  base bytes are exactly what must differ. The three paths this contract
  adds — `tests/token_lifecycle_audit.rs`, ADR-0004 and itself — must be
  regular files, not symlinks, with no execute bit. Then, with no git
  involved: every entry on the filesystem under the tree that is not a
  directory, outside three roots the tools themselves generate (`target/`,
  `book/book/`, `.git/`), must be one of those 154 paths or one of the
  three — compared with `find`, by exact spelling, whatever git's
  configuration, index or exclude files say. Last, the nine files this
  contract writes must have exactly the SHA-256 the gate lists. The contract
  itself is in the list but not hashed here, since it cannot contain its own
  digest; gate 19 compares it to the approved plan. Git's own stderr, and
  `find`'s and `stat`'s, must be empty — by size, not by line count. The
  digests are those of the tree as `cargo fmt` leaves it under `rustc
  1.102.0-nightly (6181cc4f0 2026-11-28)`; a change of toolchain that
  reformats is a change the gate must surface, not absorb. On the
  revision-6 tree, three independent applications of the contract — the
  author's and two of the reviewer's, by different methods — produced these
  digests identically, and each later revision's `src/audit.rs` has been
  confirmed the same way (rounds 7 and 8).
  Why it is built this way: revision 7 asked git what the tree was, and
  round 7 walked four trees that should have failed through it. `git diff`
  and `git ls-files` read the index, the configuration and the exclude
  files, and `sha256sum` and `cmp` follow symlinks. Each of those is
  metadata in `.git` or in a home directory, not a property of the tree.
  What gate 18 does not check, and does not claim to: anything under the
  three generated roots (at `7f9a0fc` none is a place cargo, rustdoc or
  mdbook looks for source or configuration; mdbook's `build-dir` is
  `book/book`), committed or not; the content of the contract file; a
  directory as such; and any change that lands while the gate runs. A hard
  link at a second path is a second entry and fails. The gate runs from the
  root of the tree and fails anywhere else. A file under a generated root
  and the content of the contract are gate 19's; the change that lands while
  the gate runs is the precondition.
- **What the gates assume.** No gate that reads a working tree can certify
  what a commit will contain or export, and none can certify a tree that
  changes while it is being read. So the gates assume the session running
  them runs them in good faith: it does not rewrite the repository's
  objects, references or configuration; does not replace the tools on
  `PATH` (`git`, GNU `find`, `stat`, `cmp`, `sha256sum`); and does not write
  to the tree, nor let anything else write to it, while a gate runs.
  Against a hostile operator of the machine no gate on this list stands, and
  none is meant to. What the gates are for is a tree that differs from the
  contract — an implementation that is careless, or that makes its tests
  pass by changing what they test. The verdict of gates 1 to 18 is about the
  bytes they read, at the time they read them. What binds a verdict to bytes
  that cannot change is gate 19, which reads objects. Cargo's configuration
  files are the user's own and are trusted: nothing in cargo's home, above
  the root of the tree, or in the tree, sets a runner, an environment for
  the processes cargo starts (`[env]`) with `force = true`, or cargo's
  unstable profile-specific rustflags. Those three no environment sets
  right for every gate. What a file says of `rustflags`, `rustdocflags`,
  the terminal's quiet and colour, and the doctests' capture, gate 14 — the
  one gate whose verdict is read off a transcript — pins by setting each
  variable itself, as a set variable outranks any configuration file; and
  gate 14 switches profile-specific rustflags off, so that cargo rejects a
  file that sets them; the other gates trust a file for all of those, as
  for the rest; and gate 19 refuses a configuration file in the generated
  roots between its clone and the root of the tree.
- **Gate 19 — the commit.** Gates 1 to 18 are run by whoever implements, on
  the working tree, before handoff. Gate 19 is run by the session that
  commits, from the root of its clone, after the commit and before the PR,
  and it takes one input from that session: `A5_PLAN_COMMIT`, the commit
  that holds the approved contract — a commit ID, a branch, a lightweight
  tag or a peeled tag; the name of an annotated tag names a tag object and
  fails. Unset, the gate fails. The gate owns its environment first: the
  repository-selection variables (`GIT_DIR`, `GIT_WORK_TREE` and the rest)
  are unset before the first git command, and the repository is the one git
  finds at the current directory, whose root must be the current directory.
  Round 9 showed why: with `GIT_DIR` inherited from another clone the gate
  verified that clone's commit while checking out this one's, detached the
  other clone's branch, and passed. It reads the commit's objects directly —
  `git --no-replace-objects ls-tree -r HEAD`, the names as git quotes them,
  so that every entry is one line and no name passes for another — and
  requires: the path set
  is exactly the 154 tracked paths, the two new files and the contract,
  nothing added and nothing removed; every entry is an ordinary
  non-executable blob, mode `100644` — no symlink, no submodule; every
  directory in the commit is on the way to one of those files, so an empty
  directory added to the commit is refused, by its whole name (`ls-tree -r`
  does not list one, `ls-tree -r -t` does; round 10 cut a NUL-separated
  listing into lines and took one field, so empty directories named with
  a tab or a newline passed for `book`, and one such commit passed every
  gate); and the directories are counted, not just collected, so a tree
  that holds `book` twice — an empty one beside the real one, which
  `git fsck --strict` rejects and a checkout accepts — is refused (round
  11: the list was made unique first); every tree object is the canonical tree of its own
  listing (`ls-tree` into `mktree` gives back its own ID), so an entry
  stored with a mode git would show as `100644` — `100664` — is refused;
  the 147 entries this contract leaves alone are the same mode, blob and
  path as at `7f9a0fc`; the nine rewritten files' blobs have exactly the
  digests of gate 18; and the contract's blob is the approved plan's own.
  Every git command goes through one function that keeps its exit status,
  inside a pipeline as outside it, and the gate fails if any is nonzero; the
  commit's root tree is resolved by `rev-parse` and must be one 40-digit ID,
  never read from the commit's message (round 10: a faithful commit titled
  `tree verification` was refused); and git's stderr — for the clone and
  the checkout as for the first lookup — must be empty by size.
  It then makes a fresh clone of the repository, checks the commit out into
  it — a checkout, as CI does with `actions/checkout`, never `git archive`,
  which honours `export-ignore` — and requires the clone's own `HEAD` to be
  the commit just verified. Gates 1 to 18 are run once more, there. The
  clone sits under `target/`, three directories below the root of the tree,
  and cargo reads a `.cargo/config.toml` from every ancestor of the
  directory it runs in: the gate requires that none of those three carry
  one (round 9 put `[build] rustdocflags` under `target/` — invisible to
  gate 18, read by gate 14 in the clone — and the faithful tree failed). The
  PR is opened only when gate 19 and those eighteen are green. What gate 19
  compares is committed bytes: a checkout that `core.autocrlf` or a smudge
  filter changes is gate 18's to refuse in the clone, and only the contract
  is never read from the clone — its approved blob is what gate 19 compares.
  A checkout a filter has altered is refused in the clone by gate 18, and
  first by gate 1 where the alteration is one rustfmt would make — since
  revision 11 gate 1 checks and no gate rewrites a tracked file (round 10:
  a filter appended a blank line to `src/audit.rs`; gate 1 formatted it
  back, and gate 18 then passed). The three directories the gate makes its
  own — `target/`, `target/gates` and `target/gates/a5-1` — must be
  directories and not links: cargo walks the real ancestors of the
  directory it runs in, and with `target/gates` a link the clone sat under
  ancestors the gate had not looked at (round 10). A repository whose
  `target/` is a link fails gate 19; the gate is written for a fresh clone,
  which has none.
  Round 8 showed why the rest is there: `git archive` omitted a committed
  failing test and the `.gitattributes` that excluded it, a file committed
  under `target/` passed every gate, and a contract truncated to zero bytes
  passed every gate.
- **What ran.** The `token_lifecycle_audit` target is built and run in every
  configuration and must report **20** tests passed under `--features crypto`,
  **26** under `--features crypto,policy` and `--all-features`, and
  `running 0 tests` under default features and `--features serde` (its inner
  `#![cfg(all(feature = "crypto", feature = "std"))]`). Three unit tests run in
  the lib target: `a_poisoned_lock_still_yields_what_was_recorded` in every
  configuration with `std`, `nothing_after_a_cut_piece_is_kept_whatever_would_still_fit`
  in every configuration, and `a_clock_failure_is_refused_and_reported_once`
  in every configuration with `crypto` **and** `std` — not without `std`,
  where its builder does not exist.

Expected counts against the `7f9a0fc` baseline, as a cross-check only (the
gate is the exit status):

| Configuration | `7f9a0fc` | With this unit | Gain |
|---|---:|---:|---|
| default | 160 | **172** | +2 unit, +10 doc |
| `--features serde` | 169 | **181** | +2 unit, +10 doc |
| `--features crypto` | 231 | **266** | +20 integration, +3 unit, +12 doc |
| `--features crypto,policy` | 263 | **304** | +26 integration, +3 unit, +12 doc |
| `--all-features` | 338 | **379** | +26 integration, +3 unit, +12 doc |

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
- The copy of a partition that `validate_grant_partition` itself clones into
  `InvalidGrantPartition` (`src/crypto.rs`, A3's unit). This unit stops the
  *event* from amplifying it; the error's own copy is unchanged.
- The pre-existing dead `#[cfg(not(feature = "std"))] fn record` inside the
  `#[cfg(feature = "std")] impl AuditSink for InMemoryAudit` block
  (`src/audit.rs`): never compiled; left as it is.
- The pre-existing `std`-off failures of premise 17 and the 20 unresolved
  links of premise 16.
- Bounding the rendering of a `Display` that builds its text before writing
  it. `head_of_rendered` bounds what it *keeps*; a value whose `Display`
  assembles a large string internally has allocated that before the writer
  sees it. No error grant verification returns does (`SchubertError::Io`
  wrapping a foreign error could, and is never returned there).

## Revision 2 notes

Round 1 found twelve defects in revision 1. Each was reproduced on the
revision-1 tree before being adopted; the "Pinned by" column is what would
now fail if the fix were removed.

| # | Round-1 finding | Reproduced as | Change | Pinned by |
|---|---|---|---|---|
| 1 P1 | The ignored-test gate was unsatisfiable: four doctests are `ignored` at baseline and the contract listed none | 4 `ignored` lines in the baseline `--all-features` log | Premise 15; every test gate allows exactly those four and fails on any other | test gates |
| 2 P1 | A clock failure in `verify` returned `Err` with no event | clock reading made pre-epoch: `Err`, 0 events | Premise 5 corrected; `verify` routes through a private clock seam that reports the failure (C2.8); unit test U1 | U1 |
| 3 P1 | Bounding was delegated to sinks, after the library had already copied a 65,536-byte principal and an 813-byte error text into the event | event fields measured at 65,536 and 813 bytes | `BoundedText` (C1.4): unvalidated text is cut to 256 bytes before an event exists, with the original length kept; error text is rendered through a budgeted writer, never built whole | T5, T18, T19, T20, T25, `BoundedText` doc tests |
| 4 P2 | Not additive: `record` on `InMemoryAudit` became ambiguous (E0034), and the three audited types lost `UnwindSafe`/`RefUnwindSafe` (E0277) | both compile errors reproduced | method renamed `record_token`; the trait requires the two unwind traits | T24 (fails to compile otherwise) |
| 5 P2 | Denial coverage incomplete: five mutants survived 17/17 | S1–S5 survive on the revision-1 tree | T3 has six inputs; T5 has nine cases asked about at 250 with timestamps asserted | T3, T5 |
| 6 P2 | Binding guarantees untested: four more mutants survived, and K3 was called equivalent without qualification | S6–S9 survive; K3's harness entry left a dangling `#[cfg]` | T21, T22, T23 added; "not built" and the two ordering claims are stated as source-pinned, not tested; K3 classified as an ordering mutant no public observation distinguishes | T21, T22, T23; verbatim text |
| 7 P2 | A new doctest failed without `std`, and two ungated links to `TokenAuditSink` broke | 2 failed vs 1; links at `audit.rs:20`, `:186` | `timestamp` example builds an event directly; ungated docs use plain code | gates 14, 15 |
| 8 P2 | The rustdoc gate only looked at `src/audit.rs`; a planted broken link in `src/crdt.rs` passed it | 21 warnings, gate green | gate 9 compares the whole warning multiset with a build of `7f9a0fc` | gate 9 |
| 9 P2 | Verbatim code contradicted the constraints: two new `.lock().unwrap()`, two catch-all arms, no method-level example or `# Errors` | read | no new `unwrap`; `denial_of` lists 25 variants; policy path matches no error; `record_token` has both sections | constraints; T24 |
| 10 P2 | Operational guarantees overstated: `now_millis` returns 0 without a reading; `revoke_grant` is not idempotent in the version vector; discarding `Err` does not stop latency or panics | read (`src/principal.rs:172`, `crdt.rs` `revoke_grant`) | docs, ADR and book state all three | docs |
| 11 P3 | Doctest said "At it" but verified at 250 past expiry 100; book wording vague | read | wording | — |
| 12 P3 | Prose said every configuration gains five doc tests; default gains three | read | counts table | — |

Premises 1 and 2 also had imprecise line ranges (`68–75`, `321–333`), now
corrected.

## Revision 3 notes

Round 2 (the convergence round) confirmed 5 of the 12 revision-2 amendments
closed and reopened 7; it found 13 defects, 2 of them in code revision 2 had
introduced. Each was reproduced on the revision-2 tree before being adopted;
none was rejected.

| # | Round-2 finding | Reproduced as | Change | Pinned by |
|---|---|---|---|---|
| 1 P1 | A rendered head could splice non-adjacent text: after a character that did not fit, a later piece used the leftover budget | pieces `a×255`, `é`, `z` → 256 bytes ending in `z`, not a prefix | a cut piece ends the head: the budget drops to zero and everything after is only counted | `head_of_rendered` doc example (B16) |
| 2 P1 | A non-empty policy request could report `capability: None`: `None` was keyed on the name being empty, and an empty `CapabilityId` deserializes | `alice` requesting `""` → error names `""`, event says `None` | `None` is keyed on the request being empty (C2.12); doc of the field says so | T26 (B17) |
| 3 P2 | New U1 broke `cargo test --no-default-features --features crypto --lib` (132 passed → E0599) | E0599 | U1 is `#[cfg(feature = "std")]`; that command is gate 17 | gate 17 |
| 4 P2 | The clock wiring: a partial bypass passes every test and lint; U1's error came from the real clock | partial bypass: clippy 0 diagnostics, 162 + 25 tests green | U1 builds its `Err` from two fixed instants; the guarantee is narrowed — `dead_code` catches a complete bypass only, a partial one is pinned by text | C2.8 text |
| 5 P2 | T5's other-issuer case had no expiry, so "asked about past its claimed expiry" did not hold for it | `expires_at == None` | issued with expiry 100; `Some(100)` asserted for every case | T5 (P12) |
| 6 P2 | E11, S2 and S3 were called unobservable; a counting allocator and a wrapped clock read tell them apart | reviewer's instrumentation; accepted | "unobservable" withdrawn: no returned value or recorded event distinguishes them; instrumentation can, and is not promised. Superseded in revision 4 for the clock bypasses: under a failed clock the recorded events differ | *Tests* |
| 7 P2 | The ignore allow-list matched substrings, including a test's own reason text | `#[ignore = "…check_batch (line 720)"]` on T1 → gate green | whole-line match | test gates |
| 8 P2 | The rustdoc gate compared a bag of messages: a broken link moved to a new doc line kept the count | moved link → 20/20, gate green | diagnostics compared with line and column numbers removed, so the quoted source line counts | gates 9, 15 |
| 9 P2 | Constraints contradicted the code: the `no_std` `token_events` has no example; "every doctest runs without `std`"; the ban on ungated links versus the accepted baseline | read | each constraint scoped and its exception named | Constraints |
| 10 P3 | "A poisoned read yields what was recorded before" — the code returned empty | read | read through the poison; unit test U2 | U2 (S8) |
| 11 P3 | "A failing sink changes nothing" still in four places; the ADR generalized untrusted principals to expired denials; the book said "Three rules" and listed four | read | wording | docs |
| 12 P3 | Sinkless denials still built the denial's kind, principal and error text | read | `offer_denial` builds inside the emitter closure, like every other hook site | C2.9 text (S9) |
| 13 P3 | B2's kill was attributed to T4 and T19; only T19 kills it. B13 unexplained | harness output | appendix corrected | — |

Round 2 also recorded two limits that are now written down rather than
implicit: a sink holding a bare `dyn Fn` callback does not meet the trait
(the price of the two unwind bounds), and `head_of_rendered` presumes a
streaming `Display`.

## Revision 4 notes

Round 3 confirmed 9 of the 13 revision-3 amendments closed and reopened 4;
both implementation P1s of round 2 are closed. It found 9 defects, all but
one in the gates and their wording — gates that could pass without having
looked. Each was reproduced on the revision-3 tree before being adopted;
none was rejected.

| # | Round-3 finding | Reproduced as | Change | Pinned by |
|---|---|---|---|---|
| 1 P1 | Under CI's `CARGO_TERM_COLOR: always`, gates 9 and 15 compared two empty files and passed a planted broken link | planted link, colour forced: exit 0, both normalised files 0 bytes | colour forced off for both builds; the gate fails unless both builds exit 0, the baseline has exactly 20 (22) warnings, the tree the same, and the normalised baseline is non-empty | gates 9, 15 |
| 2 P1 | A NUL in an ignore reason made `grep` report "binary file matches"; the ignore check saw nothing and passed | `#[ignore = "partial\0reason"]` on T1: `newly ignored=0`, gate green, 2 ignored lines in the log | every `grep` reads its log as text; the count of ignored lines must equal the baseline; the audit target's own result line is required | test gates |
| 3 P2 | The whole-line patterns were regexes with unescaped dots: `src/controllerXrs` passed | read | fixed-string, whole-line matching | test gates |
| 4 P2 | A link whose doc line is reproduced verbatim on another item still passes | read; accepted | the guarantee is narrowed to moves that change the quoted line | reconciliation text |
| 5 P2 | Gate 17 did not check for ignored tests | read | 132 passed, 0 ignored, exactly | gate 17 |
| 6 P2 | "No recorded event differs" was false for the clock bypasses: under a failed clock one records a denial and the other none | read; accepted | the untested guarantees are split by *why* — instrumentation, unproducible input, source property | *Tests* |
| 7 P2 | S7 was called pinned, but U2's own setup distinguishes it | read | U2 also asserts a post-poison write succeeds and adds nothing | U2 |
| 8 P3 | "Because no doctest runs without `std`" contradicted the six that do | read | wording | Constraints |
| 9 P3 | Stale appendix prose: "Four rules" over five bullets; B16 and B17 missing from the range | read | corrected | — |

## Revision 5 notes

Round 4 confirmed 6 of the 9 revision-4 amendments closed and reopened 3;
the forced-colour and binary-log escapes of round 3 are closed. It found 6
defects — two more ways for a Completion gate to stay green without having
looked, a surviving mutant the contract had not listed, and two statements
the contract no longer meant. Each was reproduced on the revision-4 tree
before it was adopted; none was rejected.

| # | Round-4 finding | Reproduced as | Change | Pinned by |
|---|---|---|---|---|
| 1 P1 | Gate 14 counted doctests but never named them: a baseline doctest made runnable and a new example ignored in exchange kept every number | `whole`'s example replaced by `assert_eq!(2 + 2, 4)`: gate green, 22/1/1 | gate 14 requires the failure, the ignored doctest and each of the six new examples **by name**, and each example's closing assertion as a line of `src/audit.rs`; the known-failure pattern is no longer a regex with a bare dot | gate 14 |
| 2 P1 | The rustdoc normaliser stripped carets from every line, quoted source included: a moved link differing only by a trailing `^` compared equal | link moved to `is_grant_revoked`'s doc with one `^`: gates 9 and 15 exit 0, diff 0 | caret lines are dropped whole and only when made of nothing but carets | gates 9, 15 |
| 3 P2 | The appendix still defined *pinned* as "no event it records differs", contradicting the S3/S3b rows | read; accepted | *pinned* defined as untested, enforced by text and review; the round-3 statement marked superseded | appendix |
| 4 P2 | U2 checked only the length after the poisoned write, so a write that replaced the recorded history survived | read; reproduced by the reviewer's witness | U2 compares the events read back with those read before; mutant S10 added | U2 |
| 5 P3 | "Green is each producer's own exit status" — but gate 14's producer exits 101 and the default rustdoc build exits 0 | read | green is the compound gate's status; default rustdoc is warning-bearing, not red; toolchain recorded | *Completion gates* |
| 6 P3 | The appendix's illustrative doctest named line 261; the reviewer's tree reported 262 | not reproducible from the retained evidence | the example no longer names a line; gate 14 pins no doctest line numbers | appendix, gate 14 |

## Revision 6 notes

Round 5 confirmed 3 of the 6 revision-5 amendments closed and reopened 3. It
passed all seventeen gates on a tree carrying the splice mutant B16, once the
`head_of_rendered` example's input was folded into one `format_args!` — which
is the most serious finding of the review: revision 5 would have shipped a
wrong implementation. It found 7 defects and one ambiguity; each was
reproduced on the revision-5 tree before it was adopted, and none was
rejected.

| # | Round-5 finding | Reproduced as | Change | Pinned by |
|---|---|---|---|---|
| 1 P1 | Gate 14 established a name in the transcript and an assertion somewhere in the file, not that the promised example executed; B16 plus a folded example passed all 17 gates | B16 applied, example's input folded: 16 of 16 gates run, green | unit test **U3** carries the three-piece witness and needs no `std`; the gate requires each example's **complete block** as contiguous whole lines; the claim is rewritten to what the gate does | U3; gate 14 |
| 2 P1 | Any failure under the module name `audit` passed as the known one | read; the log does carry `error[E0432]: unresolved import …AuditSink` | the known failure is bound to its diagnostic, and no other error code may appear | gate 14 |
| 3 P2 | U2 recorded one event, so a poisoned write that truncated or pruned the history was invisible | read; accepted | U2 records three distinct events and compares the whole vector before and after; S11 and S12 added | U2 |
| 4 P2 | The normaliser removed the source number before deciding what was annotation, so a numbered caret-only source line was deleted; unprefixed annotations were kept | read; fixture replayed | a numbered line is recognised as source first; two deletion patterns, with and without the gutter | gates 9, 15 |
| 5 P3 | The toolchain was cited as `rustc 1.97.1`; the gates ran on the `nightly` channel the repository selects | `rustc --version` inside the tree: `1.102.0-nightly (6181cc4f0 2026-11-28)` | the version and commit are recorded; the channel is said to float | *Completion gates* |
| 6 P3 | "Gate 14 pins no doctest line numbers" — but it pins `composition (line 22)` | read | scoped: the six examples and the known failure are unpinned; the baseline ignored doctest keeps its label | *Completion gates* |
| 7 P3 | Rows for E11, S2, S6 and S9 cited source where the appendix promised a separating observation | read | each row names its discriminator; the source-exhaustiveness category is added | appendix |
| 8 — | Two faithful applications differed by one blank line before `impl InMemoryAudit`, which is why the doctest line numbers differed (261 against 262) | my tree against the reviewer's description | C1.3 now says the blank line stays | C1.3 |

Author-side evidence on the applied revision 6, under CI's forced colour:
17/17 gates green (172 / 181 / 266 / 304 / 379; audit target 20 / 26 / 26;
`--no-default-features --features crypto --lib` 133); the splice bug with the
example's input folded fails all five test gates and gate 14; a text block
with a passing substitute, a renamed failure, an exchanged doctest, a
renamed file, and a verbatim copy of a block kept on another item while the
real one is altered each fail gate 14; a numbered caret-only source line survives
the normaliser while unprefixed annotation lines do not; the tree is restored
byte-identical after every planted regression.

## Revision 7 notes

Round 6 passed the faithful revision through all seventeen gates in both
colour modes and confirmed 6 of the 8 revision-6 amendments closed — U2, the
normaliser, the toolchain, the line-number wording, the discriminators, the
blank-line instruction. It then passed a tree through the same seventeen
gates in which the promised `whole` example never ran: a `#[doc = "…"]`
attribute carried a passing example, and the original block sat inside an
ordinary comment at the line the label reported. Two repairs of round 5 had
not held and one had regressed (the failed doctest's name was no longer
checked). It found 3 P1, 3 P2 and 3 P3; each was reproduced on the
revision-6 tree before it was adopted, and none was rejected.

Revision 7 changes approach on gate 14 rather than patching it a fifth time.
Four rounds of matching more text in cargo's transcript produced four rounds
of substitutions getting through: a transcript says what ran, never where it
came from.

| # | Round-6 finding | Reproduced as | Change | Pinned by |
|---|---|---|---|---|
| 1 P1 | A `#[doc = "…"]` attribute supplied the example; the original block, commented out, satisfied the block-at-line check — all 17 gates green, the promised example never ran | probe 713 replayed: 17/17 green | **gate 18**: the nine files must have exactly the stated SHA-256, and the tree may differ from `7f9a0fc` in exactly those nine and the contract. Gate 14 stops matching source | gate 18 |
| 2 P1 | The failed doctest's name was no longer checked: the genuine E0432 moved to another item passed | probe 601 replayed | exactly one failure, its label anchored and matched whole | gate 14 |
| 3 P1 | A panicking doctest's printed output passed for the diagnostic; an extra `compile_error!` passed with it | probes 702 and 701 replayed | the diagnostic must be followed by a compiler location and quote the example's own import; one abort line, one error line, no panic anywhere | gate 14 |
| 4 P2 | U3 never subtracted a whole multi-byte piece before the next one | read; mutants U31–U33 survive | cases `[a×254, é, z]` and `[a×253, é, z]` | U3; B20–B22 |
| 5 P2 | U3 told neither a partly kept cut from a rejected piece, nor an empty write from a cut | read; U34–U36 survive | cases `[a×253, é€, z]` and `[a×255, "", ab]` | U3; B23–B25 |
| 6 P2 | A one-step boundary retreat survived and panics on a three-byte character | read; U38 survives | `€` and `𝄞` cut at inner offsets, through `head_of` and the writer | U3; B26 |
| 7 P3 | B18 and B19 were said to be killed by the example rather than by U3 | read | rows corrected | — |
| 8 P3 | Editorial: "Two unit tests" (U3 omitted), the B-range short of B18–B19, a duplicated clause | read | corrected | — |
| 9 P3 | The author's applied tree differed from the contract's by seven blank lines, so its digests were not the contract's | the reviewer's nine digests against mine: four files differed, at seven sites | the apply script keeps each block's following blank line; the nine digests now equal the reviewer's two independent applications' | gate 18's list |
| 10 | (the author's own, found attacking gate 18 before dispatch) `git update-index --skip-worktree` hid a modified `src/lib.rs` from the path set | reproduced in a clone: `git diff --name-only 7f9a0fc` printed nothing | gate 18 compares every tracked file's bytes with the commit | gate 18 |

## Revision 8 notes

Round 7 applied revision 7 by two independent methods: all nine digests
matched the gate's list, all eighteen gates were green in both colour modes,
and every round-6 escape it replayed was stopped. It then walked four wrong
trees through all eighteen — a staged symlink where the test file should be,
a case-aliased test file under `core.ignoreCase`, a test file hidden in
`.git/info/exclude`, and a tree whose baseline had been replaced under the
name `7f9a0fc` — and found five `BoundedText` mutants that returned wrong
values through both suites. 3 P1, 2 P2, 3 P3; each was reproduced on the
revision-7 tree before it was adopted, and none was rejected.

Revision 7's mistake was to ask git what the tree was. Every round-7 escape
is a piece of git's metadata — an index entry's type, a configuration key, an
exclude line, a resolvable name — and none of those is a property of the
tree. Revision 8 asks git for one immutable thing, the base commit by object
ID, and reads everything else from disk.

| # | Round-7 finding | Reproduced as | Change | Pinned by |
|---|---|---|---|---|
| 1 P1 | A staged symlink passed for a file — `sha256sum` and `cmp` follow links — and an executable bit on a listed file was invisible | `tests/token_lifecycle_audit.rs` and `src/audit.rs` replaced by symlinks (index mode `120000`), and `chmod +x`: gate 18 green | a regular file, not a symlink, executable bit as at the base, for every tracked path and the three new ones | gate 18 |
| 2 P1 | The untracked inventory came from `git ls-files`: `core.ignoreCase` hid a second spelling of a test cargo ran; `.git/info/exclude` hid another | both replayed: gate 18 green, `cargo metadata` lists `STABILITY_BATCH_PARITY` | the inventory is `find`: every non-directory entry outside `target/`, `book/book/`, `.git/` must be a tracked path or one of the three | gate 18 |
| 3 P1 | The base was a name: `git replace`, a local tag or another repository's refs gave `7f9a0fc` any commit, and gates 9 and 15 built their baseline from it | both replayed: gate 18 green | gates 9, 15 and 18 name the full object ID, disable replacement objects, require the type `commit`, and fail on git's own errors | gates 9, 15, 18 |
| 4 P2 | U3 never met a cut with three bytes left over, or two left over after a kept prefix | U315 and U316 survive `--all-features` | the oracle, at every inner offset of two-, three- and four-byte characters, with zero, one or two kept bytes before the character and a piece after it that would still fit | U3; B28, B29, B32 |
| 5 P2 | U3 never charged a whole three- or four-byte piece before another write | U317, U318 and U320 survive `--all-features` | the oracle, at exact fit and one byte less, for every width | U3; B30, B31, B33 |
| 6 P3 | "Only U3 kills them" was false: B18 also fails U1 and four integration tests | replayed: B18 fails six tests in all — U3, U1 and four integration tests | the rows say U3 kills them and the example does not, without exclusivity | — |
| 7 P3 | "Two bytes less" for one; "5 of the 8" then six listed; "one file differed per site" and "seven files' worth" for seven sites in four files; "rule 13" for the ninth bullet | read, at the cited lines | corrected; the rule is cited by name | — |
| 8 P3 | Gate 14 inherited `RUST_TEST_NOCAPTURE` and failed the faithful tree | replayed: exit 1, 0 of 0 | the gate unsets it | gate 14 |
| 9 | (the author's, from round 7's parser fixtures) gate 14 accepted a failure line without the `test ` prefix, the word `panicked` split across lines, a second ignored line, and a quote at any line number | the reviewer's 17 transcripts through both gates: the old accepted 5 besides the faithful one, the new rejected 4 | any line ending `... FAILED` counts; `panicked` anywhere counts; exactly one line ends `... ignored`; the quoted line must carry the location's line number. The fifth was accepted until revision 9 required cargo's failure-block header | gate 14 |
| 10 | (the author's) the gates see a working tree; what ships is a commit, and only an index can hold a staged symlink | read | gates 2 to 18 run once more on a checkout of the commit before the PR; revision 9 makes this gate 19, over the commit's objects | procedure |

## Revision 9 notes

Round 8 applied revision 8 by two independent methods: all nine digests
matched, all eighteen gates were green in both colour modes, every round-7
case it replayed was stopped, and the mutation inventory reproduced
exactly. It then showed that the procedure revision 8 added for the commit
could pass an export that omits a committed failing test; that a file
committed under `target/` and a contract truncated to nothing passed every
gate; that the mode check asked the user rather than the bits; and that a
tree edited while gate 18 ran was certified. And it found three more
`BoundedText` mutants with wrong values. 5 P1, 4 P2, 4 P3; each was
reproduced on the revision-8 tree before it was adopted, and none was
rejected.

Four of the five P1 findings are one fact: gates that read a working tree
vouch for the bytes they read, when they read them — not for what a commit
will contain or export, and not against a tree that changes under them.
Revision 8 promised more than that in a bullet, with no check behind it.
Revision 9 states the limit as a precondition and puts the promise where it
can be kept: a nineteenth gate that reads the commit's objects.

| # | Round-8 finding | Reproduced as | Change | Pinned by |
|---|---|---|---|---|
| 1 P1 | The committed-tree procedure used `git archive`, which honours `export-ignore`: a commit whose `.gitattributes` excluded itself and a failing test exported clean, while a checkout of the same commit failed gates 2 and 18 | replayed: archive green, checkout red | gate 19 reads the commit's objects and makes a checkout, never an archive; an added `.gitattributes` is not in the allowed path set | gate 19 |
| 2 P1 | A file committed under a generated root is pruned from gate 18's inventory | replayed: `target/notes.rs` committed, gate 18 green | the commit's path set must be exactly the base's, the two new files and the contract | gate 19; disclosed for gate 18 |
| 3 P1 | The contract is listed but not hashed: truncated to zero bytes it passed every gate | replayed: gate 18 green | the commit's contract blob must equal the approved plan's, given by `A5_PLAN_COMMIT` | gate 19 |
| 4 P1 | `[ -x ]` asks whether the current user may execute the file, not whether any execute bit is set: a group-only bit passed | replayed: `chmod 654`, gate 18 green | the mode is read with `stat -c %a`, and any of the three execute bits fails, for tracked paths and the three new ones; the base's 154 entries are asserted `100644` | gate 18 |
| 5 P1 | A tree edited while gate 18 ran was certified | replayed: green during the edit, red on the next run | *What the gates assume*: no concurrent writer, a stated precondition; the verdict that binds is gate 19's, read from objects | precondition; gate 19 |
| 6 P2 | U3 never met a cut followed by an empty piece and then a piece that would fit in what the cut left over | the budget-reset mutant survives three suites | the oracle with an empty piece after every cut case, then `z`; and for every width with one to w−1 bytes left over | U3; B34 |
| 7 P2 | U3 never charged a whole piece mixing a two-, three- or four-byte character with ASCII before another write | the first-width and last-width mutants survive three suites | the oracle with `a` then the character and the character then `a`, at exact fit and with one byte to spare | U3; B35, B36 |
| 8 P2 | The bullet said every tracked file's bytes are compared with its blob; the gate exempts the seven the contract rewrites | read; `cmp` differs for all seven on the faithful tree | the bullet says 147 compared, seven held to the digests | — |
| 9 P2 | "git's stderr empty" was `wc -l`, which counts newlines, and the blob comparison's status was `cmp`'s alone | fault injection: 147 producer failures accepted; 1,470 unterminated bytes counted as zero | the blob is written to a file first and both exit statuses are required; stderr emptiness is by size | gate 18 |
| 10 P3 | Seventeen transcripts, not 21; and the fifth fixture differs from the faithful one in its failure-block header, so "indistinguishable" was false | `diff` of the two fixtures | counts corrected; gate 14 requires exactly one failure-block header, on the label's line | gate 14 |
| 11 P3 | B18 fails six tests in all, not six besides U3; and the revision-7 notes still say "only U3 kills them" | replayed | corrected in both places | — |
| 12 P3 | A local tag redirects only the short name; a replace ref redirects the full ID too | replayed | the two cases are described separately | — |
| 13 P3 | `RUSTDOCFLAGS=--test-args=--nocapture`, `--test-args=--format=terse` and `CARGO_TERM_QUIET=true` made gate 14 reject the faithful tree | replayed: exit 1 for each | gate 14 unsets all three | gate 14 |
| 14 | (the author's, while writing revision 9) gate 18's report printed an empty field, because a value was computed after the echo that showed it | read off the gate's own output | the value is computed before it is reported | — |
| 15 | (the author's) gate 19's report said "the approved plan's": the apostrophe closed the `bash -c` quote, and the line a shell was given did not run | exit 2 from the gate line | reworded; the verifier now requires exactly two single quotes in each of the nineteen gate lines | verifier |
| 16 | (the author's) gate 19 did not make its own report directory, and used a relative path for it after changing directory to hash blobs: red on a faithful commit run on its own | exit 1 on the faithful commit | it makes the directory, anchored at the root it is run from | — |
| 17 | (the author's) the checkout run was first scored against a warm target directory — the runner set its own, ignoring the one exported — and eighteen gates passed in seconds without a build | 0 to 5 seconds a gate, an empty directory | discarded; the runner takes its target directory from `A5_TARGET`, and the run was repeated from a clean one | the rule *Restored is not rebuilt*, in the author's harness |

## Revision 10 notes

Round 9 applied revision 9 by its own method: all nine digests matched, the
eighteen gates on the tree and the eighteen in gate 19's checkout were green in both
colour modes from clean target directories, the inventory reproduced at 83,
and the contract rebuilt byte for byte. Eleven of the thirteen round-8
findings it closed, and the truncated contract only partly. It then found
two trees of its own that gate 19 should have refused and did not, three
more settings that made gate 14 refuse the faithful tree, a gate 19 that
ignored the exit status of half its git commands, and five more
`BoundedText` variants with wrong values. 2 P1, 6 P2, 3 P3; each was
reproduced on the revision-9 tree before it was adopted, and none was
rejected.

The two P1 findings are the same lesson at two depths. The gate trusted its
environment for one question and its directory for the next, and it trusted
a listing to be the commit. Revision 10 has the gate clear what it
inherits, pin the repository to the current directory, and read the commit's
tree objects; and, on the evidence of four rounds of adding cases one at a
time, it replaces U3's last word with an enumeration.

| # | Round-9 finding | Reproduced as | Change | Pinned by |
|---|---|---|---|---|
| 1 P1 | With `GIT_DIR` inherited, gate 19 verified the commit the variable named and checked out the one the directory held: a branch with a zero-byte contract passed gate 19 and the seventeen gates; with `GIT_DIR` naming the current repository the gate detached the original branch, not the clone's | replayed: inherited `GIT_DIR` of another clone, exit 0, clone on the truncated commit; a changed commit verified green against the faithful clone; the original branch detached | the gate unsets the repository-selection variables before its first command, requires the repository's root to be the current directory, and requires the clone's own `HEAD` to be the verified commit | gate 19 |
| 2 P1 | `ls-tree -r` omits an added empty subtree (`git fsck --strict` accepts it) and shows a stored `100664` as `100644`: both commits passed | replayed: empty subtree, gate 19 green; raw `100664`, gate 19 green and git silent | every directory must be on the way to a listed file (`ls-tree -r -t`); every tree object must rebuild to its own ID through `ls-tree` and `mktree` | gate 19 |
| 3 P2 | `CARGO_ENCODED_RUSTDOCFLAGS` and `CARGO_BUILD_RUSTDOCFLAGS`, and `build.rustdocflags` in a configuration file, made gate 14 refuse the faithful tree | replayed: exit 1 for each of the reviewer's three | gate 14 unsets the two variables and sets `RUSTDOCFLAGS` to the empty string, which outranks every configuration-file source (probed with each source injected) | gate 14 |
| 4 P2 | The clone gate 19 makes sits under `target/`, so cargo there reads a `target/.cargo/config.toml` that gate 18 prunes: the faithful commit passed both inventories and failed gate 14 | replayed: source gate 18 green, clone gate 18 green, clone gate 14 red; green again without the file | gate 19 requires no `.cargo/config.toml` in the three generated directories between the clone and the root; cargo's configuration elsewhere is under *What the gates assume* | gate 19; precondition |
| 5 P2 | Gate 19 ignored the exit status of the type lookups, both blob lookups and the root lookup, and counted git's stderr before its last two commands | replayed: exit 37 after correct output, gate 0 for type, plan and root; 580 bytes of stderr unreported | every git command's status is kept and required; stderr is counted after the clone and the checkout; the checkout is told not to print detached-`HEAD` advice | gate 19 |
| 6 P2 | U3 never met an empty first piece: a variant ending the head on an empty piece passed all three suites | replayed: rc 0 in three suites; `["", "a"]` gives `""` | leading empty pieces, one and two; and enumerated | U3; B37 |
| 7 P2 | U3's mixed pieces never held two wide characters: three width charges passed all three suites | replayed: rc 0; `[a×251, "é€", "z"]` gives 257 bytes untruncated | every ordered pair over `a`, `é`, `€`, `𝄞` in one piece, at exact fit and with one and two bytes to spare; and enumerated | U3; B39–B41 |
| 8 P2 | U3's partly kept pieces stopped at the character that did not fit: a variant keyed on the piece's last character passed all three suites | replayed: rc 0; `[a×255, "éa", "z"]` keeps the `z` | a narrower character after the rejected one, in the same piece; and enumerated | U3; B38 |
| 9 P3 | "Three gates read the base" (four); "gates 2 to 18 are 18/18" (seventeen gates were named for eighteen runs) | read | four gates; gates 1 to 18 are what the clone runs, eighteen | — |
| 10 P3 | The revision-9 notes cite rule 13 for restoration; with two rules added it is rule 9 | read | cited by title | — |
| 11 P3 | "The first two, and the contract" named the contract twice and left the archive out | read | the three cases named | — |
| 12 | (the author's, while writing revision 10) the enumeration's count said ten bases and listed nine | the test's own count assertion failed on the faithful tree | 251 added — the base that gives `é€` its exact fit | U3 |
| 13 | (the author's) gate 19's walk up the directory tree climbed past `/` when no repository was found, and never returned | a run from a directory that is not a repository hung | the walk stops at the root of the filesystem; reaching the wrong directory fails | the rule *A gate ends in a verdict* |
| 14 | (the author's) two probes of the raw tree objects were wrong before they were right — a field split that kept the tab and the path, an anchor that only the first entry of a tree begins | read off the probe's own output | `cut` twice; the listing-into-`mktree` round trip, which needs no parsing | — |
| 15 | (the author's) gate 19 wrote the list of expected directories to its output instead of to its file, so every commit was refused for a directory beyond its files | the faithful commit, red | the list is written to its file | — |
| 16 | (the author's) the clone printed git's detached-`HEAD` note when cloned from a repository whose `HEAD` is detached — which is what the committing session's clone is | 580 bytes of stderr on a faithful commit | the clone, like the checkout, is told not to print it | — |
| 17 | (the author's, in the harness) cases committed on the faithful branch and later cases inherited a truncated contract; a display filter hid the reasons | read off the harness's own output | the branch is put back after each case, each case detaches first, and every red is read with its reason | — |

## Revision 11 notes

Round 10 applied revision 10 by its own method: all nine digests matched,
72 of 72 gate runs were green — the tree and the clone, in both colour
modes, from clean target directories — the inventory reproduced at 90, and
the contract rebuilt byte for byte. Seven of its eleven round-9 findings it
closed and four partly. It then found a commit that passed all nineteen
gates; a gate 19 that read the commit's message for its root tree and
ignored three more of its producers' exit statuses; a cargo configuration
the clone could reach through a link; five more `BoundedText` variants
with wrong values; and four faults of prose. 1 P1, 7 P2, 4 P3. The
reviewer's whole replay was run again in a fresh private root before any of
it was adopted, and every finding reproduced; none was rejected.

The P1 is round 9's lesson one level down. A listing cut into fields is
not a list of names: a tab or a newline in a name ends the field or the
line. Revision 11 reads names as git quotes them — no name can pass for
another — sends every git command through one function that keeps its
status, resolves the root by `rev-parse`, requires the three directories it
makes to be directories, makes gate 1 check instead of format, pins four
more settings in gate 14, and ends U3's families with an enumeration over
every base near the bound and a seeded walk through a wider grammar.

| # | Round-10 finding | Reproduced as | Change | Pinned by |
|---|---|---|---|---|
| 1 P1 | Gate 19 cut its NUL-separated listing into lines and took field two: empty directories named `book` plus a tab plus `more`, and `book` plus a newline, both collapsed to `book`; the first commit passed all nineteen gates | replayed: gate 19 green, gates 1 to 18 green in its clone | names are read from the quoted listing — one entry per line, one tab, a control character written in C quotes — for the path set, the directories, the untouched entries and the nine; only the `mktree` round trip stays NUL-separated | gate 19 |
| 2 P2 | The root tree was scraped from the whole commit object, message included: a faithful commit titled `tree verification`, or with a line beginning `tree ` in its body, was refused | replayed: exit 1 on both | `rev-parse --verify` on the commit's tree, its status kept, the result required to be one 40-digit ID | gate 19 |
| 3 P2 | Exit 37 after correct output from `cat-file commit`, or from the round trip's `ls-tree`, left the gate green; `cat-file commit` failing with no output left the root out of the canonicality check | replayed: exit 0, 0 and 0 | every git command through one function that records a nonzero status; `pipefail`; any record fails the gate | gate 19 |
| 4 P2 | With `target/gates` a link to a directory carrying `[term] quiet = true`, gate 19 passed and gate 14 in the clone failed: cargo walks the real ancestors of the directory it runs in | replayed: 19 green, 14 red; the same with `target/` a link | the three generated directories must be directories and not links; the disclosure that called a link harmless is gone | gate 19 |
| 5 P2 | U3 never cut inside the first piece that is not empty: a variant closing a cut only once something earlier was kept returned `a×255z` for `[a×255é, "z"]` | replayed: three suites green | the shape as a named case for every width and spare; every base ending in a character that does not fit, enumerated against every sequence | U3 |
| 6 P2 | U3's bases were all `a`: a variant charging the first piece by its characters, and one capping a whole piece's overhead at seven bytes, returned 257 bytes for `[é×128, "z"]` | replayed: three suites green | wide-only and mixed bases, named and enumerated | U3 |
| 7 P2 | The original length was never large: a variant keeping sixteen bits reported 1 for 65,537 | replayed: three suites green | pieces of 254 to 16,777,216 bytes and of 254 to 1,000 pieces; `head_of`'s `is_truncated` is asserted too | U3 |
| 8 P2 | The enumeration held no newline: a variant removing each piece's trailing newlines returned `ab` for `["a\n", "b"]` | replayed: three suites green | eighteen pieces with line endings, a tab, a null, spaces and control characters, in every position and cut at every byte; the newline joins the enumeration's alphabet; the seeded walk | U3 |
| 9 P3 | "What no environment can outrank" named `term.quiet` and `rustflags`: `CARGO_TERM_QUIET=false` and an empty `RUSTFLAGS` each outrank a file | replayed | gate 14 sets `CARGO_TERM_QUIET=false`, `RUSTFLAGS` empty and `RUST_TEST_NOCAPTURE=0`; the prose names what cannot be outranked — an `[env]` entry with `force = true`, a runner | gate 14 |
| 10 P3 | A smudge filter's extra blank line in `src/audit.rs` failed gate 18 until gate 1 formatted the tree, after which gate 18 passed | replayed: 18 red, then green | gate 1 checks and does not format; the twenty-second rule | gate 1 |
| 11 P3 | Three counts: seventeen gates for eighteen; "each red" for twenty-two red and four green; twelve variants for eleven substitutions | read | corrected where they stand | — |
| 12 P3 | The explicit pair loop ran 4 × 3 and said "every ordered pair" | read | sixteen, as it says | U3 |
| 13 | (the author's) five probes of gate 14 ran the revision-10 gate unaltered: a substitution anchored to the ends of lines was applied to a gate that is one line | every run that should have been green was red, and a check for the substitution printed nothing | the substitution is asserted; the probes were run again | — |
| 14 | (the author's) the first probe of gate 18 ran in a directory that is not a git checkout: it gave no verdict, and none was counted | `git status` said so | run again in a clone of the faithful tree | — |
| 15 | (the author's) the enumeration's list of bases said 33 and held 32 | the test's own count assertion failed on the faithful tree | the three missing bases added — one byte to spare after the wide character — and every number recomputed: 35 | — |
| 16 | (the author's) a needless borrow in the new test code | gates 7 and 8 red on the first matrix | clippy in six configurations before any gate is run | — |
| 17 | (the author's, in the harness) the gate-19 bites ran a gate line written before the digests were pinned | the faithful commit was refused, nine digests | the line is taken from the built contract | — |
| 18 | (the author's, in the harness) a link made inside a directory the previous case had left, and a failure pattern anchored at the first word of a call that begins with a flag | two cases green against their expectation; each read against the gate's own counters | the cases rebuilt; the gate was right both times | — |
| 19 | (the author's, in the harness) the wrapper that injects cargo configuration lost the quotes of its value, so cargo refused to start; and "all at once" carried only its last value | every run that should have been green was red; the log held a TOML error | one wrapper carrying every value, each quoted | — |

## Revision 12 notes

Round 11 applied revision 11 by its own method: all nine digests matched,
72 of 72 gate runs were green, the inventory reproduced at 95, and
revision 11 rebuilt byte for byte from revision 10's pieces. Ten of its
twelve round-10 findings it closed; the empty-directory finding and the
precedence prose partly. It then found a tree that holds `book` twice — an
empty one beside the real one, which `git fsck --strict` rejects and a
checkout accepts — and gate 19 passed it, in both entry orders, and so did
the eighteen gates after it; a nightly cargo feature the pins cannot
outrank; three more `BoundedText` variants with wrong values, one of them
in a method no test called; and five faults of prose and description. 1 P1,
4 P2, 5 P3. The reviewer's whole replay was run again in a fresh private
root before any of it was adopted, and every finding reproduced; none was
rejected. Round 10's first and ninth findings, which round 11 found only
partly closed, are closed by rows 1 and 2 below.

The P1 is round 10's lesson finishing itself: a list made unique is not a
list. Revision 11 made the names exact and then sorted them uniquely;
revision 12 counts them. The test findings are all one shape — a
quantity or a path the cases never reached: a method, a difference, two
characters — and revision 12 reaches them where the earlier cases are,
and in the enumeration and the walk.

| # | Round-11 finding | Reproduced as | Change | Pinned by |
|---|---|---|---|---|
| 1 P1 | Gate 19 sorted the commit's directories uniquely, so a tree holding `book` twice — an empty one beside the real one — listed one `book`; gate 19 passed, in both entry orders, and so did the eighteen gates after it | replayed: gate 19 green twice; `git fsck --strict` says `duplicateEntries` | the directories are sorted and counted against the unique expected list | gate 19 |
| 2 P2 | Profile-specific rustflags, on nightly cargo, are not outranked by `RUSTFLAGS`: with them enabled in a file the audit example compiled without `std`, 23 passed, and gate 14 refused the faithful tree | replayed | gate 14 sets `CARGO_UNSTABLE_PROFILE_RUSTFLAGS=false`, so cargo rejects such a file itself, naming it; the exclusion is under *What the gates assume* | gate 14 |
| 3 P2 | No test wrote through `write_char`: a writer charging one byte per character passed every suite | replayed: three suites green | every named case also through three renderers, one writing each character and two alternating either way round; the single sequences, every sixty-fourth pair and every twenty-fifth walk too | U3 |
| 4 P2 | The length cases bounded the original length, not the discarded one: a variant comparing the discarded length as sixteen bits passed for 65,792 bytes, in one piece, in two and in 514 | replayed: three suites green | lengths around the discarded length's boundaries as well — 511 to 513, 65,791 to 65,793, 16,780,671 to 16,780,673 — in one piece, in halves and in blocks of 128 | U3 |
| 5 P2 | The pieces with nonprinting characters held no carriage return on its own and no byte-order mark: a variant trimming either from each piece passed | replayed: three suites green | fourteen more such pieces, among them `\r`, U+FEFF, U+0085, U+3000, U+200B, a combining mark and the Hangul filler; four of them join the walk's alphabet | U3 |
| 6 P3 | The precedence prose was wrong twice more: a file's `runner` is outranked by `CARGO_TARGET_<triple>_RUNNER`, and an `[env]` entry given by `--config` without force does not outrank a set variable | replayed | the prose states each source's precedence as observed | — |
| 7 P3 | The enumeration's description overstated it: no wide-only base of 300 bytes; the spare loops' ranges unstated; "five, four and three" for at most four, three and two; 125 sequences repeated | counted | wide-only bases of 300 bytes (38 in all); the ranges as they are; the repeated triples removed (33,844) | U3 |
| 8 P3 | The walk ran past both its stated maxima: three walks held 301 pieces, and eight pieces passed 2,000 bytes | counted | the first piece is one of the count; each piece is filled to its length exactly | U3 |
| 9 P3 | Revision 11's result named more red cases than its harness ran: 46 against 43 | counted | that sentence now says which cases were one run; revision 12's result is a ledger | — |
| 10 P3 | The rule *A failure after the output is still a failure* is broader than gate 19: an exported `grep` failing after its output leaves it green | replayed | the rule says what gate 19 keeps and that the other tools are under the no-replacement assumption | — |
The author's own faults in revision 12, each caught before any review:
the comment and the bullet gave the range of the bases that end in a wide
character as 251 to 259 bytes, where the loop makes 255 to 260 — every
number in the bullet is now read off its loop; the harness that runs gate
19 case by case had its printer wired to the log's summariser instead of
the gate's output, so its first log carried no report lines (it was run
again), and its `reset` was a plain `checkout`, which aborts once a
duplicate-entry checkout has left the real files untracked — it forces
now; and the helper that writes a duplicate entry assumed a raw tree
stores a directory as `040000`, where it stores `40000`. A blob entered
twice cannot become a commit at all: `git commit-tree` refuses it. And the
report of gate 19 said `contract blob equals the approved plan=0` for a
stale contract, and the author read the 0 as success, as it is in every
other field; the field now says which value is the good one.

## Appendix — mutation inventory

Author-side evidence, run against the tests above on a scratch copy of the
applied contract. A mutant counts only if it applied (its anchor matched
exactly once) and the library compiled. **Killed** means at least one named
test failed; **build** means a test target stopped compiling because a test
asserts the removed property; **pinned** means no test in this contract
distinguishes the mutant from the contract: the property is enforced by the
verbatim text and by review, not by observation. What *would* separate a
pinned mutant is named in its row — an allocation count; an input no test
can produce, under which the recorded events *differ*; or, for
exhaustiveness, a variant the enum does not yet have — and the first two are
listed under *Tests* as untested. Survival is never evidence of equivalence.

Twenty-two rules the harness holds itself to, each learned the hard way while
writing it:

- A mutant is never scored unless the log shows a test target actually ran.
  "No failures" with nothing executed is a broken measurement, not a survivor.
- A mutant whose *library* does not compile is a harness defect. One that
  cannot be written at all is the compiler enforcing the contract: deleting
  the `GrantExpired` arm of `denial_of` is a non-exhaustive-match error, so
  P2 folds that variant into the `Invalid` chain instead.
- `cargo test` stops at the first failing target. A kill in the lib's unit
  tests (U1, U2) means the integration target never ran; that is still a kill
  — and so is a unit-test target that stops compiling.
- An empty comparison is not a pass. A gate that diffs two extracted files
  must first prove both extractions ran: non-empty, and the expected size.
  Round 3 planted a broken link under CI's forced colour and the rustdoc gate
  compared two empty files. `grep` that gives up ("binary file matches") is
  the same failure — read logs as text with `-a`, and check the count.
- A normaliser must not touch the characters it exists to compare. Stripping
  carets from every line of a rustdoc diagnostic also stripped them from the
  quoted source, and a moved link that differed by one `^` compared equal
  (round 4). Drop annotation lines whole; never edit the quoted line.
- A gate can only vouch for what it reads, and a doctest is documentation
  first. Revision 5's gate 14 saw a name in a transcript and an assertion
  somewhere in a file; a wrong implementation whose example had been
  weakened passed every gate. A property the contract depends on belongs in
  a test the gate counts (round 5).
- Match behaviour in a transcript; match source with a digest. Rounds 4 to 6
  each taught gate 14 a new fact about `src/audit.rs`, and each round a
  substitution got past it, because a line of cargo's output says what ran,
  not where it came from. Source is compared exactly, all of it, or not at
  all (round 6).
- An apply script is part of the instrument. The author's swallowed the
  blank line after each block it replaced — seven sites in four files — so every
  tree it gated differed from the contract's, and it claimed they matched.
  Compare an applied tree against an independent application before
  trusting a digest taken from it (round 6).
- Restored is not rebuilt. A tree put back byte for byte from a backup can
  still carry old mtimes, and cargo will reuse what it built from the mutated
  tree — a false red, or a false green. Byte-identity proves the tree; only a
  rebuild proves the verdict (revision 7).
- A gate's view of the tree comes from the tree. Not from git's index,
  configuration or excludes: a staged symlink is a file to `git diff`, a
  `core.ignoreCase` hides a second spelling of a test target, an exclude line
  hides a file cargo runs (round 7). Read the disk; compare bytes; ask a
  symlink whether it is one.
- Name the base by its object ID. `7f9a0fc` is a name: `git replace`, a local
  tag or another repository's refs can give it any commit, and a gate that
  builds its baseline from the name builds it from whichever it got (round 7).
- A working tree is not a commit. `git archive` honours `export-ignore`; a
  file can be committed under a directory a gate prunes; and no gate that
  reads a tree sees the edit that lands while it runs. What ships is
  objects: the last check reads them (round 8).
- A failure after the output is still a failure. A pipeline reports its last
  command, and `wc -l` counts newlines, not bytes — a producer that exits
  nonzero after writing correct bytes, or writes a diagnostic without a
  final newline, went unreported (round 8). Gate 19 keeps the status of
  every git command it runs, each on its own; of the other tools a gate
  uses — `sort`, `cut`, `grep`, `diff`, `wc` — it keeps none, and a
  replaced one is under *What the gates assume* (round 11).
- A gate owns its environment. A variable inherited from the session that
  runs it — `GIT_DIR` naming another repository, `CARGO_ENCODED_RUSTDOCFLAGS`
  doing what `RUSTDOCFLAGS` was unset to prevent — is part of the gate's
  input until the gate clears it or sets it (round 9).
- A listing is not the object. `git ls-tree -r` omits an empty directory and
  shows a stored `100664` as `100644`; a check that promises "nothing added"
  or "mode `100644`" reads what the commit holds (round 9).
- An oracle is only as good as the inputs it is given. Four rounds added the
  cases the round before had missed, and each time the next review found a
  neighbour of them; enumerate the inputs, and pin their number (round 9).
- A gate ends in a verdict. One asked for the ancestors of a directory that
  did not exist and climbed past the root of the filesystem forever (round
  9, the author's).
- A gate does not change what it judges. Gate 1 reformatted the tree
  before it checked it, so a checkout a filter had altered passed gate 18
  once gate 1 had formatted it (round 10).
- Run a gate the way it is written. The author's runner stripped `bash -c '
  and the closing quote and handed bash only the inner text — one quoting
  layer too few — and reported a green gate red (revision 6). A backtick is
  command substitution inside double quotes, too: escape it as you escape a
  quote, and dry-run a gate that carries data before anything is built on
  it.
- A quote inside a fixed-string pattern ends the shell string that holds
  it. Gate 14's fifth assertion contained `"p"`; bash silently glued the
  pattern to `&p.repeat(300)`, five of six matched, and the gate — correctly
  — refused to pass on the faithful tree. Escape the quotes, and treat a red
  gate on an untouched tree as a gate bug to find, never a count to relax.
- A doctest is named `src/audit.rs - audit::BoundedText::head_of_rendered
  (line N)`: spaces, colons and all. A failure pattern that assumes a single
  word never sees one. Revision 3's first full run reported the splice mutant B16
  as a survivor for exactly that reason; by hand its doc example kills it.
- A format string is not a piece boundary. `format_args!("{}é{}", a, "z")`
  hands the writer two pieces — `a`, then `"éz"` — because the trailing
  literal is folded in; a test for a splice needs a `Display` that writes
  `é` and `z` separately, which is what the doc example and mutant B16 use.



The bound inventory runs B1–B12 and B14–B52: there is no B13. It duplicated P7
and was removed rather than renumbered.

| ID | Change | Expected | Killed by |
|---|---|---|---|
| E1 | emitter builds the event but never offers it | killed | every event test, U1 included |
| E2 | emitter lets a sink `Err` out | killed | T16 |
| E3 | emitter stamps every event `0` | killed | T1, T4, T9, T13, T14, T15 |
| E4 | `InMemoryAudit::token_events` returns newest first | killed | T13, T15, T17 |
| E5 | a cloned hook drops the sink | killed | T17 |
| E6 | `timestamp()` misreports `GrantDenied` | killed | T4, T15 |
| E7 | `GrantIssued` not offered | killed | T1 |
| E8 | `GrantIssued` reports `expires_at: None` | killed | T1, T2 |
| E9 | `GrantIssued` offered at function entry | killed | T3 |
| E10 | `GrantIssued` offered after wire limits, before partitions | killed | T3 |
| E11 | `GrantIssued` offered after validation, before signing | **pinned** | — only the allocation count on entry to a panicking sink (C2.5 text) |
| E12 | `GrantDenied` not offered | killed | T4 |
| E13 | denial offered only when expired | killed | T5 |
| E14 | denial offered only when invalid | killed | T4, T6, T15 |
| E15 | wire-limit denials omitted | killed | T5 |
| E16 | oversized-partition denials omitted | killed | T5 |
| E17 | invalid-signature-length denials omitted | killed | T5 |
| E18 | clock-failure denial not offered | killed | U1 |
| E19 | `PolicyDenied` not offered | killed | T9, T10, T11, T25 |
| E20 | `GrantRevoked` not offered | killed | T13 |
| E21 | a repeated revoke not reported | killed | T13 |
| E22 | a `false` check not reported | killed | T14, T22 |
| E23 | single-capability issuance reported | killed | T21 |
| E24 | `merge` reports tombstones | killed | T22 |
| P1 | `Expired` swaps its two instants | killed | T4 |
| P2 | every denial reported `Invalid` (`GrantExpired` folded into the other arm) | killed | T4, T15, T19 |
| P3 | every denial reported `Expired` | killed | T5, U1 |
| P4 | invalid grant reported `Expired` once its claimed expiry has passed | killed | T5 |
| P5 | invalid-denial timestamps zeroed | killed | T5, T8 |
| P6 | a passing grant is reported too | killed | T7 |
| P7 | `PolicyDenied` names no capability | killed | T9, T10, T25 |
| P8 | `PolicyDenied` names the first requested capability | killed | T9 |
| P9 | a successful policy issuance is also reported refused | killed | T12 |
| P10 | `RevocationChecked` inverts its answer | killed | T14 |
| P11 | `GrantDenied` carries the wrong nonce | killed | T4, T5, U1 |
| B1 | claimed principal never cut | killed | T5, T18 |
| B2 | authentic principal cut | killed | T19 (T4's five-byte principal cannot tell whole from head) |
| B3 | error text rendered whole | killed | T5, T20 |
| B4 | policy text never cut | killed | T25 |
| B14 | `whole` reports `original_bytes` as 0 | killed | `BoundedText` doc tests |
| B15 | `head_of` ignores the bound | killed | `BoundedText` doc tests, T18 |
| B5 | the cut keeps one byte too many (bound 257) | killed | `BoundedText` doc test, T18 (literal 256 and the 255-boundary case) |
| B6 | the cut keeps one byte too few (bound 255) | killed | `BoundedText` doc test, T20, T25 (literals) |
| B7 | the cut ignores character boundaries | killed | `head_of` doc test, T18 |
| B8 | `original_bytes` reports the kept length | killed | `BoundedText` doc tests, T18–T20 |
| B9 | `is_truncated` always false | killed | `BoundedText` doc tests, T18, T20, T25 |
| B10 | `head_of_rendered` renders nothing | killed | T5, U1 |
| B11 | `head_of_rendered` counts the kept bytes as the original | killed | T20 |
| B12 | an empty refusal name reported as `Some("")` | killed | T11 |
| S1 | `GrantRevoked` offered before the tombstone is inserted | killed | T23 |
| S2 | every event built eagerly, sink or not | **pinned** | — only the allocation count of a sinkless issuance or denial (C1.4 text) |
| S3 | `verify` bypasses the clock seam entirely | **pinned** | — under a failed clock it records no denial where the contract records one; no test can fail the clock. C2.8 text; `dead_code` under `-D warnings` fails this one |
| S3b | `verify` applies `?` itself, then passes `Ok` to the seam | **pinned** | — same difference in recorded events; no test or lint sees it (C2.8 text) |
| S4 | sink method named `record`, in the library and the test sinks alike | **build** | U2 and T24 (E0034: `record(…)` on an `InMemoryAudit` is ambiguous) |
| S5 | unwind bounds dropped from the trait | **build** | T24 (E0277) |
| S6 | `denial_of` collapses to a catch-all | **pinned** | — a 26th `SchubertError` variant: the compiler refuses the contract's match and accepts the catch-all; a property of the source (C2.10 text) |
| S7 | `InMemoryAudit::record_token` unwraps its lock | killed | U2 (a write after the poison must succeed and add nothing) |
| S8 | a poisoned `token_events()` returns empty | killed | U2 |
| S9 | denial payload built before the sink check | **pinned** | — only the allocation count of a sinkless denial (C2.9 text) |
| S10 | a poisoned write replaces everything recorded before it | killed | U2 (what is read back after the write equals what was read before) |
| S11 | a poisoned write truncates the history to its first event | killed | U2 (three events are recorded before the poison) |
| S12 | a poisoned write drops one event from the middle of the history | killed | U2 (three events are recorded before the poison) |
| B16 | a cut piece leaves its leftover budget to later pieces | killed | U3; also the `head_of_rendered` doc example |
| B18 | nothing after the first piece is kept, whether it would fit or not | killed | U3 (every piece is kept when everything fits); also U1 and four integration tests (round 7). The `head_of_rendered` example passes it (round 6, in isolation) |
| B19 | a piece is kept whole or not at all | killed | U3 (a two-byte character that fits is kept, across pieces and within one). The `head_of_rendered` example passes it (round 6, in isolation) |
| B28 | a cut ends the head only when fewer than three bytes are left over | killed | U3 (a four-byte character cut three bytes in, then a piece that would fit) |
| B29 | a cut ends the head only when nothing was kept, or at most one byte is left over | killed | U3 (a three-byte character cut two bytes in, after a kept byte of the same piece) |
| B30 | the budget is reduced by at most two bytes per character | killed | U3 (a three- and a four-byte piece that fits, then one that must not) |
| B31 | the budget is reduced by at most three bytes per character | killed | U3 (a four-byte piece that fits, then one that must not) |
| B32 | a cut ends the head only when fewer than two bytes are left over | killed | U3 (a character cut two bytes in, then a piece that would fit) |
| B33 | a character wider than two bytes is charged one byte more than it holds | killed | U3 (a three- and a four-byte piece that fits, all three pieces fitting) |
| B34 | after a piece that fits whole, the budget is recomputed from the text so far rather than carried | killed | U3 (a cut, then an empty piece, then a piece that would fit in what the cut left over) |
| B35 | a whole piece is charged its character count times its first character's width | killed | U3 (ASCII then the character, at exact fit and with one byte to spare) |
| B36 | a whole piece is charged its character count times its last character's width | killed | U3 (the character then ASCII, the same two budgets) |
| B37 | an empty piece ends the head when nothing has been kept yet | killed | U3 (leading empty pieces, one and two; enumerated) |
| B38 | a cut closes the head only if fewer bytes than the piece's last character are left over | killed | U3 (a narrower character after the one that does not fit) |
| B39 | a whole piece is charged its characters plus its widest character's overhead, once | killed | U3 (two wide characters in one piece at exact fit) |
| B40 | every non-ASCII character of a whole piece is charged the first one's width | killed | U3 (two differing wide characters in one piece, both orders) |
| B41 | the overhead of a whole piece is capped at three bytes | killed | U3 (a three- and a four-byte character in one piece at exact fit) |
| B42 | a cut closes the head only when nothing of the piece was kept | killed | U3 (one or two kept bytes before the character) |
| B43 | the budget is recomputed from the text on an empty piece | killed | U3 (a cut, then an empty piece, then a piece that fits) |
| B44 | a cut closes the head only once something earlier was kept | killed | U3 (a first piece ending in a character that does not fit; the enumerated bases) |
| B45 | the first piece is charged by its characters | killed | U3 (a first piece of wide characters at exact fit; enumerated) |
| B46 | the overhead of a whole piece is capped at seven bytes | killed | U3 (a first piece of 128 two-byte characters; the mixed bases) |
| B47 | a trailing newline is removed from each piece | killed | U3 (line endings in every position; the newline in the enumeration) |
| B48 | the original length keeps sixteen bits | killed | U3 (pieces of 65,534 to 16,777,216 bytes) |
| B49 | a character written through `write_char` is charged one byte | killed | U3 (every named case, each single sequence, every sixty-fourth pair and every twenty-fifth walk through `write_char`) |
| B50 | the discarded length is compared as sixteen bits | killed | U3 (lengths around the discarded length's boundaries, in one piece, in halves and in blocks) |
| B51 | a trailing carriage return is removed from each piece | killed | U3 (`a\r`, `\r`, `\ra`, `a\rb`, `\r\r`) |
| B52 | a leading byte-order mark is removed from each piece | killed | U3 (`\u{feff}a`, `a\u{feff}`, `\u{feff}`, `a\u{feff}b`) |
| B20 | the budget is reduced by characters, not bytes | killed | U3 (a whole two-byte piece, then a piece that must not fit) |
| B21 | the budget is reduced by UTF-16 units | killed | U3 |
| B22 | a non-ASCII piece is charged one byte more than it holds | killed | U3 (253 + 2 + 1 all fit) |
| B23 | only an empty result ends the head | killed | U3 (a partly kept piece with a byte left over) |
| B24 | a cut ends the head only when one byte is left | killed | U3 (same case, three bytes left) |
| B25 | an empty piece ends the head | killed | U3 (an empty piece between two that are kept) |
| B26 | the cut steps back one byte, not one character | killed | U3 (a three- and a four-byte character cut at inner offsets; it panics) |
| B27 | the cut is detected by comparing lengths: `kept.text.len() < piece.len()` | equivalent | no test can: `cut` sets `original_bytes` to the piece's length, so `kept.text.len() < piece.len()` and `kept.is_truncated()` are the same predicate inside `write_str`. The reviewer's reference-oracle test passed under it too. The source is gate 18's |
| B17 | `None` keyed on an empty capability name | killed | T26 |
| P12 | reported `Expired` only for a past-expiry grant with a mismatched issuer | killed | T5 |

Author-side result on revision 7: **18/18 gates green** in both colour modes
on the applied tree, from a clean build; **fifteen bites, each restored and
the tree then proven byte-identical**. B16 with the folded example turns
gates 2–6 and 18 red. The reviewer's probe 713, replayed from their own
patch, leaves gate 14 green and turns gate 18 red — gate 14 no longer claims
to see it. Probes 601, 602, 603, 701 and 702, replayed from the reviewer's
constructions, each turn gate 14 red. A touched file outside the contract,
an untracked file and a missing blank line each turn gate 18 red; an edit to
the contract file itself does not, because it is listed and not hashed
(disclosed). In a clone with its own index, a modified `src/lib.rs` hidden
behind `git update-index --skip-worktree` or `--assume-unchanged`, a deleted
tracked file and a mode change each turn gate 18 red, while `git diff
--name-only` alone sees only the last two. **74 mutants: 66 killed, 2 killed
at build, 6 pinned survivors, 0 mismatches.** The reviewer's fifteen
`BoundedText` mutants (U30–U314) were replayed from their script: thirteen
are killed by U3, U30 is the unmutated control, and U312 survives because it
is equivalent (B27). Gate 18 green on the applied tree is the proof that a
second application reproduces the first byte for byte. One more thing went
wrong and is worth recording: the first bite run restored the tree with
timestamps preserved, and three gates then reported a mutant's failure on a
tree that was byte-identical to the contract's — cargo had reused what it
built from the mutant (the rule *Restored is not rebuilt*). The gates were cleaned and every verdict
above was taken again from a rebuilt artifact.

Author-side result on revision 8: **18/18 gates green** in both colour modes
on the applied tree, from a clean build. **Gate 18.** All eight round-7
attacks, replayed in a clone with its own index — a staged symlink (index
mode `120000`), a symlink at `src/audit.rs`, an executable bit on a listed
file, an executable bit behind `core.fileMode=false`, a case-aliased test
under `core.ignoreCase`, a file in `.git/info/exclude`, `git replace`, and a
shadowing tag — are red; the faithful tree and the restoration control are
green. Eleven attacks aimed at the new design: an added executable bit, a
directory replaced by a symlink, a tracked path replaced by a directory, a
FIFO, an unreadable directory, no repository at all, an empty repository as
`GIT_DIR`, the gate run from a subdirectory, and a hard link at a second
path are red; an empty directory and a file under `book/book/` are green,
as disclosed. **The base.** A replace ref redirects the short name and the plain full
ID alike; a local tag redirects only the short name. The gates' form,
`--no-replace-objects` with the full ID, archives the real commit under
both. **Gate 14.** Green with `RUST_TEST_NOCAPTURE=1` inherited. Of the
reviewer's 17 synthetic transcripts the old gate accepted five besides the
faithful one; the new gate rejected four and accepted the fifth, whose
failure-block header is not cargo's (revision 9 checks it). **The
earlier bites** (B16 with the folded example, probe 713, probes 601–702, the
touched, untracked and blank-lined trees, both index flags, a deleted file)
behave exactly as on revision 7. **80 mutants: 72 killed, 2 killed at build,
6 pinned survivors, 0 mismatches.** The reviewer's 21 `BoundedText` mutants
(U30–U320), replayed from their script: 19 killed by U3, U30 the unmutated
control, U312 the equivalent one; and the reviewer's own reference-oracle
test passes on all 17 of their inputs. The tree was byte-identical after
every bite. Writing gate 18, the author got it wrong three times — a tab
written with a quoted escape inside a gate that is itself single-quoted, one
field short in reading `ls-tree`, and the seven files the contract rewrites
counted as corruption — and each time the gate went red on the faithful
tree, never green on a wrong one.

Author-side result on revision 9: **18/18 gates green** in both colour
modes on the applied tree, from a clean build (`cargo clean -p schubert`,
every source touched). **Gate 14.** Green with each of
`RUST_TEST_NOCAPTURE=1`, `RUSTDOCFLAGS=--test-args=--nocapture`,
`RUSTDOCFLAGS=--test-args=--format=terse` and `CARGO_TERM_QUIET=true`
inherited, as with `RUST_BACKTRACE=full` and `RUST_TEST_THREADS=1`. Of the
reviewer's seventeen synthetic transcripts the revision-8 gate accepted
five besides the faithful one; the revision-9 gate accepts the faithful one
only — sixteen rejected, `print-lookalike` among them. **Gate 18.** The
eight round-7 attacks: red; the faithful tree and the control, green. The
eleven aimed at the revision-8 design: as before — nine red, an empty
directory and a file under `book/book/` green, as disclosed. The round-8
cases: a group-only execute bit (`chmod 654`) is red; a producer that exits
37 after writing correct bytes is red, all 147 counted; twenty-one
unterminated bytes on git's stderr are red. Still green, as the contract
now says they are: a file committed under `target/`, a contract truncated
to zero bytes, a tree edited while the gate runs, and the `git archive` of
the `export-ignore` commit. A file committed under `target/` and the truncated contract are
gate 19's, and so is the archive, which is not a tree and is never made;
the edit is the precondition. **Gate 19.** On a simulated implementation
commit of the applied tree — the approved plan given as a simulated commit
of the base plus this contract, since revision 9 was not yet committed —
green, with a checkout of 157 tracked files. Eleven commits that should
fail are red: a `.gitattributes` marking itself and a failing test
`export-ignore`; a file under `target/`; the contract truncated to zero
bytes; the new test file as a symlink; an executable bit; `A5_PLAN_COMMIT`
unset; `A5_PLAN_COMMIT` naming the base; a `HEAD` that is the plan alone;
a rewritten file changed after the gates passed; an untouched file changed;
a tracked file deleted. In the checkout gate 19 made, gates 1 to 18 are
**18/18 green** in both colour modes, from a clean target directory.
**U3.** The reviewer's three mutants, applied by the reviewer's own script
on the revision-9 tree: each fails U3 in all three suites
(`crypto,policy`, all features, and the library without default features);
the reviewer's oracle prints agreement on the faithful tree for every one
of its inputs. **Inventory.** 83 mutants: 75 killed, 2 killed at build, 6
survive (the six the contract pins), 0 harness defects, 0 mismatches;
B34 to B36 are among the killed. **Rebuilt** from the revision-8 pieces,
byte for byte.

Author-side result on revision 10: **18/18 gates green** in both colour
modes on the applied tree, from a clean build. **Gate 14.** Green with each
of eleven inherited settings — the six of revision 9;
`CARGO_ENCODED_RUSTDOCFLAGS` and `CARGO_BUILD_RUSTDOCFLAGS`, each with
`--format=terse` and with `--nocapture`; and
`CARGO_TARGET_<triple>_RUSTDOCFLAGS` — and with `[build] rustdocflags`, with
`[target.<triple>] rustdocflags`, and with all of those at once, injected as
configuration. Red, as the contract now says it is and cannot help being,
with `term.quiet` or an `[env]` table in a configuration file. Of the
reviewer's seventeen transcripts, only the faithful one is accepted.
**Gate 18.** Unchanged in logic: the eight round-7 cases and the nine
revision-8 design cases red as before; `chmod 654` red. **Gate 19.**
Twenty-six runs, each under a sixty-second limit — twenty-two red, each
for its own reason, and four green. Green: the faithful commit; the faithful commit with `GIT_DIR`, and
with `GIT_DIR` and `GIT_WORK_TREE`, inherited — the original branch still
attached and the clone's `HEAD` the verified commit; a `target/` that is a
link, as disclosed. Red: another clone's branch with a zero-byte contract,
run with `GIT_DIR` naming the faithful clone — the truncated commit is the
one verified now, and the faithful clone's branch is left attached; a
changed commit with `GIT_DIR` naming the faithful clone; an empty subtree
added to the commit, and nothing else wrong with it; `LICENSE` stored as
`100664`, and nothing else wrong with it; a git command that exits 37 after
writing its correct output, for each of the three type lookups, the plan's
blob, the root and the nine blobs; a `target/.cargo/config.toml` or
`config` carrying `[build] rustdocflags`, and nothing else wrong; the gate
run from a subdirectory; and the eleven revision-9 cases. The reviewer's
five scripts, unchanged, against the revision-10 gates: `session` gives
`initial=1 inherited=1` (round 9: `inherited=0`); `checkouts` gives
`gitdir=0` with the branch attached and the clone's `HEAD` set,
`changed-redirect=1` (round 9: 0) and `parent-14=0` (round 9: 1); the empty
subtree `gate19=1`; both raw modes `raw-g19=1`; the producers
`type=1 plan=1 top=1 blob=1` (round 9: 0, 0, 0), with no bytes of stderr on
the clean run (round 9: 580). **In the clone.** Gates 1 to 18, run in the
clone gate 19 makes for the faithful commit: **18/18 green** in both colour
modes, from a clean target directory. **U3.** The reviewer's twelve
labels — eleven distinct substitutions, since `capped-wide` and
`capped-wide3` are one: the three of round 8, the five of round 9, and
four more from the same scripts — each fails U3 on the applied tree; the
enumeration runs 165,710 heads in 0.15 s. **Inventory.** 90 mutants: 82 killed, 2 killed at
build, 6 survive (the six the contract pins), 0 harness defects, 0
mismatches; B37 to B43 are among the killed. **Digests.** The reviewer's
own application script, run on the revision-10 contract, reproduces all
nine. **Rebuilt** from the revision-9 pieces, byte for byte.

Author-side result on revision 11: **18/18 gates green** in both colour
modes on the applied tree, from a clean build. **Gate 1.** Checks and does
not format: on a tree a filter has appended a blank line to, red. **Gate
14.** Green with each of fourteen inherited settings — the eleven of
revision 10, `RUSTFLAGS`, `CARGO_ENCODED_RUSTFLAGS` and
`CARGO_TERM_VERBOSE` — and with a configuration file in the tree carrying
`rustflags` with `rustdocflags`, a target's `rustdocflags`, `term.quiet`,
an `[env]` table, and all four at once; the last three were red in revision
10. Red, as the contract says, with an `[env]` entry and `force = true` for
a variable a doctest reads; green with `RUSTDOCFLAGS` forced, because cargo
takes rustdoc's arguments from its own environment. `term.quiet` by
`--config` on the command line is red — there it outranks the environment —
and nothing but a replaced `cargo` puts one there. Of the reviewer's
seventeen transcripts, only the faithful one is accepted. **Gate 18.** The
revision-10 line but for the digest of `src/audit.rs`. **Gate 19.**
Forty-three runs, each under a sixty-second limit: thirty-six red, seven
green. Green: the faithful commit; with `GIT_DIR`, and with `GIT_DIR` and
`GIT_WORK_TREE`, inherited — the original branch attached and the clone's
`HEAD` the verified commit; a faithful tree under a commit titled `tree
verification`, and under one whose body has a line beginning `tree and
implementation agree.`; `cat-file commit` failing after its output — a
command the gate no longer runs; and a checkout a filter has altered, whose
committed bytes are right, gate 1 and gate 18 in it red. Red: another
clone's branch with a zero-byte contract under `GIT_DIR` naming the
faithful clone; a changed commit likewise; an empty subtree; `LICENSE` as
`100664`; a git command exiting 37 after its correct output, one run each —
a type lookup, the plan's contract blob, the root of the repository and the
first of the nine blobs (revision 10's four), the root tree's lookup, the
round trip's listing (twenty-nine trees then fail it), the clone, the
checkout and the clone's `HEAD` (round 10's five) — and the root tree's
lookup failing with no output at all; a cargo configuration in each of
the three generated directories, under both names; a subdirectory; a link
at each of the three generated directories — with `target/gates` a link
the clone sits under a directory carrying `[term] quiet = true`; an empty
directory whose name holds a tab, ends in a newline, or is written with
quotes, and one named `book!`; a file whose name holds a newline; and the
eleven revision-9 cases. The reviewer's scripts, unchanged, on the
revision-11 contract: their own application reproduces the nine digests,
and gate 19 is green on it; `new19` gives `empty-tab 1`, `empty-nl 1`,
`message-body 0`, `message-title 0`, `producer-ls 1`, `producer-mk 1`;
`producer-cat` and `producer-blank` are green because the command they
intercept is gone from the gate, and the like failure on the command that
replaced it is red; `tabmatrix` gives `gate19=1`; `checkouts` is its
revision-10 output but for `external`, a linked `target/`, now refused as
the contract says; `linktests` gives `gateslink 1` and `targetlink 1`,
with gate 14 in that clone green; `proof14` and `quiet` give
`quiet-false 0`, `flags-plain 0` and `pinned 0`; `more14` fourteen green,
`quiet` and `env` among them; `fmtcase` gives `gate19=0`, `fmt=1`,
`after=1`; `session`, `empty`, `raw` and `producers` are their revision-10
output. **In the clone.** Gates 1 to 18, run in the clone gate 19 makes
for the faithful commit: **18/18 green** in both colour modes, from a
target directory that did not exist. **U3.** The reviewer's five variants
each fail it under their own script, `rc 101` in
`nothing_after_a_cut_piece_is_kept_whatever_would_still_fit`. The
enumeration runs 1,217,535 heads and the walk 40,000, in 1.9 s.
**Inventory.** 95 mutants: 87 killed, 2 killed at build, 6 survive (the
six the contract pins), 0 harness defects, 0 mismatches; B44 to B48 are
among the killed. **Rebuilt** from the revision-10 pieces, byte for byte.

Author-side result on revision 12: **18/18 gates green** in both colour
modes on the applied tree — on the scratch tree, and on a second tree
built from the same contract — each time from a target directory that did
not exist. **Gate 1.** Checks and does not format: on a tree a filter has
appended a blank line to, red. **Gate 14.** Green with each of fourteen
inherited settings, and with a configuration file in the tree carrying
`rustflags` with `rustdocflags`, a target's `rustdocflags`, `term.quiet`,
an `[env]` table, all four at once, and the profile-rustflags switch on
its own. Red, as the contract says, with an `[env]` entry and
`force = true` for a variable a doctest reads; and red, by cargo's own
refusal — `config profile `test` is not valid`, the file named — with a
file that sets profile-specific rustflags: for `[profile.test]`, for
`[profile.dev]`, and for one package's flags (`remap` and `hidden` among
the reviewer's, which passed in revision 11). Red with a runner in the
file, and green with that runner's variable set in the environment. Green
with `RUSTDOCFLAGS` forced, as before. Through a wrapper, `--config` on
the command line: `term.quiet` red; an unforced `[env]` entry green, as it
does not outrank a set variable; the same entry with force red;
`profile.test.rustflags` refused while the switch is off — and accepted
with the switch turned on again by a second `--config` value, which
outranks the environment for it. Of the reviewer's seventeen transcripts,
only the faithful one is accepted. **Gate 18.** The revision-11 line but
for the digest of `src/audit.rs`. **Gate 19.** Forty-six runs, each under
a sixty-second limit — thirty-nine red, seven green — and, with the two
gates run inside the smudged checkout, forty-eight verdicts. Green, seven:
the faithful commit; with `GIT_DIR`, and with `GIT_DIR` and
`GIT_WORK_TREE`, inherited; a faithful tree under a commit titled `tree
verification`, and under one whose body has a line beginning `tree and
implementation agree.`; `cat-file commit` failing after its output, a
command the gate no longer runs; and a checkout a filter has altered,
whose committed bytes are right, gate 1 and gate 18 in it red. Red, one
run each unless said: another clone's branch with a zero-byte contract
under `GIT_DIR` naming the faithful clone; a changed commit likewise; an
empty subtree; `LICENSE` as `100664`; a git command exiting 37 after its
correct output — four runs (a type lookup, the plan's contract blob, the
top of the repository, the first of the nine blobs), the root tree's
lookup, the round trip's listing (twenty-nine trees then fail it), the
clone, the checkout and the clone's `HEAD` — five runs — and the root
tree's lookup failing with no output at all; a cargo configuration
under `target/`, under both names — two runs; a subdirectory; a link
at each of the three generated directories — three runs; the
eleven revision-9 cases; an empty directory whose name holds a tab, ends
in a newline, or is written with quotes, one named `book!`, and a file
whose name holds a newline; and `book` twice in the root tree, an empty
one before the real one and after it, and `src` twice inside `book` —
three runs, red in revision 11: in the last two the count of directories
is the only counter that differs from the faithful run. (A blob entered
twice is not among them: `git commit-tree` refuses to make the commit.)
Run once for real, with the plan commit as pushed, on an implementation of
this contract in a clone of the repository: green. And on a clone whose
implementation still carried the contract as it stood before this paragraph
was written: red, by that one field. The reviewer's scripts, unchanged but for the plan commit ID, on the
revision-12 contract: their own application reproduces the nine digests,
and gate 19 is green on it and on their `final`; `dups` gives `after=1`
and `before=1`; `neighbours` gives `char`, `discarded16`, `cr` and `bom`
each `101`, and `near` its six variants each; `pins` gives
`profile-test 1`, `profile-dev 1`, `profile-env 1`, `runner 1`,
`runner-env 0`, `cfg-env 0`, `cfg-quiet 1` and `final 0`; `profile`
gives `pkg-std 1`, `pkg-remap 1`, `pkg-hidden 1`, `final-pkg 0` — the
middle two were 0 in revision 11; `new19` is its revision-11 output;
`cases19` thirty-nine red and seven green, as before; `filters` green
twice, as the contract now says it is; and their `count11` no longer
compiles, as it slices the test by revision-11 names — the enumeration
was counted instead by a script of the author's on the same plan: 33,844
tails and as many distinct, 38 bases, 1,314,692 heads, 40,000 walks, the
longest of three hundred pieces and the widest piece of 2,000 bytes.
**In the clone.** Gates 1 to 18, run in the clone gate 19 makes for the
faithful commit: **18/18 green** in both colour modes, from a target
directory that did not exist. **U3.** The reviewer's four variants each
fail it under their own script, `rc 101` in
`nothing_after_a_cut_piece_is_kept_whatever_would_still_fit`; the five of
round 10 too. The enumeration and the walk run in 2.5 s. **Inventory.**
99 mutants: 91 killed, 2 killed at build, 6 survive (the six the contract
pins), 0 harness defects, 0 mismatches; B49 to B52 are among the killed.
**Rebuilt** from the revision-11 pieces, byte for byte.
