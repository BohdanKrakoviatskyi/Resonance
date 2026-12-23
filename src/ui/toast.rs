//! Port of `Toast.tsx`: the deck of notifications at the top of the window. Call [`init`] once,
//! render one [`ToastLayer`] above the app, and post with [`show`].

mod deck;
mod layer;

use std::{rc::Rc, time::Duration, time::Instant};

use gpui::{AnyElement, App, AppContext, Context, Entity, Global, SharedString, Task, Window};

use self::deck::{Clock, TimerKey, trim};

pub use self::{dismiss as dismiss_toast, init as init_toasts, show as show_toast};
pub use layer::ToastLayer;

const DURATION: Duration = Duration::from_secs(3);

/// A duration that never runs out: the toast stays until it is closed (`TOAST_PERSISTENT`).
pub const TOAST_PERSISTENT: Duration = Duration::from_millis(999_999);

/// The kind of a toast; it picks the icon, its color and the default lifetime.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastVariant {
    /// Green check.
    Success,
    /// Red cross.
    Error,
    /// Muted information mark.
    Info,
    /// Spinner, stays until replaced.
    Loading,
    /// Green check.
    Checkmark,
    /// Spinner, stays until replaced.
    Loader,
}

type Run = Rc<dyn Fn(&mut Window, &mut App)>;
type DismissHandler = Rc<dyn Fn(&mut App)>;
type IconBuilder = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// The button of a toast. Clicking it also closes the toast.
#[derive(Clone)]
pub struct ToastAction {
    label: SharedString,
    icon: Option<SharedString>,
    on_click: Run,
}

impl ToastAction {
    /// A button with a label.
    pub fn new(
        label: impl Into<SharedString>,
        on_click: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            icon: None,
            on_click: Rc::new(on_click),
        }
    }

    /// A monochrome icon before the label.
    pub fn icon(mut self, path: impl Into<SharedString>) -> Self {
        self.icon = Some(path.into());
        self
    }
}

/// Everything about a toast besides its text and variant.
#[derive(Clone, Default)]
pub struct ToastOptions {
    id: Option<SharedString>,
    duration: Option<Duration>,
    description: Option<SharedString>,
    action: Option<ToastAction>,
    icon: Option<IconBuilder>,
    cover: Option<SharedString>,
    on_click: Option<Run>,
    on_dismiss: Option<DismissHandler>,
}

impl ToastOptions {
    /// Posting again with the same id updates the toast in place.
    pub fn id(mut self, id: impl Into<SharedString>) -> Self {
        self.id = Some(id.into());
        self
    }

    /// Lifetime, 3 seconds by default.
    pub fn duration(mut self, duration: Duration) -> Self {
        self.duration = Some(duration);
        self
    }

    /// Stays until closed.
    pub fn persistent(self) -> Self {
        self.duration(TOAST_PERSISTENT)
    }

    /// A muted second part after the text.
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Adds a button.
    pub fn action(mut self, action: ToastAction) -> Self {
        self.action = Some(action);
        self
    }

    /// A custom element in place of the variant's icon (an avatar).
    pub fn icon(mut self, icon: impl Fn(&mut Window, &mut App) -> AnyElement + 'static) -> Self {
        self.icon = Some(Rc::new(icon));
        self
    }

    /// A 20px artwork (asset path or url) in place of the variant's icon.
    pub fn cover(mut self, url: impl Into<SharedString>) -> Self {
        self.cover = Some(url.into());
        self
    }

    /// Makes the icon and text a button.
    pub fn on_click(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    /// Runs when the toast times out, is swiped away or its button is used.
    pub fn on_dismiss(mut self, handler: impl Fn(&mut App) + 'static) -> Self {
        self.on_dismiss = Some(Rc::new(handler));
        self
    }
}

#[derive(Clone)]
struct Toast {
    id: SharedString,
    text: SharedString,
    variant: ToastVariant,
    duration: Duration,
    options: ToastOptions,
    in_settings: bool,
    revision: u64,
}

impl Toast {
    fn timed(&self) -> bool {
        self.duration < TOAST_PERSISTENT
    }

