//! Zero-reflection, strongly-typed Guarded Finite State Machine (`GuardedStateMachine`)
//! surpassing Java `Spring StateMachine` with compile-time type safety, static reachability
//! and sink-state graph verification, optimistic CAS fencing, and tamper-evident audit receipts.

use std::collections::{BTreeSet, VecDeque};
use std::fmt;
use std::sync::Arc;

const FNV1A_64_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV1A_64_PRIME: u64 = 0x0100_0000_01b3;

/// Runtime limits governing state machine transition history retention.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FsmRuntimeLimits {
    max_history_entries: usize,
}

impl FsmRuntimeLimits {
    /// Default bounded transition history capacity per instance.
    pub const DEFAULT_MAX_HISTORY_ENTRIES: usize = 512;
    /// Maximum allowed transition history capacity per instance.
    pub const MAX_ALLOWED_HISTORY_ENTRIES: usize = 65_536;

    /// Constructs validated runtime limits without panicking.
    pub fn new(max_history_entries: usize) -> Result<Self, FsmEngineError> {
        if !(1..=Self::MAX_ALLOWED_HISTORY_ENTRIES).contains(&max_history_entries) {
            return Err(FsmEngineError::InvalidHistoryLimit(max_history_entries));
        }
        Ok(Self {
            max_history_entries,
        })
    }

    /// Maximum bounded history entries retained per state machine instance.
    pub fn max_history_entries(&self) -> usize {
        self.max_history_entries
    }
}

impl Default for FsmRuntimeLimits {
    fn default() -> Self {
        Self {
            max_history_entries: Self::DEFAULT_MAX_HISTORY_ENTRIES,
        }
    }
}

/// Errors produced by `GuardedStateMachine` definition or execution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FsmEngineError {
    /// History capacity was outside `1..=65_536`.
    InvalidHistoryLimit(usize),
    /// Transition rule list was empty.
    EmptyTransitionTable,
    /// Graph static analysis detected unreachable states from `initial_state`.
    UnreachableStatesDetected(Vec<String>),
    /// Graph static analysis detected a non-terminal state with zero outgoing transitions.
    UnmarkedDeadEndStatesDetected(Vec<String>),
    /// Optimistic concurrency version did not match current state version.
    VersionConflict { expected: u64, actual: u64 },
    /// No transition matched `(current_state, event)` or all guards rejected the context.
    TransitionRejected { state: String, event: String },
}

impl fmt::Display for FsmEngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidHistoryLimit(n) => {
                write!(f, "FSM history limit `{n}` must be within 1..=65536")
            }
            Self::EmptyTransitionTable => {
                write!(f, "FSM specification requires at least one transition rule")
            }
            Self::UnreachableStatesDetected(states) => {
                write!(f, "unreachable FSM states detected: {}", states.join(", "))
            }
            Self::UnmarkedDeadEndStatesDetected(states) => {
                write!(
                    f,
                    "non-terminal dead-end FSM states detected: {}",
                    states.join(", ")
                )
            }
            Self::VersionConflict { expected, actual } => write!(
                f,
                "optimistic CAS version conflict: expected {expected}, actual {actual}"
            ),
            Self::TransitionRejected { state, event } => write!(
                f,
                "transition rejected from state `{state}` on event `{event}`"
            ),
        }
    }
}

impl std::error::Error for FsmEngineError {}

/// Narrow guard interface (SOLID Interface Segregation Principle) deciding whether a transition may fire.
pub trait TransitionGuard<Ctx>: Send + Sync {
    /// Human-readable guard identifier recorded in audit receipts.
    fn guard_name(&self) -> &'static str;
    /// Pure predicate evaluated against the transition context.
    fn is_satisfied(&self, context: &Ctx) -> bool;
}

/// Narrow side-effect descriptor (ISP) invoked only after guard approval.
pub trait TransitionEffect<Ctx>: Send + Sync {
    /// Deterministic effect tag recorded in the audit receipt.
    fn effect_name(&self) -> &'static str;
    /// Executes domain bookkeeping against mutable transition context.
    fn on_transition(&self, context: &mut Ctx);
}

