//! Rows and sections of the settings tabs (`settings/ui/controls.tsx`).
//!
//! A tab is a column (`gap 28px`) of [`SettingSection`]s holding [`SettingRow`]s and
//! [`SettingBlock`]s. Give every row the search query: rows that do not match disappear, and
//! a section left without rows disappears with them.

use std::{
    cell::RefCell,
    sync::LazyLock,
    time::{Duration, Instant},
};

use gpui::{
    Animation, AnimationExt, AnyElement, App, ElementId, FontWeight, IntoElement, RenderOnce,
    SharedString, Window, div, prelude::*, px, relative, svg,
};
use serde_json::Value;

use crate::{
    assets::Assets,
    i18n,
    theme::{self, ActiveTheme},
    ui::Panel,
    util::ease,
};

#[allow(unused_imports)]
pub use crate::ui::SegmentedControl;

/// Descriptions that change sooner than this after mounting are only settling.
const SETTLE: Duration = Duration::from_millis(1200);

static DICTIONARIES: LazyLock<Vec<Value>> = LazyLock::new(|| {
    i18n::LOCALES
        .iter()
        .filter_map(|locale| Assets::get(&format!("locales/{}.json", locale.0)))
        .filter_map(|file| serde_json::from_slice(&file.data).ok())
        .collect()
});

/// The text of `key` in every locale that has it (`getTranslationsForAllLocales`).
pub fn translations(key: &str) -> Vec<&'static str> {
    DICTIONARIES
        .iter()
        .filter_map(|dictionary| {
            key.split('.')
                .try_fold(dictionary, |value, part| value.get(part))?
                .as_str()
        })
        .collect()
}

/// Whether a setting answers the search: its shown texts, or `keys` in any language.
pub fn matches_search(query: &str, texts: &[&str], keys: &[&str]) -> bool {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return true;
    }
    let found = |text: &str| text.to_lowercase().contains(&query);
    texts.iter().any(|text| found(text))
        || keys
            .iter()
            .any(|key| translations(key).into_iter().any(found))
}

thread_local! {
    static QUERY: RefCell<SharedString> = RefCell::default();
}

/// Set by the modal while it renders: the query of every row that was not given one.
pub fn set_search_query(query: impl Into<SharedString>) {
    QUERY.set(query.into());
}

/// The query typed in the settings sidebar.
pub fn search_query() -> SharedString {
    QUERY.with_borrow(Clone::clone)
}

/// Title, description and what the search looks through.
struct RowText {
    title: SharedString,
    description: Option<SharedString>,
    title_key: Option<&'static str>,
    desc_key: Option<&'static str>,
    query: SharedString,
}

impl RowText {
    fn new(title: SharedString) -> Self {
        Self {
            title,
            description: None,
            title_key: None,
            desc_key: None,
            query: SharedString::default(),
        }
    }

    fn keyed(title_key: &'static str, desc_key: &'static str) -> Self {
        Self {
            description: Some(i18n::t(desc_key)),
            title_key: Some(title_key),
            desc_key: Some(desc_key),
            ..Self::new(i18n::t(title_key))
        }
    }

    fn visible(&self) -> bool {
        let description = self.description.as_deref().unwrap_or_default();
        let keys: Vec<&str> = self.title_key.into_iter().chain(self.desc_key).collect();
        let query = if self.query.is_empty() {
            search_query()
        } else {
            self.query.clone()
        };
        matches_search(&query, &[&self.title, description], &keys)
    }

    fn element(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.colors();
        let (primary, tertiary) = (colors.text_primary, colors.text_tertiary);
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(3.))
            .child(
                div()
                    .text_size(theme::text::LABEL)
                    .line_height(px(18.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(primary)
                    .child(self.title.clone()),
            )
            .children(self.description.map(|description| {
                let version = change_version(&self.title, &description, window, cx);
                let text = div()
                    .relative()
                    .max_w(px(420.))
                    .text_size(theme::text::CAPTION)
                    .line_height(px(17.))
                    .text_color(tertiary)
                    .child(description);
                if version == 0 {
                    text.into_any_element()
                } else {
                    text.with_animation(
                        ("setting-description", version),
                        Animation::new(Duration::from_millis(450))
                            .with_easing(ease::out_quint_ui()),
                        |text, delta| text.top(px(30. * (1. - delta))).opacity(delta),
                    )
                    .into_any_element()
                }
            }))
    }
}

/// Counts the changes of a description once the row has settled; each one replays the entrance.
fn change_version(
    title: &SharedString,
    description: &SharedString,
    window: &mut Window,
    cx: &mut App,
) -> usize {
    struct Seen {
        mounted_at: Instant,
        description: SharedString,
        version: usize,
    }
    let key = ElementId::Name(format!("setting-text-{title}").into());
    let seen = window.use_keyed_state(key, cx, |_, _| Seen {
        mounted_at: Instant::now(),
        description: description.clone(),
        version: 0,
    });
    seen.update(cx, |seen, _| {
        if seen.description != *description {
            seen.description = description.clone();
            if seen.mounted_at.elapsed() > SETTLE {
                seen.version += 1;
            }
        }
        seen.version
    })
}

macro_rules! text_builders {
    () => {
        /// A row titled by free text.
        pub fn new(title: impl Into<SharedString>) -> Self {
            Self::from_text(RowText::new(title.into()))
        }

        /// Title and description from locale keys, both searchable in every language.
        pub fn keyed(title_key: &'static str, desc_key: &'static str) -> Self {
            Self::from_text(RowText::keyed(title_key, desc_key))
        }

        /// Sets or replaces the description under the title.
        pub fn description(mut self, description: impl Into<SharedString>) -> Self {
            self.text.description = Some(description.into());
            self
        }

        /// The key whose translations the search also looks through for the title.
        pub fn title_key(mut self, key: &'static str) -> Self {
            self.text.title_key = Some(key);
            self
        }

        /// The key whose translations the search also looks through for the description.
        pub fn desc_key(mut self, key: &'static str) -> Self {
            self.text.desc_key = Some(key);
            self
        }

        /// The settings search query; without one the modal's own query applies.
        pub fn search(mut self, query: impl Into<SharedString>) -> Self {
            self.text.query = query.into();
            self
        }

        /// Whether the search lets this setting through.
        pub fn visible(&self) -> bool {
            self.text.visible()
        }
    };
}

/// `SettingRow`: text on the left, a control on the right.
#[derive(IntoElement)]
pub struct SettingRow {
    text: RowText,
    control: Option<AnyElement>,
    icon: Option<SharedString>,
}

impl SettingRow {
    text_builders!();

