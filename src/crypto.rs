// Copyright (C) 2026 Industrial Algebra
// SPDX-License-Identifier: Apache-2.0

//! Cryptographic capability tokens for distributed access control.
//!
//! Proof-carrying capabilities as Ed25519-signed tokens. A capability
//! issuer signs a token containing a capability definition and a principal
//! identifier. Verifiers check the signature and the Schubert intersection
//! to authorize access — no shared database required.
//!
//! # Architecture
//!
//! ```text
//! Issuer                         Verifier
//! ──────                         ────────
//! signing_key ──→ sign(cap) ──→  token ──→ verify(sig, pubkey)
//!                                            └──→ check(cap, principal)
//! ```
//!
//! # Example
//!
//! ```
//! # #[cfg(feature = "crypto")] {
//! use schubert::crypto::{CapabilityIssuer, CapabilityVerifier, CapabilityToken};
//! use schubert::{CapabilityId, PrincipalId};
//!
//! let issuer = CapabilityIssuer::generate();
//! let token = issuer.issue(PrincipalId::new("alice").expect("valid id"), CapabilityId::new("read:data").expect("valid id"))?;
//!
//! let verifier = CapabilityVerifier::new(issuer.public_key()).expect("valid key");
//! assert!(verifier.verify(&token).is_ok());
//! # }
//! # Ok::<(), schubert::SchubertError>(())
//! ```

use crate::{CapabilityId, PrincipalId, Result, SchubertError};
use ed25519_dalek::{
    Signature, Signer, SigningKey, VerifyingKey, PUBLIC_KEY_LENGTH, SIGNATURE_LENGTH,
};
use rand::rngs::OsRng;
use std::time::{SystemTime, UNIX_EPOCH};

const ISSUER_KEY_LEN: usize = PUBLIC_KEY_LENGTH;
const SIG_LEN: usize = SIGNATURE_LENGTH;

/// A cryptographic capability token — a signed assertion that a principal
/// holds a specific capability.
///
/// Tokens are self-contained: they carry the principal ID, capability ID,
/// public key, and Ed25519 signature. Verifiers need only the issuer's
/// public key to validate.
#[derive(Debug, Clone)]
pub struct CapabilityToken {
    /// The principal this token is issued to.
    pub principal: PrincipalId,
    /// The capability granted by this token.
    pub capability: CapabilityId,
    /// The issuer's public key (Ed25519, 32 bytes).
    pub issuer_key: Vec<u8>,
    /// Ed25519 signature over `principal || capability || issuer_key`.
    pub signature: Vec<u8>,
}

impl CapabilityToken {
    /// Serialize the token to a binary wire format.
    ///
    /// Produces a length-prefixed binary blob:
    /// ```text
    /// u16 BE principal_len | principal utf-8
    /// u16 BE capability_len | capability utf-8
    /// 32 bytes issuer public key
    /// 64 bytes Ed25519 signature
    /// ```
    ///
    /// Callers typically base64-encode the result for bearer token use.
    pub fn to_bytes(token: &Self) -> Vec<u8> {
        let p = token.principal.as_str().as_bytes();
        let c = token.capability.as_str().as_bytes();
        let mut buf = Vec::with_capacity(2 + p.len() + 2 + c.len() + ISSUER_KEY_LEN + SIG_LEN);
        buf.extend_from_slice(&(p.len() as u16).to_be_bytes());
        buf.extend_from_slice(p);
        buf.extend_from_slice(&(c.len() as u16).to_be_bytes());
        buf.extend_from_slice(c);
        buf.extend_from_slice(&token.issuer_key);
        buf.extend_from_slice(&token.signature);
        buf
    }

    /// Deserialize a token from the binary wire format.
    ///
    /// # Errors
    ///
    /// Returns an error if the byte slice is truncated or malformed.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let mut pos = 0;
        let plen = read_u16(bytes, &mut pos)?;
        let principal = read_str(bytes, &mut pos, plen)?;
        let clen = read_u16(bytes, &mut pos)?;
        let capability = read_str(bytes, &mut pos, clen)?;
        let issuer_key = read_bytes(bytes, &mut pos, ISSUER_KEY_LEN)?;
        let signature = read_bytes(bytes, &mut pos, SIG_LEN)?;
        if pos != bytes.len() {
            return Err(SchubertError::CryptoVerificationFailed(
                "trailing bytes in token".into(),
            ));
        }
        Ok(CapabilityToken {
            principal: PrincipalId::new(principal)?,
            capability: CapabilityId::new(capability)?,
            issuer_key: issuer_key.to_vec(),
            signature: signature.to_vec(),
        })
    }
}

/// An issuer of cryptographic capability tokens.
///
/// Holds an Ed25519 signing key and can issue tokens to principals.
/// The corresponding public key is distributed to verifiers.
#[derive(Debug)]
pub struct CapabilityIssuer {
    signing_key: SigningKey,
}

impl CapabilityIssuer {
    /// Generate a new issuer with a random key pair.
    pub fn generate() -> Self {
        let mut csprng = OsRng;
        let signing_key = SigningKey::generate(&mut csprng);
        Self { signing_key }
    }

    /// Create an issuer from an existing signing key.
    pub fn from_key(signing_key: SigningKey) -> Self {
        Self { signing_key }
    }

    /// Create an issuer from a 32-byte Ed25519 seed.
    ///
    /// This is the recommended way to persist and restore an issuer
    /// identity across process restarts. The seed is the raw Ed25519
    /// key material — store it securely (e.g. in a 0600 file).
    pub fn from_seed(seed: [u8; 32]) -> Self {
        let signing_key = SigningKey::from_bytes(&seed);
        Self { signing_key }
    }

    /// Return the public key for distribution to verifiers.
    pub fn public_key(&self) -> Vec<u8> {
        self.signing_key.verifying_key().to_bytes().to_vec()
    }

    /// Return the public key as a lowercase hex string.
    ///
    /// Produces a 64-character hex string suitable for display,
    /// configuration files, and operator visibility.
    pub fn public_key_hex(&self) -> String {
        self.signing_key
            .verifying_key()
            .to_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// Issue a capability token to a principal.
    ///
    /// Signs the tuple `(principal_id, capability_id, public_key)` with
    /// the issuer's Ed25519 key.
    pub fn issue(
        &self,
        principal: PrincipalId,
        capability: CapabilityId,
    ) -> Result<CapabilityToken> {
        let key_bytes = self.signing_key.verifying_key().to_bytes();

        // Build message: principal || capability || public_key
        let mut message = Vec::new();
        message.extend_from_slice(principal.as_str().as_bytes());
        message.push(0); // separator
        message.extend_from_slice(capability.as_str().as_bytes());
        message.push(0);
        message.extend_from_slice(&key_bytes);

        let signature = self.signing_key.sign(&message);

        Ok(CapabilityToken {
            principal,
            capability,
            issuer_key: key_bytes.to_vec(),
            signature: signature.to_bytes().to_vec(),
        })
    }

    /// Issue multiple tokens at once.
    pub fn issue_batch(
        &self,
        grants: &[(PrincipalId, CapabilityId)],
    ) -> Result<Vec<CapabilityToken>> {
        grants
            .iter()
            .map(|(p, c)| self.issue(p.clone(), c.clone()))
            .collect()
    }

    /// Issue a grant token carrying multiple capabilities.
    ///
    /// Each entry in `capabilities` is a `(capability_id, partition)` pair.
    /// The partition is signed alongside the ID, enabling geometric
    /// containment checks (write-implies-read, admin-implies-all) at
    /// verification time without access to a capability registry.
    ///
    /// Capabilities are canonically sorted by partition (component-wise)
    /// before signing, so order-independent grants produce the same signature.
    /// Issue a multi-capability grant with default options.
    ///
    /// Defaults (#20.1): a random 16-byte nonce — every issuance is distinct —
    /// and no expiry. Equivalent to
    /// `issue_grant_with_options(.., GrantOptions::default())`.
    ///
    /// # Errors
    /// Returns [`SchubertError::InvalidGrantPartition`] for partitions that increase,
    /// have more than 255 parts, or contain a part greater than 255. Returns
    /// [`SchubertError::CryptoVerificationFailed`] if the capability count or
    /// the byte length of any principal or capability ID exceeds 65,535.
    pub fn issue_grant(
        &self,
        principal: PrincipalId,
        capabilities: &[(CapabilityId, Vec<usize>)],
    ) -> Result<GrantToken> {
        self.issue_grant_with_options(principal, capabilities, GrantOptions::default())
    }

    /// Issue a grant that dies at `expires_at_unix` (Unix seconds).
    ///
    /// The expiry is covered by the signature and checked standalone by
    /// [`GrantVerifier::verify`] / [`GrantVerifier::verify_at`] — no
    /// controller round-trip (ADR-0001). The nonce is random.
    ///
    /// # Errors
    /// Rejects invalid partitions and wire lengths as in [`Self::issue_grant`].
    pub fn issue_grant_with_expiry(
        &self,
        principal: PrincipalId,
        capabilities: &[(CapabilityId, Vec<usize>)],
        expires_at_unix: u64,
    ) -> Result<GrantToken> {
        self.issue_grant_with_options(
            principal,
            capabilities,
            GrantOptions::with_expiry(expires_at_unix),
        )
    }

    /// Issue a grant with explicit [`GrantOptions`] (nonce and/or expiry).
    ///
    /// `GrantOptions::with_nonce` gives deterministic issuance for tests;
    /// the nonce never participates in the canonical capability sort.
    ///
    /// # Errors
    /// Rejects invalid partitions and wire lengths as in [`Self::issue_grant`].
    pub fn issue_grant_with_options(
        &self,
        principal: PrincipalId,
        capabilities: &[(CapabilityId, Vec<usize>)],
        options: GrantOptions,
    ) -> Result<GrantToken> {
        let key_bytes = self.signing_key.verifying_key().to_bytes();

        validate_grant_wire_limits(&principal, capabilities.iter().map(|(id, _)| id))?;
        for (_, partition) in capabilities {
            validate_grant_partition(partition)?;
        }
        let mut entries: Vec<GrantCapability> = capabilities
            .iter()
            .map(|(id, partition)| GrantCapability {
                id: id.clone(),
                partition: partition.clone(),
            })
            .collect();

        // Canonical sort: by component-wise partition comparison, then by ID.
        // The nonce is deliberately NOT part of the sort — issuance
        // distinctness is carried by the signature alone (#20.1).
        entries.sort_by(|a, b| {
            a.partition
                .cmp(&b.partition)
                .then_with(|| a.id.as_str().cmp(b.id.as_str()))
        });

        let message = grant_signing_message(
            principal.as_str(),
            &entries,
            &key_bytes,
            &options.nonce,
            options.expires_at,
        );
        let signature = self.signing_key.sign(&message);

        Ok(GrantToken {
            principal,
            capabilities: entries,
            nonce: options.nonce,
            expires_at: options.expires_at,
            issuer_key: key_bytes.to_vec(),
            signature: signature.to_bytes().to_vec(),
        })
    }
}

/// A verifier of cryptographic capability tokens.
///
/// Holds the issuer's public key and validates token signatures.
/// Can be combined with an [`AccessController`](crate::AccessController)
/// for full geometric access checking.
#[derive(Debug)]
pub struct CapabilityVerifier {
    verifying_key: VerifyingKey,
}

impl CapabilityVerifier {
    /// Create a verifier from the issuer's public key bytes.
    ///
    /// # Errors
    ///
    /// Returns [`SchubertError::InvalidVerifyingKey`] if `public_key` is
    /// not exactly 32 bytes or is not a valid Ed25519 verifying key.
    pub fn new(public_key: Vec<u8>) -> Result<Self> {
        let bytes: [u8; 32] = public_key.as_slice().try_into().map_err(|_| {
            SchubertError::InvalidVerifyingKey(format!(
                "expected 32 bytes, got {}",
                public_key.len()
            ))
        })?;
        let verifying_key = VerifyingKey::from_bytes(&bytes)
            .map_err(|_| SchubertError::InvalidVerifyingKey("invalid Ed25519 public key".into()))?;
        Ok(Self { verifying_key })
    }

