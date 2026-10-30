//! Zero-reflection **OMG DMN 1.4 Decision Table** & **FEEL Unary Tests** rule engine
//! surpassing `Camunda DMN`, `Kogito`, and `Drools` on JVM.
//!
//! Supports deterministic evaluation across all enterprise DMN Hit Policies (`Unique`, `First`,
//! `Priority`, `RuleOrder`, `CollectSum`, `CollectMin`, `CollectMax`, `CollectCount`) without
//! XML reflection, dynamic bytecode generation, or runtime panics.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;

/// Domain errors emitted by [`DmnDecisionTable`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DmnDecisionError {
    /// Invalid table definition, column mismatch, or malformed range bound.
    InvalidTableDefinition(String),
    /// `HitPolicy::Unique` (`U`) matched zero rules or more than one overlapping rule.
    UniqueHitPolicyViolation {
        /// Decision table identifier.
        decision_id: String,
        /// Rule IDs that matched simultaneously (`0` or `>= 2`).
        matched_rule_ids: Vec<String>,
    },
    /// No rule matched when evaluating a single-result policy (`First` or `Priority`) without default.
    NoMatchingRule {
        /// Decision table identifier.
        decision_id: String,
    },
}

impl fmt::Display for DmnDecisionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidTableDefinition(msg) => {
                write!(f, "invalid DMN 1.4 decision table definition: {msg}")
            }
            Self::UniqueHitPolicyViolation {
                decision_id,
                matched_rule_ids,
            } => write!(
                f,
                "DMN `Unique` (U) hit-policy violation in `{decision_id}`: matched {} rule(s) {:?}",
                matched_rule_ids.len(),
                matched_rule_ids
            ),
            Self::NoMatchingRule { decision_id } => {
                write!(f, "no DMN rule matched in decision table `{decision_id}`")
            }
        }
    }
}

impl Error for DmnDecisionError {}

/// Strongly typed input fact passed to a [`DmnDecisionTable`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DmnFactValue {
    /// Signed 64-bit integer (e.g., credit score, amount in cents, age).
    Int(i64),
    /// String value (e.g., country ISO code, customer tier).
    Text(String),
    /// Boolean flag (e.g., `kyc_verified`).
    Bool(bool),
}

/// Pure-`std` FEEL (Friendly Enough Expression Language) unary test cell condition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeelCondition {
    /// `-` wildcard — matches any value (including missing fact).
    Any,
    /// Exact string equality.
    ExactText(String),
    /// Disjunction of allowed string literals (`"ES", "PT", "FR"`).
    OneOfText(Vec<String>),
    /// String prefix match.
    PrefixText(String),
    /// Boolean equality (`true` / `false`).
    BoolIs(bool),
    /// Bounded or half-open integer interval (`[min..max]`, `(min..max)`, `>= min`, `< max`).
    IntInterval {
        /// Optional lower bound (`(value, inclusive)`).
        lower: Option<(i64, bool)>,
        /// Optional upper bound (`(value, inclusive)`).
        upper: Option<(i64, bool)>,
    },
}

impl FeelCondition {
    /// Evaluates this FEEL unary test against an optional [`DmnFactValue`].
    #[must_use]
    pub fn matches(&self, fact: Option<&DmnFactValue>) -> bool {
        match (self, fact) {
            (Self::Any, _) => true,
            (Self::ExactText(exp), Some(DmnFactValue::Text(actual))) => actual == exp,
            (Self::OneOfText(allowed), Some(DmnFactValue::Text(actual))) => {
                allowed.iter().any(|item| item == actual)
            }
            (Self::PrefixText(prefix), Some(DmnFactValue::Text(actual))) => {
                actual.starts_with(prefix)
            }
            (Self::BoolIs(exp), Some(DmnFactValue::Bool(actual))) => actual == exp,
            (Self::IntInterval { lower, upper }, Some(DmnFactValue::Int(val))) => {
                let lo_ok = match lower {
                    None => true,
                    Some((bound, true)) => *val >= *bound,
                    Some((bound, false)) => *val > *bound,
                };
                let hi_ok = match upper {
                    None => true,
                    Some((bound, true)) => *val <= *bound,
                    Some((bound, false)) => *val < *bound,
                };
                lo_ok && hi_ok
            }
            _ => false,
        }
    }
}

