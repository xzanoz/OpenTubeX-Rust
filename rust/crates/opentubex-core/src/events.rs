//! `DOMException`, `Event`, `EventTarget`, `AbortController` and
//! `AbortSignal`, ported from `src/tvos/runtime/events.js`.
//!
//! The caller owns the actual listener functions, the clock and the timers:
//! a listener is an ID the caller maps back to its function, dispatch and
//! abort call back into the caller for each listener in order, and
//! `AbortSignal.timeout` is a reason plus a delay for the caller's timer.
//! Targets and signals live in one [`EventSystem`] arena so that an abort
//! can remove registrations on other targets, as the JavaScript does.
//! The unit tests mirror the abort cases in `tests/unit/tvos-runtime.test.mjs`
//! and the dispatch rules of the source.

/// A `DOMException`: a message, a name, and the legacy numeric code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DomException {
    pub message: String,
    pub name: String,
}

impl DomException {
    pub fn new(message: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            name: name.into(),
        }
    }

    pub fn code(&self) -> u32 {
        match self.name.as_str() {
            "IndexSizeError" => 1,
            "HierarchyRequestError" => 3,
            "NotFoundError" => 8,
            "NotSupportedError" => 9,
            "InvalidStateError" => 11,
            "SyntaxError" => 12,
            "InvalidAccessError" => 15,
            "AbortError" => 20,
            "TimeoutError" => 23,
            "DataCloneError" => 25,
            _ => 0,
        }
    }
}

impl Default for DomException {
    fn default() -> Self {
        Self::new("", "Error")
    }
}

/// An abort reason: the default `AbortError`, another exception, or any
/// other value the caller aborted with, carried as text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AbortReason {
    Dom(DomException),
    Value(String),
}

impl AbortReason {
    /// The reason `AbortController.abort()` uses without an argument.
    pub fn aborted() -> Self {
        Self::Dom(DomException::new(
            "This operation was aborted",
            "AbortError",
        ))
    }

    /// The reason `AbortSignal.timeout` aborts with once the caller's timer
    /// for the delay fires.
    pub fn timeout() -> Self {
        Self::Dom(DomException::new(
            "The operation timed out.",
            "TimeoutError",
        ))
    }
}

/// Identifies an event target in an [`EventSystem`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TargetId(pub usize);

/// Identifies an abort signal in an [`EventSystem`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SignalId(pub usize);

/// Identifies a listener function, which stays with the caller. Adding the
/// same ID for the same type again is a no-op, as in JavaScript.
pub type ListenerId = u64;

/// Identifies one registration of a listener.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RegistrationId(pub u64);

/// An `Event`. `target` and `current_target` are arena IDs; `time_stamp_ms`
/// is the caller's `Date.now()`.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub event_type: String,
    pub bubbles: bool,
    pub cancelable: bool,
    pub default_prevented: bool,
    pub time_stamp_ms: f64,
    pub target: Option<TargetId>,
    pub current_target: Option<TargetId>,
    stopped: bool,
}

impl Event {
    pub fn new(
        event_type: impl Into<String>,
        bubbles: bool,
        cancelable: bool,
        now_ms: f64,
    ) -> Self {
        Self {
            event_type: event_type.into(),
            bubbles,
            cancelable,
            default_prevented: false,
            time_stamp_ms: now_ms,
            target: None,
            current_target: None,
            stopped: false,
        }
    }

    pub fn prevent_default(&mut self) {
        if self.cancelable {
            self.default_prevented = true;
        }
    }

    /// There is no propagation path in this runtime, so this does nothing.
    pub fn stop_propagation(&mut self) {}

    pub fn stop_immediate_propagation(&mut self) {
        self.stopped = true;
    }
}

/// A `CustomEvent`: an event plus a detail value, `None` for the JavaScript
/// `null` default.
#[derive(Debug, Clone, PartialEq)]
pub struct CustomEvent {
    pub event: Event,
    pub detail: Option<String>,
}

