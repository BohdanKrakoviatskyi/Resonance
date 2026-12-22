//! The square card of an album or public playlist (`AlbumCard.tsx`, `ReleaseCard.tsx`). Fills its parent's width.
use gpui::{
    AnyElement, App, ElementId, IntoElement, ParentElement as _, RenderOnce, SharedString,
    Styled as _, Window, div,
};

use super::{
    cache,
    card::{CardParts, dot, square_card},
    open_release::{ReleaseHint, is_single_release, open_release},
};
use crate::{
    i18n::t,
    router::{self, CollectionKind, Preview, Route},
    ui::{ExplicitBadge, MenuItem},
};

#[derive(IntoElement)]
pub struct AlbumCard {
    kind: CollectionKind,
    id: SharedString,
    title: SharedString,
    cover_url: SharedString,
    year: Option<SharedString>,
    subtitle: Option<SharedString>,
    track_count: Option<u32>,
    explicit: bool,
    badge: Option<AnyElement>,
    menu_items: Vec<MenuItem>,
}

impl AlbumCard {
    pub fn new(
        kind: CollectionKind,
        id: impl Into<SharedString>,
        title: impl Into<SharedString>,
        cover_url: impl Into<SharedString>,
    ) -> Self {
        Self {
            kind,
            id: id.into(),
            title: title.into(),
            cover_url: cover_url.into(),
            year: None,
            subtitle: None,
            track_count: None,
            explicit: false,
            badge: None,
            menu_items: Vec::new(),
        }
    }
    pub fn year(mut self, year: impl Into<SharedString>) -> Self {
        self.year = Some(year.into());
        self
    }
    pub fn subtitle(mut self, text: impl Into<SharedString>) -> Self {
        self.subtitle = Some(text.into());
        self
    }
    pub fn track_count(mut self, count: u32) -> Self {
        self.track_count = Some(count);
        self
    }
    pub fn explicit(mut self, explicit: bool) -> Self {
        self.explicit = explicit;
        self
    }
    pub fn badge(mut self, badge: impl IntoElement) -> Self {
        self.badge = Some(badge.into_any_element());
        self
    }
    pub fn menu_items(mut self, items: Vec<MenuItem>) -> Self {
        self.menu_items = items;
        self
    }
}

impl RenderOnce for AlbumCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut facts = Vec::new();
        if let Some(badge) = self.badge {
            facts.push(badge);
        }
        if self.explicit {
            facts.push(ExplicitBadge::new().into_any_element());
        }
        if let Some(subtitle) = self.subtitle.clone() {
            facts.push(
                div()
                    .min_w_0()
                    .truncate()
                    .child(subtitle)
                    .into_any_element(),
            );
        } else {
            let count = self.track_count.filter(|count| *count > 0);
            if let Some(year) = self.year.clone() {
                facts.push(div().flex_none().child(year).into_any_element());
                if count.is_some() {
                    facts.push(dot(cx).into_any_element());
                }
            }
            if let Some(count) = count {
                let text = format!("{count} {}", t("collection.tracks_count"));
                facts.push(div().flex_none().child(text).into_any_element());
            }
        }
        let preview = Preview {
            title: Some(self.title.clone()),
            subtitle: self.subtitle,
            cover_url: (!self.cover_url.is_empty()).then(|| self.cover_url.clone()),
        };
        let (kind, id, press_id) = (self.kind, self.id.clone(), self.id.clone());
        let hint = ReleaseHint {
            release_type: None,
            track_count: self.track_count,
        };
        square_card(
            CardParts {
                id: ElementId::Name(format!("album-{}", self.id).into()),
                title: self.title,
                cover_url: self.cover_url,
                facts,
                menu_items: self.menu_items,
            },
            move |_, _| cache::prefetch(kind, &press_id),
            move |_, _, cx| {
                if kind == CollectionKind::Album && is_single_release(hint) != Some(false) {
                    open_release(id.clone(), preview.clone(), hint, cx);
                } else {
                    router::navigate(
                        Route::Collection {
                            kind,
                            id: id.clone(),
                            preview: preview.clone(),
                        },
                        cx,
                    );
                }
            },
            window,
            cx,
        )
    }
}
