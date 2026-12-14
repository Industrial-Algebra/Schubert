// SPDX-License-Identifier: Apache-2.0
//! Closure-poset and LR-budget signals for retained capability pairs.
use crate::stability::{
    analyze_composed_stability, decompose_composed_stability, is_stable_at, principal_namespace,
    stability_threshold, AdditiveDecomposition, ComposedStabilityReport, TrustLevel,
};
use crate::{AccessController, PrincipalId, Result, SchubertError};
use std::collections::HashSet;
use thatch::{OmegaValue, Pairing, Partition};

/// An incomparable pair that must wait for its common join stratum.
///
/// # Examples
/// ```
/// use schubert::stability::JoinInteraction;
/// fn waiting_interval(j: &JoinInteraction) -> (f64,f64) {
///     (j.activation_threshold.value(), j.join_threshold.value())
/// }
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct JoinInteraction {
    /// Retained capability on A.
    pub cap_a: String,
    /// Retained capability on B.
    pub cap_b: String,
    /// Partition granted to A.
    pub partition_a: Vec<usize>,
    /// Partition granted to B.
    pub partition_b: Vec<usize>,
    /// Componentwise maximum, without trailing zeros.
    pub join_partition: Vec<usize>,
    /// First threshold at which both constituents are active.
    pub activation_threshold: TrustLevel,
    /// Threshold of their join.
    pub join_threshold: TrustLevel,
}
/// A meeting pair whose combined codimension exceeds the LR budget.
///
/// # Examples
/// ```
/// use schubert::stability::BudgetInterference;
/// fn excess(b: &BudgetInterference) -> usize { b.combined_codimension - b.variety_dimension }
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BudgetInterference {
    /// Retained capability on A.
    pub cap_a: String,
    /// Retained capability on B.
    pub cap_b: String,
    /// Partition granted to A.
    pub partition_a: Vec<usize>,
    /// Partition granted to B.
    pub partition_b: Vec<usize>,
    /// Sum of both partition sizes.
    pub combined_codimension: usize,
    /// Codimension budget of the ambient Grassmannian.
    pub variety_dimension: usize,
}
/// Additive decomposition compared to a join-adjusted count on an extended grid.
///
/// # Examples
/// ```
/// use schubert::stability::StrataInteractionReport;
/// fn deficits(r: &StrataInteractionReport) -> usize { r.non_additive_breakpoints.len() }
/// ```
#[derive(Debug, Clone)]
pub struct StrataInteractionReport {
    /// Unchanged composed stability analysis.
    pub base: ComposedStabilityReport,
    /// Additive prediction on the original grid.
    pub decomposition: AdditiveDecomposition,
    /// Sorted union of original levels and join thresholds.
    pub trust_levels: Vec<TrustLevel>,
    /// Additive prediction at each extended-grid level.
    pub additive_counts: Vec<usize>,
    /// Active pairs still below their join threshold at each level.
    pub unresolved_interactions: Vec<usize>,
    /// Additive counts less unresolved pairs, floored at zero.
    pub interaction_adjusted: Vec<usize>,
    /// Levels where the adjusted count differs from the prediction.
    pub non_additive_breakpoints: Vec<TrustLevel>,
    /// Whether any extended-grid level shows a deficit.
    pub has_non_additive_interaction: bool,
    /// Join records in A-major, then B grant order.
    pub join_interactions: Vec<JoinInteraction>,
    /// Budget records in A-major, then B grant order; do not affect counts.
    pub budget_interferences: Vec<BudgetInterference>,
}

fn thatch_error(e: thatch::ThatchError) -> SchubertError {
    SchubertError::Generic(e.to_string())
}
struct Retained<'a> {
    id: String,
    parts: &'a [usize],
    partition: Partition,
    threshold: TrustLevel,
}
fn retained<'a>(
    acl: &'a AccessController,
    p: &PrincipalId,
    exclude: &str,
) -> Result<Vec<Retained<'a>>> {
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    for cap in &principal_namespace(acl, p)?.capabilities {
        let id = cap.id.to_string();
        if id == exclude || !seen.insert(id.clone()) {
            continue;
        }
        let parts = &cap.schubert_class.partition;
        let converted = parts
            .iter()
            .copied()
            .map(u32::try_from)
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|e| SchubertError::Generic(e.to_string()))?;
        result.push(Retained {
            id,
            parts,
            partition: Partition::new(converted).map_err(thatch_error)?,
            threshold: stability_threshold(acl.grassmannian(), parts)?,
        });
    }
    Ok(result)
}