impl CustomEvent {
    pub fn new(
        event_type: impl Into<String>,
        detail: Option<String>,
        bubbles: bool,
        cancelable: bool,
        now_ms: f64,
    ) -> Self {
        Self {
            event: Event::new(event_type, bubbles, cancelable, now_ms),
            detail,
        }
    }
}

/// What a listener did, as the caller reports it after running it: an error
/// it threw (reported, never stopping the dispatch), listeners it removed,
/// and listeners it added, which this dispatch does not call.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListenerOutcome {
    pub error: Option<String>,
    pub remove: Vec<(String, ListenerId)>,
    pub add: Vec<AddListener>,
}

/// A listener added from inside a listener.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddListener {
    pub event_type: String,
    pub listener: ListenerId,
    pub once: bool,
    pub signal: Option<SignalId>,
}

/// The result of a dispatch: `not_prevented` is the JavaScript return value,
/// and `errors` are what `reportError` would have logged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DispatchResult {
    pub not_prevented: bool,
    pub errors: Vec<String>,
}

/// An internal abort step, run before the signal's abort listeners. Removing
/// a registration is what an `addEventListener` signal option registers;
/// a custom step is an ID the caller maps back to its function.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AbortAlgorithm {
    RemoveRegistration {
        target: TargetId,
        registration: RegistrationId,
    },
    RemoveSignalRegistration {
        signal: SignalId,
        registration: RegistrationId,
    },
    Custom(u64),
}

#[derive(Debug, Clone)]
struct Registration {
    id: RegistrationId,
    event_type: String,
    listener: ListenerId,
    once: bool,
    /// The signal whose abort removes this registration, if any.
    detach_from: Option<SignalId>,
}

#[derive(Debug, Default)]
struct Target {
    listeners: Vec<Registration>,
    /// The `on<type>` handler properties, by event type.
    handlers: Vec<(String, ListenerId)>,
}

#[derive(Debug, Default)]
struct Signal {
    aborted: bool,
    reason: Option<AbortReason>,
    listeners: Vec<Registration>,
    onabort: Option<ListenerId>,
    dependents: Vec<SignalId>,
    sources: Vec<SignalId>,
    algorithms: Vec<AbortAlgorithm>,
}

/// Every event target and abort signal of one runtime.
#[derive(Debug, Default)]
pub struct EventSystem {
    targets: Vec<Target>,
    signals: Vec<Signal>,
    next_registration: u64,
}

impl EventSystem {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn new_target(&mut self) -> TargetId {
        self.targets.push(Target::default());
        TargetId(self.targets.len() - 1)
    }

    pub fn new_signal(&mut self) -> SignalId {
        self.signals.push(Signal::default());
        SignalId(self.signals.len() - 1)
    }

    /// `AbortSignal.abort(reason)`: a signal that is already aborted.
    pub fn aborted_signal(&mut self, reason: Option<AbortReason>) -> SignalId {
        let signal = self.new_signal();
        self.abort(
            signal,
            reason,
            &mut |_, _| ListenerOutcome::default(),
            &mut |_| None,
        );
        signal
    }

    pub fn is_aborted(&self, signal: SignalId) -> bool {
        self.signals[signal.0].aborted
    }

    pub fn reason(&self, signal: SignalId) -> Option<&AbortReason> {
        self.signals[signal.0].reason.as_ref()
    }

    /// `throwIfAborted`: the reason, once aborted.
    pub fn throw_if_aborted(&self, signal: SignalId) -> Result<(), AbortReason> {
        match &self.signals[signal.0].reason {
            Some(reason) if self.signals[signal.0].aborted => Err(reason.clone()),
            _ => Ok(()),
        }
    }

    /// Sets or clears the `on<type>` handler property of a target.
    pub fn set_handler(&mut self, target: TargetId, event_type: &str, handler: Option<ListenerId>) {
        let handlers = &mut self.targets[target.0].handlers;
        handlers.retain(|(kind, _)| kind != event_type);
        if let Some(handler) = handler {
            handlers.push((event_type.to_string(), handler));
        }
    }

    /// Sets or clears a signal's `onabort` handler.
    pub fn set_onabort(&mut self, signal: SignalId, handler: Option<ListenerId>) {
        self.signals[signal.0].onabort = handler;
    }