    /// Verify a token's signature.
    ///
    /// Returns `Ok(())` if the signature is valid for the claimed
    /// principal and capability under this issuer's public key.
    pub fn verify(&self, token: &CapabilityToken) -> Result<()> {
        // Reconstruct the signed message
        let mut message = Vec::new();
        message.extend_from_slice(token.principal.as_str().as_bytes());
        message.push(0);
        message.extend_from_slice(token.capability.as_str().as_bytes());
        message.push(0);
        message.extend_from_slice(&token.issuer_key);

        // Verify the issuer key matches
        if token.issuer_key != self.verifying_key.to_bytes() {
            return Err(SchubertError::CryptoVerificationFailed(
                "token issuer key does not match verifier key".into(),
            ));
        }

        // Verify signature
        let sig_bytes: [u8; 64] = token.signature.as_slice().try_into().map_err(|_| {
            SchubertError::CryptoVerificationFailed("invalid signature length".into())
        })?;
        let signature = Signature::from_bytes(&sig_bytes);

        self.verifying_key
            .verify_strict(&message, &signature)
            .map_err(|e| SchubertError::CryptoVerificationFailed(format!("bad signature: {e}")))?;

        Ok(())
    }

    /// Verify a token and extract the principal and capability IDs.
    ///
    /// Returns the `(principal_id, capability_id)` if valid.
    pub fn verify_and_extract<'a>(
        &self,
        token: &'a CapabilityToken,
    ) -> Result<(&'a PrincipalId, &'a CapabilityId)> {
        self.verify(token)?;
        Ok((&token.principal, &token.capability))
    }

    /// Verify multiple tokens in parallel.
    #[cfg(feature = "parallel")]
    pub fn verify_batch(&self, tokens: &[CapabilityToken]) -> Vec<Result<()>> {
        use rayon::prelude::*;
        tokens.par_iter().map(|t| self.verify(t)).collect()
    }
}

// ---------------------------------------------------------------------------
// Grant types — multi-capability tokens with geometric containment
// ---------------------------------------------------------------------------

/// A capability entry within a grant token.
///
/// Carries both the capability ID and its Schubert partition.
/// Both fields are cryptographically signed — tampering with either
/// invalidates the token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrantCapability {
    /// The capability identifier.
    pub id: CapabilityId,
    /// The Schubert partition defining this capability's geometric condition.
    pub partition: Vec<usize>,
}

/// Issuance options for a [`GrantToken`] (#20.1).
///
/// Controls the two token-carried lifecycle fields:
/// - `nonce` — 16 random bytes by default, making every issuance distinct
///   (a revoked grant can be cleanly re-issued from the same seed).
/// - `expires_at` — optional Unix-seconds expiry covered by the signature;
///   `None` means the grant does not expire (the pre-0.5.0 behavior).
#[derive(Debug, Clone, Copy)]
pub struct GrantOptions {
    /// Unix-seconds instant after which the grant is dead (`None` = never).
    ///
    /// A grant is dead the instant `now >= expires_at` — the boundary is
    /// inclusive (see [`GrantVerifier::verify_at`]).
    pub expires_at: Option<u64>,
    /// Issuance nonce — included in the signature, not in the capability sort.
    pub nonce: [u8; 16],
}

impl Default for GrantOptions {
    /// No expiry, random nonce.
    fn default() -> Self {
        Self {
            expires_at: None,
            nonce: rand::random(),
        }
    }
}

impl GrantOptions {
    /// A grant expiring at `expires_at_unix` (Unix seconds), random nonce.
    pub fn with_expiry(expires_at_unix: u64) -> Self {
        Self {
            expires_at: Some(expires_at_unix),
            ..Self::default()
        }
    }

    /// A deterministic nonce (tests, reproducible issuance), no expiry.
    pub fn with_nonce(nonce: [u8; 16]) -> Self {
        Self {
            nonce,
            ..Self::default()
        }
    }
}

/// Canonical signing message for a grant (#20.1 layout).
///
/// `principal || 0 || caps(id || 0 || len || parts) || 0 || issuer_key ||
/// nonce(16) || tag(1) || [expiry u64 BE]`
///
/// Shared by issuance and verification so the two constructions can never
/// drift apart.
fn grant_signing_message(
    principal: &str,
    capabilities: &[GrantCapability],
    issuer_key: &[u8],
    nonce: &[u8; 16],
    expires_at: Option<u64>,
) -> Vec<u8> {
    let mut message = Vec::new();
    message.extend_from_slice(principal.as_bytes());
    message.push(0);
    for cap in capabilities {
        message.extend_from_slice(cap.id.as_str().as_bytes());
        message.push(0);
        message.push(cap.partition.len() as u8);
        for &part in &cap.partition {
            message.push(part as u8);
        }
    }
    message.push(0);
    message.extend_from_slice(issuer_key);
    message.extend_from_slice(nonce);
    message.push(u8::from(expires_at.is_some()));
    if let Some(expiry) = expires_at {
        message.extend_from_slice(&expiry.to_be_bytes());
    }
    message
}

/// A multi-capability grant token.
///
/// A grant carries a principal, a set of capabilities (each with its
/// partition), the issuer's public key, and an Ed25519 signature.
/// This supersedes `CapabilityToken` for consumers that need multiple
/// capabilities in a single signed token (Ijima, Dominic).
///
/// Singleton grants (`[cap]`) are operationally equivalent to single-cap
/// `CapabilityToken`s. The partition data enables geometric containment
/// checks (write-implies-read, admin-implies-all) at verification time
/// without access to a capability registry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrantToken {
    /// The principal this grant is issued to.
    pub principal: PrincipalId,
    /// The granted capabilities with their partitions.
    pub capabilities: Vec<GrantCapability>,
    /// Issuance nonce — makes every issuance distinct (#20.1).
    ///
    /// Covered by the signature, deliberately excluded from the canonical
    /// capability sort. Without it, re-issuing the same grant from the same
    /// seed yields a byte-identical bearer, so a revocation entry keyed by
    /// content hash would kill the re-issue along with the original.
    pub nonce: [u8; 16],
    /// Optional expiry (Unix seconds), covered by the signature (#20.1).
    ///
    /// `None` = the grant does not expire (the pre-0.5.0 behavior).
    /// Checked by the verifier standalone — no controller round-trip — which
    /// is what federation satellites need (ADR-0001).
    pub expires_at: Option<u64>,
    /// The issuer's public key (Ed25519, 32 bytes).
    pub issuer_key: Vec<u8>,
    /// Ed25519 signature over the canonical encoding of principal,
    /// capabilities, and issuer key.
    pub signature: Vec<u8>,
}

impl GrantToken {
    fn contains_partition(&self, partition: &[usize]) -> bool {
        self.capabilities
            .iter()
            .any(|cap| partitions_le(partition, &cap.partition))
    }

