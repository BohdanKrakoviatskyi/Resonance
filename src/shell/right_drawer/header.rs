//! Port of `RightDrawerHeader.tsx`: title, track count and the queue's three actions.

use gpui::{
    App, ElementId, FontWeight, IntoElement, SharedString, Window, div, prelude::*, px, svg,
};

use crate::{
    i18n,
    player::{Player, Repeat},
    theme::{self, ActiveTheme as _},
    ui,
};

/// The plural category of `count` in the active locale, for `common.tracks_{category}`.
fn plural_category(locale: &str, count: usize) -> &'static str {
    let (ten, hundred) = (count % 10, count % 100);
    let few = (2..=4).contains(&ten) && !(12..=14).contains(&hundred);
    match locale {
        "ru" | "uk" if ten == 1 && hundred != 11 => "one",
        "ru" | "uk" if few => "few",
        "ru" | "uk" => "many",
        "pl" if count == 1 => "one",
        "pl" if few => "few",
        "pl" => "many",
        "fr" | "pt" if count < 2 => "one",
        "id" => "other",
        _ if count == 1 => "one",
        _ => "other",
    }
}

/// `t("common.tracks", { count })`.
fn tracks_label(count: usize) -> SharedString {
    let key = format!("common.tracks_{}", plural_category(i18n::locale(), count));
    let number = count.to_string();
    let values = [("count", number.as_str())];
    if i18n::t(&key).as_ref() == key {
        i18n::t_with("common.tracks_plural", &values)
    } else {
        i18n::t_with(&key, &values)
    }
}

type Press = fn(&mut Window, &mut App);

fn action(
    id: &'static str,
    label: SharedString,
    icon: &'static str,
    active: bool,
    disabled: bool,
    press: Press,
    cx: &App,
) -> impl IntoElement + use<> {
    let colors = cx.colors();
    let (rest, primary, fill) = (colors.text_secondary, colors.text_primary, colors.fill);
    let color = if active {
        colors.accent_brand_text
    } else {
        rest
    };
    let mut glyph = svg().path(icon).size(px(18.)).text_color(color);
    let mut button = div()
        .id(ElementId::from(id))
        .group(id)
        .flex()
        .items_center()
        .justify_center()
        .w(px(36.))
        .h(px(32.))
        .rounded(crate::theme::radius::CONTROL);
    if active {
        button = button.bg(colors.fill_hover);
    }
    if disabled {
        button = button.opacity(0.35);
    } else {
        if !active {
            button = button.hover(move |style| style.bg(fill));
            glyph = glyph.group_hover(id, move |style| style.text_color(primary));
        }
        button = button
            .cursor_pointer()
            .tooltip(ui::tooltip_box(label, false))
            .on_click(move |_, window, cx| press(window, cx));
    }
    button.child(glyph)
}

/// The drawer's title row.
pub(super) fn queue_header(cx: &App) -> impl IntoElement + use<> {
    let colors = cx.colors();
    let state = Player::global(cx).read(cx).state();
    let (count, shuffle, repeat) = (state.queue.len(), state.shuffle, state.repeat);
    let (repeat_label, repeat_icon) = match repeat {
        Repeat::Off => ("player.repeat_off", "icons/solar/repeat.svg"),
        Repeat::All => ("player.repeat_all", "icons/solar/repeat.svg"),
        Repeat::One => ("player.repeat_one", "icons/solar/repeat-one.svg"),
    };
    let shuffle_label = if shuffle {
        "player.shuffle_on"
    } else {
        "player.shuffle_off"
    };

    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(10.))
        .px(px(12.))
        .pt(px(12.))
        .pb(px(8.))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .font_family(theme::font::DISPLAY)
                        .text_size(px(30.))
                        .line_height(px(36.))
                        .font_weight(FontWeight::EXTRA_BOLD)
                        .text_color(colors.text_primary)
                        .child(i18n::t("player.queue")),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(theme::text::CAPTION)
                        .line_height(px(15.))
                        .text_color(colors.text_tertiary)
                        .child(tracks_label(count)),
                ),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .h(px(40.))
                .gap(px(2.))
                .child(action(
                    "queue-shuffle",
                    i18n::t(shuffle_label),
                    "icons/solar/shuffle.svg",
                    shuffle,
                    false,
                    |_, cx| {
                        let player = Player::global(cx);
                        let shuffle = player.read(cx).state().shuffle;
                        player.update(cx, |player, cx| player.set_shuffle(!shuffle, cx));
                    },
                    cx,
                ))
                .child(action(
                    "queue-repeat",
                    i18n::t(repeat_label),
                    repeat_icon,
                    repeat != Repeat::Off,
                    false,
                    |_, cx| Player::global(cx).update(cx, |player, cx| player.cycle_repeat(cx)),
                    cx,
                ))
                .child(action(
                    "queue-clear",
                    i18n::t("player.clear_queue"),
                    "icons/solar/trash-bin2.svg",
                    false,
                    count <= 1,
                    |_, cx| Player::global(cx).update(cx, |player, cx| player.clear_queue(cx)),
                    cx,
                )),
        )
}

#[cfg(test)]
mod tests {
    use super::plural_category;

    #[test]
    fn picks_slavic_and_english_plurals() {
        let ru: Vec<_> = [1, 3, 5, 11, 21, 22]
            .iter()
            .map(|n| plural_category("ru", *n))
            .collect();
        assert_eq!(ru, ["one", "few", "many", "many", "one", "few"]);
        assert_eq!(plural_category("en", 0), "other");
        assert_eq!(plural_category("fr", 0), "one");
    }
}