    fn register(
        &mut self,
        listeners: &mut Vec<Registration>,
        event_type: &str,
        listener: ListenerId,
        once: bool,
    ) -> Option<RegistrationId> {
        if listeners
            .iter()
            .any(|entry| entry.event_type == event_type && entry.listener == listener)
        {
            return None;
        }
        self.next_registration += 1;
        let id = RegistrationId(self.next_registration);
        listeners.push(Registration {
            id,
            event_type: event_type.to_string(),
            listener,
            once,
            detach_from: None,
        });
        Some(id)
    }

    /// `addEventListener` on a target. With a signal, the registration is
    /// removed when the signal aborts, before any abort listener runs; an
    /// already aborted signal registers nothing. Returns whether a new
    /// registration was made.
    pub fn add_event_listener(
        &mut self,
        target: TargetId,
        event_type: &str,
        listener: ListenerId,
        once: bool,
        signal: Option<SignalId>,
    ) -> bool {
        if signal.is_some_and(|signal| self.signals[signal.0].aborted) {
            return false;
        }
        let mut listeners = std::mem::take(&mut self.targets[target.0].listeners);
        let registered = self.register(&mut listeners, event_type, listener, once);
        if let (Some(registration), Some(signal)) = (registered, signal) {
            if let Some(entry) = listeners.iter_mut().find(|entry| entry.id == registration) {
                entry.detach_from = Some(signal);
            }
            // The signal removes this registration, not a later one of the
            // same listener.
            self.signals[signal.0]
                .algorithms
                .push(AbortAlgorithm::RemoveRegistration {
                    target,
                    registration,
                });
        }
        self.targets[target.0].listeners = listeners;
        registered.is_some()
    }

    /// `addEventListener` on a signal itself, for its `abort` event.
    pub fn add_signal_listener(
        &mut self,
        signal: SignalId,
        event_type: &str,
        listener: ListenerId,
        once: bool,
        detach_signal: Option<SignalId>,
    ) -> bool {
        if detach_signal.is_some_and(|detach| self.signals[detach.0].aborted) {
            return false;
        }
        let mut listeners = std::mem::take(&mut self.signals[signal.0].listeners);
        let registered = self.register(&mut listeners, event_type, listener, once);
        if let (Some(registration), Some(detach)) = (registered, detach_signal) {
            if let Some(entry) = listeners.iter_mut().find(|entry| entry.id == registration) {
                entry.detach_from = Some(detach);
            }
            self.signals[detach.0]
                .algorithms
                .push(AbortAlgorithm::RemoveSignalRegistration {
                    signal,
                    registration,
                });
        }
        self.signals[signal.0].listeners = listeners;
        registered.is_some()
    }

    fn remove_signal_registration(&mut self, signal: SignalId, registration: RegistrationId) {
        let listeners = &mut self.signals[signal.0].listeners;
        if let Some(index) = listeners.iter().position(|entry| entry.id == registration) {
            let entry = listeners.remove(index);
            if let Some(detach) = entry.detach_from {
                self.signals[detach.0].algorithms.retain(|algorithm| {
                    *algorithm
                        != AbortAlgorithm::RemoveSignalRegistration {
                            signal,
                            registration,
                        }
                });
            }
        }
    }

    fn remove_registration(&mut self, target: TargetId, registration: RegistrationId) {
        let listeners = &mut self.targets[target.0].listeners;
        if let Some(index) = listeners.iter().position(|entry| entry.id == registration) {
            let entry = listeners.remove(index);
            if let Some(signal) = entry.detach_from {
                self.signals[signal.0].algorithms.retain(|algorithm| {
                    *algorithm
                        != AbortAlgorithm::RemoveRegistration {
                            target,
                            registration,
                        }
                });
            }
        }
    }

    /// `removeEventListener` on a target.
    pub fn remove_event_listener(
        &mut self,
        target: TargetId,
        event_type: &str,
        listener: ListenerId,
    ) {
        if let Some(registration) = self.targets[target.0]
            .listeners
            .iter()
            .find(|entry| entry.event_type == event_type && entry.listener == listener)
            .map(|entry| entry.id)
        {
            self.remove_registration(target, registration);
        }
    }