    /// Serialize a grant token to the binary wire format.
    ///
    /// ```text
    /// u16 BE principal_len | principal utf-8
    /// u16 BE cap_count
    /// for each cap:
    ///   u16 BE cap_id_len | cap_id utf-8
    ///   u8 partition_len | partition bytes
    /// 32 bytes issuer public key
    /// 64 bytes Ed25519 signature
    /// 16 bytes nonce
    /// u8 expiry tag (0 = none, 1 = present)
    /// [8 bytes u64 BE expires_at] (present iff tag = 1)
    /// ```
    ///
    /// The trailing nonce + expiry fields are new in v0.5.0 (#20.1); the
    /// layout change is breaking per ADR-0001 (Ijima, the sole bearer
    /// holder, re-mints on upgrade).
    ///
    /// Assumes validated wire lengths and partitions, as returned by issuance or decoding. After
    /// manually constructing or modifying a grant, verify it before encoding.
    pub fn to_bytes(token: &Self) -> Vec<u8> {
        let mut buf = Vec::new();
        let p = token.principal.as_str().as_bytes();
        buf.extend_from_slice(&(p.len() as u16).to_be_bytes());
        buf.extend_from_slice(p);
        buf.extend_from_slice(&(token.capabilities.len() as u16).to_be_bytes());
        for cap in &token.capabilities {
            let c = cap.id.as_str().as_bytes();
            buf.extend_from_slice(&(c.len() as u16).to_be_bytes());
            buf.extend_from_slice(c);
            buf.push(cap.partition.len() as u8);
            for &part in &cap.partition {
                buf.push(part as u8);
            }
        }
        buf.extend_from_slice(&token.issuer_key);
        buf.extend_from_slice(&token.signature);
        buf.extend_from_slice(&token.nonce);
        buf.push(u8::from(token.expires_at.is_some()));
        if let Some(expiry) = token.expires_at {
            buf.extend_from_slice(&expiry.to_be_bytes());
        }
        buf
    }

    /// Deserialize a grant token from the binary wire format.
    ///
    /// # Errors
    ///
    /// Returns [`SchubertError::InvalidGrantPartition`] for a partition that
    /// is not weakly decreasing; other malformed or truncated data also fails.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let mut pos = 0;
        let plen = read_u16(bytes, &mut pos)?;
        let principal = read_str(bytes, &mut pos, plen)?;
        let cap_count = read_u16(bytes, &mut pos)?;
        let mut capabilities = Vec::with_capacity(cap_count);
        for _ in 0..cap_count {
            let clen = read_u16(bytes, &mut pos)?;
            let cap_id = read_str(bytes, &mut pos, clen)?;
            let plen = read_u8(bytes, &mut pos)?;
            let partition: Vec<usize> = (0..plen)
                .map(|_| read_u8(bytes, &mut pos))
                .collect::<std::result::Result<_, _>>()
                .map_err(|_| {
                    SchubertError::CryptoVerificationFailed(
                        "truncated partition in grant token".into(),
                    )
                })?;
            validate_grant_partition(&partition)?;
            capabilities.push(GrantCapability {
                id: CapabilityId::new(cap_id)?,
                partition,
            });
        }
        let issuer_key = read_bytes(bytes, &mut pos, ISSUER_KEY_LEN)?;
        let signature = read_bytes(bytes, &mut pos, SIG_LEN)?;
        let nonce: [u8; 16] = read_bytes(bytes, &mut pos, 16)?
            .try_into()
            .map_err(|_| SchubertError::CryptoVerificationFailed("bad nonce length".into()))?;
        let tag = read_u8(bytes, &mut pos)?;
        let expires_at = match tag {
            0 => None,
            1 => {
                let mut buf = [0u8; 8];
                buf.copy_from_slice(read_bytes(bytes, &mut pos, 8)?);
                Some(u64::from_be_bytes(buf))
            }
            _ => {
                return Err(SchubertError::CryptoVerificationFailed(
                    "invalid expiry tag in grant token".into(),
                ))
            }
        };
        if pos != bytes.len() {
            return Err(SchubertError::CryptoVerificationFailed(
                "trailing bytes in grant token".into(),
            ));
        }
        Ok(GrantToken {
            principal: PrincipalId::new(principal)?,
            capabilities,
            nonce,
            expires_at,
            issuer_key: issuer_key.to_vec(),
            signature: signature.to_vec(),
        })
    }
}

/// An owned grant whose signature and expiry were checked at verification time.
/// Containment checks do not recheck expiry or consult a revocation list.
///
/// ```compile_fail,E0451
/// use schubert::crypto::{GrantToken, VerifiedGrant};
/// fn forge(token: GrantToken) -> VerifiedGrant { VerifiedGrant { token } }
/// ```
///
/// ```compile_fail,E0308
/// use schubert::crypto::{GrantToken, VerifiedGrant};
/// fn can_read(grant: &VerifiedGrant) -> bool { grant.may(&[1]) }
/// fn unchecked(token: &GrantToken) -> bool { can_read(token) }
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedGrant {
    token: GrantToken,
}

impl VerifiedGrant {
    /// Whether a signed partition contains `cap_partition` component-wise.
    ///
    /// # Examples
    /// ```
    /// use schubert::crypto::{GrantToken, GrantVerifier};
    /// fn can_read(verifier: &GrantVerifier, token: &GrantToken) -> schubert::Result<bool> {
    ///     Ok(verifier.verify(token)?.may(&[1]))
    /// }
    /// ```
    pub fn may(&self, cap_partition: &[usize]) -> bool {
        self.token.contains_partition(cap_partition)
    }
    /// The signed principal.
    pub fn principal(&self) -> &PrincipalId {
        &self.token.principal
    }
    /// The signed capabilities and their partitions.
    pub fn capabilities(&self) -> &[GrantCapability] {
        &self.token.capabilities
    }
    /// The issuance nonce.
    pub fn nonce(&self) -> &[u8; 16] {
        &self.token.nonce
    }
    /// The expiry in Unix seconds, if set.
    pub fn expires_at(&self) -> Option<u64> {
        self.token.expires_at
    }
    /// The issuer's public key bytes.
    pub fn issuer_key(&self) -> &[u8] {
        &self.token.issuer_key
    }
    /// Borrow the immutable snapshot.
    pub fn token(&self) -> &GrantToken {
        &self.token
    }
    /// Consume the proof and return the underlying token.
    pub fn into_token(self) -> GrantToken {
        self.token
    }
}

/// Verifier for multi-capability grant tokens.
///
/// Checks cryptographic signatures and performs geometric containment
/// checks using the signed partition data carried in the grant.
#[derive(Debug)]
pub struct GrantVerifier {
    verifying_key: VerifyingKey,
}

impl GrantVerifier {
    /// Create a verifier from the issuer's public key bytes.
    ///
    /// # Errors
    ///
    /// Returns [`SchubertError::InvalidVerifyingKey`] if `public_key` is
    /// not exactly 32 bytes or is not a valid Ed25519 verifying key.
    pub fn new(public_key: Vec<u8>) -> Result<Self> {
        let bytes: [u8; 32] = public_key.as_slice().try_into().map_err(|_| {
            SchubertError::InvalidVerifyingKey(format!(
                "expected 32 bytes, got {}",
                public_key.len()
            ))
        })?;
        let verifying_key = VerifyingKey::from_bytes(&bytes)
            .map_err(|_| SchubertError::InvalidVerifyingKey("invalid Ed25519 public key".into()))?;
        Ok(Self { verifying_key })
    }

    /// Validate wire lengths and partitions, then check the signature and expiry (ADR-0001).
    ///
    /// Returns an owned [`VerifiedGrant`] on success.
    /// Uses the system wall clock. For deterministic tests or replay, use
    /// [`verify_at`](Self::verify_at). Caller-side revocation composes
    /// afterward as an OR (access = valid signature AND not expired AND not
    /// revoked).
    ///
    /// # Errors
    ///
    /// [`SchubertError::CryptoVerificationFailed`] if wire limits are exceeded or the
    /// signature or issuer key is wrong; [`SchubertError::GrantExpired`] if the grant has expired;
    /// [`SchubertError::InvalidGrantPartition`] for malformed partitions.
    pub fn verify(&self, grant: &GrantToken) -> Result<VerifiedGrant> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| SchubertError::CryptoVerificationFailed(format!("clock error: {e}")))?
            .as_secs();
        self.verify_at(grant, now)
    }

    /// Verify a grant at an explicit Unix time and return an owned [`VerifiedGrant`].
    ///
    /// Verification order: wire lengths, partitions, signature, then expiry (ADR-0001 rule 2). A grant
    /// is expired the instant `now_unix >= expires_at` — **the boundary is
    /// inclusive**. Clock-skew tolerance is the verifier's concern, not the
    /// token's (rule 3): near trust boundaries, callers may widen `now_unix`
    /// or pre/post-pad before calling.
    ///
    /// # Errors
    ///
    /// Same as [`verify`](Self::verify).
    pub fn verify_at(&self, grant: &GrantToken, now_unix: u64) -> Result<VerifiedGrant> {
        validate_grant_wire_limits(
            &grant.principal,
            grant.capabilities.iter().map(|cap| &cap.id),
        )?;
        for cap in &grant.capabilities {
            validate_grant_partition(&cap.partition)?;
        }
        self.verify_signature(grant)?;
        if let Some(expires_at) = grant.expires_at {
            if now_unix >= expires_at {
                return Err(SchubertError::GrantExpired {
                    expires_at,
                    now: now_unix,
                });
            }
        }
        Ok(VerifiedGrant {
            token: grant.clone(),
        })
    }

    /// Check the Ed25519 signature over the canonical grant encoding.
    fn verify_signature(&self, grant: &GrantToken) -> Result<()> {
        // Verify the issuer key matches
        if grant.issuer_key != self.verifying_key.to_bytes() {
            return Err(SchubertError::CryptoVerificationFailed(
                "grant issuer key does not match verifier key".into(),
            ));
        }

        // Reconstruct signing message (shared with issue_grant — cannot drift)
        let message = grant_signing_message(
            grant.principal.as_str(),
            &grant.capabilities,
            &grant.issuer_key,
            &grant.nonce,
            grant.expires_at,
        );

        let sig_bytes: [u8; 64] = grant.signature.as_slice().try_into().map_err(|_| {
            SchubertError::CryptoVerificationFailed("invalid grant signature length".into())
        })?;
        let signature = Signature::from_bytes(&sig_bytes);

        self.verifying_key
            .verify_strict(&message, &signature)
            .map_err(|e| {
                SchubertError::CryptoVerificationFailed(format!("bad grant signature: {e}"))
            })?;

        Ok(())
    }

    /// Check geometric containment: does the grant imply the given capability?
    ///
    /// Returns `true` iff any granted partition `λ` satisfies
    /// `cap_partition ≤ λ` component-wise. This is geometric containment
    /// via the Schubert variety partition lattice — not set membership.
    ///
    /// # Properties
    ///
    /// - **Write implies read:** If `[2]` is granted, `[1]` is implied
    ///   (because `[1] ≤ [2]` component-wise).
    /// - **Admin implies all:** If `[4,4,4,4]` is granted on Gr(4,8), every
    ///   partition is implied (because all partitions are ≤ the max).
    ///
    /// This method does not verify the token. Prefer [`VerifiedGrant::may`].
    #[deprecated(
        since = "0.6.0",
        note = "verify the grant first and call VerifiedGrant::may instead"
    )]
    pub fn may(&self, grant: &GrantToken, cap_partition: &[usize]) -> bool {
        grant.contains_partition(cap_partition)
    }
}

