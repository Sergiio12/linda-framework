//! Type-keyed application events.
//!
//! Any `'static` value can be published as an event; listeners subscribe by the
//! exact event type and receive a shared reference when it is published. The bus
//! is shared through [`ApplicationContext::event_bus`](crate::ApplicationContext::event_bus)
//! so every bean built from the same context observes the same registrations.
//!
//! Design notes:
//!
//! - **Exact types.** Dispatch matches the concrete type only: a listener for
//!   `AnimalCreated` does not receive `PetCreated`. Hierarchy dispatch (Spring's
//!   superclass listeners) is intentionally absent because Rust has no runtime
//!   subtyping; wrapping shared payloads in one enum is the idiomatic alternative.
//! - **Registration order.** Listeners of the same type run in the order they
//!   subscribed. Subscribing from inside a listener is allowed and appends to the
//!   end of the list, so the currently running publish is unaffected.
//! - **Infallible handlers.** Handlers return nothing and are expected to handle
//!   their own errors, so a publish cannot fail halfway. A panicking handler
//!   aborts the remaining handlers of that publish and propagates to the caller.
//! - **Counters survive closure.** Per-type publication and listener counts stay
//!   available after subscriptions drop, which is what `/actuator/events` reports.
//!
//! ```
//! use linda_core::{ApplicationContext, Environment};
//!
//! struct PetCreated {
//!     name: String,
//! }
//!
//! let context = ApplicationContext::new(Environment::default());
//! let subscription = context.on_event::<PetCreated>(|event| {
//!     assert_eq!(event.name, "Aurora");
//! });
//!
//! assert_eq!(context.publish_event(PetCreated { name: "Aurora".to_owned() }), 1);
//! drop(subscription);
//! assert_eq!(context.publish_event(PetCreated { name: "Bruno".to_owned() }), 0);
//! ```

use parking_lot::RwLock;
use std::any::{type_name, Any, TypeId};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::SystemTime;

/// Identifier assigned to a listener when it subscribes.
///
/// Identifiers start at one for each event type and are unique within the bus,
/// which makes them usable as log or diagnostics keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EventListenerId(u64);

impl EventListenerId {
    /// Numeric identifier, stable for the lifetime of the bus.
    pub fn get(self) -> u64 {
        self.0
    }
}

impl std::fmt::Display for EventListenerId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(formatter)
    }
}

/// Snapshot of one event type known to the bus.
///
/// Types appear here as soon as they are subscribed to or published, and stay
/// until the process ends, so the numbers are cumulative rather than a live view
/// of the current listeners.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventDescription {
    /// Rust type name of the event, e.g. `petclinic_rust::PetCreated`.
    pub type_name: &'static str,
    /// Listeners currently subscribed to this type.
    pub listeners: usize,
    /// Times this type has been published, including publishes without listeners.
    pub publications: u64,
}

type ErasedListener = Box<dyn Fn(&dyn Any) + Send + Sync>;

struct ListenerSet {
    type_name: &'static str,
    next_id: u64,
    publications: u64,
    // `Arc` so a publish can clone the list and release the lock before running
    // user code; that keeps handlers free to subscribe, publish, or query the bus.
    handlers: Vec<(EventListenerId, Arc<ErasedListener>)>,
}

impl ListenerSet {
    fn new(type_name: &'static str) -> Self {
        Self {
            type_name,
            next_id: 0,
            publications: 0,
            handlers: Vec::new(),
        }
    }

    fn add(&mut self, handler: ErasedListener) -> EventListenerId {
        self.next_id += 1;
        let id = EventListenerId(self.next_id);
        self.handlers.push((id, Arc::new(handler)));
        id
    }

    fn remove(&mut self, id: EventListenerId) {
        self.handlers.retain(|(listener_id, _)| *listener_id != id);
    }
}

#[derive(Default)]
struct EventBusInner {
    listeners: RwLock<HashMap<TypeId, ListenerSet>>,
}

/// Cloneable, thread-safe registry of typed event listeners.
///
/// Clones share the same registrations, so a bus handed to a bean observes
/// listeners subscribed through the application context and vice versa.
#[derive(Clone, Default)]
pub struct EventBus {
    inner: Arc<EventBusInner>,
}

impl std::fmt::Debug for EventBus {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("EventBus")
            .field("types", &self.published_events().len())
            .finish()
    }
}

impl EventBus {
    /// Creates an empty bus.
    pub fn new() -> Self {
        Self::default()
    }

