//! The sleeve of the playing song: the column along the window's left edge with its cover, name,
//! what comes next and the controls. It has the parts of the original's bottom player.

mod info;
#[cfg(test)]
mod tests;
mod tools;

use std::{cell::Cell, rc::Rc};

use gpui::{
    AnyElement, AnyView, App, AppContext as _, Bounds, Context, ElementId, Entity, FontWeight,
    IntoElement, Pixels, Render, SharedString, Subscription, Task, Window, canvas, deferred, div,
    prelude::*, px,
};

use self::{
    info::InfoPane,
    tools::{Picker, ToolsEvent, ToolsPane},
};
use super::{
    controls::{
        ButtonLook, ControlButton, PlayPauseButton, like_button, next_button, previous_button,
        repeat_button, shuffle_button,
    },
    equalizer_picker::EqualizerPicker,
    popup::{POPUP_EXIT, POPUP_WIDTH, PlayerPopup, PopupOrigin},
    speed_picker::SpeedPitchPicker,
    timeline::Timeline,
};
use crate::{
    models::Track,
    player::{Player, PlayerStatus, Repeat},
    state::{AccountLikes, Library, Modals, is_liked},
    theme::{self, ActiveTheme, layout},
    ui::{sync_layer, use_layer},
};

/// The edge every text of the sleeve starts at.
const EDGE: Pixels = px(24.);
/// Height of the line of tools and the space under it.
const TOOLS: f32 = 32.;
const BOTTOM: f32 = 16.;
/// What the name and the controls need under the cover; the rest shows what comes next.
const TAKEN: f32 = 322.;
const NEXT_ROW: f32 = 25.;
const NEXT_MOST: usize = 8;
/// Draw priority of the popups: over the page, under dialogs and menus.
const POPUP_PRIORITY: usize = 50;

/// What the sleeve itself draws from; its parts watch the rest.
#[derive(Clone, PartialEq)]
struct Shown {
    status: PlayerStatus,
    shuffle: bool,
    repeat: Repeat,
    track: Option<Track>,
    liked: bool,
    /// Name and artists of the songs that follow.
    next: Vec<(SharedString, SharedString)>,
}

fn shown(cx: &App) -> Shown {
    let player = Player::global(cx).read(cx);
    let state = player.state();
    let track = player.current_track().cloned();
    let from = state.current_index.map_or(0, |index| index + 1);
    Shown {
        status: state.status,
        shuffle: state.shuffle,
        repeat: state.repeat,
        liked: track.as_ref().is_some_and(|t| is_liked(&t.id, cx)),
        track,
        next: (state.queue.iter().skip(from).take(NEXT_MOST))
            .map(|t| (t.title.clone().into(), t.artists_line().into()))
            .collect(),
    }
}

struct Popup {
    picker: Picker,
    view: AnyView,
    origin: PopupOrigin,
    left: f32,
    bottom: f32,
    open: bool,
    /// Drops the popup once its way out has played.
    _closing: Option<Task<()>>,
}

/// The column of the playing song.
pub struct MiniPlayer {
    shown: Shown,
    info: Entity<InfoPane>,
    tools: Entity<ToolsPane>,
    timeline: Entity<Timeline>,
    popup: Option<Popup>,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    _subscriptions: [Subscription; 5],
}

impl MiniPlayer {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let info = cx.new(InfoPane::new);
        let tools = cx.new(ToolsPane::new);
        let timeline = cx.new(|cx| Timeline::new(cx));
        let player = Player::global(cx);
        let modals = Modals::global(cx);
        let library = Library::global(cx);
        let account = AccountLikes::global(cx);
        let _subscriptions = [
            cx.observe(&player, |this, _, cx| this.refresh(cx)),
            cx.observe(&library, |this, _, cx| this.refresh(cx)),
            cx.observe(&account, |this, _, cx| this.refresh(cx)),
            cx.observe(&crate::state::YoutubeLibrary::global(cx), |this, _, cx| {
                this.refresh(cx)
            }),
            cx.subscribe(&tools, |this: &mut Self, _, event, cx| match event {
                ToolsEvent::Toggle(picker) => this.toggle(*picker, cx),
                ToolsEvent::ClosePopups => this.close_popup(cx),
            }),
            // whatever opens the drawer or a dialog takes the popup's place
            cx.observe(&modals, |this: &mut Self, modals, cx| {
                let modals = modals.read(cx);
                if modals.right_drawer_open || modals.open.is_some() {
                    this.close_popup(cx);
                }
            }),
        ];
        Self {
            shown: shown(cx),
            info,
            tools,
            timeline,
            popup: None,
            bounds: Rc::default(),
            _subscriptions,
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let now = shown(cx);
        if now != self.shown {
            self.shown = now;
            cx.notify();
        }
    }

    fn mark_open(&self, open: Option<Picker>, cx: &mut Context<Self>) {
        self.tools.update(cx, |tools, cx| {
            tools.open = open;
            cx.notify();
        });
    }