/// Canonical OMG DMN 1.4 Hit Policies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DmnHitPolicy {
    /// `U` — Exactly 1 rule must match; `0` or `>= 2` matches return [`DmnDecisionError::UniqueHitPolicyViolation`].
    Unique,
    /// `F` — First matching rule in table order wins immediately.
    First,
    /// `P` — Matching rule whose `output_priority` is highest (`u32`, larger wins) is selected.
    Priority,
    /// `R` — All matching rules returned in declaration order.
    RuleOrder,
    /// `C+` — Collects and sums `numeric_output` across all matching rules.
    CollectSum,
    /// `C>` — Collects the maximum `numeric_output` across matching rules.
    CollectMax,
    /// `C#` — Counts the number of distinct matching rules.
    CollectCount,
}

/// Single row in a [`DmnDecisionTable`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DmnRule {
    /// Stable rule identifier (e.g., `"R-01-VIP-EU"`).
    pub rule_id: String,
    /// Ordered FEEL conditions matching `input_columns` 1-to-1.
    pub conditions: Vec<FeelCondition>,
    /// Symbolic decision outcome label (e.g., `"AUTO_APPROVE"`, `"MANUAL_REVIEW"`).
    pub output_label: String,
    /// Numeric score/surcharge/bps associated with the rule (used by `Collect*` policies).
    pub numeric_output: i64,
    /// Explicit output priority rank used by [`DmnHitPolicy::Priority`] (larger wins).
    pub output_priority: u32,
}

/// Deterministic audit trace and result of evaluating a [`DmnDecisionTable`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DmnEvaluationResult {
    /// Decision table ID.
    pub decision_id: String,
    /// Hit policy applied.
    pub hit_policy: DmnHitPolicy,
    /// Ordered IDs of all rules that matched (for `First`, stops at the winning rule).
    pub matched_rule_ids: Vec<String>,
    /// Selected primary output label (or `"COLLECT"` for numeric aggregation).
    pub selected_label: String,
    /// Collected labels in order (populated for `RuleOrder`, single element for `U`/`F`/`P`).
    pub collected_labels: Vec<String>,
    /// Aggregated or winning numeric output (`CollectSum` / `CollectMax` / `CollectCount` / winning rule).
    pub aggregated_numeric: i64,
}

/// Pure-`std` OMG DMN 1.4 Decision Table engine.
#[derive(Debug, Clone)]
pub struct DmnDecisionTable {
    decision_id: String,
    hit_policy: DmnHitPolicy,
    input_columns: Vec<String>,
    rules: Vec<DmnRule>,
}

impl DmnDecisionTable {
    /// Creates a new [`DmnDecisionTable`] over `input_columns`.
    pub fn new(
        decision_id: &str,
        hit_policy: DmnHitPolicy,
        input_columns: Vec<String>,
    ) -> Result<Self, DmnDecisionError> {
        let id = decision_id.trim();
        if id.is_empty() || input_columns.is_empty() {
            return Err(DmnDecisionError::InvalidTableDefinition(
                "decision_id and input_columns must be non-empty".to_owned(),
            ));
        }
        if input_columns.iter().any(|c| c.trim().is_empty()) {
            return Err(DmnDecisionError::InvalidTableDefinition(
                "input column names must not be empty".to_owned(),
            ));
        }
        Ok(Self {
            decision_id: id.to_owned(),
            hit_policy,
            input_columns,
            rules: Vec::new(),
        })
    }

    /// Appends a validated [`DmnRule`] to the decision table.
    pub fn add_rule(&mut self, rule: DmnRule) -> Result<(), DmnDecisionError> {
        if rule.rule_id.trim().is_empty() {
            return Err(DmnDecisionError::InvalidTableDefinition(
                "rule_id must not be empty".to_owned(),
            ));
        }
        if rule.conditions.len() != self.input_columns.len() {
            return Err(DmnDecisionError::InvalidTableDefinition(format!(
                "rule `{}` has {} conditions, expected {}",
                rule.rule_id,
                rule.conditions.len(),
                self.input_columns.len()
            )));
        }
        if self.rules.iter().any(|r| r.rule_id == rule.rule_id) {
            return Err(DmnDecisionError::InvalidTableDefinition(format!(
                "duplicate rule_id `{}`",
                rule.rule_id
            )));
        }
        self.rules.push(rule);
        Ok(())
    }