    /// Subscribes `handler` to events of type `E`.
    ///
    /// The returned [`EventSubscription`] keeps the listener registered; dropping
    /// it (or calling [`EventSubscription::cancel`]) unsubscribes immediately.
    /// Handlers run in subscription order.
    pub fn subscribe<E>(&self, handler: impl Fn(&E) + Send + Sync + 'static) -> EventSubscription
    where
        E: 'static,
    {
        let erased: ErasedListener = Box::new(move |event: &dyn Any| {
            if let Some(event) = event.downcast_ref::<E>() {
                handler(event);
            }
        });
        let type_id = TypeId::of::<E>();
        let mut listeners = self.inner.listeners.write();
        let set = listeners
            .entry(type_id)
            .or_insert_with(|| ListenerSet::new(type_name::<E>()));
        let listener_id = set.add(erased);
        EventSubscription {
            bus: self.clone(),
            type_id,
            listener_id,
        }
    }

    /// Publishes `event` to every listener of its exact type.
    ///
    /// Returns how many listeners were invoked, which is zero when nothing is
    /// subscribed. The publication is recorded either way.
    pub fn publish<E: 'static>(&self, event: E) -> usize {
        let type_id = TypeId::of::<E>();
        let handlers = {
            let mut listeners = self.inner.listeners.write();
            let set = listeners
                .entry(type_id)
                .or_insert_with(|| ListenerSet::new(type_name::<E>()));
            set.publications += 1;
            set.handlers
                .iter()
                .map(|(_, handler)| Arc::clone(handler))
                .collect::<Vec<_>>()
        };
        for handler in &handlers {
            handler(&event);
        }
        handlers.len()
    }

    /// Number of listeners currently subscribed to `E`.
    pub fn listener_count<E: 'static>(&self) -> usize {
        self.inner
            .listeners
            .read()
            .get(&TypeId::of::<E>())
            .map_or(0, |set| set.handlers.len())
    }

    /// Times `E` has been published through this bus.
    pub fn publication_count<E: 'static>(&self) -> u64 {
        self.inner
            .listeners
            .read()
            .get(&TypeId::of::<E>())
            .map_or(0, |set| set.publications)
    }

    /// Every event type known to the bus, sorted by Rust type name.
    pub fn published_events(&self) -> Vec<EventDescription> {
        let mut descriptions = self
            .inner
            .listeners
            .read()
            .values()
            .map(|set| EventDescription {
                type_name: set.type_name,
                listeners: set.handlers.len(),
                publications: set.publications,
            })
            .collect::<Vec<_>>();
        descriptions.sort_by_key(|description| description.type_name);
        descriptions
    }

    /// Unsubscribes every listener while keeping the recorded counters.
    ///
    /// [`ApplicationContext::close`](crate::ApplicationContext::close) clears the
    /// bus after publishing [`ApplicationClosed`], so closures captured by
    /// handlers are released when the application stops.
    pub fn clear(&self) {
        for set in self.inner.listeners.write().values_mut() {
            set.handlers.clear();
        }
    }

    fn unsubscribe(&self, type_id: TypeId, listener_id: EventListenerId) {
        if let Some(set) = self.inner.listeners.write().get_mut(&type_id) {
            set.remove(listener_id);
        }
    }
}

/// Handle returned by [`EventBus::subscribe`].
///
/// The listener stays registered for as long as the subscription is alive. Store
/// it next to the component that owns the handler, or call
/// [`EventSubscription::cancel`] once it is no longer needed.
#[derive(Debug)]
pub struct EventSubscription {
    bus: EventBus,
    type_id: TypeId,
    listener_id: EventListenerId,
}

impl EventSubscription {
    /// Identifier of this listener within the bus.
    pub fn listener_id(&self) -> EventListenerId {
        self.listener_id
    }

    /// Unsubscribes eagerly; dropping without calling this has the same effect.
    pub fn cancel(self) {}
}

impl Drop for EventSubscription {
    fn drop(&mut self) {
        self.bus.unsubscribe(self.type_id, self.listener_id);
    }
}

/// Published by [`ApplicationContext::start`](crate::ApplicationContext::start).
///
/// Mirrors Spring Boot's `ApplicationStartedEvent`: it fires once the dependency
/// graph has been validated and the context is running, which makes it the right
/// hook for cache warm-ups, health announcements, or startup logging.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplicationStarted {
    /// Active profiles reported by the context environment.
    pub profiles: Vec<String>,
    /// Wall-clock instant of the transition to the running phase.
    pub started_at: SystemTime,
}

impl ApplicationStarted {
    /// Creates the event for the given profiles, stamping the current time.
    pub fn now(profiles: Vec<String>) -> Self {
        Self {
            profiles,
            started_at: SystemTime::now(),
        }
    }
}

/// Published by [`ApplicationContext::close`](crate::ApplicationContext::close).
///
/// Mirrors Spring Boot's `ContextClosedEvent`. It fires once per context, not on
/// repeated `close()` calls, and after it all listeners are cleared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplicationClosed {
    /// Wall-clock instant of the transition to the stopped phase.
    pub closed_at: SystemTime,
}