/// Analyze the retained cross-product using Thatch's closure and budget laws.
/// Shared IDs do not interact with themselves. Budget interference is metadata,
/// independent of the join penalty. A deficit is a prediction of the join-stratum
/// model, not measured non-additivity: for `[2]` and `[1,1]` on `Gr(2,4)`, it
/// predicts one stable capability at trust `0.5` where the engine measures two.
///
/// # Examples
/// ```
/// use schubert::{AccessController, Capability, CapabilityId, CapabilityKind, PrincipalId};
/// use schubert::stability::analyze_composed_stability_with_interaction;
/// let mut acl = AccessController::new(2,4)?;
/// for (id, parts) in [("hand",vec![1]),("row",vec![2]),("col",vec![1,1])] {
///     acl.register_capability(Capability::new(CapabilityId::new(id)?, id, parts, CapabilityKind::ReadLike))?;
/// }
/// let a=acl.create_principal(PrincipalId::new("a")?)?;
/// let b=acl.create_principal(PrincipalId::new("b")?)?;
/// for (p,cap) in [(&a,"row"),(&b,"col")] { acl.grant(p,"hand")?; acl.grant(p,cap)?; }
/// let r=analyze_composed_stability_with_interaction(&acl,&a,"hand",&b,"hand")?;
/// assert_eq!(r.join_interactions[0].join_partition,[2,1]);
/// # Ok::<(),schubert::SchubertError>(())
/// ```
/// # Errors
/// Propagates base analysis and decomposition errors. Returns a generic error
/// if Thatch cannot represent the box or classify a retained partition.
pub fn analyze_composed_stability_with_interaction(
    controller: &AccessController,
    principal_a: &PrincipalId,
    a_output: &str,
    principal_b: &PrincipalId,
    b_input: &str,
) -> Result<StrataInteractionReport> {
    let base = analyze_composed_stability(controller, principal_a, a_output, principal_b, b_input)?;
    let decomposition =
        decompose_composed_stability(controller, principal_a, a_output, principal_b, b_input)?;
    let (k, n) = controller.grassmannian();
    let m = n - k;
    let width = u32::try_from(m).map_err(|_| {
        SchubertError::Generic("Grassmannian slack exceeds Thatch's u32 range".into())
    })?;
    let gr = thatch::Grassmannian::new(k, m).map_err(thatch_error)?;
    let aa = retained(controller, principal_a, a_output)?;
    let bb = retained(controller, principal_b, b_input)?;
    let mut join_interactions = Vec::new();
    let mut budget_interferences = Vec::new();
    let mut trust_levels = decomposition.trust_levels.clone();
    for a in &aa {
        for b in &bb {
            if a.id == b.id {
                continue;
            }
            let (x, y) = (&a.partition, &b.partition);
            match thatch::omega_pair(&gr, x, y).map_err(thatch_error)? {
                OmegaValue::Positive => (),
                OmegaValue::Underdetermined
                | OmegaValue::StructuralZero
                | OmegaValue::GeometricZero => continue,
            }
            match thatch::pairing(x, y) {
                Pairing::Incomparable => {
                    let join = x.join_componentwise(y).map_err(thatch_error)?;
                    if !join.fits_in(k, width) {
                        return Err(SchubertError::Generic(
                            "Join exceeds Grassmannian box".into(),
                        ));
                    }
                    let join_partition: Vec<_> = join
                        .parts()
                        .iter()
                        .take_while(|&&p| p != 0)
                        .map(|&p| p as usize)
                        .collect();
                    let join_threshold = stability_threshold((k, n), &join_partition)?;
                    trust_levels.push(join_threshold);
                    join_interactions.push(JoinInteraction {
                        cap_a: a.id.clone(),
                        cap_b: b.id.clone(),
                        partition_a: a.parts.to_vec(),
                        partition_b: b.parts.to_vec(),
                        join_partition,
                        activation_threshold: TrustLevel::new(
                            a.threshold.value().max(b.threshold.value()),
                        ),
                        join_threshold,
                    });
                }
                Pairing::SameStratum | Pairing::Stricter | Pairing::Looser => (),
            }
            match thatch::omega_composition(&gr, x, y).map_err(thatch_error)? {
                OmegaValue::StructuralZero => budget_interferences.push(BudgetInterference {
                    cap_a: a.id.clone(),
                    cap_b: b.id.clone(),
                    partition_a: a.parts.to_vec(),
                    partition_b: b.parts.to_vec(),
                    combined_codimension: usize::try_from(x.size() + y.size())
                        .map_err(|e| SchubertError::Generic(e.to_string()))?,
                    variety_dimension: k * m,
                }),
                OmegaValue::Positive | OmegaValue::GeometricZero | OmegaValue::Underdetermined => {}
            }
        }
    }
    trust_levels.sort_by(|a, b| a.value().total_cmp(&b.value()));
    trust_levels.dedup();
    let mut additive_counts = Vec::new();
    let mut unresolved_interactions = Vec::new();
    let mut interaction_adjusted = Vec::new();
    let mut non_additive_breakpoints = Vec::new();
    for &t in &trust_levels {
        // The decomposition starts at zero, so a predecessor always exists.
        let i = decomposition
            .trust_levels
            .partition_point(|level| level.value() <= t.value())
            - 1;
        let count = decomposition.predicted[i];
        let pending = join_interactions
            .iter()
            .filter(|j| {
                is_stable_at(t, j.activation_threshold) && !is_stable_at(t, j.join_threshold)
            })
            .count();
        let adjusted = count.saturating_sub(pending);
        additive_counts.push(count);
        unresolved_interactions.push(pending);
        interaction_adjusted.push(adjusted);
        if adjusted != count {
            non_additive_breakpoints.push(t);
        }
    }
    Ok(StrataInteractionReport {
        base,
        decomposition,
        trust_levels,
        additive_counts,
        unresolved_interactions,
        interaction_adjusted,
        has_non_additive_interaction: !non_additive_breakpoints.is_empty(),
        non_additive_breakpoints,
        join_interactions,
        budget_interferences,
    })
}