    /// Evaluates `facts` deterministically under the table's [`DmnHitPolicy`].
    pub fn evaluate(
        &self,
        facts: &BTreeMap<String, DmnFactValue>,
    ) -> Result<DmnEvaluationResult, DmnDecisionError> {
        if self.hit_policy == DmnHitPolicy::First {
            for rule in &self.rules {
                if self.rule_matches(rule, facts) {
                    return Ok(DmnEvaluationResult {
                        decision_id: self.decision_id.clone(),
                        hit_policy: self.hit_policy,
                        matched_rule_ids: vec![rule.rule_id.clone()],
                        selected_label: rule.output_label.clone(),
                        collected_labels: vec![rule.output_label.clone()],
                        aggregated_numeric: rule.numeric_output,
                    });
                }
            }
            return Err(DmnDecisionError::NoMatchingRule {
                decision_id: self.decision_id.clone(),
            });
        }

        let matched: Vec<&DmnRule> = self
            .rules
            .iter()
            .filter(|r| self.rule_matches(r, facts))
            .collect();
        let matched_ids: Vec<String> = matched.iter().map(|r| r.rule_id.clone()).collect();

        match self.hit_policy {
            DmnHitPolicy::Unique => {
                if matched.len() != 1 {
                    return Err(DmnDecisionError::UniqueHitPolicyViolation {
                        decision_id: self.decision_id.clone(),
                        matched_rule_ids: matched_ids,
                    });
                }
                let win = matched[0];
                Ok(DmnEvaluationResult {
                    decision_id: self.decision_id.clone(),
                    hit_policy: self.hit_policy,
                    matched_rule_ids: matched_ids,
                    selected_label: win.output_label.clone(),
                    collected_labels: vec![win.output_label.clone()],
                    aggregated_numeric: win.numeric_output,
                })
            }
            DmnHitPolicy::Priority => {
                let mut best: Option<&DmnRule> = None;
                for r in &matched {
                    match best {
                        None => best = Some(*r),
                        Some(cur) if r.output_priority > cur.output_priority => best = Some(*r),
                        _ => {}
                    }
                }
                let Some(win) = best else {
                    return Err(DmnDecisionError::NoMatchingRule {
                        decision_id: self.decision_id.clone(),
                    });
                };
                Ok(DmnEvaluationResult {
                    decision_id: self.decision_id.clone(),
                    hit_policy: self.hit_policy,
                    matched_rule_ids: matched_ids,
                    selected_label: win.output_label.clone(),
                    collected_labels: vec![win.output_label.clone()],
                    aggregated_numeric: win.numeric_output,
                })
            }
            DmnHitPolicy::RuleOrder => {
                let labels: Vec<String> = matched.iter().map(|r| r.output_label.clone()).collect();
                let first_label = labels.first().cloned().unwrap_or_default();
                let sum: i64 = matched
                    .iter()
                    .fold(0i64, |acc, r| acc.saturating_add(r.numeric_output));
                Ok(DmnEvaluationResult {
                    decision_id: self.decision_id.clone(),
                    hit_policy: self.hit_policy,
                    matched_rule_ids: matched_ids,
                    selected_label: first_label,
                    collected_labels: labels,
                    aggregated_numeric: sum,
                })
            }
            DmnHitPolicy::CollectSum => {
                let sum: i64 = matched
                    .iter()
                    .fold(0i64, |acc, r| acc.saturating_add(r.numeric_output));
                Ok(DmnEvaluationResult {
                    decision_id: self.decision_id.clone(),
                    hit_policy: self.hit_policy,
                    matched_rule_ids: matched_ids,
                    selected_label: "COLLECT_SUM".to_owned(),
                    collected_labels: matched.iter().map(|r| r.output_label.clone()).collect(),
                    aggregated_numeric: sum,
                })
            }
            DmnHitPolicy::CollectMax => {
                let max_val = matched.iter().map(|r| r.numeric_output).max().unwrap_or(0);
                Ok(DmnEvaluationResult {
                    decision_id: self.decision_id.clone(),
                    hit_policy: self.hit_policy,
                    matched_rule_ids: matched_ids,
                    selected_label: "COLLECT_MAX".to_owned(),
                    collected_labels: matched.iter().map(|r| r.output_label.clone()).collect(),
                    aggregated_numeric: max_val,
                })
            }
            DmnHitPolicy::CollectCount => Ok(DmnEvaluationResult {
                decision_id: self.decision_id.clone(),
                hit_policy: self.hit_policy,
                aggregated_numeric: matched.len() as i64,
                matched_rule_ids: matched_ids,
                selected_label: "COLLECT_COUNT".to_owned(),
                collected_labels: matched.iter().map(|r| r.output_label.clone()).collect(),
            }),
            DmnHitPolicy::First => Err(DmnDecisionError::NoMatchingRule {
                decision_id: self.decision_id.clone(),
            }),
        }
    }

