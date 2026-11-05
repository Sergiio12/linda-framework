//! Clean Architecture Saga orchestrator with reverse-order compensating actions.
//!
//! Coordinates multi-step workflows across repositories, caches, and external
//! gateways where a single ACID database transaction is not available. When a
//! forward step fails or the [`ExecutionContext`] deadline expires, previously
//! completed steps are compensated in strict reverse (`LIFO`) order and captured
//! in an auditable [`SagaExecutionReport`].

use crate::architecture::{Clock, DomainError, ExecutionContext, SystemClock};

/// High-level outcome of executing a [`SagaOrchestrator`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SagaOutcome {
    /// Every forward step succeeded in order.
    Completed,
    /// A forward step failed and all prior completed steps were compensated cleanly.
    Compensated,
    /// A forward step failed and one or more compensating actions also reported an error.
    CompensationFailed,
}

/// Auditable failure detail recorded for a failed compensation step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SagaStepFailure {
    /// Step identifier that failed.
    pub step_name: String,
    /// Structured [`DomainError`] returned by the step.
    pub error: DomainError,
}

/// Complete execution report produced by [`SagaOrchestrator::execute`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SagaExecutionReport {
    /// Overall saga terminal state.
    pub outcome: SagaOutcome,
    /// Forward steps that completed before termination (in execution order).
    pub completed_steps: Vec<String>,
    /// Compensating steps that succeeded (in reverse execution order).
    pub compensated_steps: Vec<String>,
    /// Name of the forward step that triggered rollback, if any.
    pub failed_step: Option<String>,
    /// Error returned by [`Self::failed_step`], if any.
    pub primary_error: Option<DomainError>,
    /// Any errors encountered while running reverse compensations.
    pub compensation_errors: Vec<SagaStepFailure>,
    /// Elapsed wall-clock time in milliseconds according to the supplied [`Clock`].
    pub duration_millis: u64,
}

impl SagaExecutionReport {
    /// Returns `true` iff every forward step succeeded (`SagaOutcome::Completed`).
    pub const fn is_completed(&self) -> bool {
        matches!(self.outcome, SagaOutcome::Completed)
    }
}

/// Single forward + compensating step participating in a [`SagaOrchestrator`].
pub trait SagaStep<S>: Send + Sync {
    /// Stable step name for tracing, metrics, and audit reports.
    fn name(&self) -> &'static str;

    /// Performs the forward action, mutating workflow `state`.
    fn execute(&self, ctx: &ExecutionContext, state: &mut S) -> Result<(), DomainError>;

    /// Reverses the side effects of [`Self::execute`] when a downstream step fails.
    fn compensate(&self, ctx: &ExecutionContext, state: &mut S) -> Result<(), DomainError>;
}

/// Closure-backed [`SagaStep`] builder for concise use-case orchestration.
pub struct FnSagaStep<F, C> {
    name: &'static str,
    forward: F,
    compensate: C,
}

impl<F, C> FnSagaStep<F, C> {
    /// Creates a saga step from forward and compensating closures.
    pub const fn new(name: &'static str, forward: F, compensate: C) -> Self {
        Self {
            name,
            forward,
            compensate,
        }
    }
}

impl<S, F, C> SagaStep<S> for FnSagaStep<F, C>
where
    F: Fn(&ExecutionContext, &mut S) -> Result<(), DomainError> + Send + Sync,
    C: Fn(&ExecutionContext, &mut S) -> Result<(), DomainError> + Send + Sync,
{
    fn name(&self) -> &'static str {
        self.name
    }

    fn execute(&self, ctx: &ExecutionContext, state: &mut S) -> Result<(), DomainError> {
        (self.forward)(ctx, state)
    }

    fn compensate(&self, ctx: &ExecutionContext, state: &mut S) -> Result<(), DomainError> {
        (self.compensate)(ctx, state)
    }
}

/// Ordered coordinator running [`SagaStep`]s with automatic LIFO compensation.
pub struct SagaOrchestrator<S> {
    saga_name: String,
    steps: Vec<Box<dyn SagaStep<S>>>,
}

impl<S> SagaOrchestrator<S> {
    /// Creates an empty saga orchestrator identified by `saga_name`.
    pub fn new(saga_name: impl Into<String>) -> Self {
        Self {
            saga_name: saga_name.into(),
            steps: Vec::new(),
        }
    }

