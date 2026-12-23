//! The bottom player (`MiniPlayer.tsx`).

mod avatar;
mod info;
#[cfg(test)]
mod tests;
mod tools;

use std::{cell::Cell, rc::Rc};

use gpui::{
    AnyElement, AnyView, App, AppContext as _, Bounds, Context, ElementId, Entity, IntoElement,
    Pixels, Render, StyleRefinement, Subscription, Task, Window, canvas, deferred, div, prelude::*,
    px, relative,
};

use self::{
    info::InfoPane,
    tools::{Picker, ToolsEvent, ToolsPane},
};
use super::{
    controls::{
        ButtonLook, PlayPauseButton, next_button, previous_button, repeat_button, shuffle_button,
    },
    equalizer_picker::EqualizerPicker,
    popup::{POPUP_EXIT, POPUP_WIDTH, PlayerPopup, PopupOrigin},
    speed_picker::SpeedPitchPicker,
    timeline::{Timeline, TimelineStyle},
};
use crate::{
    player::{MiniPlayerStyle, Player, PlayerStatus, Repeat},
    state::{Modals, page_backdrop::has_page_backdrop},
    theme::ActiveTheme,
    ui::{sync_layer, use_layer},
};

/// Runs when Escape is pressed over the popup.
type CloseHandler = Rc<dyn Fn(&mut Window, &mut App)>;

const HEIGHT: f32 = 66.;
/// How far above the player's bottom edge a popup ends.
const POPUP_BOTTOM: f32 = 76.;
/// Draw priority of the popups: over the page, under dialogs and menus.
const POPUP_PRIORITY: usize = 50;

/// What the middle of the player draws from.
#[derive(Clone, Copy, PartialEq)]
struct Shown {
    status: PlayerStatus,
    shuffle: bool,
    repeat: Repeat,
    style: MiniPlayerStyle,
}

fn shown(cx: &App) -> Shown {
    let state = Player::global(cx).read(cx).state();
    Shown {
        status: state.status,
        shuffle: state.shuffle,
        repeat: state.repeat,
        style: state.mini_player_style,
    }
}

struct Popup {
    picker: Picker,
    view: AnyView,
    origin: PopupOrigin,
    right: f32,
    open: bool,
    /// Drops the popup once its way out has played.
    _closing: Option<Task<()>>,
}

/// Cover and title, transport and timeline, tools.
pub struct MiniPlayer {
    shown: Shown,
    embedded: bool,
    info: Entity<InfoPane>,
    tools: Entity<ToolsPane>,
    timeline: Entity<Timeline>,
    popup: Option<Popup>,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    _subscriptions: [Subscription; 3],
}

impl MiniPlayer {
    /// The player as the app frame shows it (`embedded`).
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let info = cx.new(InfoPane::new);
        let tools = cx.new(ToolsPane::new);
        let timeline = cx.new(|cx| Timeline::new(TimelineStyle::mini, cx));
        let player = Player::global(cx);
        let modals = Modals::global(cx);
        let _subscriptions = [
            cx.observe(&player, |this: &mut Self, _, cx| {
                let now = shown(cx);
                if now != this.shown {
                    this.shown = now;
                    cx.notify();
                }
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
            embedded: true,
            info,
            tools,
            timeline,
            popup: None,
            bounds: Rc::default(),
            _subscriptions,
        }
    }

    /// `false` draws the free-standing player, which follows the "mini player style" setting.
    pub fn set_embedded(&mut self, embedded: bool, cx: &mut Context<Self>) {
        self.embedded = embedded;
        cx.notify();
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
        let right = f32::from(root.right() - toggle.right()) + (width - POPUP_WIDTH) / 2.;
        let right = right.max(8.);
        let popup_left = f32::from(root.right()) - right - POPUP_WIDTH;
        let popup_bottom = f32::from(root.bottom()) - POPUP_BOTTOM;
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
            right,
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
        let close: CloseHandler = Rc::new(move |_, cx| {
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
            .bottom(px(POPUP_BOTTOM))
            .right(px(popup.right))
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

impl Render for MiniPlayer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.colors().clone();
        let rounded = !self.embedded && self.shown.style == MiniPlayerStyle::Rounded;
        // no backdrop blur: over a page backdrop the panel is all but solid instead
        let glass = self.embedded && has_page_backdrop(cx);
        let surface = if glass {
            colors.surface_glass.alpha(0.96)
        } else {
            colors.bg_primary
        };
        if self.info.read(cx).surface != surface {
            self.info.update(cx, |info, cx| {
                info.surface = surface;
                cx.notify();
            });
        }
        let side = px(if self.embedded { 280. } else { 286. });
        let pane = |view: AnyView| {
            let mut style = StyleRefinement::default();
            style = style.w(side).h_full().flex_none();
            view.cached(style)
        };

        let look = ButtonLook::mini(cx);
        let skip = look.sized(px(32.));
        let transport = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(shuffle_button("mini-shuffle", px(17.), look, cx))
            .child(previous_button("mini-previous", px(20.), skip))
            .child(PlayPauseButton::mini("mini-play", cx))
            .child(next_button("mini-next", px(20.), skip))
            .child(repeat_button("mini-repeat", px(18.), look, true, cx));
        let center = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .items_center()
            .justify_center()
            .gap(px(2.))
            .px(px(16.))
            .child(transport)
            .child(
                div()
                    .w(relative(1.))
                    .max_w(px(460.))
                    .child(self.timeline.clone()),
            );

        let panel = div()
            .flex()
            .w_full()
            .h(px(HEIGHT))
            .overflow_hidden()
            .bg(surface)
            .map(|panel| {
                if self.embedded && !rounded {
                    panel.rounded(px(14.))
                } else {
                    let corner = if rounded { px(HEIGHT / 2.) } else { px(24.) };
                    panel
                        .rounded(corner)
                        .border(px(0.5))
                        .border_color(colors.border_tertiary)
                }
            })
            .child(pane(AnyView::from(self.info.clone())))
            .child(center)
            .child(pane(AnyView::from(self.tools.clone())));

        let bounds = self.bounds.clone();
        let popup = self.popup(window, cx);
        div()
            .relative()
            .w_full()
            .h(px(HEIGHT))
            .text_color(colors.text_primary)
            .font_family(crate::theme::font::SANS)
            .child(
                canvas(move |new, _, _| bounds.set(new), |_, (), _, _| {})
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
            )
            .child(panel)
            .children(popup)
    }
}
