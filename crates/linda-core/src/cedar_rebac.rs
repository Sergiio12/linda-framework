//! Zanzibar-Inspired Relationship-Based Access Control (`ReBAC`, Pang et al. USENIX ATC 2019)
//! Tuple Graph, Schema Rewrites & Zookie Causal Consistency Guard (`cedar_rebac`).
//!
//! Pure-`std`, thread-safe (`RwLock` poison-safe) fine-grained authorization graph supporting:
//! - Direct relation tuples: `object_ns:object_id#relation@user:alice`
//! - Indirect userset tuples: `folder:eng#viewer@group:sre#member`
//! - Schema rewrites: concentric role hierarchy (`editor -> viewer`) and parent tuple inheritance
//!   (`doc#viewer` inherits `parent -> folder#viewer`).
//! - Monotonic Zookie causal consistency tokens (`min_zookie_seq`) defeating the New-Enemy Problem.

use crate::architecture::DomainError;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::RwLock;

/// Canonical object identifier (`namespace:object_id`, e.g. `"doc:quarterly-report"`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObjectRef {
    pub namespace: String,
    pub object_id: String,
}

impl ObjectRef {
    /// Validates and constructs an [`ObjectRef`].
    pub fn new(
        namespace: impl Into<String>,
        object_id: impl Into<String>,
    ) -> Result<Self, DomainError> {
        let ns = namespace.into();
        let oid = object_id.into();
        if ns.trim().is_empty() || oid.trim().is_empty() || ns.contains(':') || oid.contains('#') {
            return Err(DomainError::validation(
                "invalid_rebac_object",
                "ReBAC namespace and object_id must be non-empty without delimiter collisions",
            ));
        }
        Ok(Self {
            namespace: ns,
            object_id: oid,
        })
    }
}

/// Subject of a Zanzibar relation tuple: either a concrete principal or a nested userset.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SubjectSpec {
    /// Concrete principal ID (e.g., `"user:alice"` or `"spiffe://prod/orders"`).
    Principal(String),
    /// Userset reference (`object#relation`, e.g. `group:sre#member` or `folder:eng#viewer`).
    Userset { object: ObjectRef, relation: String },
}

/// Stored Zanzibar relation tuple (`object#relation@subject`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct RelationTuple {
    pub object: ObjectRef,
    pub relation: String,
    pub subject: SubjectSpec,
}

/// Declarative Zanzibar schema rewrite rule attached to `(namespace, target_relation)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UsersetRewrite {
    /// Grants `target_relation` to anyone holding `computed_relation` on the same object
    /// (e.g., `doc#owner` implies `doc#editor`, `doc#editor` implies `doc#viewer`).
    ComputedUserset { computed_relation: String },
    /// Traverses `tupleset_relation` (e.g., `parent`) on the object to target parent objects and
    /// checks `computed_userset_relation` (e.g., `viewer`) on each parent.
    TupleToUserset {
        tupleset_relation: String,
        computed_userset_relation: String,
    },
}

#[derive(Default, Debug)]
struct RebacState {
    tuples: BTreeSet<RelationTuple>,
    rewrites: BTreeMap<(String, String), Vec<UsersetRewrite>>,
    zookie_seq: u64,
}

/// Thread-safe Google Zanzibar ReBAC authorization graph and Zookie causal guard.
#[derive(Debug)]
pub struct ZanzibarRebacEngine {
    max_depth: usize,
    state: RwLock<RebacState>,
}

impl ZanzibarRebacEngine {
    /// Creates a new [`ZanzibarRebacEngine`] with cycle-safe traversal ceiling `max_depth` (`1..=64`).
    pub fn new(max_depth: usize) -> Result<Self, DomainError> {
        if !(1..=64).contains(&max_depth) {
            return Err(DomainError::validation(
                "invalid_rebac_max_depth",
                "max_depth must be in 1..=64",
            ));
        }
        Ok(Self {
            max_depth,
            state: RwLock::new(RebacState::default()),
        })
    }

    /// Maximum graph traversal depth.
    #[must_use]
    pub const fn max_depth(&self) -> usize {
        self.max_depth
    }

    /// Current monotonic Zookie sequence token reflecting the latest ACL mutation.
    #[must_use]
    pub fn current_zookie(&self) -> u64 {
        self.state
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .zookie_seq
    }