// ---------------------------------------------------------------------------
// Policy → issuance linkage — #20.3
// ---------------------------------------------------------------------------

#[cfg(all(feature = "crypto", feature = "policy"))]
mod policy_issuance {
    use super::{
        CapabilityId, CapabilityIssuer, GrantCapability, GrantOptions, GrantToken, PrincipalId,
    };
    use crate::error::{Result, SchubertError};
    use std::collections::HashMap;

    /// Policy-derived constraints on grant issuance (#20.3).
    ///
    /// Answers *what grants may be issued*, derived from a validated
    /// [`PolicyConfig`](crate::policy::PolicyConfig): a principal may be issued
    /// exactly the `(id, partition)` pairs their policy entry entitles — **both**
    /// the capability id and its Schubert partition must match, so a caller
    /// cannot smuggle a stronger geometry under an allowed id. This closes the
    /// seam between the policy layer (`from_policy_toml` → `AccessController`)
    /// and the crypto layer (`CapabilityIssuer` → `GrantToken`): consumers like
    /// Ijima can own policy while principals carry proof-carrying grants.
    ///
    /// # Example
    ///
    /// ```
    /// # use schubert::crypto::{issue_grant_under_policy, CapabilityIssuer, GrantOptions, GrantPolicy};
    /// # use schubert::{CapabilityId, PrincipalId};
    /// # use schubert::policy::PolicyConfig;
    /// let policy_toml = r#"
    /// [grassmannian]
    /// k = 2
    /// n = 4
    ///
    /// [capabilities.read]
    /// partition = [1]
    /// kind = "ReadLike"
    /// label = "Read"
    ///
    /// [principals.alice]
    /// grants = ["read"]
    /// "#;
    /// let policy = GrantPolicy::from_policy(&PolicyConfig::from_toml(policy_toml).unwrap()).unwrap();
    /// let issuer = CapabilityIssuer::from_seed([7u8; 32]);
    ///
    /// // Entitled issuance succeeds and verifies; anything else is denied.
    /// let grant = issue_grant_under_policy(
    ///     &issuer, &policy, PrincipalId::new("alice").expect("valid id"),
    ///     &[(CapabilityId::new("read").expect("valid id"), vec![1])],
    ///     GrantOptions::default(),
    /// ).unwrap();
    /// # let _ = grant;
    /// ```
    #[derive(Debug, Clone)]
    pub struct GrantPolicy {
        entitled: HashMap<PrincipalId, Vec<GrantCapability>>,
    }

    impl GrantPolicy {
        /// Derive issuance constraints from a validated policy.
        ///
        /// # Errors
        ///
        /// Propagates the policy's own validation errors (bad partitions,
        /// unknown capability references, invalid Grassmannian).
        pub fn from_policy(policy: &crate::policy::PolicyConfig) -> Result<Self> {
            policy.validate()?;
            let mut entitled: HashMap<PrincipalId, Vec<GrantCapability>> = HashMap::new();
            for (name, principal) in &policy.principals {
                let mut caps = Vec::new();
                for id in &principal.grants {
                    if let Some(c) = policy.capabilities.get(id) {
                        caps.push(GrantCapability {
                            id: CapabilityId::new(id.clone())?,
                            partition: c.partition.clone(),
                        });
                    }
                }
                entitled.insert(PrincipalId::new(name.clone())?, caps);
            }
            Ok(Self { entitled })
        }

        /// Check an issuance request against the policy.
        ///
        /// `Ok(())` iff every requested `(id, partition)` pair is exactly what
        /// the policy entitles this principal. Fails closed: unknown principals
        /// and partition mismatches are both denials.
        ///
        /// # Errors
        ///
        /// [`SchubertError::GrantDeniedByPolicy`] naming the first offending
        /// capability.
        pub fn may_issue(
            &self,
            principal: &PrincipalId,
            capabilities: &[(CapabilityId, Vec<usize>)],
        ) -> Result<()> {
            let entitled =
                self.entitled
                    .get(principal)
                    .ok_or_else(|| SchubertError::GrantDeniedByPolicy {
                        principal: principal.to_string(),
                        capability: capabilities
                            .first()
                            .map(|(id, _)| id.to_string())
                            .unwrap_or_default(),
                    })?;

            for (id, partition) in capabilities {
                let ok = entitled
                    .iter()
                    .any(|e| &e.id == id && e.partition == *partition);
                if !ok {
                    return Err(SchubertError::GrantDeniedByPolicy {
                        principal: principal.to_string(),
                        capability: id.to_string(),
                    });
                }
            }
            Ok(())
        }

        /// The exact grant pairs this policy entitles the principal to
        /// (borrowed; empty slice for principals absent from the policy).
        pub fn grants_for(&self, principal: &PrincipalId) -> &[GrantCapability] {
            self.entitled
                .get(principal)
                .map(|v| v.as_slice())
                .unwrap_or(&[])
        }
    }

    /// Issue a grant constrained by policy (#20.3): check first, then sign.
    ///
    /// Composes [`GrantPolicy::may_issue`] with
    /// [`CapabilityIssuer::issue_grant_with_options`] — the single seam both
    /// the controller path and raw issuance share. On success the grant is
    /// policy-entitled, signed, and carries the given options (nonce/expiry,
    /// ADR-0001).
    ///
    /// # Errors
    ///
    /// [`SchubertError::GrantDeniedByPolicy`] if the request exceeds the
    /// entitlement; otherwise the issuer's own errors.
    pub fn issue_grant_under_policy(
        issuer: &CapabilityIssuer,
        policy: &GrantPolicy,
        principal: PrincipalId,
        capabilities: &[(CapabilityId, Vec<usize>)],
        options: GrantOptions,
    ) -> Result<GrantToken> {
        policy.may_issue(&principal, capabilities)?;
        issuer.issue_grant_with_options(principal, capabilities, options)
    }
}

#[cfg(all(feature = "crypto", feature = "policy"))]
pub use policy_issuance::{issue_grant_under_policy, GrantPolicy};

// ---------- grant validation and partition helpers ----------

fn validate_grant_wire_limits<'a>(
    principal: &PrincipalId,
    mut ids: impl ExactSizeIterator<Item = &'a CapabilityId>,
) -> Result<()> {
    let max = usize::from(u16::MAX);
    let field = if principal.as_str().len() > max {
        "principal byte length"
    } else if ids.len() > max {
        "capability count"
    } else if ids.any(|id| id.as_str().len() > max) {
        "capability ID byte length"
    } else {
        return Ok(());
    };
    Err(SchubertError::CryptoVerificationFailed(format!(
        "grant {field} exceeds wire limit of {max}"
    )))
}

fn validate_grant_partition(partition: &[usize]) -> Result<()> {
    let reason = if partition.len() > u8::MAX as usize {
        "more than 255 parts"
    } else if partition.iter().any(|&part| part > u8::MAX as usize) {
        "part exceeds 255"
    } else if !partition.windows(2).all(|w| w[0] >= w[1]) {
        "parts are not weakly decreasing"
    } else {
        return Ok(());
    };
    Err(SchubertError::InvalidGrantPartition {
        partition: partition.to_vec(),
        reason: reason.into(),
    })
}

/// Returns `true` if `a ≤ b` component-wise, padding shorter sequences with zeros.
fn partitions_le(a: &[usize], b: &[usize]) -> bool {
    let max_len = a.len().max(b.len());
    for i in 0..max_len {
        let av = a.get(i).copied().unwrap_or(0);
        let bv = b.get(i).copied().unwrap_or(0);
        if av > bv {
            return false;
        }
    }
    true
}

// ---------------------------------------------------------------------------
// Key persistence — #16.5
// ---------------------------------------------------------------------------

