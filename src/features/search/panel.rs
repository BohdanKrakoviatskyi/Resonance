//! The search panel of `AppFrame.tsx`: the query, its requests and the growing popup.

use std::{collections::HashMap, rc::Rc, time::Duration};

use gpui::{
    Animation, AnimationExt as _, AppContext as _, Context, Entity, InteractiveElement as _,
    IntoElement, KeyDownEvent, MouseButton, ParentElement as _, Render, ScrollHandle,
    StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window, div,
    prelude::FluentBuilder as _, px, svg,
};

use super::model::{Filter, Hit, query_item};
use crate::{
    i18n::t,
    router::Router,
    runtime,
    state::{Modals, MotionPrefs, MusicService, SearchHistory, Services},
    theme::{self, ActiveTheme as _, layout, radius},
    ui::{Spinner, TextInput, TextInputEvent},
    util::ease,
};

/// The pause after the last keystroke before asking YouTube.
const DEBOUNCE: Duration = Duration::from_millis(320);
/// How long the query outlives a closed panel.
const KEEP_QUERY: Duration = Duration::from_secs(60);
const MIN_QUERY: usize = 2;

const BAR_HEIGHT: f32 = 54.;
const BAR_TOP: f32 = 60.;
const BAR_WIDTH: f32 = 660.;
const ISLAND_TOP: f32 = BAR_TOP + BAR_HEIGHT + 8.;
const RESULTS_HEIGHT: f32 = 500.;
const HISTORY_HEIGHT: f32 = 480.;
/// The sidebar button the popup grows out of: x, y, width, height.
const BUTTON: [f32; 4] = [6., 83., 204., 34.];

/// The search popup over the window, open while `Modals::search_open`.
pub struct SearchPanel {
    pub(super) input: Entity<TextInput>,
    pub(super) query: String,
    pub(super) service: MusicService,
    pub(super) filter: Filter,
    /// The last answer per filter, with the query it answered.
    pub(super) answers: HashMap<Filter, (String, Rc<Vec<Hit>>)>,
    pub(super) suggestions: Vec<String>,
    /// The i18n key of the failure of the current request.
    pub(super) error: Option<&'static str>,
    pub(super) loading: bool,
    /// The row chosen with the arrow keys.
    pub(super) selected: Option<usize>,
    pub(super) scroll: ScrollHandle,
    /// Looking up a release before opening it.
    pub(super) release: Option<Task<()>>,
    request: Option<Task<()>>,
    suggest: Option<Task<()>>,
    forget: Option<Task<()>>,
    open: bool,
    /// Counts openings; each replays the popup animation.
    visit: usize,
    _subscriptions: Vec<Subscription>,
}