    /// `removeEventListener` on a signal.
    pub fn remove_signal_listener(
        &mut self,
        signal: SignalId,
        event_type: &str,
        listener: ListenerId,
    ) {
        if let Some(registration) = self.signals[signal.0]
            .listeners
            .iter()
            .find(|entry| entry.event_type == event_type && entry.listener == listener)
            .map(|entry| entry.id)
        {
            self.remove_signal_registration(signal, registration);
        }
    }

    /// Registers an internal abort step. On an aborted signal it never runs,
    /// as in the JavaScript.
    pub fn add_abort_algorithm(&mut self, signal: SignalId, algorithm: AbortAlgorithm) {
        if !self.signals[signal.0].aborted {
            self.signals[signal.0].algorithms.push(algorithm);
        }
    }

    pub fn remove_abort_algorithm(&mut self, signal: SignalId, algorithm: AbortAlgorithm) {
        self.signals[signal.0]
            .algorithms
            .retain(|entry| *entry != algorithm);
    }

    /// `AbortSignal.any(signals)`: aborts with the first aborted source's
    /// reason, or when any source aborts. It depends on the original
    /// signals, so no listener of an intermediate signal can keep the abort
    /// from arriving.
    pub fn any_signal(&mut self, signals: &[SignalId]) -> SignalId {
        let signal = self.new_signal();
        if let Some(aborted) = signals.iter().find(|source| self.signals[source.0].aborted) {
            self.signals[signal.0].aborted = true;
            self.signals[signal.0].reason = self.signals[aborted.0].reason.clone();
            return signal;
        }
        let sources: Vec<SignalId> = signals
            .iter()
            .flat_map(|source| {
                let nested = &self.signals[source.0].sources;
                if nested.is_empty() {
                    vec![*source]
                } else {
                    nested.clone()
                }
            })
            .collect();
        for source in sources {
            if self.signals[signal.0].sources.contains(&source) {
                continue;
            }
            self.signals[signal.0].sources.push(source);
            self.signals[source.0].dependents.push(signal);
        }
        signal
    }

    /// `dispatchEvent`: the `on<type>` handler first, then the listeners in
    /// registration order. `call` runs each listener in the caller.
    pub fn dispatch_event(
        &mut self,
        target: TargetId,
        event: &mut Event,
        call: &mut dyn FnMut(ListenerId, &mut Event) -> ListenerOutcome,
    ) -> DispatchResult {
        if event.target.is_none() {
            event.target = Some(target);
        }
        event.current_target = Some(target);
        let snapshot: Vec<Registration> = self.targets[target.0]
            .listeners
            .iter()
            .filter(|entry| entry.event_type == event.event_type)
            .cloned()
            .collect();
        let handler = self.targets[target.0]
            .handlers
            .iter()
            .find(|(kind, _)| *kind == event.event_type)
            .map(|(_, listener)| *listener);
        let mut errors = Vec::new();
        let mut queue: Vec<Option<Registration>> = handler.map(|_| None).into_iter().collect();
        queue.extend(snapshot.into_iter().map(Some));
        for entry in queue {
            // Removed by an earlier listener of this dispatch.
            if let Some(entry) = &entry {
                let still_registered = self.targets[target.0]
                    .listeners
                    .iter()
                    .any(|current| current.id == entry.id);
                if !still_registered {
                    continue;
                }
                if entry.once {
                    self.remove_registration(target, entry.id);
                }
            }
            let listener = match &entry {
                Some(entry) => entry.listener,
                None => handler.expect("a handler entry has a handler"),
            };
            let outcome = call(listener, event);
            if let Some(error) = outcome.error {
                errors.push(error);
            }
            for (event_type, removed) in outcome.remove {
                self.remove_event_listener(target, &event_type, removed);
            }
            for add in outcome.add {
                self.add_event_listener(
                    target,
                    &add.event_type,
                    add.listener,
                    add.once,
                    add.signal,
                );
            }
            if event.stopped {
                break;
            }
        }
        event.current_target = None;
        event.stopped = false;
        DispatchResult {
            not_prevented: !event.default_prevented,
            errors,
        }
    }