/// Single typed transition rule `source --[event / guard / effect]--> target`.
pub struct FsmTransitionRule<S, E, Ctx> {
    pub from_state: S,
    pub event: E,
    pub to_state: S,
    pub guard: Option<Arc<dyn TransitionGuard<Ctx>>>,
    pub effect: Option<Arc<dyn TransitionEffect<Ctx>>>,
}

impl<S, E, Ctx> FsmTransitionRule<S, E, Ctx> {
    /// Creates an unguarded transition rule.
    pub fn unguarded(from_state: S, event: E, to_state: S) -> Self {
        Self {
            from_state,
            event,
            to_state,
            guard: None,
            effect: None,
        }
    }

    /// Attaches a strongly-typed guard to this transition rule.
    pub fn with_guard(mut self, guard: Arc<dyn TransitionGuard<Ctx>>) -> Self {
        self.guard = Some(guard);
        self
    }

    /// Attaches a post-guard transition effect to this transition rule.
    pub fn with_effect(mut self, effect: Arc<dyn TransitionEffect<Ctx>>) -> Self {
        self.effect = Some(effect);
        self
    }
}

/// Static graph verification report produced before running any state machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FsmGraphDiagnostics<S> {
    pub reachable_states: BTreeSet<S>,
    pub unreachable_states: BTreeSet<S>,
    pub unmarked_dead_ends: BTreeSet<S>,
}

/// Tamper-evident receipt emitted upon every committed state transition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FsmAuditStep<S, E> {
    pub from_state: S,
    pub event: E,
    pub to_state: S,
    pub new_version: u64,
    pub guard_evaluated: &'static str,
    pub effect_tag: &'static str,
    pub chain_digest_fnv1a64: u64,
}

/// Mutable state & bounded tamper-evident history of one state machine instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FsmInstanceSnapshot<S, E> {
    current_state: S,
    version: u64,
    last_digest_fnv1a64: u64,
    audit_trail: VecDeque<FsmAuditStep<S, E>>,
    max_history_entries: usize,
}

impl<S: Copy, E> FsmInstanceSnapshot<S, E> {
    /// Current state of the instance.
    pub fn current_state(&self) -> S {
        self.current_state
    }

    /// Current optimistic concurrency version (`0` at initialization).
    pub fn version(&self) -> u64 {
        self.version
    }

    /// Rolling FNV-1a 64-bit chain digest across all transitions since genesis.
    pub fn last_digest_fnv1a64(&self) -> u64 {
        self.last_digest_fnv1a64
    }

    /// Bounded audit steps retained in memory.
    pub fn audit_trail(&self) -> &VecDeque<FsmAuditStep<S, E>> {
        &self.audit_trail
    }
}

/// Immutable, thread-safe specification of a Guarded Finite State Machine.
pub struct GuardedStateMachine<S, E, Ctx> {
    initial_state: S,
    declared_states: BTreeSet<S>,
    terminal_states: BTreeSet<S>,
    rules: Vec<FsmTransitionRule<S, E, Ctx>>,
    limits: FsmRuntimeLimits,
}

