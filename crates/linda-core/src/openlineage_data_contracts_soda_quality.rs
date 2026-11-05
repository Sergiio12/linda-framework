//! LF AI & Data `OpenLineage v2` Column-Level Lineage & PII Taint Verifier, Bitol `ODCS v3.0`
//! Data Contract Schema Evolution Gate & Write-Audit-Publish (`WAP`) Data Quality Circuit-Breaker.
//!
//! Pure-`std`, zero-panic data governance primitives enabling compile-free runtime verification of
//! column-level PII masking, backward/forward/full schema evolution, and automated quarantine before
//! corrupt batches pollute production Iceberg/SQL tables.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;

/// Typed errors emitted by OpenLineage v2 governance, ODCS v3.0 contracts, and WAP quality gates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenLineageGovernanceError {
    EmptyIdentifier {
        field: &'static str,
    },
    LineageCycleDetected {
        source_node: String,
        target_node: String,
    },
    UnmaskedPiiSinkExposure {
        source_column: String,
        sink_column: String,
        job_name: String,
    },
    ContractBreakingChange {
        mode: &'static str,
        field_name: String,
        reason: &'static str,
    },
    DataQualityQuarantined {
        check_name: &'static str,
        observed_value: u64,
        threshold_value: u64,
    },
}

impl fmt::Display for OpenLineageGovernanceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyIdentifier { field } => {
                write!(f, "OpenLineage/ODCS identifier `{field}` cannot be empty")
            }
            Self::LineageCycleDetected {
                source_node,
                target_node,
            } => write!(
                f,
                "cycle detected in OpenLineage column DAG: `{source_node}` -> `{target_node}`"
            ),
            Self::UnmaskedPiiSinkExposure {
                source_column,
                sink_column,
                job_name,
            } => write!(
                f,
                "unmasked PII leakage via job `{job_name}`: `{source_column}` flows into public `{sink_column}`"
            ),
            Self::ContractBreakingChange {
                mode,
                field_name,
                reason,
            } => write!(
                f,
                "ODCS v3.0 `{mode}` data contract violation on `{field_name}`: {reason}"
            ),
            Self::DataQualityQuarantined {
                check_name,
                observed_value,
                threshold_value,
            } => write!(
                f,
                "WAP circuit-breaker quarantined batch on `{check_name}`: observed {observed_value} > max {threshold_value}"
            ),
        }
    }
}

impl Error for OpenLineageGovernanceError {}

/// OpenLineage v2 `RunEvent` lifecycle state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineageRunState {
    Start,
    Running,
    Complete,
    Fail,
    Abort,
}

impl LineageRunState {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Start => "START",
            Self::Running => "RUNNING",
            Self::Complete => "COMPLETE",
            Self::Fail => "FAIL",
            Self::Abort => "ABORT",
        }
    }
}

/// Data classification tag attached to dataset columns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnSensitivity {
    Public,
    Internal,
    Confidential,
    PiiRestricted,
}

/// OpenLineage `ColumnLineageDatasetFacet` transformation semantics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineageTransformKind {
    Identity,
    Aggregated,
    PseudonymizedMasked,
}

#[derive(Debug, Clone)]
struct ColumnLineageEdge {
    target_key: String,
    job_name: String,
    transform: LineageTransformKind,
}

/// OpenLineage v2 DAG tracker enforcing cycle-freedom and PII taint-masking before public sink exposure.
#[derive(Debug, Default, Clone)]
pub struct OpenLineageV2GraphTracker {
    column_sensitivity: BTreeMap<String, ColumnSensitivity>,
    edges: BTreeMap<String, Vec<ColumnLineageEdge>>,
    run_states: BTreeMap<String, LineageRunState>,
}

impl OpenLineageV2GraphTracker {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn canonical_col_key(
        dataset: &str,
        column: &str,
    ) -> Result<String, OpenLineageGovernanceError> {
        let ds = dataset.trim();
        let col = column.trim();
        if ds.is_empty() {
            return Err(OpenLineageGovernanceError::EmptyIdentifier { field: "dataset" });
        }
        if col.is_empty() {
            return Err(OpenLineageGovernanceError::EmptyIdentifier { field: "column" });
        }
        Ok(format!("{ds}.{col}"))
    }

    /// Registers a dataset column with an explicit sensitivity classification.
    pub fn register_column(
        &mut self,
        dataset: &str,
        column: &str,
        sensitivity: ColumnSensitivity,
    ) -> Result<(), OpenLineageGovernanceError> {
        let key = Self::canonical_col_key(dataset, column)?;
        self.column_sensitivity.insert(key, sensitivity);
        Ok(())
    }

