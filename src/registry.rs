//! Typed singleton registry (std only; decision 0017 — the JigsawFlow registry
//! primitive without the `singleton-registry` crate, per decision 0003).
//!
//! One instance per type; registration never resolves; re-registration atomically
//! replaces the stored value (hot-swap points are explicit; existing `Arc` holders keep
//! their reference). Missing capabilities are a normal `None` — the consumer owns the
//! degradation decision, nothing panics.

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};

#[derive(Default)]
pub struct Registry {
    slots: RwLock<HashMap<TypeId, Arc<dyn Any + Send + Sync>>>,
}

impl Registry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register (or replace) the singleton for type `T` (e.g. `Arc<dyn FileSystem>`).
    pub fn register<T: Send + Sync + 'static>(&self, value: T) {
        let mut slots = self
            .slots
            .write()
            .unwrap_or_else(|poison| poison.into_inner());
        slots.insert(TypeId::of::<T>(), Arc::new(value));
    }

    /// Look up the singleton for type `T`. `None` means the capability is not registered
    /// — the caller degrades with a logged/typed error, never a panic.
    pub fn get<T: Clone + Send + Sync + 'static>(&self) -> Option<T> {
        let slots = self
            .slots
            .read()
            .unwrap_or_else(|poison| poison.into_inner());
        slots
            .get(&TypeId::of::<T>())
            .and_then(|slot| (**slot).downcast_ref::<T>())
            .cloned()
    }

    #[cfg(test)]
    pub fn has<T: Send + Sync + 'static>(&self) -> bool {
        let slots = self
            .slots
            .read()
            .unwrap_or_else(|poison| poison.into_inner());
        slots.contains_key(&TypeId::of::<T>())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    trait Greeter: Send + Sync {
        fn greet(&self) -> String;
    }

    struct Hello;
    impl Greeter for Hello {
        fn greet(&self) -> String {
            "hello".into()
        }
    }

    struct Hi;
    impl Greeter for Hi {
        fn greet(&self) -> String {
            "hi".into()
        }
    }

    #[test]
    fn registers_resolves_replaces_and_reports_absence() {
        let registry = Registry::new();
        assert!(registry.get::<Arc<dyn Greeter>>().is_none());
        assert!(!registry.has::<Arc<dyn Greeter>>());

        registry.register::<Arc<dyn Greeter>>(Arc::new(Hello));
        assert!(registry.has::<Arc<dyn Greeter>>());
        let first = registry.get::<Arc<dyn Greeter>>().unwrap();
        assert_eq!(first.greet(), "hello");

        // hot-swap: new lookups see the replacement, the old Arc holder keeps working
        registry.register::<Arc<dyn Greeter>>(Arc::new(Hi));
        let second = registry.get::<Arc<dyn Greeter>>().unwrap();
        assert_eq!(second.greet(), "hi");
        assert_eq!(first.greet(), "hello");
    }
}
