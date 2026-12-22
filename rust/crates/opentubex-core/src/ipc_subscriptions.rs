//! Preload IPC subscriptions, ported from `src/preload/ipcSubscriptions.js`.
//!
//! Electron's `ipcRenderer` stays with the caller, as do the listener
//! functions and the message arguments: a subscription is an ID the caller
//! maps back to its listener, and dispatching returns the listener IDs to
//! call, in order, without the IPC event, which must not reach the page.
//! The unit tests mirror the shared-listener cases in
//! `tests/unit/preload-ipc-listeners.test.mjs`.

/// Identifies a listener function, which stays with the caller.
pub type ListenerId = u64;

/// Identifies one subscription. Each subscription is its own entry, so one
/// listener can subscribe twice and unsubscribe once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SubscriptionId(pub u64);

/// Identifies one shared subscription channel, created by
/// [`IpcSubscriptions::shared_subscription`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SharedChannelId(pub u64);

/// What subscribing asks of the caller: whether it must add an IPC listener
/// for the channel. A plain subscription always adds its own; a shared
/// channel adds one for all of its subscriptions, and unsubscribing never
/// removes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SubscribeEffect {
    pub subscription: SubscriptionId,
    pub add_ipc_listener: bool,
}

#[derive(Debug, Clone)]
struct Subscription {
    id: SubscriptionId,
    channel: String,
    listener: ListenerId,
    /// The shared channel this subscription belongs to, if any.
    shared: Option<SharedChannelId>,
}

/// Every plain and shared subscription of one preload script.
#[derive(Debug, Default)]
pub struct IpcSubscriptions {
    subscriptions: Vec<Subscription>,
    shared_channels: Vec<(SharedChannelId, String)>,
    next_subscription: u64,
    next_shared_channel: u64,
}

impl IpcSubscriptions {
    pub fn new() -> Self {
        Self::default()
    }

    /// `subscribe`: the listener gets the arguments of each message on the
    /// channel, without the IPC event. The caller adds one IPC listener for
    /// this subscription and removes it when it unsubscribes, so the page
    /// never gets `ipcRenderer` itself.
    pub fn subscribe(&mut self, channel: &str, listener: ListenerId) -> SubscribeEffect {
        self.next_subscription += 1;
        let subscription = SubscriptionId(self.next_subscription);
        self.subscriptions.push(Subscription {
            id: subscription,
            channel: channel.to_string(),
            listener,
            shared: None,
        });
        SubscribeEffect {
            subscription,
            add_ipc_listener: true,
        }
    }

    /// `sharedSubscription`: for channels many components subscribe to at
    /// once, such as one per row of a video list, which would exceed Node's
    /// listener warning threshold. They share one IPC listener, which the
    /// caller adds when the shared channel is created. Calling this again
    /// for the same channel makes another shared channel with its own IPC
    /// listener, as in the JavaScript.
    pub fn shared_subscription(&mut self, channel: &str) -> SharedChannelId {
        self.next_shared_channel += 1;
        let shared = SharedChannelId(self.next_shared_channel);
        self.shared_channels.push((shared, channel.to_string()));
        shared
    }

    /// Subscribes a listener to a shared channel; no new IPC listener.
    pub fn subscribe_shared(
        &mut self,
        shared: SharedChannelId,
        listener: ListenerId,
    ) -> SubscribeEffect {
        let channel = self
            .shared_channels
            .iter()
            .find(|(id, _)| *id == shared)
            .map(|(_, channel)| channel.clone())
            .unwrap_or_default();
        self.next_subscription += 1;
        let subscription = SubscriptionId(self.next_subscription);
        self.subscriptions.push(Subscription {
            id: subscription,
            channel,
            listener,
            shared: Some(shared),
        });
        SubscribeEffect {
            subscription,
            add_ipc_listener: false,
        }
    }

    /// The unsubscribe function both forms return. For a plain subscription
    /// the caller also removes its IPC listener; a shared channel's IPC
    /// listener stays. Returns whether the subscription was still active,
    /// and whether to remove an IPC listener.
    pub fn unsubscribe(&mut self, subscription: SubscriptionId) -> (bool, bool) {
        let Some(index) = self
            .subscriptions
            .iter()
            .position(|entry| entry.id == subscription)
        else {
            return (false, false);
        };
        let entry = self.subscriptions.remove(index);
        (true, entry.shared.is_none())
    }