    /// Records an OpenLineage v2 `RunEvent` transition (`START -> RUNNING -> COMPLETE`).
    pub fn record_run_event(
        &mut self,
        run_id: &str,
        state: LineageRunState,
    ) -> Result<(), OpenLineageGovernanceError> {
        if run_id.trim().is_empty() {
            return Err(OpenLineageGovernanceError::EmptyIdentifier { field: "run_id" });
        }
        self.run_states.insert(run_id.trim().to_owned(), state);
        Ok(())
    }

    /// Adds a directed column-level lineage edge while rejecting cycles in the lineage DAG.
    pub fn add_column_lineage_edge(
        &mut self,
        src_dataset: &str,
        src_col: &str,
        job_name: &str,
        dst_dataset: &str,
        dst_col: &str,
        transform: LineageTransformKind,
    ) -> Result<(), OpenLineageGovernanceError> {
        if job_name.trim().is_empty() {
            return Err(OpenLineageGovernanceError::EmptyIdentifier { field: "job_name" });
        }
        let src_key = Self::canonical_col_key(src_dataset, src_col)?;
        let dst_key = Self::canonical_col_key(dst_dataset, dst_col)?;
        if src_key == dst_key || self.can_reach(&dst_key, &src_key) {
            return Err(OpenLineageGovernanceError::LineageCycleDetected {
                source_node: src_key,
                target_node: dst_key,
            });
        }
        self.edges
            .entry(src_key)
            .or_default()
            .push(ColumnLineageEdge {
                target_key: dst_key,
                job_name: job_name.trim().to_owned(),
                transform,
            });
        Ok(())
    }

    fn can_reach(&self, start: &str, goal: &str) -> bool {
        let mut visited = BTreeSet::new();
        let mut stack = vec![start.to_owned()];
        while let Some(curr) = stack.pop() {
            if curr == goal {
                return true;
            }
            if !visited.insert(curr.clone()) {
                continue;
            }
            if let Some(children) = self.edges.get(&curr) {
                for edge in children {
                    stack.push(edge.target_key.clone());
                }
            }
        }
        false
    }

    /// Verifies that no `PiiRestricted` upstream column reaches any `Public` sink column without
    /// traversing at least one `PseudonymizedMasked` transformation along every path.
    pub fn verify_zero_unmasked_pii_exposure(&self) -> Result<usize, OpenLineageGovernanceError> {
        let mut verified_pii_roots = 0_usize;
        for (root_col, &sens) in &self.column_sensitivity {
            if sens != ColumnSensitivity::PiiRestricted {
                continue;
            }
            verified_pii_roots += 1;
            let mut stack: Vec<(String, String)> = vec![(root_col.clone(), String::new())];
            let mut visited = BTreeSet::new();
            while let Some((curr, last_job)) = stack.pop() {
                if !visited.insert(curr.clone()) {
                    continue;
                }
                if curr != *root_col
                    && self.column_sensitivity.get(&curr) == Some(&ColumnSensitivity::Public)
                {
                    return Err(OpenLineageGovernanceError::UnmaskedPiiSinkExposure {
                        source_column: root_col.clone(),
                        sink_column: curr,
                        job_name: last_job,
                    });
                }
                if let Some(children) = self.edges.get(&curr) {
                    for edge in children {
                        if edge.transform == LineageTransformKind::PseudonymizedMasked {
                            continue;
                        }
                        stack.push((edge.target_key.clone(), edge.job_name.clone()));
                    }
                }
            }
        }
        Ok(verified_pii_roots)
    }
}

/// Bitol / Linux Foundation Open Data Contract Standard (`ODCS v3.0`) compatibility policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OdcsCompatibilityMode {
    Backward,
    Forward,
    Full,
}

impl OdcsCompatibilityMode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Backward => "BACKWARD",
            Self::Forward => "FORWARD",
            Self::Full => "FULL",
        }
    }
}

/// Logical data types governed by ODCS v3.0 contracts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OdcsColumnType {
    Int32,
    Int64,
    Utf8,
    Decimal128,
    TimestampMicros,
}

/// Field specification in an ODCS v3.0 schema contract.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OdcsFieldSpec {
    pub name: String,
    pub col_type: OdcsColumnType,
    pub required_without_default: bool,
}

/// Stateless ODCS v3.0 schema evolution compatibility verifier.
#[derive(Debug, Default, Clone, Copy)]
pub struct OdcsV3DataContractValidator;

