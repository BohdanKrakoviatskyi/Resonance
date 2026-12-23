//! `AboutTab.tsx`: the version, the update check and the links.

mod backdrop;
mod links;

use std::{f32::consts::TAU, time::Duration};

use gpui::{
    Animation, AnimationExt as _, Context, FontWeight, IntoElement, Render, SharedString,
    Subscription, Transformation, Window, div, prelude::*, px, radians, rgb, svg,
};

use self::{backdrop::about_backdrop, links::about_links};
use crate::{
    features::settings::controls::{matches_search, search_query},
    i18n::{t, t_with},
    state::{Updater, updater_store::{UpdaterEvent, UpdaterStatus}},
    theme::{self, ActiveTheme as _, radius},
    ui::{ToastOptions, ToastVariant, show_toast},
    updates::VERSION,
};

const SEARCH_KEYS: [&str; 4] = [
    "settings.about.liner",
    "settings.about.tagline",
    "settings.about.updates_title",
    "settings.about.build_info",
];

/// The about page.
pub struct AboutTab {
    last_checked: Option<SharedString>,
    _updater: [Subscription; 2],
}

impl AboutTab {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let updater = Updater::global(cx);
        Self {
            last_checked: None,
            _updater: [
                cx.observe(&updater, |_, _, cx| cx.notify()),
                cx.subscribe(&updater, |_, _, event, cx| match event {
                    UpdaterEvent::UpToDate => {
                        show_toast(
                            cx,
                            t_with(
                                "settings.about.latest_version_toast",
                                &[("version", VERSION)],
                            ),
                            ToastVariant::Info,
                            ToastOptions::default(),
                        );
                    }
                }),
            ],
        }
    }

    fn check(&mut self, cx: &mut Context<Self>) {
        Updater::global(cx).update(cx, |updater, cx| updater.check_for_updates(cx));
        self.last_checked = Some(chrono::Local::now().format("%H:%M").to_string().into());
        cx.notify();
    }
}

impl Render for AboutTab {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !matches_search(&search_query(), &[], &SEARCH_KEYS) {
            return div();
        }
        let checking = Updater::global(cx).read(cx).status == UpdaterStatus::Checking;
        let dark = cx.theme().is_dark;
        let colors = cx.colors().clone();
        let spinner = svg()
            .path("icons/mingcute/refresh1-line.svg")
            .size(px(18.))
            .text_color(colors.btn_primary_text);
        let spinner = if checking {
            spinner
                .with_animation(
                    "about-checking",
                    Animation::new(Duration::from_secs(1)).repeat(),
                    |icon, t| icon.with_transformation(Transformation::rotate(radians(t * TAU))),
                )
                .into_any_element()
        } else {
            spinner.into_any_element()
        };
        let strong = colors.btn_primary_bg;
        let button = div()
            .id("about-check-updates")
            .flex()
            .items_center()
            .h(px(42.))
            .gap(px(10.))
            .px(px(18.))
            .rounded(radius::ITEM)
            .bg(colors.btn_primary_bg)
            .shadow(theme::key_shadow(dark))
            .text_size(theme::text::TITLE)
            .font_weight(FontWeight::MEDIUM)
            .text_color(colors.btn_primary_text)
            .map(|button| {
                if checking {
                    button.opacity(0.7)
                } else {
                    button
                        .cursor_pointer()
                        .hover(move |s| s.bg(strong.opacity(0.9)))
                        .on_click(cx.listener(|this, _, _, cx| this.check(cx)))
                }
            })
            .child(spinner)
            .child(t(if checking {
                "settings.about.checking_updates"
            } else {
                "settings.about.check_updates"
            }));

        let top = div()
            .relative()
            .flex()
            .items_start()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(8.))
                    .child(
                        svg()
                            .path("images/logo.svg")
                            .w(px(43.7))
                            .h(px(34.))
                            .text_color(colors.accent_brand_text),
                    )
                    .child(
                        div()
                            .font_family(theme::font::DISPLAY)
                            .text_size(px(30.))
                            .line_height(px(30.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(colors.text_primary)
                            .child(crate::app::NAME),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .h(px(34.))
                    .gap(px(8.))
                    .px(px(14.))
                    .rounded(radius::CONTROL)
                    .bg(colors.fill_hover)
                    .text_size(theme::text::LABEL)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.text_primary)
                    .child(div().size(px(8.)).rounded_full().bg(rgb(0x34d399)))
                    .child(format!("v{VERSION}")),
            );

        let client = match &self.last_checked {
            Some(time) => format!("Client {VERSION} · {time}"),
            None => format!("Client {VERSION}"),
        };
        let bottom = div()
            .relative()
            .mt_auto()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(10.))
            .pt(px(40.))
            .child(
                div()
                    .text_size(theme::text::BODY)
                    .text_color(colors.text_secondary)
                    .child(client),
            )
            .child(button)
            .child(div().mt(px(18.)).child(about_links(cx)));

        div()
            .relative()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w_full()
            .min_h(px(340.))
            .p(px(28.))
            .overflow_hidden()
            .rounded(radius::PANEL)
            .bg(colors.fill_subtle)
            .child(about_backdrop(colors.text_primary))
            .child(top)
            .child(bottom)
    }
}

#[cfg(test)]
mod tests;