impl ApplicationClosed {
    /// Creates the event, stamping the current time.
    pub fn now() -> Self {
        Self {
            closed_at: SystemTime::now(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    #[derive(Debug, PartialEq, Eq)]
    struct PetCreated {
        name: String,
    }

    struct PetDeleted;

    #[test]
    fn invokes_matching_listeners_in_registration_order() {
        let bus = EventBus::new();
        let order = Arc::new(Mutex::new(Vec::new()));

        let first = {
            let order = Arc::clone(&order);
            bus.subscribe::<PetCreated>(move |event| {
                order
                    .lock()
                    .expect("order lock")
                    .push(format!("first:{}", event.name));
            })
        };
        let second = {
            let order = Arc::clone(&order);
            bus.subscribe::<PetCreated>(move |event| {
                order
                    .lock()
                    .expect("order lock")
                    .push(format!("second:{}", event.name));
            })
        };
        let ignored = bus.subscribe::<PetDeleted>(|_| {
            panic!("listeners only receive their exact event type");
        });

        let invoked = bus.publish(PetCreated {
            name: "Aurora".to_owned(),
        });

        assert_eq!(invoked, 2);
        assert_eq!(
            *order.lock().expect("order lock"),
            vec!["first:Aurora".to_owned(), "second:Aurora".to_owned()]
        );
        assert_eq!(bus.publication_count::<PetCreated>(), 1);
        assert_eq!(bus.publication_count::<PetDeleted>(), 0);
        drop((first, second, ignored));
    }

    #[test]
    fn counts_publications_without_listeners() {
        let bus = EventBus::new();
        assert_eq!(bus.publish(PetDeleted), 0);
        assert_eq!(bus.publish(PetDeleted), 0);
        assert_eq!(bus.listener_count::<PetDeleted>(), 0);
        assert_eq!(bus.publication_count::<PetDeleted>(), 2);
    }

    #[test]
    fn dropping_a_subscription_unsubscribes() {
        let bus = EventBus::new();
        let seen = Arc::new(AtomicUsize::new(0));
        let subscription = {
            let seen = Arc::clone(&seen);
            bus.subscribe::<PetDeleted>(move |_| {
                seen.fetch_add(1, Ordering::Relaxed);
            })
        };

        assert_eq!(bus.publish(PetDeleted), 1);
        let listener_id = subscription.listener_id();
        assert_eq!(listener_id.get(), 1);
        subscription.cancel();
        assert_eq!(bus.publish(PetDeleted), 0);
        assert_eq!(seen.load(Ordering::Relaxed), 1);
        assert_eq!(bus.listener_count::<PetDeleted>(), 0);
    }

    #[test]
    fn listeners_may_subscribe_and_publish_during_a_publish() {
        let bus = EventBus::new();
        let seen = Arc::new(Mutex::new(Vec::new()));
        // Dropping a subscription unsubscribes, so the listener subscribed while
        // another publication is running has to be kept alive somewhere.
        let nested: Arc<Mutex<Vec<EventSubscription>>> = Arc::new(Mutex::new(Vec::new()));
        let chained = {
            let seen = Arc::clone(&seen);
            let nested = Arc::clone(&nested);
            // The listener owns its own handle: the outer `bus` keeps being used
            // by the assertions below, and a closure cannot move a value that the
            // `subscribe` call itself borrows.
            let listener_bus = bus.clone();
            bus.subscribe::<PetCreated>(move |event| {
                seen.lock().expect("seen lock").push(event.name.clone());
                let seen = Arc::clone(&seen);
                let subscription = listener_bus.subscribe::<PetCreated>(move |nested| {
                    seen.lock()
                        .expect("seen lock")
                        .push(format!("nested:{}", nested.name));
                });
                nested.lock().expect("nested lock").push(subscription);
                // Publishing reentrantly must not deadlock either.
                assert_eq!(listener_bus.publish(PetDeleted), 0);
            })
        };

        assert_eq!(
            bus.publish(PetCreated {
                name: "Bruno".to_owned()
            }),
            1
        );
        assert_eq!(
            bus.publish(PetCreated {
                name: "Chispa".to_owned()
            }),
            2
        );
        assert_eq!(
            *seen.lock().expect("seen lock"),
            vec![
                "Bruno".to_owned(),
                "Chispa".to_owned(),
                "nested:Chispa".to_owned(),
            ]
        );
        drop(chained);
    }

    #[test]
    fn clones_share_registrations_and_describe_events() {
        let bus = EventBus::new();
        let clone = bus.clone();
        let subscription = clone.subscribe::<PetCreated>(|_| {});
        clone.publish(PetDeleted);

        assert_eq!(bus.listener_count::<PetCreated>(), 1);
        let descriptions = bus.published_events();
        assert_eq!(descriptions.len(), 2);
        assert_eq!(descriptions[0].listeners, 1);
        assert_eq!(descriptions[0].publications, 0);
        assert!(descriptions[0].type_name.ends_with("PetCreated"));
        assert_eq!(descriptions[1].listeners, 0);
        assert_eq!(descriptions[1].publications, 1);

        bus.clear();
        assert_eq!(bus.listener_count::<PetCreated>(), 0);
        assert_eq!(bus.publication_count::<PetDeleted>(), 1);
        drop(subscription);
    }

    #[test]
    fn lifecycle_events_are_comparable_and_stamped() {
        let started = ApplicationStarted::now(vec!["dev".to_owned()]);
        assert_eq!(started.profiles, vec!["dev".to_owned()]);
        assert!(started.started_at <= SystemTime::now());
        assert_eq!(started.clone(), started);
        let closed = ApplicationClosed::now();
        assert!(closed.closed_at <= SystemTime::now());
    }
}