    /// Registers a schema rewrite rule on `(namespace, relation)` and advances the Zookie token.
    pub fn register_rewrite(
        &self,
        namespace: impl Into<String>,
        relation: impl Into<String>,
        rule: UsersetRewrite,
    ) -> u64 {
        let mut guard = self
            .state
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.zookie_seq = guard.zookie_seq.saturating_add(1);
        guard
            .rewrites
            .entry((namespace.into(), relation.into()))
            .or_default()
            .push(rule);
        guard.zookie_seq
    }

    /// Writes a [`RelationTuple`] and returns the newly minted Zookie consistency token.
    pub fn write_tuple(&self, tuple: RelationTuple) -> u64 {
        let mut guard = self
            .state
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.zookie_seq = guard.zookie_seq.saturating_add(1);
        guard.tuples.insert(tuple);
        guard.zookie_seq
    }

    /// Deletes a [`RelationTuple`] (revoking access) and advances the Zookie consistency token.
    pub fn delete_tuple(&self, tuple: &RelationTuple) -> u64 {
        let mut guard = self
            .state
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.zookie_seq = guard.zookie_seq.saturating_add(1);
        guard.tuples.remove(tuple);
        guard.zookie_seq
    }

    fn eval_recursive(
        state: &RebacState,
        object: &ObjectRef,
        relation: &str,
        principal: &str,
        depth: usize,
        max_depth: usize,
        visited: &mut BTreeSet<(ObjectRef, String)>,
    ) -> bool {
        if depth > max_depth {
            return false;
        }
        let key = (object.clone(), relation.to_owned());
        if !visited.insert(key) {
            return false;
        }

        // 1. Direct & indirect userset tuples matching `(object, relation)`
        for tuple in &state.tuples {
            if &tuple.object != object || tuple.relation != relation {
                continue;
            }
            match &tuple.subject {
                SubjectSpec::Principal(p) if p == principal => return true,
                SubjectSpec::Principal(_) => {}
                SubjectSpec::Userset {
                    object: sub_obj,
                    relation: sub_rel,
                } => {
                    if Self::eval_recursive(
                        state,
                        sub_obj,
                        sub_rel,
                        principal,
                        depth + 1,
                        max_depth,
                        visited,
                    ) {
                        return true;
                    }
                }
            }
        }

        // 2. Schema rewrites attached to `(object.namespace, relation)`
        if let Some(rules) = state
            .rewrites
            .get(&(object.namespace.clone(), relation.to_owned()))
        {
            for rule in rules {
                match rule {
                    UsersetRewrite::ComputedUserset { computed_relation } => {
                        if Self::eval_recursive(
                            state,
                            object,
                            computed_relation,
                            principal,
                            depth + 1,
                            max_depth,
                            visited,
                        ) {
                            return true;
                        }
                    }
                    UsersetRewrite::TupleToUserset {
                        tupleset_relation,
                        computed_userset_relation,
                    } => {
                        for tuple in &state.tuples {
                            if &tuple.object != object || &tuple.relation != tupleset_relation {
                                continue;
                            }
                            if let SubjectSpec::Userset {
                                object: parent_obj, ..
                            } = &tuple.subject
                            {
                                if Self::eval_recursive(
                                    state,
                                    parent_obj,
                                    computed_userset_relation,
                                    principal,
                                    depth + 1,
                                    max_depth,
                                    visited,
                                ) {
                                    return true;
                                }
                            }
                        }
                    }
                }
            }
        }

        false
    }