impl SearchPanel {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| TextInput::new(cx).bare().placeholder(t("common.search")));
        let modals = Modals::global(cx);
        let services = Services::global(cx);
        let history = SearchHistory::global(cx);
        let router = Router::global(cx);
        let subscriptions = vec![
            cx.subscribe(&input, |this, _, event, cx| match event {
                TextInputEvent::Change(text) => this.set_query(text.clone(), cx),
                TextInputEvent::Submit => this.submit(cx),
                _ => {}
            }),
            cx.observe_in(&modals, window, |this, modals, window, cx| {
                let open = modals.read(cx).search_open;
                this.set_open(open, window, cx);
            }),
            cx.observe(&history, |_, _, cx| cx.notify()),
            cx.observe(&services, |this, services, cx| {
                let service = services.read(cx).current(cx);
                if service != this.service {
                    this.service = service;
                    this.answers.clear();
                    this.suggestions.clear();
                    this.set_filter(Filter::default_of(service), cx);
                }
            }),
            // moving to another page dismisses a panel with nothing typed
            cx.observe(&router, |this, _, cx| {
                if this.open && this.query.trim().is_empty() {
                    cx.defer(super::open::close_search);
                }
            }),
        ];
        let service = services.read(cx).current(cx);
        Self {
            service,
            input,
            query: String::new(),
            filter: Filter::default_of(service),
            answers: HashMap::new(),
            suggestions: Vec::new(),
            error: None,
            loading: false,
            selected: None,
            scroll: ScrollHandle::new(),
            release: None,
            request: None,
            suggest: None,
            forget: None,
            open: false,
            visit: 0,
            _subscriptions: subscriptions,
        }
    }

    /// Shows an answer without asking YouTube.
    #[cfg(test)]
    pub(super) fn show(&mut self, query: &str, hits: Vec<Hit>, cx: &mut Context<Self>) {
        self.replace_query(query.to_owned(), cx);
        self.request = None;
        self.suggest = None;
        self.loading = false;
        self.answers
            .insert(self.filter, (query.to_owned(), Rc::new(hits)));
        cx.notify();
    }

    /// Shows a failed request.
    #[cfg(test)]
    pub(super) fn show_failure(&mut self, key: &'static str, cx: &mut Context<Self>) {
        self.answers.clear();
        self.error = Some(key);
        cx.notify();
    }

    fn set_open(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        if open == self.open {
            return;
        }
        self.open = open;
        if open {
            self.visit += 1;
            self.forget = None;
            self.input.update(cx, |input, cx| {
                input.focus(window, cx);
                input.select_everything(cx);
            });
        } else {
            self.forget = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(KEEP_QUERY).await;
                let _ = this.update(cx, |this, cx| this.replace_query(String::new(), cx));
            }));
        }
        cx.notify();
    }

    /// Sets the field and the query together.
    pub(super) fn replace_query(&mut self, query: String, cx: &mut Context<Self>) {
        self.input
            .update(cx, |input, cx| input.set_text(query.clone(), cx));
        self.set_query(query, cx);
    }

    fn set_query(&mut self, query: String, cx: &mut Context<Self>) {
        if query == self.query {
            return;
        }
        self.query = query;
        self.suggestions.clear();
        if self.query.trim().is_empty() {
            self.answers.clear();
        }
        self.search(DEBOUNCE, cx);
    }

    pub(super) fn set_filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        self.filter = filter;
        self.scroll = ScrollHandle::new();
        self.search(Duration::ZERO, cx);
    }

    /// Asks for the current query unless it is answered already; a stale request is dropped.
    pub(super) fn search(&mut self, delay: Duration, cx: &mut Context<Self>) {
        self.error = None;
        self.selected = None;
        self.request = None;
        self.suggest = None;
        self.loading = false;
        cx.notify();

        let query = self.query.trim().to_owned();
        let filter = self.filter;
        let answered = self.answers.get(&filter).is_some_and(|a| a.0 == query);
        let Some(source) = filter.source(self.service) else {
            return;
        };
        if query.chars().count() < MIN_QUERY || answered {
            return;
        }
        self.loading = true;

        if !self.answers.contains_key(&filter) {
            let typed = query.clone();
            self.suggest = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(delay).await;
                let answer = runtime::io(async move { source.suggestions(&typed).await }).await;
                // the panel works without them, so a failure shows nothing
                if let Ok(Ok(suggestions)) = answer {
                    let _ = this.update(cx, |this, cx| {
                        this.suggestions = suggestions.into_iter().take(6).collect();
                        cx.notify();
                    });
                }
            }));
        }
        self.request = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let asked = query.clone();
            let answer = runtime::io(async move { source.search(&asked).await }).await;
            let answer = answer
                .map_err(crate::innertube::Error::from)
                .and_then(|a| a);
            let _ = this.update(cx, |this, cx| {
                this.loading = false;
                match answer {
                    Ok(results) => {
                        let hits = results.into_iter().map(Hit::new).collect();
                        this.answers.insert(filter, (query, Rc::new(hits)));
                        this.selected = None;
                        this.scroll = ScrollHandle::new();
                    }
                    Err(error) => this.error = Some(error.message_key()),
                }
                cx.notify();
            });
        }));
    }

    pub(super) fn retry(&mut self, cx: &mut Context<Self>) {
        self.search(Duration::ZERO, cx);
    }

    /// Puts a query into the history and searches it at once.
    pub(super) fn submit_query(&mut self, query: String, cx: &mut Context<Self>) {
        let Some(item) = query_item(&query) else {
            return;
        };
        SearchHistory::global(cx).update(cx, |history, cx| history.add_item(item, cx));
        self.replace_query(query, cx);
        self.search(Duration::ZERO, cx);
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        match self.selected {
            Some(row) => self.activate_row(row, cx),
            None => self.submit_query(self.query.clone(), cx),
        }
    }

    /// Up and Down walk the rows.
    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let step: isize = match event.keystroke.key.as_str() {
            "up" => -1,
            "down" => 1,
            _ => return,
        };
        cx.stop_propagation();
        let count = self.row_count(cx);
        if count == 0 {
            return;
        }
        let next = match self.selected {
            None if step > 0 => Some(0),
            None => None,
            Some(row) => row.checked_add_signed(step).map(|row| row.min(count - 1)),
        };
        self.selected = next;
        if let Some(row) = next {
            self.scroll_to_row(row);
        }
        cx.notify();
    }

    fn bar(&self, cx: &mut Context<Self>) -> gpui::Div {
        let colors = cx.colors().clone();
        let status = if self.loading {
            Spinner::new()
                .size(px(17.))
                .thickness(px(1.5))
                .color(colors.text_secondary)
                .into_any_element()
        } else {
            svg()
                .path("icons/mingcute/search3-line.svg")
                .size(px(19.))
                .text_color(colors.text_tertiary)
                .into_any_element()
        };
        let ink = colors.text_primary;
        let clear = (!self.query.is_empty()).then(|| {
            div()
                .id("search-clear")
                .group("search-clear")
                .flex_none()
                .cursor_pointer()
                .on_click(cx.listener(|this, _, window, cx| {
                    this.replace_query(String::new(), cx);
                    this.input.update(cx, |input, cx| input.focus(window, cx));
                }))
                .child(
                    svg()
                        .path("icons/mingcute/close-circle-fill.svg")
                        .size(px(18.))
                        .text_color(colors.text_tertiary)
                        .group_hover("search-clear", move |s| s.text_color(ink)),
                )
        });
        div()
            .flex()
            .items_center()
            .gap(px(14.))
            .px(px(18.))
            .size_full()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(19.))
                    .child(status),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(17.))
                    .text_color(colors.text_primary)
                    .child(self.input.clone()),
            )
            .children(clear)
    }
}