    fn from_text(text: RowText) -> Self {
        Self {
            text,
            control: None,
            icon: None,
        }
    }

    /// The switch, select or button at the right end.
    pub fn control(mut self, control: impl IntoElement) -> Self {
        self.control = Some(control.into_any_element());
        self
    }

    /// An 18px icon at the left, level with the title; an `assets/` path.
    pub fn icon(mut self, path: impl Into<SharedString>) -> Self {
        self.icon = Some(path.into());
        self
    }
}

impl RenderOnce for SettingRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        if !self.visible() {
            return div().hidden();
        }
        let tertiary = cx.colors().text_tertiary;
        div()
            .flex()
            .w_full()
            .items_center()
            .justify_between()
            .gap(px(14.))
            .px(px(16.))
            .py(px(10.))
            .min_h(px(52.))
            .line_height(relative(1.5))
            .children(self.icon.map(|path| {
                div()
                    .flex()
                    .flex_shrink_0()
                    .self_start()
                    .pt(px(1.))
                    .child(svg().path(path).size(px(18.)).text_color(tertiary))
            }))
            .child(self.text.element(window, cx))
            .children(
                self.control
                    .map(|control| div().flex().flex_shrink_0().child(control)),
            )
    }
}

/// `SettingBlock`: text on top, wide content under it.
#[derive(IntoElement)]
pub struct SettingBlock {
    text: RowText,
    children: Vec<AnyElement>,
}

impl SettingBlock {
    text_builders!();

    fn from_text(text: RowText) -> Self {
        Self {
            text,
            children: Vec::new(),
        }
    }
}

impl ParentElement for SettingBlock {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for SettingBlock {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        if !self.visible() {
            return div().hidden();
        }
        div()
            .flex()
            .flex_col()
            .w_full()
            .gap(px(12.))
            .px(px(16.))
            .py(px(10.))
            .child(self.text.element(window, cx))
            .children(self.children)
    }
}

/// `SettingSection`: an optional heading (with an action) over a filled card of rows.
#[derive(IntoElement, Default)]
pub struct SettingSection {
    label: Option<SharedString>,
    action: Option<AnyElement>,
    children: Vec<AnyElement>,
}

impl SettingSection {
    /// A section with no heading and no rows yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// The heading above the card.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// An element at the right end of the heading; shown only with a label.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
        self
    }

    /// Adds a row, unless the search hides it.
    pub fn row(mut self, row: SettingRow) -> Self {
        if row.visible() {
            self.children.push(row.into_any_element());
        }
        self
    }

    /// Adds a block, unless the search hides it.
    pub fn block(mut self, block: SettingBlock) -> Self {
        if block.visible() {
            self.children.push(block.into_any_element());
        }
        self
    }

    /// Whether nothing was let into the card: the section then takes no space.
    pub fn is_empty(&self) -> bool {
        self.children.is_empty()
    }
}

/// Arbitrary card content; the caller applies the search to it.
impl ParentElement for SettingSection {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for SettingSection {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        if self.is_empty() {
            return div().hidden();
        }
        let primary = cx.colors().text_primary;
        let action = self.action;
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w_full()
            .children(self.label.map(|label| {
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .px(px(2.))
                    .pb(px(8.))
                    .child(
                        div()
                            .text_size(theme::text::LABEL)
                            .line_height(px(20.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(primary)
                            .child(label),
                    )
                    .children(
                        action.map(|action| div().flex().flex_shrink_0().mr(px(4.)).child(action)),
                    )
            }))
            .child(
                Panel::fill()
                    .flex()
                    .flex_col()
                    .py(px(4.))
                    .children(self.children),
            )
    }
}
