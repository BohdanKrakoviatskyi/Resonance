//! `CoverCollage` of `PlaylistCard.tsx` and the covers of the built-in collections.

use gpui::{
    App, Corners, IntoElement, ParentElement as _, Pixels, RenderOnce, SharedString, Styled as _,
    Window, div, prelude::FluentBuilder as _, px, relative, svg,
};

use crate::{
    theme::{ActiveTheme as _, radius},
    ui::CoverImage,
};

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
    /// One bold shape in the ground's color on a block of ink.
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let (ground, ink) = (cx.colors().bg_primary, cx.colors().text_primary);
        let shape = |x: f32, y: f32, share: f32| {
            div()
                .absolute()
                .left(relative(x))
                .top(relative(y))
                .w(relative(share))
                .h(relative(share))
        };
        let block = div()
            .relative()
            .overflow_hidden()
            .rounded(self.radius)
            .bg(ink);
        let block = match self.kind {
            LibraryCoverKind::Likes => block.child(
                shape(-0.06, 0.1, 1.12).child(
                    svg()
                        .path("icons/mingcute/heart-fill.svg")
                        .size_full()
                        .text_color(ground),
                ),
            ),
            LibraryCoverKind::Cached => block
                .child(shape(0.1, 0.5, 0.8).rounded(radius::FULL).bg(ground))
                .child(shape(0.36, 0.76, 0.28).rounded(radius::FULL).bg(ink)),
            LibraryCoverKind::LocalFiles => block
                .child(shape(0.14, 0.14, 0.52).bg(ground))
                .child(shape(0.34, 0.34, 0.52).bg(ink))
                .child(shape(0.4, 0.4, 0.46).bg(ground)),
            LibraryCoverKind::AllOffline => block
                .child(shape(0.12, 0.12, 0.34).rounded(radius::FULL).bg(ground))
                .child(shape(0.54, 0.12, 0.34).bg(ground))
                .child(shape(0.12, 0.54, 0.34).bg(ground))
                .child(shape(0.54, 0.54, 0.34).rounded(radius::FULL).bg(ground)),
        };
        match self.size {
            Some(side) => block.flex_none().size(side),
            None => block.size_full(),
        }
    }
}