impl OdcsV3DataContractValidator {
    /// Validates `candidate_schema` against `baseline_schema` under `mode`.
    pub fn verify_schema_evolution(
        mode: OdcsCompatibilityMode,
        baseline_schema: &[OdcsFieldSpec],
        candidate_schema: &[OdcsFieldSpec],
    ) -> Result<(), OpenLineageGovernanceError> {
        let base_map: BTreeMap<&str, &OdcsFieldSpec> = baseline_schema
            .iter()
            .map(|f| (f.name.as_str(), f))
            .collect();
        let cand_map: BTreeMap<&str, &OdcsFieldSpec> = candidate_schema
            .iter()
            .map(|f| (f.name.as_str(), f))
            .collect();

        // 1. Check removed baseline fields
        for (&name, base_f) in &base_map {
            let Some(cand_f) = cand_map.get(name) else {
                if matches!(
                    mode,
                    OdcsCompatibilityMode::Backward | OdcsCompatibilityMode::Full
                ) && base_f.required_without_default
                {
                    return Err(OpenLineageGovernanceError::ContractBreakingChange {
                        mode: mode.as_str(),
                        field_name: name.to_owned(),
                        reason: "removing a required column breaks existing readers",
                    });
                }
                continue;
            };
            // 2. Check type compatibility on surviving fields
            if base_f.col_type != cand_f.col_type {
                let safe_backward_widen = mode == OdcsCompatibilityMode::Backward
                    && base_f.col_type == OdcsColumnType::Int32
                    && cand_f.col_type == OdcsColumnType::Int64;
                if !safe_backward_widen {
                    return Err(OpenLineageGovernanceError::ContractBreakingChange {
                        mode: mode.as_str(),
                        field_name: name.to_owned(),
                        reason: "incompatible column type mutation",
                    });
                }
            }
        }

        // 3. Check newly added fields in candidate
        for (&name, cand_f) in &cand_map {
            if !base_map.contains_key(name) && cand_f.required_without_default {
                if matches!(
                    mode,
                    OdcsCompatibilityMode::Backward | OdcsCompatibilityMode::Full
                ) {
                    return Err(OpenLineageGovernanceError::ContractBreakingChange {
                        mode: mode.as_str(),
                        field_name: name.to_owned(),
                        reason: "new required column without default cannot read historical rows",
                    });
                }
                if mode == OdcsCompatibilityMode::Forward {
                    return Err(OpenLineageGovernanceError::ContractBreakingChange {
                        mode: mode.as_str(),
                        field_name: name.to_owned(),
                        reason: "older writers omit new required column without default",
                    });
                }
            }
        }
        Ok(())
    }
}

/// Observed batch telemetry evaluated by the Write-Audit-Publish (`WAP`) circuit-breaker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WapBatchTelemetry {
    pub row_count: u64,
    pub null_violations_bps: u16,
    pub duplicate_primary_keys: u64,
    pub zscore_drift_centi: u32,
}

/// Write-Audit-Publish (`WAP`) Data Quality SLA Circuit-Breaker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DataQualitySlaCircuitBreaker {
    max_null_bps: u16,
    max_duplicate_keys: u64,
    max_zscore_drift_centi: u32,
}

impl DataQualitySlaCircuitBreaker {
    #[must_use]
    pub const fn new(
        max_null_bps: u16,
        max_duplicate_keys: u64,
        max_zscore_drift_centi: u32,
    ) -> Self {
        Self {
            max_null_bps,
            max_duplicate_keys,
            max_zscore_drift_centi,
        }
    }