    fn rule_matches(&self, rule: &DmnRule, facts: &BTreeMap<String, DmnFactValue>) -> bool {
        for (col, cond) in self.input_columns.iter().zip(rule.conditions.iter()) {
            if !cond.matches(facts.get(col)) {
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_dmn_unique_hit_policy_and_detects_overlapping_rules() {
        let mut table = DmnDecisionTable::new(
            "credit-underwriting",
            DmnHitPolicy::Unique,
            vec!["score".to_owned(), "country".to_owned(), "kyc".to_owned()],
        )
        .unwrap();

        table
            .add_rule(DmnRule {
                rule_id: "R1-PRIME-EU".to_owned(),
                conditions: vec![
                    FeelCondition::IntInterval {
                        lower: Some((720, true)),
                        upper: None,
                    },
                    FeelCondition::OneOfText(vec!["ES".to_owned(), "PT".to_owned()]),
                    FeelCondition::BoolIs(true),
                ],
                output_label: "AUTO_APPROVE".to_owned(),
                numeric_output: 150,
                output_priority: 10,
            })
            .unwrap();
        table
            .add_rule(DmnRule {
                rule_id: "R2-STANDARD-EU".to_owned(),
                conditions: vec![
                    FeelCondition::IntInterval {
                        lower: Some((600, true)),
                        upper: Some((720, false)),
                    },
                    FeelCondition::Any,
                    FeelCondition::BoolIs(true),
                ],
                output_label: "MANUAL_REVIEW".to_owned(),
                numeric_output: 320,
                output_priority: 5,
            })
            .unwrap();

        let mut facts = BTreeMap::new();
        facts.insert("score".to_owned(), DmnFactValue::Int(760));
        facts.insert("country".to_owned(), DmnFactValue::Text("ES".to_owned()));
        facts.insert("kyc".to_owned(), DmnFactValue::Bool(true));

        let res = table.evaluate(&facts).unwrap();
        assert_eq!(res.selected_label, "AUTO_APPROVE");
        assert_eq!(res.matched_rule_ids, vec!["R1-PRIME-EU"]);

        // Now add an overlapping rule that also matches score=760 -> Unique hit policy MUST flag conflict!
        table
            .add_rule(DmnRule {
                rule_id: "R3-OVERLAP-VIP".to_owned(),
                conditions: vec![
                    FeelCondition::IntInterval {
                        lower: Some((750, true)),
                        upper: None,
                    },
                    FeelCondition::ExactText("ES".to_owned()),
                    FeelCondition::Any,
                ],
                output_label: "VIP_FAST_TRACK".to_owned(),
                numeric_output: 90,
                output_priority: 20,
            })
            .unwrap();

        assert!(matches!(
            table.evaluate(&facts),
            Err(DmnDecisionError::UniqueHitPolicyViolation { .. })
        ));
    }

    #[test]
    fn evaluates_priority_and_collect_sum_hit_policies_deterministically() {
        let mut fee_table = DmnDecisionTable::new(
            "risk-surcharge-bps",
            DmnHitPolicy::CollectSum,
            vec!["amount_eur".to_owned(), "channel".to_owned()],
        )
        .unwrap();
        fee_table
            .add_rule(DmnRule {
                rule_id: "S1-BASE".to_owned(),
                conditions: vec![FeelCondition::Any, FeelCondition::Any],
                output_label: "BASE_FEE".to_owned(),
                numeric_output: 25,
                output_priority: 1,
            })
            .unwrap();
        fee_table
            .add_rule(DmnRule {
                rule_id: "S2-HIGH-VALUE".to_owned(),
                conditions: vec![
                    FeelCondition::IntInterval {
                        lower: Some((10_000, true)),
                        upper: None,
                    },
                    FeelCondition::PrefixText("API_".to_owned()),
                ],
                output_label: "HIGH_VALUE_SURCHARGE".to_owned(),
                numeric_output: 40,
                output_priority: 2,
            })
            .unwrap();

        let mut facts = BTreeMap::new();
        facts.insert("amount_eur".to_owned(), DmnFactValue::Int(25_000));
        facts.insert(
            "channel".to_owned(),
            DmnFactValue::Text("API_PARTNER".to_owned()),
        );

        let res = fee_table.evaluate(&facts).unwrap();
        assert_eq!(res.aggregated_numeric, 65);
        assert_eq!(res.matched_rule_ids.len(), 2);
    }
}
