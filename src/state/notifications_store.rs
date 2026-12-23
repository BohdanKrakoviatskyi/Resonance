//! Port of `notifications/store/notificationsStore.ts`. Notifications came from the original
//! app's server: the list is always empty.

use super::Notify;

#[derive(Clone, Debug, PartialEq)]
pub struct Notification {
    pub id: String,
    pub actor_id: String,
}

/// Unread notifications.
#[derive(Default)]
pub struct Notifications {
    items: Vec<Notification>,
}

global_store!(Notifications);

impl Notifications {
    pub fn items(&self) -> &[Notification] {
        &self.items
    }

    pub fn unread_count(&self) -> usize {
        self.items.len()
    }

    pub fn close(&mut self, id: &str, cx: &mut impl Notify) {
        self.items.retain(|item| item.id != id);
        cx.changed();
    }

    pub fn close_for_actor(&mut self, actor_id: &str, cx: &mut impl Notify) {
        self.items.retain(|item| item.actor_id != actor_id);
        cx.changed();
    }

    pub fn close_all(&mut self, cx: &mut impl Notify) {
        self.items.clear();
        cx.changed();
    }
}