    /// A message arrived on a plain subscription's IPC listener: the
    /// listener to call with the message arguments, if still subscribed.
    pub fn dispatch(&self, subscription: SubscriptionId) -> Option<ListenerId> {
        self.subscriptions
            .iter()
            .find(|entry| entry.id == subscription && entry.shared.is_none())
            .map(|entry| entry.listener)
    }

    /// A message arrived on a shared channel's IPC listener: every
    /// subscription's listener, in subscription order, duplicates included.
    pub fn dispatch_shared(&self, shared: SharedChannelId) -> Vec<ListenerId> {
        self.subscriptions
            .iter()
            .filter(|entry| entry.shared == Some(shared))
            .map(|entry| entry.listener)
            .collect()
    }

    /// How many IPC listeners a channel has: one per plain subscription and
    /// one per shared channel created for it.
    pub fn ipc_listener_count(&self, channel: &str) -> usize {
        let plain = self
            .subscriptions
            .iter()
            .filter(|entry| entry.shared.is_none() && entry.channel == channel)
            .count();
        let shared = self
            .shared_channels
            .iter()
            .filter(|(_, name)| name == channel)
            .count();
        plain + shared
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_subscriptions_each_add_and_remove_their_ipc_listener() {
        let mut subscriptions = IpcSubscriptions::new();
        let first = subscriptions.subscribe("minimized", 1);
        let second = subscriptions.subscribe("minimized", 1);
        assert!(first.add_ipc_listener && second.add_ipc_listener);
        assert_eq!(subscriptions.ipc_listener_count("minimized"), 2);
        assert_eq!(subscriptions.dispatch(first.subscription), Some(1));
        assert_eq!(subscriptions.unsubscribe(first.subscription), (true, true));
        assert_eq!(subscriptions.dispatch(first.subscription), None);
        // Unsubscribing twice, and the other subscription of the same
        // listener, are unaffected.
        assert_eq!(
            subscriptions.unsubscribe(first.subscription),
            (false, false)
        );
        assert_eq!(subscriptions.dispatch(second.subscription), Some(1));
        assert_eq!(subscriptions.ipc_listener_count("minimized"), 1);
    }

    #[test]
    fn shared_subscriptions_share_one_ipc_listener_per_channel() {
        let mut subscriptions = IpcSubscriptions::new();
        let minimized = subscriptions.shared_subscription("minimized");
        let focused = subscriptions.shared_subscription("focused");
        let mut ids = Vec::new();
        for listener in 0..11 {
            let effect = subscriptions.subscribe_shared(minimized, listener);
            assert!(!effect.add_ipc_listener);
            ids.push(effect.subscription);
            subscriptions.subscribe_shared(focused, listener);
        }
        assert_eq!(subscriptions.ipc_listener_count("minimized"), 1);
        assert_eq!(subscriptions.ipc_listener_count("focused"), 1);
        assert_eq!(
            subscriptions.dispatch_shared(minimized),
            (0..11).collect::<Vec<_>>()
        );
        for id in &ids[..5] {
            assert_eq!(subscriptions.unsubscribe(*id), (true, false));
        }
        assert_eq!(
            subscriptions.dispatch_shared(minimized),
            (5..11).collect::<Vec<_>>()
        );
        for id in &ids[5..] {
            subscriptions.unsubscribe(*id);
        }
        assert!(subscriptions.dispatch_shared(minimized).is_empty());
        // The shared IPC listener itself is never removed.
        assert_eq!(subscriptions.ipc_listener_count("minimized"), 1);
    }

    #[test]
    fn one_listener_can_subscribe_twice_to_a_shared_channel() {
        let mut subscriptions = IpcSubscriptions::new();
        let shared = subscriptions.shared_subscription("fullscreen");
        let first = subscriptions.subscribe_shared(shared, 7);
        subscriptions.subscribe_shared(shared, 7);
        assert_eq!(subscriptions.dispatch_shared(shared), vec![7, 7]);
        subscriptions.unsubscribe(first.subscription);
        assert_eq!(subscriptions.dispatch_shared(shared), vec![7]);
    }
}