/// File-based Ed25519 seed persistence.
///
/// Provides load-or-create semantics for an issuer key seed.
/// The seed is stored as a raw 32-byte file with platform-appropriate
/// permissions (mode `0600` on Unix).
///
/// # Example
///
/// ```
/// # use std::path::Path;
/// # use schubert::crypto::KeyStore;
/// # let dir = std::env::temp_dir().join(format!("schubert-keystore-test-{}", std::process::id()));
/// # std::fs::create_dir_all(&dir).unwrap();
/// let path = dir.join("issuer.key");
///
/// // First call creates the file with a random seed.
/// let seed = KeyStore::load_or_create(&path).unwrap();
///
/// // Second call reads the same seed back.
/// let same_seed = KeyStore::load_or_create(&path).unwrap();
/// assert_eq!(seed, same_seed);
///
/// // Direct load also works.
/// let loaded = KeyStore::load(&path).unwrap();
/// assert_eq!(seed, loaded);
/// ```
pub struct KeyStore;

impl KeyStore {
    /// Load an existing 32-byte key seed from `path`, or create it with a
    /// fresh random value if the file does not exist.
    ///
    /// On Unix, creates the file with mode `0600` (owner read/write only).
    /// Creates parent directories as needed.
    ///
    /// # Errors
    ///
    /// Returns an I/O error if the file cannot be read or written.
    /// Returns a verification error if an existing file is not exactly 32 bytes.
    pub fn load_or_create(path: &std::path::Path) -> Result<[u8; 32]> {
        match std::fs::read(path) {
            Ok(bytes) => Self::seed_from_bytes(&bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let seed = Self::generate_seed();
                Self::write_seed(path, &seed)?;
                Ok(seed)
            }
            Err(e) => Err(SchubertError::Io(e)),
        }
    }

    /// Load an existing key seed. Fails if the file is absent or malformed.
    ///
    /// # Errors
    ///
    /// Returns an I/O error if the file cannot be read.
    /// Returns a verification error if the file is not exactly 32 bytes.
    pub fn load(path: &std::path::Path) -> Result<[u8; 32]> {
        let bytes = std::fs::read(path)?;
        Self::seed_from_bytes(&bytes)
    }

    /// Generate a fresh random 32-byte seed using the OS CSPRNG.
    pub fn generate_seed() -> [u8; 32] {
        use rand::RngCore;
        let mut seed = [0u8; 32];
        OsRng.fill_bytes(&mut seed);
        seed
    }

    fn seed_from_bytes(bytes: &[u8]) -> Result<[u8; 32]> {
        bytes.try_into().map_err(|_| {
            SchubertError::CryptoVerificationFailed("key file must be exactly 32 bytes".into())
        })
    }

    fn write_seed(path: &std::path::Path, seed: &[u8; 32]) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        Self::write_secret_file(path, seed)?;
        #[cfg(unix)]
        Self::set_owner_only(path)?;
        Ok(())
    }

    #[cfg(unix)]
    fn set_owner_only(path: &std::path::Path) -> Result<()> {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        Ok(())
    }

    #[cfg(unix)]
    fn write_secret_file(path: &std::path::Path, seed: &[u8; 32]) -> Result<()> {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)?;
        f.write_all(seed)?;
        Ok(())
    }

    #[cfg(not(unix))]
    fn write_secret_file(path: &std::path::Path, seed: &[u8; 32]) -> Result<()> {
        std::fs::write(path, seed)?;
        Ok(())
    }
}

// ---------- wire format helpers ----------

fn read_u16(buf: &[u8], pos: &mut usize) -> Result<usize> {
    if *pos + 2 > buf.len() {
        return Err(SchubertError::CryptoVerificationFailed(
            "truncated token: expected u16".into(),
        ));
    }
    let v = u16::from_be_bytes([buf[*pos], buf[*pos + 1]]) as usize;
    *pos += 2;
    Ok(v)
}

fn read_u8(buf: &[u8], pos: &mut usize) -> Result<usize> {
    if *pos >= buf.len() {
        return Err(SchubertError::CryptoVerificationFailed(
            "truncated token: expected u8".into(),
        ));
    }
    let v = buf[*pos] as usize;
    *pos += 1;
    Ok(v)
}

fn read_str(buf: &[u8], pos: &mut usize, len: usize) -> Result<String> {
    let bytes = read_bytes(buf, pos, len)?;
    String::from_utf8(bytes.to_vec())
        .map_err(|e| SchubertError::CryptoVerificationFailed(format!("non-utf8 token field: {e}")))
}