    /// Appends a typed [`SagaStep`] to the workflow pipeline.
    pub fn add_step<T: SagaStep<S> + 'static>(mut self, step: T) -> Self {
        self.steps.push(Box::new(step));
        self
    }

    /// Appends a closure-based forward + compensating step.
    pub fn step<F, C>(self, name: &'static str, forward: F, compensate: C) -> Self
    where
        F: Fn(&ExecutionContext, &mut S) -> Result<(), DomainError> + Send + Sync + 'static,
        C: Fn(&ExecutionContext, &mut S) -> Result<(), DomainError> + Send + Sync + 'static,
    {
        self.add_step(FnSagaStep::new(name, forward, compensate))
    }

    /// Identifier of this saga definition.
    pub fn name(&self) -> &str {
        &self.saga_name
    }

    /// Number of registered steps.
    pub fn len(&self) -> usize {
        self.steps.len()
    }

    /// Returns `true` when no steps have been added.
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// Executes the saga using [`SystemClock`].
    pub fn execute(&self, ctx: &ExecutionContext, state: &mut S) -> SagaExecutionReport {
        self.execute_with_clock(ctx, state, &SystemClock)
    }

    /// Executes the saga using a deterministic [`Clock`] (ideal for unit tests).
    pub fn execute_with_clock(
        &self,
        ctx: &ExecutionContext,
        state: &mut S,
        clock: &dyn Clock,
    ) -> SagaExecutionReport {
        let started_millis = clock.now_millis();
        let mut completed_indices: Vec<usize> = Vec::with_capacity(self.steps.len());
        let mut completed_steps: Vec<String> = Vec::with_capacity(self.steps.len());

        for (idx, step) in self.steps.iter().enumerate() {
            let step_result = ctx
                .verify_deadline(clock.now_millis())
                .and_then(|()| step.execute(ctx, state));

            match step_result {
                Ok(()) => {
                    completed_indices.push(idx);
                    completed_steps.push(step.name().to_owned());
                }
                Err(primary_err) => {
                    let mut compensated_steps = Vec::with_capacity(completed_indices.len());
                    let mut compensation_errors = Vec::new();

                    // Compensate completed steps in strict LIFO order, continuing even if
                    // one compensation fails so earlier resources are still released.
                    for &done_idx in completed_indices.iter().rev() {
                        let done_step = &self.steps[done_idx];
                        match done_step.compensate(ctx, state) {
                            Ok(()) => compensated_steps.push(done_step.name().to_owned()),
                            Err(comp_err) => compensation_errors.push(SagaStepFailure {
                                step_name: done_step.name().to_owned(),
                                error: comp_err,
                            }),
                        }
                    }

                    let outcome = if compensation_errors.is_empty() {
                        SagaOutcome::Compensated
                    } else {
                        SagaOutcome::CompensationFailed
                    };

                    return SagaExecutionReport {
                        outcome,
                        completed_steps,
                        compensated_steps,
                        failed_step: Some(step.name().to_owned()),
                        primary_error: Some(primary_err),
                        compensation_errors,
                        duration_millis: clock.now_millis().saturating_sub(started_millis),
                    };
                }
            }
        }

        SagaExecutionReport {
            outcome: SagaOutcome::Completed,
            completed_steps,
            compensated_steps: Vec::new(),
            failed_step: None,
            primary_error: None,
            compensation_errors: Vec::new(),
            duration_millis: clock.now_millis().saturating_sub(started_millis),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::architecture::FixedClock;

    #[derive(Debug, Default, PartialEq, Eq)]
    struct OrderCheckoutState {
        inventory_reserved: bool,
        payment_authorized: bool,
        shipment_booked: bool,
        audit_trail: Vec<String>,
    }

    #[test]
    fn saga_compensates_in_strict_reverse_lifo_order_when_downstream_step_fails() {
        let saga = SagaOrchestrator::<OrderCheckoutState>::new("order-checkout")
            .step(
                "reserve_inventory",
                |_ctx, s| {
                    s.inventory_reserved = true;
                    s.audit_trail.push("fwd:inventory".into());
                    Ok(())
                },
                |_ctx, s| {
                    s.inventory_reserved = false;
                    s.audit_trail.push("comp:inventory".into());
                    Ok(())
                },
            )
            .step(
                "authorize_payment",
                |_ctx, s| {
                    s.payment_authorized = true;
                    s.audit_trail.push("fwd:payment".into());
                    Ok(())
                },
                |_ctx, s| {
                    s.payment_authorized = false;
                    s.audit_trail.push("comp:payment".into());
                    Ok(())
                },
            )
            .step(
                "book_shipment",
                |_ctx, _s| {
                    Err(DomainError::unavailable(
                        "carrier.down",
                        "Carrier API timed out",
                    ))
                },
                |_ctx, s| {
                    s.shipment_booked = false;
                    s.audit_trail.push("comp:shipment".into());
                    Ok(())
                },
            );

        let mut state = OrderCheckoutState::default();
        let clock = FixedClock::new(10_000);
        let ctx = ExecutionContext::new("corr-saga-1");
        let report = saga.execute_with_clock(&ctx, &mut state, &clock);

        assert_eq!(report.outcome, SagaOutcome::Compensated);
        assert!(!report.is_completed());
        assert_eq!(
            report.completed_steps,
            vec!["reserve_inventory", "authorize_payment"]
        );
        assert_eq!(
            report.compensated_steps,
            vec!["authorize_payment", "reserve_inventory"]
        );
        assert_eq!(report.failed_step.as_deref(), Some("book_shipment"));
        assert!(!state.inventory_reserved);
        assert!(!state.payment_authorized);
        assert_eq!(
            state.audit_trail,
            vec![
                "fwd:inventory",
                "fwd:payment",
                "comp:payment",
                "comp:inventory"
            ]
        );
    }

    #[test]
    fn saga_completes_cleanly_and_aborts_on_expired_execution_deadline() {
        let saga = SagaOrchestrator::<Vec<&'static str>>::new("two-step")
            .step(
                "step_one",
                |_ctx, log| {
                    log.push("one");
                    Ok(())
                },
                |_ctx, log| {
                    log.push("undo_one");
                    Ok(())
                },
            )
            .step(
                "step_two",
                |_ctx, log| {
                    log.push("two");
                    Ok(())
                },
                |_ctx, log| {
                    log.push("undo_two");
                    Ok(())
                },
            );

        let mut ok_log = Vec::new();
        let ok_report = saga.execute_with_clock(
            &ExecutionContext::new("ok").with_deadline(5_000),
            &mut ok_log,
            &FixedClock::new(4_000),
        );
        assert!(ok_report.is_completed());
        assert_eq!(ok_log, vec!["one", "two"]);

        let mut expired_log = Vec::new();
        let expired_report = saga.execute_with_clock(
            &ExecutionContext::new("expired").with_deadline(3_000),
            &mut expired_log,
            &FixedClock::new(4_000),
        );
        assert_eq!(expired_report.outcome, SagaOutcome::Compensated);
        assert_eq!(expired_report.failed_step.as_deref(), Some("step_one"));
        assert!(expired_log.is_empty());
    }
}