    /// Evaluates a staged branch batch before atomic Iceberg/SQL fast-forward publication.
    pub fn evaluate_wap_gate(
        &self,
        telemetry: &WapBatchTelemetry,
    ) -> Result<&'static str, OpenLineageGovernanceError> {
        if telemetry.row_count == 0 {
            return Err(OpenLineageGovernanceError::DataQualityQuarantined {
                check_name: "non_empty_batch",
                observed_value: 0,
                threshold_value: 1,
            });
        }
        if telemetry.null_violations_bps > self.max_null_bps {
            return Err(OpenLineageGovernanceError::DataQualityQuarantined {
                check_name: "null_rate_bps",
                observed_value: u64::from(telemetry.null_violations_bps),
                threshold_value: u64::from(self.max_null_bps),
            });
        }
        if telemetry.duplicate_primary_keys > self.max_duplicate_keys {
            return Err(OpenLineageGovernanceError::DataQualityQuarantined {
                check_name: "primary_key_uniqueness",
                observed_value: telemetry.duplicate_primary_keys,
                threshold_value: self.max_duplicate_keys,
            });
        }
        if telemetry.zscore_drift_centi > self.max_zscore_drift_centi {
            return Err(OpenLineageGovernanceError::DataQualityQuarantined {
                check_name: "distribution_zscore_centi",
                observed_value: u64::from(telemetry.zscore_drift_centi),
                threshold_value: u64::from(self.max_zscore_drift_centi),
            });
        }
        Ok("WAP_PROMOTE_TO_MAIN")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn openlineage_dag_blocks_cycles_and_catches_unmasked_pii_leakage_into_public_sinks() {
        let mut dag = OpenLineageV2GraphTracker::new();
        dag.register_column(
            "raw.customers",
            "national_id",
            ColumnSensitivity::PiiRestricted,
        )
        .expect("register pii");
        dag.register_column("staging.customers", "nid_hash", ColumnSensitivity::Internal)
            .expect("register staging");
        dag.register_column(
            "mart.public_kpis",
            "customer_token",
            ColumnSensitivity::Public,
        )
        .expect("register public");
        dag.record_run_event("run-56-001", LineageRunState::Complete)
            .expect("run state");

        // Safe masked lineage passes
        let mut safe_dag = dag.clone();
        safe_dag
            .add_column_lineage_edge(
                "raw.customers",
                "national_id",
                "spark_mask_job",
                "staging.customers",
                "nid_hash",
                LineageTransformKind::PseudonymizedMasked,
            )
            .expect("edge 1");
        safe_dag
            .add_column_lineage_edge(
                "staging.customers",
                "nid_hash",
                "dbt_mart_job",
                "mart.public_kpis",
                "customer_token",
                LineageTransformKind::Identity,
            )
            .expect("edge 2");
        assert_eq!(safe_dag.verify_zero_unmasked_pii_exposure(), Ok(1));

        // Cycle rejection
        assert!(safe_dag
            .add_column_lineage_edge(
                "mart.public_kpis",
                "customer_token",
                "bad_loop_job",
                "raw.customers",
                "national_id",
                LineageTransformKind::Identity,
            )
            .is_err());

        // Unmasked PII flowing into public column is caught deterministically!
        dag.add_column_lineage_edge(
            "raw.customers",
            "national_id",
            "leaky_etl_job",
            "mart.public_kpis",
            "customer_token",
            LineageTransformKind::Identity,
        )
        .expect("leaky edge");
        assert!(matches!(
            dag.verify_zero_unmasked_pii_exposure(),
            Err(OpenLineageGovernanceError::UnmaskedPiiSinkExposure { .. })
        ));
    }

    #[test]
    fn odcs_v3_data_contract_validates_backward_and_full_schema_evolution() {
        let v1 = vec![
            OdcsFieldSpec {
                name: "order_id".to_owned(),
                col_type: OdcsColumnType::Int32,
                required_without_default: true,
            },
            OdcsFieldSpec {
                name: "amount_minor".to_owned(),
                col_type: OdcsColumnType::Int64,
                required_without_default: true,
            },
        ];
        let v2_widened_with_optional = vec![
            OdcsFieldSpec {
                name: "order_id".to_owned(),
                col_type: OdcsColumnType::Int64,
                required_without_default: true,
            },
            OdcsFieldSpec {
                name: "amount_minor".to_owned(),
                col_type: OdcsColumnType::Int64,
                required_without_default: true,
            },
            OdcsFieldSpec {
                name: "coupon_code".to_owned(),
                col_type: OdcsColumnType::Utf8,
                required_without_default: false,
            },
        ];

        assert!(OdcsV3DataContractValidator::verify_schema_evolution(
            OdcsCompatibilityMode::Backward,
            &v1,
            &v2_widened_with_optional
        )
        .is_ok());

        // FULL mode rejects Int32 -> Int64 widening because old readers expect Int32
        assert!(OdcsV3DataContractValidator::verify_schema_evolution(
            OdcsCompatibilityMode::Full,
            &v1,
            &v2_widened_with_optional
        )
        .is_err());
    }

    #[test]
    fn wap_data_quality_circuit_breaker_promotes_clean_batches_and_quarantines_anomalies() {
        let gate = DataQualitySlaCircuitBreaker::new(50, 0, 300);
        let healthy = WapBatchTelemetry {
            row_count: 25_000,
            null_violations_bps: 12,
            duplicate_primary_keys: 0,
            zscore_drift_centi: 145,
        };
        assert_eq!(gate.evaluate_wap_gate(&healthy), Ok("WAP_PROMOTE_TO_MAIN"));

        let drifted = WapBatchTelemetry {
            null_violations_bps: 85,
            ..healthy
        };
        assert!(matches!(
            gate.evaluate_wap_gate(&drifted),
            Err(OpenLineageGovernanceError::DataQualityQuarantined {
                check_name: "null_rate_bps",
                ..
            })
        ));
    }
}