    /// Whether posting `next` over this toast would change nothing visible.
    fn same(&self, next: &Toast) -> bool {
        self.text == next.text
            && self.options.description == next.options.description
            && self.variant == next.variant
            && self.duration == next.duration
            && self.options.action.as_ref().map(|a| &a.label)
                == next.options.action.as_ref().map(|a| &a.label)
            && self.options.on_click.is_some() == next.options.on_click.is_some()
            && self.options.cover == next.options.cover
    }
}

#[derive(Default)]
struct ToastStore {
    /// Newest first.
    toasts: Vec<Toast>,
    posted: u64,
    hovered: bool,
    settings_open: bool,
    clock: Clock,
    timer_key: Option<TimerKey>,
    timer: Option<Task<()>>,
}

impl ToastStore {
    fn post(
        &mut self,
        text: SharedString,
        variant: ToastVariant,
        options: ToastOptions,
        cx: &mut Context<Self>,
    ) -> SharedString {
        self.posted += 1;
        let id = options
            .id
            .clone()
            .unwrap_or_else(|| format!("toast-{}", self.posted).into());
        let spinning = matches!(variant, ToastVariant::Loading | ToastVariant::Loader);
        let duration =
            options
                .duration
                .unwrap_or(if spinning { TOAST_PERSISTENT } else { DURATION });
        let mut toast = Toast {
            id: id.clone(),
            text,
            variant,
            duration,
            options,
            in_settings: self.settings_open,
            revision: self.posted,
        };
        match self.toasts.iter_mut().find(|t| t.id == id) {
            Some(previous) => {
                toast.in_settings = previous.in_settings;
                if previous.same(&toast) {
                    return id;
                }
                *previous = toast;
            }
            None => {
                self.toasts.insert(0, toast);
                trim(&mut self.toasts, Toast::timed);
            }
        }
        self.schedule(cx);
        cx.notify();
        id
    }

    fn remove(&mut self, id: &str, cx: &mut Context<Self>) -> Option<Toast> {
        let ix = self.toasts.iter().position(|t| t.id.as_ref() == id)?;
        let toast = self.toasts.remove(ix);
        // the pointer cannot be over a deck that is gone
        if self.toasts.is_empty() {
            self.hovered = false;
        }
        self.schedule(cx);
        cx.notify();
        Some(toast)
    }

    fn set_hovered(&mut self, hovered: bool, cx: &mut Context<Self>) {
        if self.hovered != hovered {
            self.hovered = hovered;
            self.schedule(cx);
        }
    }

    /// The oldest toast that runs out goes first; the timer is kept while nothing changes.
    fn schedule(&mut self, cx: &mut Context<Self>) {
        let entries: Vec<_> = self
            .toasts
            .iter()
            .map(|t| (t.id.clone(), t.timed().then_some(t.duration), t.revision))
            .collect();
        let plan = self.clock.plan(&entries, self.hovered, Instant::now());
        let key = plan.as_ref().map(|plan| plan.key.clone());
        if key == self.timer_key {
            return;
        }
        self.timer_key = key;
        self.timer = plan.map(|plan| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(plan.delay).await;
                let removed = this
                    .update(cx, |this, cx| this.remove(&plan.expiring, cx))
                    .ok()
                    .flatten();
                if let Some(on_dismiss) = removed.and_then(|t| t.options.on_dismiss) {
                    cx.update(|cx| on_dismiss(cx));
                }
            })
        });
    }
}

struct Toasts(Entity<ToastStore>);

impl Global for Toasts {}

fn store(cx: &mut App) -> Entity<ToastStore> {
    if !cx.has_global::<Toasts>() {
        let store = cx.new(|_| ToastStore::default());
        cx.set_global(Toasts(store));
    }
    cx.global::<Toasts>().0.clone()
}

/// Creates the toast store.
pub fn init(cx: &mut App) {
    store(cx);
}

/// Posts a toast and returns its id.
pub fn show(
    cx: &mut App,
    text: impl Into<SharedString>,
    variant: ToastVariant,
    options: ToastOptions,
) -> SharedString {
    let text = text.into();
    store(cx).update(cx, |store, cx| store.post(text, variant, options, cx))
}

/// Closes a toast without running its `on_dismiss`.
pub fn dismiss(cx: &mut App, id: &str) {
    store(cx).update(cx, |store, cx| {
        store.remove(id, cx);
    });
}

/// While settings are open new toasts sit higher (`inSettings`).
pub fn set_toasts_in_settings(cx: &mut App, open: bool) {
    store(cx).update(cx, |store, _| store.settings_open = open);
}