    /// `AbortController.abort(reason)`: every dependent signal is aborted
    /// before any listener runs, internal steps run before the public abort
    /// event, and aborting again does nothing. `call` runs the abort
    /// listeners, `algorithm` the custom internal steps; both report errors
    /// the way `reportError` would log them.
    pub fn abort(
        &mut self,
        signal: SignalId,
        reason: Option<AbortReason>,
        call: &mut dyn FnMut(SignalId, ListenerId) -> ListenerOutcome,
        algorithm: &mut dyn FnMut(u64) -> Option<String>,
    ) -> Vec<String> {
        if self.signals[signal.0].aborted {
            return Vec::new();
        }
        let reason = reason.unwrap_or_else(AbortReason::aborted);
        let mut signals = vec![signal];
        signals.extend(self.signals[signal.0].dependents.iter().copied());
        signals.retain(|entry| !self.signals[entry.0].aborted);
        for entry in &signals {
            let sources = std::mem::take(&mut self.signals[entry.0].sources);
            self.signals[entry.0].aborted = true;
            self.signals[entry.0].reason = Some(reason.clone());
            for source in sources {
                self.signals[source.0]
                    .dependents
                    .retain(|dependent| dependent != entry);
            }
        }
        self.signals[signal.0].dependents.clear();
        let mut errors = Vec::new();
        for entry in signals {
            let algorithms = std::mem::take(&mut self.signals[entry.0].algorithms);
            for step in algorithms {
                match step {
                    AbortAlgorithm::RemoveRegistration {
                        target,
                        registration,
                    } => self.remove_registration(target, registration),
                    AbortAlgorithm::RemoveSignalRegistration {
                        signal,
                        registration,
                    } => self.remove_signal_registration(signal, registration),
                    AbortAlgorithm::Custom(id) => {
                        if let Some(error) = algorithm(id) {
                            errors.push(error);
                        }
                    }
                }
            }
            let snapshot: Vec<Registration> = self.signals[entry.0]
                .listeners
                .iter()
                .filter(|listener| listener.event_type == "abort")
                .cloned()
                .collect();
            let mut queue: Vec<Option<Registration>> = self.signals[entry.0]
                .onabort
                .map(|_| None)
                .into_iter()
                .collect();
            queue.extend(snapshot.into_iter().map(Some));
            for listener in queue {
                if let Some(listener) = &listener {
                    let still_registered = self.signals[entry.0]
                        .listeners
                        .iter()
                        .any(|current| current.id == listener.id);
                    if !still_registered {
                        continue;
                    }
                    if listener.once {
                        self.signals[entry.0]
                            .listeners
                            .retain(|current| current.id != listener.id);
                    }
                }
                let listener = match &listener {
                    Some(listener) => listener.listener,
                    None => self.signals[entry.0]
                        .onabort
                        .expect("a handler entry has a handler"),
                };
                let outcome = call(entry, listener);
                if let Some(error) = outcome.error {
                    errors.push(error);
                }
                // Removals and additions a listener reports apply to the
                // signal's own listeners; additions are not called now.
                for (event_type, removed) in outcome.remove {
                    self.remove_signal_listener(entry, &event_type, removed);
                }
                for add in outcome.add {
                    self.add_signal_listener(
                        entry,
                        &add.event_type,
                        add.listener,
                        add.once,
                        add.signal,
                    );
                }
            }
        }
        errors
    }
}