impl<S, E, Ctx> GuardedStateMachine<S, E, Ctx>
where
    S: Copy + Ord + fmt::Debug,
    E: Copy + Ord + fmt::Debug,
{
    /// Builds and statically validates the state machine topology, rejecting unreachable
    /// states or unmarked dead-end states at construction time.
    pub fn build_verified(
        initial_state: S,
        declared_states: impl IntoIterator<Item = S>,
        terminal_states: impl IntoIterator<Item = S>,
        rules: Vec<FsmTransitionRule<S, E, Ctx>>,
        limits: FsmRuntimeLimits,
    ) -> Result<Self, FsmEngineError> {
        if rules.is_empty() {
            return Err(FsmEngineError::EmptyTransitionTable);
        }
        let mut all_states: BTreeSet<S> = declared_states.into_iter().collect();
        all_states.insert(initial_state);
        let terminals: BTreeSet<S> = terminal_states.into_iter().collect();
        for term in &terminals {
            all_states.insert(*term);
        }
        for rule in &rules {
            all_states.insert(rule.from_state);
            all_states.insert(rule.to_state);
        }

        let machine = Self {
            initial_state,
            declared_states: all_states,
            terminal_states: terminals,
            rules,
            limits,
        };
        machine.verify_graph_soundness()?;
        Ok(machine)
    }

    /// Computes reachability and dead-end diagnostics via deterministic BFS.
    pub fn analyze_graph(&self) -> FsmGraphDiagnostics<S> {
        let mut reachable = BTreeSet::new();
        let mut queue = VecDeque::new();
        reachable.insert(self.initial_state);
        queue.push_back(self.initial_state);

        while let Some(state) = queue.pop_front() {
            for rule in &self.rules {
                if rule.from_state == state && reachable.insert(rule.to_state) {
                    queue.push_back(rule.to_state);
                }
            }
        }

        let unreachable: BTreeSet<S> = self
            .declared_states
            .difference(&reachable)
            .copied()
            .collect();

        let unmarked_dead_ends: BTreeSet<S> = self
            .declared_states
            .iter()
            .copied()
            .filter(|state| !self.terminal_states.contains(state))
            .filter(|state| !self.rules.iter().any(|rule| rule.from_state == *state))
            .collect();

        FsmGraphDiagnostics {
            reachable_states: reachable,
            unreachable_states: unreachable,
            unmarked_dead_ends,
        }
    }

    fn verify_graph_soundness(&self) -> Result<(), FsmEngineError> {
        let diag = self.analyze_graph();
        if !diag.unreachable_states.is_empty() {
            let names = diag
                .unreachable_states
                .iter()
                .map(|s| format!("{s:?}"))
                .collect();
            return Err(FsmEngineError::UnreachableStatesDetected(names));
        }
        if !diag.unmarked_dead_ends.is_empty() {
            let names = diag
                .unmarked_dead_ends
                .iter()
                .map(|s| format!("{s:?}"))
                .collect();
            return Err(FsmEngineError::UnmarkedDeadEndStatesDetected(names));
        }
        Ok(())
    }

    /// Spawns a fresh state machine instance at `initial_state` and version `0`.
    pub fn new_instance(&self) -> FsmInstanceSnapshot<S, E> {
        FsmInstanceSnapshot {
            current_state: self.initial_state,
            version: 0,
            last_digest_fnv1a64: FNV1A_64_OFFSET_BASIS,
            audit_trail: VecDeque::with_capacity(self.limits.max_history_entries().min(64)),
            max_history_entries: self.limits.max_history_entries(),
        }
    }

    /// Returns `true` when `state` is a declared terminal state.
    pub fn is_terminal(&self, state: S) -> bool {
        self.terminal_states.contains(&state)
    }

    /// Fires `event` against `instance` enforcing optimistic CAS (`expected_version`)
    /// and deterministic guard evaluation.
    pub fn fire_event(
        &self,
        instance: &mut FsmInstanceSnapshot<S, E>,
        expected_version: u64,
        event: E,
        context: &mut Ctx,
    ) -> Result<FsmAuditStep<S, E>, FsmEngineError> {
        if instance.version != expected_version {
            return Err(FsmEngineError::VersionConflict {
                expected: expected_version,
                actual: instance.version,
            });
        }

        let current = instance.current_state;
        for rule in &self.rules {
            if rule.from_state != current || rule.event != event {
                continue;
            }
            let guard_label = match &rule.guard {
                Some(guard) => {
                    if !guard.is_satisfied(context) {
                        continue;
                    }
                    guard.guard_name()
                }
                None => "unconditional",
            };

            let effect_label = match &rule.effect {
                Some(effect) => {
                    effect.on_transition(context);
                    effect.effect_name()
                }
                None => "none",
            };

            let next_version = instance.version.saturating_add(1);
            let digest = compute_step_digest(
                instance.last_digest_fnv1a64,
                current,
                event,
                rule.to_state,
                next_version,
                guard_label,
                effect_label,
            );

            let step = FsmAuditStep {
                from_state: current,
                event,
                to_state: rule.to_state,
                new_version: next_version,
                guard_evaluated: guard_label,
                effect_tag: effect_label,
                chain_digest_fnv1a64: digest,
            };

            instance.current_state = rule.to_state;
            instance.version = next_version;
            instance.last_digest_fnv1a64 = digest;
            if instance.audit_trail.len() == instance.max_history_entries {
                instance.audit_trail.pop_front();
            }
            instance.audit_trail.push_back(step.clone());
            return Ok(step);
        }

        Err(FsmEngineError::TransitionRejected {
            state: format!("{current:?}"),
            event: format!("{event:?}"),
        })
    }
}