fn read_bytes<'a>(buf: &'a [u8], pos: &mut usize, len: usize) -> Result<&'a [u8]> {
    if *pos + len > buf.len() {
        return Err(SchubertError::CryptoVerificationFailed(
            "truncated token field".into(),
        ));
    }
    let slice = &buf[*pos..*pos + len];
    *pos += len;
    Ok(slice)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issue_and_verify() {
        let issuer = CapabilityIssuer::generate();
        let token = issuer
            .issue(
                PrincipalId::new("alice").expect("valid id"),
                CapabilityId::new("read:data").expect("valid id"),
            )
            .unwrap();

        let verifier = CapabilityVerifier::new(issuer.public_key()).expect("valid key");
        verifier.verify(&token).unwrap();
    }

    #[test]
    fn verify_wrong_key_fails() {
        let issuer1 = CapabilityIssuer::generate();
        let issuer2 = CapabilityIssuer::generate();
        let token = issuer1
            .issue(
                PrincipalId::new("alice").expect("valid id"),
                CapabilityId::new("read:data").expect("valid id"),
            )
            .unwrap();

        let wrong_verifier = CapabilityVerifier::new(issuer2.public_key()).expect("valid key");
        assert!(wrong_verifier.verify(&token).is_err());
    }

    #[test]
    fn tampered_token_fails() {
        let issuer = CapabilityIssuer::generate();
        let mut token = issuer
            .issue(
                PrincipalId::new("alice").expect("valid id"),
                CapabilityId::new("read:data").expect("valid id"),
            )
            .unwrap();

        // Tamper with capability
        token.capability = CapabilityId::new("write:data").expect("valid id");

        let verifier = CapabilityVerifier::new(issuer.public_key()).expect("valid key");
        assert!(verifier.verify(&token).is_err());
    }

    #[test]
    fn tampered_principal_fails() {
        let issuer = CapabilityIssuer::generate();
        let mut token = issuer
            .issue(
                PrincipalId::new("alice").expect("valid id"),
                CapabilityId::new("read:data").expect("valid id"),
            )
            .unwrap();

        token.principal = PrincipalId::new("bob").expect("valid id");

        let verifier = CapabilityVerifier::new(issuer.public_key()).expect("valid key");
        assert!(verifier.verify(&token).is_err());
    }

    #[test]
    fn verify_and_extract() {
        let issuer = CapabilityIssuer::generate();
        let token = issuer
            .issue(
                PrincipalId::new("alice").expect("valid id"),
                CapabilityId::new("read:data").expect("valid id"),
            )
            .unwrap();

        let verifier = CapabilityVerifier::new(issuer.public_key()).expect("valid key");
        let (pid, cid) = verifier.verify_and_extract(&token).unwrap();
        assert_eq!(pid.as_str(), "alice");
        assert_eq!(cid.as_str(), "read:data");
    }

    #[test]
    fn issue_batch() {
        let issuer = CapabilityIssuer::generate();
        let tokens = issuer
            .issue_batch(&[
                (
                    PrincipalId::new("alice").expect("valid id"),
                    CapabilityId::new("read:data").expect("valid id"),
                ),
                (
                    PrincipalId::new("bob").expect("valid id"),
                    CapabilityId::new("write:data").expect("valid id"),
                ),
            ])
            .unwrap();

        assert_eq!(tokens.len(), 2);

        let verifier = CapabilityVerifier::new(issuer.public_key()).expect("valid key");
        for token in &tokens {
            verifier.verify(token).unwrap();
        }
    }

    // --- #16.1: to_bytes / from_bytes ---

    #[test]
    fn token_to_bytes_roundtrips() {
        let issuer = CapabilityIssuer::generate();
        let token = issuer
            .issue(
                PrincipalId::new("alice").expect("valid id"),
                CapabilityId::new("read:data").expect("valid id"),
            )
            .unwrap();

        let bytes = CapabilityToken::to_bytes(&token);
        let decoded = CapabilityToken::from_bytes(&bytes).unwrap();

        assert_eq!(decoded.principal.as_str(), "alice");
        assert_eq!(decoded.capability.as_str(), "read:data");
        assert_eq!(decoded.issuer_key, token.issuer_key);
        assert_eq!(decoded.signature, token.signature);
    }

    #[test]
    fn token_from_bytes_rejects_empty() {
        assert!(CapabilityToken::from_bytes(&[]).is_err());
    }

    #[test]
    fn token_from_bytes_rejects_truncated() {
        let issuer = CapabilityIssuer::generate();
        let token = issuer
            .issue(
                PrincipalId::new("alice").expect("valid id"),
                CapabilityId::new("read:data").expect("valid id"),
            )
            .unwrap();
        let bytes = CapabilityToken::to_bytes(&token);
        // Truncate last byte
        assert!(CapabilityToken::from_bytes(&bytes[..bytes.len() - 1]).is_err());
    }

    // --- #16.2: from_seed + public_key_hex ---

    #[test]
    fn issuer_from_seed_is_deterministic() {
        let seed = [42u8; 32];
        let issuer1 = CapabilityIssuer::from_seed(seed);
        let issuer2 = CapabilityIssuer::from_seed(seed);
        assert_eq!(issuer1.public_key(), issuer2.public_key());
    }

    #[test]
    fn issuer_from_seed_produces_usable_keys() {
        let seed = [7u8; 32];
        let issuer = CapabilityIssuer::from_seed(seed);
        let token = issuer
            .issue(
                PrincipalId::new("alice").expect("valid id"),
                CapabilityId::new("read:data").expect("valid id"),
            )
            .unwrap();

        let verifier = CapabilityVerifier::new(issuer.public_key()).expect("valid key");
        verifier.verify(&token).unwrap();
    }

    #[test]
    fn public_key_hex_is_64_lowercase_chars() {
        let seed = [1u8; 32];
        let issuer = CapabilityIssuer::from_seed(seed);
        let hex = issuer.public_key_hex();
        assert_eq!(hex.len(), 64);
        assert!(hex
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
    }

    #[test]
    fn public_key_hex_matches_raw() {
        let issuer = CapabilityIssuer::generate();
        let hex = issuer.public_key_hex();
        let raw = issuer.public_key();
        let expected: String = raw.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, expected);
    }

    // --- #16.4: Multi-capability grant tokens ---

    fn grant_cap(id: &str, partition: Vec<usize>) -> (CapabilityId, Vec<usize>) {
        (CapabilityId::new(id).expect("valid id"), partition)
    }

    #[test]
    fn grant_partition_issuance_boundaries() {
        let issuer = CapabilityIssuer::generate();
        let principal = PrincipalId::new("alice").unwrap();
        for partition in [
            vec![300],
            vec![256],
            vec![1; 256],
            vec![1, 2],
            vec![2, 1, 2],
        ] {
            let caps = [
                grant_cap("valid", vec![]),
                grant_cap("bad", partition.clone()),
            ];
            for result in [
                issuer.issue_grant(principal.clone(), &caps),
                issuer.issue_grant_with_expiry(principal.clone(), &caps, 10),
                issuer.issue_grant_with_options(principal.clone(), &caps, GrantOptions::default()),
            ] {
                assert!(
                    matches!(result, Err(SchubertError::InvalidGrantPartition { partition: rejected, .. }) if rejected == partition)
                );
            }
        }
        let verifier = GrantVerifier::new(issuer.public_key()).unwrap();
        for partition in [
            vec![255],
            vec![1; 255],
            vec![],
            vec![2, 1],
            vec![2, 2],
            vec![2, 0],
        ] {
            let grant = issuer
                .issue_grant(principal.clone(), &[grant_cap("cap", partition.clone())])
                .unwrap();
            let bytes = GrantToken::to_bytes(&grant);
            let decoded = GrantToken::from_bytes(&bytes).unwrap();
            assert_eq!(GrantToken::to_bytes(&decoded), bytes);
            for token in [&grant, &decoded] {
                let verified = verifier.verify(token).unwrap();
                assert_eq!(verified.capabilities()[0].partition, partition);
                assert!(verified.may(&partition));
                assert!(!verified.may(&[256]));
            }
        }
    }

    #[test]
    fn grant_wire_length_boundaries() {
        let issuer = CapabilityIssuer::generate();
        let verifier = GrantVerifier::new(issuer.public_key()).unwrap();
        let max = usize::from(u16::MAX);
        let mut id = "é".repeat(max / 2);
        id.push('a');
        assert_eq!(id.len(), max);
        let grant = issuer
            .issue_grant(PrincipalId::new(&id).unwrap(), &[grant_cap(&id, vec![])])
            .unwrap();
        verifier.verify(&grant).unwrap();
        let decoded = GrantToken::from_bytes(&GrantToken::to_bytes(&grant)).unwrap();
        verifier.verify(&decoded).unwrap();
        assert_eq!(decoded.principal.as_str(), id);
        assert_eq!(decoded.capabilities[0].id.as_str(), id);

        let long = format!("{id}a");
        assert_eq!(long.len(), max + 1);
        assert!(long.chars().count() <= max);
        let small = PrincipalId::new("a").unwrap();
        for (principal, caps) in [
            (PrincipalId::new(&long).unwrap(), vec![]),
            (small.clone(), vec![grant_cap(&long, vec![])]),
            (small, vec![grant_cap("c", vec![]); max + 1]),
        ] {
            assert!(
                matches!(issuer.issue_grant(principal.clone(), &caps), Err(SchubertError::CryptoVerificationFailed(message)) if message.contains("wire limit"))
            );
            let invalid = GrantToken {
                principal,
                capabilities: caps
                    .into_iter()
                    .map(|(id, partition)| GrantCapability { id, partition })
                    .collect(),
                ..grant.clone()
            };
            assert!(
                matches!(verifier.verify(&invalid), Err(SchubertError::CryptoVerificationFailed(message)) if message.contains("wire limit"))
            );
        }
    }

    #[test]
    fn grant_round_trips_maximum_capability_count() {
        let issuer = CapabilityIssuer::generate();
        let verifier = GrantVerifier::new(issuer.public_key()).unwrap();
        let caps = vec![grant_cap("c", vec![]); usize::from(u16::MAX)];
        let grant = issuer
            .issue_grant(PrincipalId::new("a").unwrap(), &caps)
            .unwrap();
        verifier.verify(&grant).unwrap();
        let decoded = GrantToken::from_bytes(&GrantToken::to_bytes(&grant)).unwrap();
        assert_eq!(decoded.capabilities.len(), 65_535);
    }

    #[test]
    fn grant_partition_validation_covers_both_positions() {
        let issuer = CapabilityIssuer::generate();
        let principal = PrincipalId::new("a").unwrap();
        assert!(matches!(
            issuer.issue_grant(
                principal.clone(),
                &[grant_cap("a", vec![300]), grant_cap("b", vec![1])]
            ),
            Err(SchubertError::InvalidGrantPartition { .. })
        ));
        let mut grant = issuer
            .issue_grant(
                principal,
                &[grant_cap("a", vec![1]), grant_cap("b", vec![2, 1])],
            )
            .unwrap();
        let verifier = GrantVerifier::new(issuer.public_key()).unwrap();
        grant.capabilities[1].partition = vec![300];
        assert!(matches!(
            verifier.verify(&grant),
            Err(SchubertError::InvalidGrantPartition { .. })
        ));
        grant.capabilities[1].partition = vec![1, 2];
        grant.signature[0] ^= 1;
        assert!(matches!(
            verifier.verify(&grant),
            Err(SchubertError::InvalidGrantPartition { .. })
        ));
        assert!(matches!(
            GrantToken::from_bytes(&GrantToken::to_bytes(&grant)),
            Err(SchubertError::InvalidGrantPartition { .. })
        ));
    }

    #[test]
    fn grant_verification_rejects_out_of_range_part() {
        let issuer = CapabilityIssuer::generate();
        let mut grant = issuer
            .issue_grant(PrincipalId::new("a").unwrap(), &[grant_cap("c", vec![44])])
            .unwrap();
        grant.capabilities[0].partition = vec![300];
        let verifier = GrantVerifier::new(issuer.public_key()).unwrap();
        assert!(matches!(
            verifier.verify(&grant),
            Err(SchubertError::InvalidGrantPartition { .. })
        ));
    }

    #[test]
    fn grant_decode_rejects_increasing_partition() {
        let issuer = CapabilityIssuer::generate();
        let grant = issuer
            .issue_grant(
                PrincipalId::new("a").unwrap(),
                &[grant_cap("c", vec![2, 1])],
            )
            .unwrap();
        let mut bytes = GrantToken::to_bytes(&grant);
        // Principal (3), capability count (2), ID (3), then partition length (1).
        bytes[9..11].reverse();
        assert!(
            matches!(GrantToken::from_bytes(&bytes), Err(SchubertError::InvalidGrantPartition { partition, .. }) if partition == [1, 2])
        );
    }

    #[test]
    fn issue_grant_and_verify() {
        let issuer = CapabilityIssuer::generate();
        let grant = issuer
            .issue_grant(
                PrincipalId::new("alice").expect("valid id"),
                &[
                    grant_cap("memory:read", vec![1]),
                    grant_cap("memory:write", vec![2]),
                ],
            )
            .unwrap();

        let verifier = GrantVerifier::new(issuer.public_key()).expect("valid key");
        verifier.verify(&grant).unwrap();
    }

    #[test]
    fn verified_grant_owns_verified_claims() {
        let issuer = CapabilityIssuer::generate();
        let mut token = issuer
            .issue_grant(
                PrincipalId::new("alice").unwrap(),
                &[grant_cap("write", vec![2])],
            )
            .unwrap();
        let original = token.clone();
        let verifier = GrantVerifier::new(issuer.public_key()).unwrap();
        let verified: VerifiedGrant = verifier.verify(&token).unwrap();
        assert_eq!(verifier.verify_at(&token, 0).unwrap(), verified);
        token.capabilities.clear();
        assert!(verified.may(&[1]));
        assert_eq!(verified.principal(), &original.principal);
        assert_eq!(verified.capabilities(), original.capabilities.as_slice());
        assert_eq!(verified.nonce(), &original.nonce);
        assert_eq!(verified.expires_at(), original.expires_at);
        assert_eq!(verified.issuer_key(), original.issuer_key.as_slice());
        assert_eq!(verified.token(), &original);
        assert_eq!(verified.into_token(), original);
    }

    #[test]
    #[allow(deprecated)]
    fn deprecated_may_agrees_with_verified_may() {
        let issuer = CapabilityIssuer::generate();
        let token = issuer
            .issue_grant(
                PrincipalId::new("alice").unwrap(),
                &[grant_cap("read", vec![1])],
            )
            .unwrap();
        let verifier = GrantVerifier::new(issuer.public_key()).unwrap();
        let verified = verifier.verify(&token).unwrap();
        for partition in [[1], [2]] {
            assert_eq!(verifier.may(&token, &partition), verified.may(&partition));
        }
    }

    #[test]
    fn grant_may_single_cap() {
        let issuer = CapabilityIssuer::generate();
        let grant = issuer
            .issue_grant(
                PrincipalId::new("alice").expect("valid id"),
                &[grant_cap("memory:read", vec![1])],
            )
            .unwrap();

        let verifier = GrantVerifier::new(issuer.public_key()).expect("valid key");
        let verified = verifier.verify(&grant).unwrap();
        assert!(verified.may(&[1]));
        assert!(!verified.may(&[2]));
    }

    #[test]
    fn grant_may_write_implies_read() {
        // Geometric containment: σ₂ ≥ σ₁ component-wise, so write implies read.
        let issuer = CapabilityIssuer::generate();
        let grant = issuer
            .issue_grant(
                PrincipalId::new("alice").expect("valid id"),
                &[grant_cap("memory:write", vec![2])],
            )
            .unwrap();

        let verifier = GrantVerifier::new(issuer.public_key()).expect("valid key");
        let verified = verifier.verify_at(&grant, 0).unwrap();
        assert!(verified.may(&[1])); // read implied by write
        assert!(verified.may(&[2])); // write explicitly granted
        assert!(!verified.may(&[2, 1])); // manage not granted
    }

    #[test]
    fn grant_may_admin_implies_all() {
        // σ₄₄₄₄ is the maximum partition — everything ≤ it component-wise.
        let issuer = CapabilityIssuer::generate();
        let grant = issuer
            .issue_grant(
                PrincipalId::new("alice").expect("valid id"),
                &[grant_cap("admin", vec![4, 4, 4, 4])],
            )
            .unwrap();

        let verifier = GrantVerifier::new(issuer.public_key()).expect("valid key");
        let verified = verifier.verify(&grant).unwrap();
        assert!(verified.may(&[1]));
        assert!(verified.may(&[2]));
        assert!(verified.may(&[3, 1]));
        assert!(verified.may(&[4, 4, 4, 4]));
    }

    #[test]
    fn grant_roundtrip_bytes() {
        let issuer = CapabilityIssuer::generate();
        let grant = issuer
            .issue_grant(
                PrincipalId::new("alice").expect("valid id"),
                &[
                    grant_cap("memory:read", vec![1]),
                    grant_cap("memory:write", vec![2]),
                ],
            )
            .unwrap();

        let bytes = GrantToken::to_bytes(&grant);
        let decoded = GrantToken::from_bytes(&bytes).unwrap();

        assert_eq!(decoded.principal.as_str(), "alice");
        assert_eq!(decoded.capabilities.len(), 2);
    }

    #[test]
    fn grant_tampered_caps_fails_verify() {
        let issuer = CapabilityIssuer::generate();
        let mut grant = issuer
            .issue_grant(
                PrincipalId::new("alice").expect("valid id"),
                &[grant_cap("memory:read", vec![1])],
            )
            .unwrap();

        grant.capabilities.push(GrantCapability {
            id: CapabilityId::new("memory:write").expect("valid id"),
            partition: vec![2],
        });

        let verifier = GrantVerifier::new(issuer.public_key()).expect("valid key");
        assert!(verifier.verify(&grant).is_err());
    }

    #[test]
    fn grant_singleton_is_backward_compatible() {
        let seed = [99u8; 32];
        let issuer = CapabilityIssuer::from_seed(seed);

        let single = issuer
            .issue(
                PrincipalId::new("alice").expect("valid id"),
                CapabilityId::new("read:data").expect("valid id"),
            )
            .unwrap();
        let grant = issuer
            .issue_grant(
                PrincipalId::new("alice").expect("valid id"),
                &[grant_cap("read:data", vec![1])],
            )
            .unwrap();

        // Both verify cryptographically
        let verifier = CapabilityVerifier::new(issuer.public_key()).expect("valid key");
        verifier.verify(&single).unwrap();
        let gv = GrantVerifier::new(issuer.public_key()).expect("valid key");
        let verified = gv.verify(&grant).unwrap();
        assert!(verified.may(&[1]));
    }

    #[test]
    fn grant_issue_batch_still_works() {
        let issuer = CapabilityIssuer::generate();
        let tokens = issuer
            .issue_batch(&[
                (
                    PrincipalId::new("alice").expect("valid id"),
                    CapabilityId::new("read:data").expect("valid id"),
                ),
                (
                    PrincipalId::new("bob").expect("valid id"),
                    CapabilityId::new("write:data").expect("valid id"),
                ),
            ])
            .unwrap();
        assert_eq!(tokens.len(), 2);
    }

    // --- #20.1: expiry & nonce -------------------------------------------------

    #[test]
    fn grant_expiry_future_verifies() {
        let issuer = CapabilityIssuer::from_seed([7u8; 32]);
        let grant = issuer
            .issue_grant_with_expiry(
                PrincipalId::new("alice").expect("valid id"),
                &[grant_cap("read", vec![1])],
                2_000_000,
            )
            .unwrap();
        let verifier = GrantVerifier::new(issuer.public_key()).expect("valid key");
        assert!(verifier.verify_at(&grant, 1_000_000).is_ok());
    }

    #[test]
    fn grant_expiry_past_rejected() {
        let issuer = CapabilityIssuer::from_seed([7u8; 32]);
        let grant = issuer
            .issue_grant_with_expiry(
                PrincipalId::new("alice").expect("valid id"),
                &[grant_cap("read", vec![1])],
                1_000_000,
            )
            .unwrap();
        let verifier = GrantVerifier::new(issuer.public_key()).expect("valid key");
        let err = verifier.verify_at(&grant, 2_000_000).unwrap_err();
        assert!(matches!(
            err,
            SchubertError::GrantExpired {
                expires_at: 1_000_000,
                now: 2_000_000
            }
        ));
    }

    #[test]
    fn grant_expiry_boundary_is_inclusive() {
        let issuer = CapabilityIssuer::from_seed([7u8; 32]);
        let grant = issuer
            .issue_grant_with_expiry(
                PrincipalId::new("alice").expect("valid id"),
                &[grant_cap("read", vec![1])],
                1_000_000,
            )
            .unwrap();
        let verifier = GrantVerifier::new(issuer.public_key()).expect("valid key");
        // Alive one second before the boundary, dead *at* it.
        assert!(verifier.verify_at(&grant, 999_999).is_ok());
        assert!(verifier.verify_at(&grant, 1_000_000).is_err());
    }

    #[test]
    fn grant_without_expiry_never_expires() {
        let issuer = CapabilityIssuer::from_seed([7u8; 32]);
        let grant = issuer
            .issue_grant(
                PrincipalId::new("alice").expect("valid id"),
                &[grant_cap("read", vec![1])],
            )
            .unwrap();
        let verifier = GrantVerifier::new(issuer.public_key()).expect("valid key");
        assert!(verifier.verify_at(&grant, u64::MAX).is_ok());
    }

    #[test]
    fn verify_wall_clock_checks_expiry() {
        let issuer = CapabilityIssuer::from_seed([7u8; 32]);
        let verifier = GrantVerifier::new(issuer.public_key()).expect("valid key");

        let dead = issuer
            .issue_grant_with_expiry(
                PrincipalId::new("alice").expect("valid id"),
                &[grant_cap("read", vec![1])],
                1,
            )
            .unwrap();
        assert!(matches!(
            verifier.verify(&dead),
            Err(SchubertError::GrantExpired { .. })
        ));

        let alive = issuer
            .issue_grant_with_expiry(
                PrincipalId::new("alice").expect("valid id"),
                &[grant_cap("read", vec![1])],
                u64::MAX,
            )
            .unwrap();
        assert!(verifier.verify(&alive).is_ok());
    }

    #[test]
    fn grant_nonce_makes_issues_distinct() {
        let issuer = CapabilityIssuer::from_seed([7u8; 32]);
        let a = issuer
            .issue_grant(
                PrincipalId::new("alice").expect("valid id"),
                &[grant_cap("read", vec![1])],
            )
            .unwrap();
        let b = issuer
            .issue_grant(
                PrincipalId::new("alice").expect("valid id"),
                &[grant_cap("read", vec![1])],
            )
            .unwrap();
        assert_ne!(a.nonce, b.nonce);
        assert_ne!(GrantToken::to_bytes(&a), GrantToken::to_bytes(&b));

        let verifier = GrantVerifier::new(issuer.public_key()).expect("valid key");
        assert!(verifier.verify(&a).is_ok());
        assert!(verifier.verify(&b).is_ok());
    }

    #[test]
    fn grant_injected_nonce_is_deterministic() {
        let issuer = CapabilityIssuer::from_seed([7u8; 32]);
        let a = issuer
            .issue_grant_with_options(
                PrincipalId::new("alice").expect("valid id"),
                &[grant_cap("read", vec![1])],
                GrantOptions::with_nonce([9u8; 16]),
            )
            .unwrap();
        let b = issuer
            .issue_grant_with_options(
                PrincipalId::new("alice").expect("valid id"),
                &[grant_cap("read", vec![1])],
                GrantOptions::with_nonce([9u8; 16]),
            )
            .unwrap();
        assert_eq!(GrantToken::to_bytes(&a), GrantToken::to_bytes(&b));
    }

    #[test]
    fn grant_tamper_nonce_or_expiry_breaks_signature() {
        let issuer = CapabilityIssuer::from_seed([7u8; 32]);
        let verifier = GrantVerifier::new(issuer.public_key()).expect("valid key");
        let grant = issuer
            .issue_grant_with_expiry(
                PrincipalId::new("alice").expect("valid id"),
                &[grant_cap("read", vec![1])],
                2_000_000,
            )
            .unwrap();

        // Flip a nonce byte -> signature failure (signature checked before expiry).
        let mut tampered = grant.clone();
        tampered.nonce[0] ^= 1;
        assert!(matches!(
            verifier.verify_at(&tampered, 1_000_000),
            Err(SchubertError::CryptoVerificationFailed(_))
        ));

        // Strip the expiry -> signature failure.
        let mut stripped = grant.clone();
        stripped.expires_at = None;
        assert!(verifier.verify_at(&stripped, 1_000_000).is_err());
    }

    #[test]
    fn grant_canonical_sort_unaffected_by_nonce() {
        let issuer = CapabilityIssuer::from_seed([7u8; 32]);
        let a = issuer
            .issue_grant(
                PrincipalId::new("alice").expect("valid id"),
                &[grant_cap("write", vec![2]), grant_cap("read", vec![1])],
            )
            .unwrap();
        let b = issuer
            .issue_grant(
                PrincipalId::new("alice").expect("valid id"),
                &[grant_cap("read", vec![1]), grant_cap("write", vec![2])],
            )
            .unwrap();
        assert_eq!(a.capabilities, b.capabilities);
    }

    #[test]
    fn grant_wire_roundtrip_preserves_expiry_and_nonce() {
        let issuer = CapabilityIssuer::from_seed([7u8; 32]);
        let nonce = [4u8; 16];
        let grant = issuer
            .issue_grant_with_options(
                PrincipalId::new("alice").expect("valid id"),
                &[
                    grant_cap("read", vec![1]),
                    grant_cap("admin", vec![4, 4, 4, 4]),
                ],
                GrantOptions {
                    expires_at: Some(1_234_567_890),
                    nonce,
                },
            )
            .unwrap();
        let bytes = GrantToken::to_bytes(&grant);
        let back = GrantToken::from_bytes(&bytes).unwrap();
        assert_eq!(back.expires_at, Some(1_234_567_890));
        assert_eq!(back.nonce, nonce);
        assert_eq!(back, grant);
    }

    // --- #16.5: KeyStore ---

    #[test]
    fn keystore_load_or_create_then_load_roundtrip() {
        let dir = tempfile_dir();
        let path = dir.join("issuer.key");
        let created = KeyStore::load_or_create(&path).unwrap();
        // Second call must read the same seed, not regenerate.
        let loaded = KeyStore::load_or_create(&path).unwrap();
        assert_eq!(created, loaded);
        let direct = KeyStore::load(&path).unwrap();
        assert_eq!(created, direct);
    }

    #[test]
    fn keystore_load_missing_file_fails() {
        let dir = tempfile_dir();
        let path = dir.join("nonexistent.key");
        assert!(KeyStore::load(&path).is_err());
    }

    #[test]
    fn keystore_wrong_size_file_rejected() {
        let dir = tempfile_dir();
        let path = dir.join("short.key");
        std::fs::write(&path, b"too short").unwrap();
        assert!(KeyStore::load(&path).is_err());
    }

    #[test]
    fn keystore_generate_seed_is_random() {
        let s1 = KeyStore::generate_seed();
        let s2 = KeyStore::generate_seed();
        assert_ne!(s1, s2);
    }

    fn tempfile_dir() -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "schubert-keystore-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    // --- A2/A4: constructor rigor ---

    #[test]
    fn grant_verifier_rejects_wrong_length_key() {
        assert!(matches!(
            GrantVerifier::new(vec![0u8; 31]),
            Err(SchubertError::InvalidVerifyingKey(_))
        ));
        assert!(matches!(
            GrantVerifier::new(vec![0u8; 33]),
            Err(SchubertError::InvalidVerifyingKey(_))
        ));
    }

    #[test]
    fn grant_verifier_accepts_32_byte_key() {
        let signing_key = SigningKey::generate(&mut OsRng);
        let bytes = signing_key.verifying_key().as_bytes().to_vec();
        assert!(GrantVerifier::new(bytes).is_ok());
    }

    #[test]
    fn capability_verifier_rejects_wrong_length_key() {
        assert!(matches!(
            CapabilityVerifier::new(vec![0u8; 31]),
            Err(SchubertError::InvalidVerifyingKey(_))
        ));
        assert!(matches!(
            CapabilityVerifier::new(vec![0u8; 33]),
            Err(SchubertError::InvalidVerifyingKey(_))
        ));
    }

    #[test]
    fn capability_verifier_accepts_32_byte_key() {
        let signing_key = SigningKey::generate(&mut OsRng);
        let bytes = signing_key.verifying_key().as_bytes().to_vec();
        assert!(CapabilityVerifier::new(bytes).is_ok());
    }

    #[test]
    fn verifier_constructors_do_not_panic_on_short_input() {
        assert!(CapabilityVerifier::new(vec![0u8; 8]).is_err());
        assert!(GrantVerifier::new(vec![0u8; 8]).is_err());
    }

    #[test]
    fn grant_wire_decode_rejects_embedded_nul_principal() {
        let issuer = CapabilityIssuer::generate();
        let grant = issuer
            .issue_grant(
                PrincipalId::new("alice").expect("valid id"),
                &[grant_cap("read", vec![1])],
            )
            .unwrap();
        let mut bytes = GrantToken::to_bytes(&grant);

        // Wire layout: u16 BE principal_len | principal utf-8 | ...
        let plen = u16::from_be_bytes([bytes[0], bytes[1]]) as usize;
        assert_eq!(plen, 5);
        // Splice a NUL into the principal bytes and grow the length prefix so
        // the remainder of the stream stays aligned.
        bytes.insert(2 + 1, 0u8);
        bytes[0..2].copy_from_slice(&((plen + 1) as u16).to_be_bytes());

        assert!(matches!(
            GrantToken::from_bytes(&bytes),
            Err(SchubertError::InvalidPrincipalId(_))
        ));
    }

    // --- #20.3: policy -> issuance linkage -------------------------------------
    #[cfg(all(feature = "crypto", feature = "policy"))]
    mod policy_link {
        use super::*;
        use crate::policy::PolicyConfig;

        const LINK_POLICY_TOML: &str = r#"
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
"#;

        fn link_policy() -> PolicyConfig {
            PolicyConfig::from_toml(LINK_POLICY_TOML).unwrap()
        }

        #[test]
        fn grant_policy_allows_entitled_issuance() {
            let policy = GrantPolicy::from_policy(&link_policy()).unwrap();
            let issuer = CapabilityIssuer::from_seed([21u8; 32]);
            let caps = vec![grant_cap("read", vec![1]), grant_cap("write", vec![2])];

            policy
                .may_issue(&PrincipalId::new("alice").expect("valid id"), &caps)
                .unwrap();

            let grant = issue_grant_under_policy(
                &issuer,
                &policy,
                PrincipalId::new("alice").expect("valid id"),
                &caps,
                GrantOptions::default(),
            )
            .unwrap();
            GrantVerifier::new(issuer.public_key())
                .expect("valid key")
                .verify(&grant)
                .unwrap();
        }

        #[test]
        fn grant_policy_denies_unentitled_capability() {
            let policy = GrantPolicy::from_policy(&link_policy()).unwrap();
            let caps = vec![grant_cap("write", vec![2])];
            let err = policy
                .may_issue(&PrincipalId::new("bob").expect("valid id"), &caps)
                .unwrap_err();
            assert!(matches!(
                err,
                SchubertError::GrantDeniedByPolicy {
                    ref principal,
                    ref capability
                } if principal == "bob" && capability == "write"
            ));
        }

        #[test]
        fn grant_policy_denies_unknown_principal() {
            let policy = GrantPolicy::from_policy(&link_policy()).unwrap();
            let caps = vec![grant_cap("read", vec![1])];
            let err = policy
                .may_issue(&PrincipalId::new("mallory").expect("valid id"), &caps)
                .unwrap_err();
            assert!(matches!(
                err,
                SchubertError::GrantDeniedByPolicy { ref principal, .. } if principal == "mallory"
            ));
        }

        #[test]
        fn grant_policy_denies_partition_mismatch() {
            let policy = GrantPolicy::from_policy(&link_policy()).unwrap();
            let caps = vec![grant_cap("read", vec![2])];
            assert!(policy
                .may_issue(&PrincipalId::new("alice").expect("valid id"), &caps)
                .is_err());
        }

        #[test]
        fn issue_under_policy_honors_expiry_options() {
            let policy = GrantPolicy::from_policy(&link_policy()).unwrap();
            let issuer = CapabilityIssuer::from_seed([21u8; 32]);
            let caps = vec![grant_cap("read", vec![1])];
            let grant = issue_grant_under_policy(
                &issuer,
                &policy,
                PrincipalId::new("bob").expect("valid id"),
                &caps,
                GrantOptions::with_expiry(1_500_000_000),
            )
            .unwrap();
            let verifier = GrantVerifier::new(issuer.public_key()).expect("valid key");
            verifier.verify_at(&grant, 1_000_000).unwrap();
            assert!(matches!(
                verifier.verify_at(&grant, 1_500_000_000),
                Err(SchubertError::GrantExpired { .. })
            ));
        }
    }
}
