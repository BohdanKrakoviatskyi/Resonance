//! `CoverCollage` of `PlaylistCard.tsx` and the covers of the built-in collections.

use gpui::{
    App, Corners, IntoElement, ObjectFit, ParentElement as _, Pixels, RenderOnce, SharedString,
    Styled as _, StyledImage as _, Window, div, img, prelude::FluentBuilder as _, px,
};

use crate::ui::CoverImage;

/// A playlist cover made of up to four track covers; fills its parent.
#[derive(IntoElement)]
pub struct CoverCollage {
    urls: Vec<SharedString>,
    radius: Pixels,
    display: Pixels,
    hover_group: Option<SharedString>,
}

impl CoverCollage {
    pub fn new(urls: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        Self {
            urls: urls.into_iter().map(Into::into).take(4).collect(),
            radius: px(0.),
            display: px(180.),
            hover_group: None,
        }
    }

    /// Radius of the outer corners.
    pub fn radius(mut self, radius: Pixels) -> Self {
        self.radius = radius;
        self
    }

    /// Side of the whole collage on screen; picks the downloaded size.
    pub fn display_size(mut self, side: Pixels) -> Self {
        self.display = side;
        self
    }

    pub fn hover_group(mut self, group: impl Into<SharedString>) -> Self {
        self.hover_group = Some(group.into());
        self
    }
}

impl RenderOnce for CoverCollage {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let r = self.radius;
        let zero = px(0.);
        let half = self.display / 2.;
        let group = self.hover_group;
        let cell = |url: SharedString, corners: [bool; 4], side: Pixels| {
            let pick = |on: bool| if on { r } else { zero };
            div()
                .relative()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .overflow_hidden()
                .child(
                    CoverImage::new(url)
                        .display_size(side)
                        .corners(Corners {
                            top_left: pick(corners[0]),
                            top_right: pick(corners[1]),
                            bottom_right: pick(corners[2]),
                            bottom_left: pick(corners[3]),
                        })
                        .when_some(group.clone(), |image, group| image.hover_group(group)),
                )
        };
        let row = || div().flex().flex_1().min_h_0().gap(px(1.5));
        let column = || div().flex().flex_col().flex_1().min_w_0().gap(px(1.5));
        let urls = self.urls.clone();
        let root = div().size_full().flex().flex_col().gap(px(1.5));
        match urls.as_slice() {
            [] => root,
            [one] => root.child(cell(one.clone(), [true; 4], self.display)),
            [a, b] => root.child(
                row()
                    .child(cell(a.clone(), [true, false, false, true], self.display))
                    .child(cell(b.clone(), [false, true, true, false], self.display)),
            ),
            [a, b, c] => root.child(
                row()
                    .child(cell(a.clone(), [true, false, false, true], self.display))
                    .child(
                        column()
                            .child(cell(b.clone(), [false, true, false, false], half))
                            .child(cell(c.clone(), [false, false, true, false], half)),
                    ),
            ),
            [a, b, c, d, ..] => root
                .child(
                    row()
                        .child(cell(a.clone(), [true, false, false, false], half))
                        .child(cell(b.clone(), [false, true, false, false], half)),
                )
                .child(
                    row()
                        .child(cell(c.clone(), [false, false, false, true], half))
                        .child(cell(d.clone(), [false, false, true, false], half)),
                ),
        }
    }
}

/// The built-in collections that have their own artwork.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LibraryCoverKind {
    Likes,
    Cached,
    LocalFiles,
    AllOffline,
}

impl LibraryCoverKind {
    /// The embedded enamel plate, the same in both themes.
    pub fn asset(self) -> &'static str {
        match self {
            Self::Likes => "images/likes-cover.svg",
            Self::Cached => "images/cached-songs-cover.svg",
            Self::LocalFiles => "images/local-files-cover.svg",
            Self::AllOffline => "images/all-offline-cover.svg",
        }
    }
}

/// The cover of likes, cached songs or local files; fills its parent.
#[derive(IntoElement)]
pub struct LibraryCover {
    kind: LibraryCoverKind,
    radius: Pixels,
    size: Option<Pixels>,
}

impl LibraryCover {
    pub fn new(kind: LibraryCoverKind) -> Self {
        Self {
            kind,
            radius: px(0.),
            size: None,
        }
    }

    pub fn radius(mut self, radius: Pixels) -> Self {
        self.radius = radius;
        self
    }

    pub fn size(mut self, side: Pixels) -> Self {
        self.size = Some(side);
        self
    }
}

impl RenderOnce for LibraryCover {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let picture = img(self.kind.asset())
            .object_fit(ObjectFit::Cover)
            .rounded(self.radius);
        match self.size {
            Some(side) => picture.flex_none().size(side),
            None => picture.size_full(),
        }
    }
}
