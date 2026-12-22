//! Port of `SidebarStatusBadge.tsx` and `issueLook.ts`: the sidebar's button for the current
//! connection issue. Takes no room while there is none.

use gpui::{App, IntoElement, RenderOnce, Window, div, prelude::*, px, rgb, svg};

use crate::{
    i18n,
    state::{Connectivity, connectivity_store::ConnectionIssue},
    theme::ActiveTheme as _,
    ui,
};

/// Put it where the sidebar has its status; it reads `Connectivity` itself.
#[derive(IntoElement, Default)]
pub struct SidebarStatusBadge;

impl SidebarStatusBadge {
    pub fn new() -> Self {
        Self
    }
}

impl RenderOnce for SidebarStatusBadge {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let Some(issue) = Connectivity::global(cx).read(cx).active_issue else {
            return div().into_any_element();
        };
        let colors = cx.colors();
        let dark = cx.theme().is_dark;
        let (tooltip, icon, dot) = match issue {
            ConnectionIssue::Offline => (
                "connectivity.badge_offline",
                "icons/mingcute/wifi-off-line.svg",
                colors.text_tertiary,
            ),
            ConnectionIssue::YoutubeBlocked => (
                "connectivity.badge_youtube_blocked",
                "icons/mingcute/youtube-line.svg",
                rgb(if dark { 0xf87171 } else { 0xef4444 }).into(),
            ),
        };
        let (rest, hover, ring) = (
            colors.text_primary.opacity(0.65),
            colors.text_primary.opacity(0.95),
            colors.bg_canvas,
        );
        let fill = colors.fill_hover;

        div()
            .flex()
            .justify_center()
            .mb(px(6.))
            .child(
                div()
                    .id("sidebar-connection-status")
                    .group("connection-status")
                    .relative()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(44.))
                    .h(px(36.))
                    .rounded(px(9.))
                    .cursor_pointer()
                    .hover(move |style| style.bg(fill))
                    .tooltip(ui::tooltip_box(i18n::t(tooltip), false))
                    .on_click(|_, _, cx| {
                        Connectivity::global(cx).update(cx, |store, cx| store.open_modal(cx));
                    })
                    .child(
                        svg()
                            .path(icon)
                            .size(px(22.))
                            .text_color(rest)
                            .group_hover("connection-status", move |style| style.text_color(hover)),
                    )
                    .child(
                        // the 2px ring around the 8px dot
                        div()
                            .absolute()
                            .right(px(8.))
                            .top(px(4.))
                            .size(px(12.))
                            .rounded_full()
                            .border_2()
                            .border_color(ring)
                            .bg(dot),
                    ),
            )
            .into_any_element()
    }
}
