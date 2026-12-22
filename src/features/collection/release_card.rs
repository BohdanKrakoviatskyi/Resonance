//! The card of a single or EP (`ReleaseCard.tsx`). Fills its parent's width.

use gpui::{
    App, ElementId, IntoElement, ParentElement as _, RenderOnce, SharedString, Styled as _, Window,
    div,
};

use super::{
    cache,
    card::{CardParts, dot, square_card},
    menu::release_menu_items,
    open_release::{ReleaseHint, open_release},
};
use crate::{
    i18n::t,
    models::ReleaseType,
    router::{self, CollectionKind, Preview, Route},
    ui::ExplicitBadge,
};

#[derive(IntoElement)]
pub struct ReleaseCard {
    id: SharedString,
    title: SharedString,
    cover_url: SharedString,
    release_type: ReleaseType,
    year: Option<SharedString>,
    explicit: bool,
}

impl ReleaseCard {
    pub fn new(
        id: impl Into<SharedString>,
        title: impl Into<SharedString>,
        cover_url: impl Into<SharedString>,
        release_type: ReleaseType,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            cover_url: cover_url.into(),
            release_type,
            year: None,
            explicit: false,
        }
    }

    pub fn year(mut self, year: impl Into<SharedString>) -> Self {
        self.year = Some(year.into());
        self
    }

    pub fn explicit(mut self, explicit: bool) -> Self {
        self.explicit = explicit;
        self
    }
}

impl RenderOnce for ReleaseCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut facts = Vec::new();
        if self.explicit {
            facts.push(ExplicitBadge::new().into_any_element());
        }
        let label = match self.release_type {
            ReleaseType::Ep => t("collection.ep"),
            ReleaseType::Single => t("collection.single"),
            ReleaseType::Album => t("collection.album"),
        };
        facts.push(div().flex_none().child(label).into_any_element());
        if let Some(year) = self.year {
            facts.push(dot(cx).into_any_element());
            facts.push(div().flex_none().child(year).into_any_element());
        }
        let menu_items = release_menu_items(
            CollectionKind::Album,
            &self.id,
            &self.title,
            "",
            &self.cover_url,
            None,
        );
        let (id, press_id, release_type) = (self.id.clone(), self.id.clone(), self.release_type);
        square_card(
            CardParts {
                id: ElementId::Name(format!("release-{}", self.id).into()),
                title: self.title,
                cover_url: self.cover_url,
                facts,
                menu_items,
            },
            move |_, _| cache::prefetch(CollectionKind::Album, &press_id),
            move |_, _, cx| {
                if release_type == ReleaseType::Single {
                    let hint = ReleaseHint {
                        release_type: Some(release_type),
                        track_count: None,
                    };
                    open_release(id.clone(), Preview::default(), hint, cx);
                } else {
                    router::navigate(
                        Route::Collection {
                            kind: CollectionKind::Album,
                            id: id.clone(),
                            preview: Preview::default(),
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