/// A floating surface of the popup; a press inside keeps the field focused.
fn surface(cx: &gpui::App) -> gpui::Div {
    let colors = cx.colors();
    div()
        .absolute()
        .overflow_hidden()
        .bg(colors.bg_panel)
        .border_1()
        .border_color(colors.border_primary.opacity(0.5))
        .rounded(radius::CONTROL)
        .shadow_lg()
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
}

/// Grows from the sidebar button into `to`, or drops in from above without the morph.
fn appear(
    surface: gpui::Div,
    id: (&'static str, usize),
    to: [f32; 4],
    morph: bool,
    height: fn(gpui::Div, f32) -> gpui::Div,
) -> impl IntoElement {
    let (duration, easing) = if morph {
        (
            260,
            Box::new(ease::out_quint_ui()) as Box<dyn Fn(f32) -> f32>,
        )
    } else {
        (
            180,
            Box::new(ease::cubic_bezier(0.16, 1., 0.3, 1.)) as Box<dyn Fn(f32) -> f32>,
        )
    };
    surface.with_animation(
        id,
        Animation::new(Duration::from_millis(duration)).with_easing(easing),
        move |surface, t| {
            let lerp = |from: f32, to: f32| from + (to - from) * t;
            if morph {
                let surface = surface
                    .left(px(lerp(BUTTON[0], to[0])))
                    .top(px(lerp(BUTTON[1], to[1])))
                    .w(px(lerp(BUTTON[2], to[2])));
                height(surface, lerp(BUTTON[3], to[3]))
            } else {
                let surface = surface
                    .opacity(t)
                    .left(px(to[0]))
                    .top(px(to[1] - 12. * (1. - t)))
                    .w(px(to[2]));
                height(surface, to[3])
            }
        },
    )
}

impl Render for SearchPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.open {
            return div();
        }
        let morph = MotionPrefs::global(cx).read(cx).popup_morph();
        let viewport = f32::from(window.viewport_size().width);
        let width = BAR_WIDTH.min(viewport - 220.);
        // centered over the page, right of the sidebar
        let sidebar = f32::from(layout::SIDEBAR) + 12.;
        let left = sidebar + (viewport - sidebar - 6. - width) / 2.;
        let visit = self.visit;

        let content = self.bar(cx).with_animation(
            ("search-bar-content", visit),
            Animation::new(Duration::from_millis(260)),
            move |bar, t| {
                bar.opacity(if morph {
                    ((t * 260. - 70.) / 190.).clamp(0., 1.)
                } else {
                    1.
                })
            },
        );
        let bar = appear(
            surface(cx).child(content),
            ("search-bar", visit),
            [left, BAR_TOP, width, BAR_HEIGHT],
            morph,
            |surface, height| surface.h(px(height)),
        );

        let typed = !self.query.trim().is_empty();
        let remembered = !SearchHistory::global(cx).read(cx).items().is_empty();
        let island = (typed || remembered).then(|| {
            let body = self.island(cx);
            let (target, height): (f32, fn(gpui::Div, f32) -> gpui::Div) = if typed {
                (RESULTS_HEIGHT, |surface, height| surface.h(px(height)))
            } else {
                (HISTORY_HEIGHT, |surface, height| surface.max_h(px(height)))
            };
            appear(
                surface(cx).flex().flex_col().child(body),
                ("search-island", visit),
                [left, ISLAND_TOP, width, target],
                morph,
                height,
            )
        });

        div()
            .absolute()
            .inset_0()
            .bg(theme::black(0.2))
            .on_key_down(cx.listener(Self::on_key))
            .child(bar)
            .when_some(island, |root, island| root.child(island))
    }
}