    /// Evaluates whether `principal` holds `relation` on `object`, enforcing `min_zookie_seq`
    /// so stale replicas never evaluate against outdated ACL state (New-Enemy protection).
    pub fn check_permission(
        &self,
        object: &ObjectRef,
        relation: &str,
        principal: &str,
        min_zookie_seq: Option<u64>,
    ) -> Result<bool, DomainError> {
        if relation.trim().is_empty() || principal.trim().is_empty() {
            return Err(DomainError::validation(
                "invalid_rebac_check",
                "relation and principal must be non-empty",
            ));
        }
        let guard = self
            .state
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(required_seq) = min_zookie_seq {
            if guard.zookie_seq < required_seq {
                return Err(DomainError::conflict(
                    "zanzibar_stale_zookie",
                    format!(
                        "replica Zookie {} is behind caller causal fence {required_seq}",
                        guard.zookie_seq
                    ),
                ));
            }
        }
        let mut visited = BTreeSet::new();
        Ok(Self::eval_recursive(
            &guard,
            object,
            relation,
            principal,
            0,
            self.max_depth,
            &mut visited,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zanzibar_rebac_evaluates_transitive_usersets_parent_inheritance_and_cycle_guard() {
        let engine = ZanzibarRebacEngine::new(16).expect("valid rebac engine");

        // Schema: doc#viewer <- ComputedUserset(editor) | TupleToUserset(parent -> viewer)
        engine.register_rewrite(
            "doc",
            "viewer",
            UsersetRewrite::ComputedUserset {
                computed_relation: "editor".to_owned(),
            },
        );
        engine.register_rewrite(
            "doc",
            "viewer",
            UsersetRewrite::TupleToUserset {
                tupleset_relation: "parent".to_owned(),
                computed_userset_relation: "viewer".to_owned(),
            },
        );

        let group_sre = ObjectRef::new("group", "sre").unwrap();
        let group_plat = ObjectRef::new("group", "platform").unwrap();
        let folder_eng = ObjectRef::new("folder", "eng").unwrap();
        let doc_spec = ObjectRef::new("doc", "arch-v2").unwrap();

        // Intentional cycle in group membership: sre#member <-> platform#member
        engine.write_tuple(RelationTuple {
            object: group_sre.clone(),
            relation: "member".to_owned(),
            subject: SubjectSpec::Userset {
                object: group_plat.clone(),
                relation: "member".to_owned(),
            },
        });
        engine.write_tuple(RelationTuple {
            object: group_plat.clone(),
            relation: "member".to_owned(),
            subject: SubjectSpec::Userset {
                object: group_sre.clone(),
                relation: "member".to_owned(),
            },
        });
        engine.write_tuple(RelationTuple {
            object: group_plat,
            relation: "member".to_owned(),
            subject: SubjectSpec::Principal("user:sergio".to_owned()),
        });

        // folder:eng#viewer @ group:sre#member
        engine.write_tuple(RelationTuple {
            object: folder_eng.clone(),
            relation: "viewer".to_owned(),
            subject: SubjectSpec::Userset {
                object: group_sre,
                relation: "member".to_owned(),
            },
        });
        // doc:arch-v2#parent @ folder:eng#...
        engine.write_tuple(RelationTuple {
            object: doc_spec.clone(),
            relation: "parent".to_owned(),
            subject: SubjectSpec::Userset {
                object: folder_eng,
                relation: "self".to_owned(),
            },
        });

        assert!(engine
            .check_permission(&doc_spec, "viewer", "user:sergio", None)
            .expect("transitive check"));
        // Cycle-safe termination when checking an unauthorized user!
        assert!(!engine
            .check_permission(&doc_spec, "viewer", "user:intruder", None)
            .expect("cycle-safe false"));
    }

    #[test]
    fn zanzibar_zookie_token_blocks_new_enemy_stale_replica_evaluation() {
        assert!(ZanzibarRebacEngine::new(0).is_err());
        let engine = ZanzibarRebacEngine::new(8).unwrap();
        let doc = ObjectRef::new("doc", "roadmap").unwrap();
        let tuple = RelationTuple {
            object: doc.clone(),
            relation: "viewer".to_owned(),
            subject: SubjectSpec::Principal("user:mallory".to_owned()),
        };

        let grant_zookie = engine.write_tuple(tuple.clone());
        assert!(engine
            .check_permission(&doc, "viewer", "user:mallory", Some(grant_zookie))
            .unwrap());

        // Revoke access -> mints newer Zookie
        let revoke_zookie = engine.delete_tuple(&tuple);
        assert!(revoke_zookie > grant_zookie);
        assert!(!engine
            .check_permission(&doc, "viewer", "user:mallory", Some(revoke_zookie))
            .unwrap());

        // Presenting a future Zookie ahead of local replica state fails closed with Conflict!
        let stale_err = engine
            .check_permission(&doc, "viewer", "user:mallory", Some(revoke_zookie + 10))
            .unwrap_err();
        assert_eq!(stale_err.code(), "zanzibar_stale_zookie");
    }
}