/// `reportError`: what the caller logs; a listener's error never stops the
/// dispatch to the next one.
pub fn report_error(error: &str) -> String {
    error.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn dom_exception_codes_and_custom_event() {
        assert_eq!(DomException::default().code(), 0);
        assert_eq!(DomException::new("x", "AbortError").code(), 20);
        assert_eq!(DomException::new("x", "TimeoutError").code(), 23);
        let custom = CustomEvent::new("pick", None, true, false, 5.0);
        assert_eq!(custom.detail, None);
        assert!(custom.event.bubbles);
        assert_eq!(custom.event.time_stamp_ms, 5.0);
    }

    #[test]
    fn dispatch_order_once_dedupe_and_prevent_default() {
        let mut system = EventSystem::new();
        let target = system.new_target();
        system.set_handler(target, "click", Some(1));
        assert!(system.add_event_listener(target, "click", 2, false, None));
        // The same listener again is a no-op, even with different options.
        assert!(!system.add_event_listener(target, "click", 2, true, None));
        assert!(system.add_event_listener(target, "click", 3, true, None));
        let calls = Rc::new(RefCell::new(Vec::new()));
        let recorded = calls.clone();
        let mut event = Event::new("click", false, true, 0.0);
        let result = system.dispatch_event(target, &mut event, &mut |listener, event| {
            recorded.borrow_mut().push(listener);
            if listener == 3 {
                event.prevent_default();
            }
            ListenerOutcome::default()
        });
        assert_eq!(*calls.borrow(), vec![1, 2, 3]);
        assert!(!result.not_prevented);
        assert_eq!(event.target, Some(target));
        assert_eq!(event.current_target, None);
        // The once listener is gone; a non-cancelable event cannot be prevented.
        calls.borrow_mut().clear();
        let mut event = Event::new("click", false, false, 0.0);
        let result = system.dispatch_event(target, &mut event, &mut |listener, event| {
            recorded.borrow_mut().push(listener);
            event.prevent_default();
            ListenerOutcome::default()
        });
        assert_eq!(*calls.borrow(), vec![1, 2]);
        assert!(result.not_prevented);
    }

    #[test]
    fn removal_addition_errors_and_stop_immediate_during_dispatch() {
        let mut system = EventSystem::new();
        let target = system.new_target();
        for listener in [1, 2, 3] {
            system.add_event_listener(target, "x", listener, false, None);
        }
        let calls = Rc::new(RefCell::new(Vec::new()));
        let recorded = calls.clone();
        let mut event = Event::new("x", false, false, 0.0);
        let result = system.dispatch_event(target, &mut event, &mut |listener, _event| {
            recorded.borrow_mut().push(listener);
            match listener {
                1 => ListenerOutcome {
                    error: Some("boom".to_string()),
                    remove: vec![("x".to_string(), 2)],
                    add: vec![AddListener {
                        event_type: "x".to_string(),
                        listener: 4,
                        once: false,
                        signal: None,
                    }],
                },
                _ => ListenerOutcome::default(),
            }
        });
        // 2 was removed before its turn, 4 was added too late for this
        // dispatch, and the error did not stop 3.
        assert_eq!(*calls.borrow(), vec![1, 3]);
        assert_eq!(result.errors, vec!["boom".to_string()]);
        calls.borrow_mut().clear();
        let mut event = Event::new("x", false, false, 0.0);
        system.dispatch_event(target, &mut event, &mut |listener, event| {
            recorded.borrow_mut().push(listener);
            event.stop_immediate_propagation();
            ListenerOutcome::default()
        });
        assert_eq!(*calls.borrow(), vec![1]);
    }

    #[test]
    fn abort_default_reason_idempotent_and_throw_if_aborted() {
        let mut system = EventSystem::new();
        let signal = system.new_signal();
        assert!(system.throw_if_aborted(signal).is_ok());
        let calls = Rc::new(RefCell::new(Vec::new()));
        let recorded = calls.clone();
        system.set_onabort(signal, Some(1));
        system.add_signal_listener(signal, "abort", 2, false, None);
        system.abort(
            signal,
            None,
            &mut |_, listener| {
                recorded.borrow_mut().push(listener);
                ListenerOutcome::default()
            },
            &mut |_| None,
        );
        assert_eq!(*calls.borrow(), vec![1, 2]);
        assert!(system.is_aborted(signal));
        assert_eq!(
            system.throw_if_aborted(signal).unwrap_err(),
            AbortReason::aborted()
        );
        system.abort(
            signal,
            Some(AbortReason::Value("again".to_string())),
            &mut |_, listener| {
                recorded.borrow_mut().push(listener);
                ListenerOutcome::default()
            },
            &mut |_| None,
        );
        assert_eq!(*calls.borrow(), vec![1, 2]);
        let pre_aborted = system.aborted_signal(Some(AbortReason::Value("stop".to_string())));
        assert_eq!(
            system.reason(pre_aborted),
            Some(&AbortReason::Value("stop".to_string()))
        );
    }

    #[test]
    fn signal_option_removes_registration_before_abort_listeners() {
        let mut system = EventSystem::new();
        let target = system.new_target();
        let signal = system.new_signal();
        assert!(system.add_event_listener(target, "x", 1, false, Some(signal)));
        // An already aborted signal registers nothing.
        let aborted = system.aborted_signal(None);
        assert!(!system.add_event_listener(target, "x", 2, false, Some(aborted)));
        let seen = Rc::new(RefCell::new(Vec::new()));
        let recorded = seen.clone();
        system.add_signal_listener(signal, "abort", 9, false, None);
        system.abort(
            signal,
            None,
            &mut |_, listener| {
                recorded.borrow_mut().push(listener);
                ListenerOutcome::default()
            },
            &mut |_| None,
        );
        assert_eq!(*seen.borrow(), vec![9]);
        // The registration the signal owned is gone.
        let calls = Rc::new(RefCell::new(Vec::new()));
        let recorded = calls.clone();
        let mut event = Event::new("x", false, false, 0.0);
        system.dispatch_event(target, &mut event, &mut |listener, _| {
            recorded.borrow_mut().push(listener);
            ListenerOutcome::default()
        });
        assert!(calls.borrow().is_empty());
    }

    #[test]
    fn any_signal_depends_on_the_original_sources() {
        let mut system = EventSystem::new();
        let first = system.new_signal();
        let second = system.new_signal();
        let inner = system.any_signal(&[first, second]);
        let outer = system.any_signal(&[inner]);
        let order = Rc::new(RefCell::new(Vec::new()));
        let recorded = order.clone();
        system.add_signal_listener(inner, "abort", 1, false, None);
        system.add_signal_listener(outer, "abort", 2, false, None);
        system.abort(
            second,
            Some(AbortReason::Value("stop".to_string())),
            &mut |signal, listener| {
                // Every dependent is already aborted when listeners run.
                recorded.borrow_mut().push((signal, listener));
                ListenerOutcome::default()
            },
            &mut |_| None,
        );
        assert!(system.is_aborted(inner));
        assert!(system.is_aborted(outer));
        assert_eq!(
            system.reason(outer),
            Some(&AbortReason::Value("stop".to_string()))
        );
        assert_eq!(order.borrow().len(), 2);
        // An already aborted source aborts the combined signal at once.
        let combined = system.any_signal(&[first, second]);
        assert!(system.is_aborted(combined));
        assert_eq!(
            system.reason(combined),
            Some(&AbortReason::Value("stop".to_string()))
        );
    }

    #[test]
    fn custom_algorithms_run_before_listeners_and_errors_are_reported() {
        let mut system = EventSystem::new();
        let signal = system.new_signal();
        system.add_abort_algorithm(signal, AbortAlgorithm::Custom(7));
        let order = Rc::new(RefCell::new(Vec::new()));
        let recorded = order.clone();
        system.add_signal_listener(signal, "abort", 1, false, None);
        let errors = system.abort(
            signal,
            None,
            &mut |_, listener| {
                recorded.borrow_mut().push(listener);
                ListenerOutcome::default()
            },
            &mut |id| {
                recorded.borrow_mut().push(id);
                Some("algorithm failed".to_string())
            },
        );
        assert_eq!(*order.borrow(), vec![7, 1]);
        assert_eq!(errors, vec!["algorithm failed".to_string()]);
        assert_eq!(report_error("x"), "x");
        assert_eq!(
            AbortReason::timeout(),
            AbortReason::Dom(DomException::new(
                "The operation timed out.",
                "TimeoutError"
            ))
        );
    }
}