fn compute_step_digest<S: fmt::Debug, E: fmt::Debug>(
    previous_digest: u64,
    from_state: S,
    event: E,
    to_state: S,
    version: u64,
    guard_label: &str,
    effect_label: &str,
) -> u64 {
    let serialized = format!(
        "{previous_digest:016x}|{from_state:?}|{event:?}|{to_state:?}|{version}|{guard_label}|{effect_label}"
    );
    let mut hash = previous_digest;
    for byte in serialized.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(FNV1A_64_PRIME);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
    enum OrderState {
        PendingPayment,
        Paid,
        Shipped,
        Delivered,
        Cancelled,
        OrphanedGhost,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
    enum OrderEvent {
        AuthorizePayment,
        DispatchShipment,
        ConfirmDelivery,
        CancelOrder,
    }

    struct OrderCtx {
        authorized_cents: u64,
        required_cents: u64,
        ledger_entries: usize,
    }

    struct SufficientFundsGuard;
    impl TransitionGuard<OrderCtx> for SufficientFundsGuard {
        fn guard_name(&self) -> &'static str {
            "sufficient_funds"
        }
        fn is_satisfied(&self, context: &OrderCtx) -> bool {
            context.authorized_cents >= context.required_cents
        }
    }

    struct RecordPaymentEffect;
    impl TransitionEffect<OrderCtx> for RecordPaymentEffect {
        fn effect_name(&self) -> &'static str {
            "record_payment_posting"
        }
        fn on_transition(&self, context: &mut OrderCtx) {
            context.ledger_entries += 1;
        }
    }

    #[test]
    fn enforces_guarded_transitions_optimistic_cas_and_tamper_evident_audit_chain() {
        let limits = FsmRuntimeLimits::new(2).expect("valid FSM history limit");
        let rules = vec![
            FsmTransitionRule::unguarded(
                OrderState::PendingPayment,
                OrderEvent::AuthorizePayment,
                OrderState::Paid,
            )
            .with_guard(Arc::new(SufficientFundsGuard))
            .with_effect(Arc::new(RecordPaymentEffect)),
            FsmTransitionRule::unguarded(
                OrderState::PendingPayment,
                OrderEvent::CancelOrder,
                OrderState::Cancelled,
            ),
            FsmTransitionRule::unguarded(
                OrderState::Paid,
                OrderEvent::DispatchShipment,
                OrderState::Shipped,
            ),
            FsmTransitionRule::unguarded(
                OrderState::Shipped,
                OrderEvent::ConfirmDelivery,
                OrderState::Delivered,
            ),
        ];

        let fsm = GuardedStateMachine::build_verified(
            OrderState::PendingPayment,
            [
                OrderState::PendingPayment,
                OrderState::Paid,
                OrderState::Shipped,
                OrderState::Delivered,
                OrderState::Cancelled,
            ],
            [OrderState::Delivered, OrderState::Cancelled],
            rules,
            limits,
        )
        .expect("sound state machine");

        let mut instance = fsm.new_instance();
        let mut underfunded = OrderCtx {
            authorized_cents: 500,
            required_cents: 1_000,
            ledger_entries: 0,
        };
        assert!(matches!(
            fsm.fire_event(
                &mut instance,
                0,
                OrderEvent::AuthorizePayment,
                &mut underfunded
            ),
            Err(FsmEngineError::TransitionRejected { .. })
        ));
        assert_eq!(instance.version(), 0);
        assert_eq!(underfunded.ledger_entries, 0);

        let mut funded = OrderCtx {
            authorized_cents: 1_000,
            required_cents: 1_000,
            ledger_entries: 0,
        };
        let step1 = fsm
            .fire_event(&mut instance, 0, OrderEvent::AuthorizePayment, &mut funded)
            .expect("guard passes");
        assert_eq!(step1.to_state, OrderState::Paid);
        assert_eq!(step1.guard_evaluated, "sufficient_funds");
        assert_eq!(step1.effect_tag, "record_payment_posting");
        assert_eq!(funded.ledger_entries, 1);

        // Stale CAS version must fail cleanly without mutating state
        assert_eq!(
            fsm.fire_event(&mut instance, 0, OrderEvent::DispatchShipment, &mut funded),
            Err(FsmEngineError::VersionConflict {
                expected: 0,
                actual: 1
            })
        );

        let step2 = fsm
            .fire_event(&mut instance, 1, OrderEvent::DispatchShipment, &mut funded)
            .expect("ship");
        let step3 = fsm
            .fire_event(&mut instance, 2, OrderEvent::ConfirmDelivery, &mut funded)
            .expect("deliver");
        assert!(fsm.is_terminal(instance.current_state()));
        assert_ne!(step2.chain_digest_fnv1a64, step3.chain_digest_fnv1a64);
        // Bounded history limit of 2 evicted step1 while retaining step2 and step3
        assert_eq!(instance.audit_trail().len(), 2);
        assert_eq!(instance.audit_trail()[0].to_state, OrderState::Shipped);
        assert_eq!(instance.audit_trail()[1].to_state, OrderState::Delivered);
    }

    #[test]
    fn static_graph_verifier_catches_unreachable_and_unmarked_dead_end_states() {
        assert!(matches!(
            FsmRuntimeLimits::new(0),
            Err(FsmEngineError::InvalidHistoryLimit(0))
        ));

        // 1. Unreachable `OrphanedGhost` state must fail static verification
        let unreachable_err =
            GuardedStateMachine::<OrderState, OrderEvent, OrderCtx>::build_verified(
                OrderState::PendingPayment,
                [
                    OrderState::PendingPayment,
                    OrderState::Cancelled,
                    OrderState::OrphanedGhost,
                ],
                [OrderState::Cancelled, OrderState::OrphanedGhost],
                vec![FsmTransitionRule::unguarded(
                    OrderState::PendingPayment,
                    OrderEvent::CancelOrder,
                    OrderState::Cancelled,
                )],
                FsmRuntimeLimits::default(),
            );
        assert!(matches!(
            unreachable_err,
            Err(FsmEngineError::UnreachableStatesDetected(ref v)) if v == &vec!["OrphanedGhost".to_string()]
        ));

        // 2. Non-terminal state `Paid` without outgoing transitions must fail static verification
        let dead_end_err = GuardedStateMachine::<OrderState, OrderEvent, OrderCtx>::build_verified(
            OrderState::PendingPayment,
            [OrderState::PendingPayment, OrderState::Paid],
            [],
            vec![FsmTransitionRule::unguarded(
                OrderState::PendingPayment,
                OrderEvent::AuthorizePayment,
                OrderState::Paid,
            )],
            FsmRuntimeLimits::default(),
        );
        assert!(matches!(
            dead_end_err,
            Err(FsmEngineError::UnmarkedDeadEndStatesDetected(ref v)) if v == &vec!["Paid".to_string()]
        ));
    }
}