    /// Opens a picker over its toggle, or closes it if it is the one shown.
    fn toggle(&mut self, picker: Picker, cx: &mut Context<Self>) {
        if self
            .popup
            .as_ref()
            .is_some_and(|p| p.open && p.picker == picker)
        {
            self.close_popup(cx);
            return;
        }
        Modals::global(cx).update(cx, |modals, cx| modals.set_right_drawer_open(false, cx));
        let root = self.bounds.get();
        let toggle = self.tools.read(cx).toggle_bounds(picker).get();
        let width = f32::from(toggle.size.width);
        let room = f32::from(root.size.width) - POPUP_WIDTH - 12.;
        let center = f32::from(toggle.center().x - root.left());
        let left = (center - POPUP_WIDTH / 2.).min(room).max(12.);
        let bottom = f32::from(root.bottom() - toggle.top()) + 8.;
        let popup_left = f32::from(root.left()) + left;
        let popup_bottom = f32::from(root.bottom()) - bottom;
        let view = match picker {
            Picker::Equalizer => AnyView::from(cx.new(EqualizerPicker::new)),
            Picker::Speed => AnyView::from(cx.new(SpeedPitchPicker::new)),
        };
        self.popup = Some(Popup {
            picker,
            view,
            origin: PopupOrigin {
                left: f32::from(toggle.left()) - popup_left,
                bottom: popup_bottom - f32::from(toggle.bottom()),
                width,
                height: f32::from(toggle.size.height),
            },
            left,
            bottom,
            open: true,
            _closing: None,
        });
        self.mark_open(Some(picker), cx);
        cx.notify();
    }

    fn close_popup(&mut self, cx: &mut Context<Self>) {
        let Some(popup) = self.popup.as_mut().filter(|p| p.open) else {
            return;
        };
        popup.open = false;
        popup._closing = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(POPUP_EXIT).await;
            this.update(cx, |this, cx| {
                this.popup = None;
                cx.notify();
            })
            .ok();
        }));
        self.mark_open(None, cx);
        cx.notify();
    }

    fn popup(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let this = cx.weak_entity();
        let close: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new(move |_, cx| {
            this.update(cx, |this, cx| this.close_popup(cx)).ok();
        });
        // Escape closes the popup, as it does a dialog
        let layer = use_layer(ElementId::Name("mini-popup-layer".into()), window, cx);
        let open = self.popup.as_ref().is_some_and(|p| p.open);
        sync_layer(&layer, open.then(|| close.clone()), cx);

        let popup = self.popup.as_ref()?;
        let toggle = self.tools.read(cx).toggle_bounds(popup.picker);
        let id = match popup.picker {
            Picker::Equalizer => "mini-eq-popup",
            Picker::Speed => "mini-speed-popup",
        };
        let panel = div()
            .absolute()
            .bottom(px(popup.bottom))
            .left(px(popup.left))
            .child(
                div()
                    .occlude()
                    .when(popup.open, |d| {
                        d.on_mouse_down_out(move |event, window, cx| {
                            // the toggle closes its own popup
                            if !toggle.get().contains(&event.position) {
                                close(window, cx);
                            }
                        })
                    })
                    .child(
                        PlayerPopup::new(id, popup.view.clone(), popup.open).origin(popup.origin),
                    ),
            );
        Some(
            deferred(panel)
                .with_priority(POPUP_PRIORITY)
                .into_any_element(),
        )
    }
}

impl MiniPlayer {
    /// The songs that follow, as many as fit; the whole block opens the queue.
    fn next_up(&self, rows: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        if rows == 0 || self.shown.next.is_empty() {
            return None;
        }
        let colors = cx.colors().clone();
        let hover = colors.fill;
        let songs = self.shown.next.iter().take(rows).map(|(title, artists)| {
            div()
                .flex()
                .h(px(NEXT_ROW))
                .items_center()
                .gap(px(8.))
                .text_size(theme::text::BODY)
                .child(
                    div()
                        .flex_initial()
                        .min_w_0()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.text_primary)
                        .child(title.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(60.))
                        .truncate()
                        .text_color(colors.text_tertiary)
                        .child(artists.clone()),
                )
        });
        Some(
            div()
                .id("mini-next")
                .flex()
                .flex_col()
                .mx(px(-8.))
                .px(px(8.))
                .py(px(4.))
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.close_popup(cx);
                    Modals::global(cx).update(cx, |modals, cx| modals.toggle_right_drawer(cx));
                }))
                .children(songs)
                .into_any_element(),
        )
    }

    fn like(&self, cx: &App) -> Option<ControlButton> {
        let look = ButtonLook::transport(cx).sized(px(36.));
        let track = self.shown.track.as_ref().filter(|t| !t.is_local())?;
        Some(like_button("mini-like", track, px(22.), look, cx))
    }
}

impl Render for MiniPlayer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.colors().clone();
        let viewport = window.viewport_size();
        let side = layout::sleeve(viewport);
        let free = f32::from(viewport.height - side) - TAKEN - 22.;
        let rows = (free / NEXT_ROW).floor().max(0.) as usize;

        let look = ButtonLook::transport(cx);
        let small = look.sized(px(36.));
        let transport = div()
            .flex()
            .items_center()
            .mt(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .ml(px(-10.))
                    .child(previous_button("mini-previous", px(24.), look))
                    .child(PlayPauseButton::mini("mini-play", cx))
                    .child(next_button("mini-next-song", px(24.), look)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(2.))
                    .ml_auto()
                    .mr(px(-8.))
                    .child(shuffle_button("mini-shuffle", px(19.), small, cx))
                    .child(repeat_button("mini-repeat", px(19.), small, true, cx))
                    .children(self.like(cx)),
            );

        let bounds = self.bounds.clone();
        let popup = self.popup(window, cx);
        div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .text_color(colors.text_primary)
            .child(
                canvas(move |new, _, _| bounds.set(new), |_, (), _, _| {})
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
            )
            .child(self.info.clone())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .px(EDGE)
                    .pb(px(BOTTOM))
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .pt(px(18.))
                            .children(self.next_up(rows, cx)),
                    )
                    .child(self.timeline.clone())
                    .child(transport)
                    .child(
                        div()
                            .flex_none()
                            .h(px(TOOLS))
                            .mt(px(10.))
                            .child(self.tools.clone()),
                    ),
            )
            .children(popup)
    }
}
