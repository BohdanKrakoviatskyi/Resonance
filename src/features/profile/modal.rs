//! `ProfileModal.tsx` with the state of `useMyProfile.ts`: the frame, the profile card and the
//! editor beside it.

use std::{cell::Cell, cell::RefCell, collections::HashMap, rc::Rc, time::Duration};

use gpui::{
    AnyElement, App, Context, FontWeight, InteractiveElement as _, IntoElement, Overflow,
    ParentElement as _, Pixels, Point, Render, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, Task, Window, div, prelude::FluentBuilder as _, px, rgb,
};

use super::{
    data::Data,
    editor::Editor,
    grid::{Drag, Zones},
    layout::ModuleLayout,
    pickers::Picker,
};
use crate::{
    i18n::t,
    innertube::catalog,
    models::Track,
    player::Player,
    runtime,
    state::{History, Library, Modals, Profile, Services, YoutubeLibrary},
    theme::{self, ActiveTheme as _},
    ui::{Dialog, DialogActions, DialogButton, DialogHeader},
};

const MODAL_WIDTH: f32 = 820.;
pub(super) const EDIT_PANEL_WIDTH: f32 = 360.;
const CARD_GAP: f32 = 12.;

/// `#eeeef1` / `#161618`: the surface of the profile and editor cards.
pub(super) fn card_surface(cx: &App) -> gpui::Hsla {
    if cx.theme().is_dark {
        rgb(0x161618).into()
    } else {
        rgb(0xeeeef1).into()
    }
}

/// The profile window: shows while `Modals.profile_open`.
pub struct ProfileModal {
    pub(super) open: bool,
    pub(super) data: Data,
    pub(super) card_width: f32,
    pub(super) drag: Option<Drag>,
    pub(super) zones: Rc<RefCell<Zones>>,
    /// A module waiting for its picker where it was dropped: its key and the layout before.
    pub(super) awaiting: Option<(String, ModuleLayout)>,
    /// The layout shown while it differs from the saved one (dragging, awaiting setup).
    pub(super) shown_layout: Option<ModuleLayout>,
    pub(super) card_menu: Option<(String, Point<Pixels>)>,
    pub(super) track_menu: Option<(Track, Point<Pixels>)>,
    pub(super) picker: Option<Picker>,
    pub(super) editor: Option<Editor>,
    pub(super) confirm_discard: bool,
    pub(super) bio_open: bool,
    pub(super) bio_width: Rc<Cell<f32>>,
    pub(super) hovered_artist: Option<usize>,
    pub(super) artist_images: HashMap<String, Option<SharedString>>,
    artist_tasks: Vec<Task<()>>,
    /// Redraws the now playing bar once a second while the window is open.
    tick: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl ProfileModal {
    /// A closed window.
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let subscriptions = vec![
            cx.observe(&Modals::global(cx), |this, modals, cx| {
                let open = modals.read(cx).profile_open;
                if open != this.open {
                    this.set_open(open, cx);
                }
                cx.notify();
            }),
            cx.observe(&Profile::global(cx), |this, _, cx| this.refresh(cx)),
            cx.observe(&History::global(cx), |this, _, cx| this.refresh(cx)),
            cx.observe(&Library::global(cx), |this, _, cx| this.refresh(cx)),
            // the account, its playlists and its likes arrive after the first sync
            cx.observe(&YoutubeLibrary::global(cx), |this, _, cx| this.refresh(cx)),
            // switching between YouTube Music and SoundCloud changes whose profile this is
            cx.observe(&Services::global(cx), |this, _, cx| this.refresh(cx)),
            cx.observe(&Player::global(cx), |this, _, cx| {
                if this.open {
                    cx.notify();
                }
            }),
        ];
        Self {
            open: false,
            data: Data::default(),
            card_width: MODAL_WIDTH,
            drag: None,
            zones: Rc::default(),
            awaiting: None,
            shown_layout: None,
            card_menu: None,
            track_menu: None,
            picker: None,
            editor: None,
            confirm_discard: false,
            bio_open: false,
            bio_width: Rc::default(),
            hovered_artist: None,
            artist_images: HashMap::new(),
            artist_tasks: Vec::new(),
            tick: None,
            _subscriptions: subscriptions,
        }
    }

    fn set_open(&mut self, open: bool, cx: &mut Context<Self>) {
        self.open = open;
        self.drag = None;
        self.awaiting = None;
        self.shown_layout = None;
        self.card_menu = None;
        self.track_menu = None;
        self.picker = None;
        self.editor = None;
        self.confirm_discard = false;
        self.bio_open = false;
        self.hovered_artist = None;
        self.tick = None;
        if open {
            self.refresh(cx);
            self.tick = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                    if this.update(cx, |_, cx| cx.notify()).is_err() {
                        break;
                    }
                }
            }));
        } else {
            self.artist_tasks.clear();
            self.artist_images.retain(|_, image| image.is_some());
        }
    }

    pub(super) fn refresh(&mut self, cx: &mut Context<Self>) {
        if !self.open {
            return;
        }
        self.data = Data::read(cx);
        self.load_artist_images(cx);
        cx.notify();
    }

    /// Asks for the pictures of the top artists; the cover of a track stands in meanwhile.
    fn load_artist_images(&mut self, cx: &mut Context<Self>) {
        let wanted: Vec<String> = self
            .data
            .artists
            .iter()
            .filter_map(|artist| artist.id.clone())
            .filter(|id| !self.artist_images.contains_key(id))
            .collect();
        for id in wanted {
            self.artist_images.insert(id.clone(), None);
            self.artist_tasks.push(cx.spawn(async move |this, cx| {
                let asked = id.clone();
                let found = runtime::io(async move { catalog::artist_image(&asked).await }).await;
                let Ok(Ok(Some(url))) = found else {
                    return;
                };
                this.update(cx, |this, cx| {
                    this.artist_images.insert(id, Some(url.into()));
                    cx.notify();
                })
                .ok();
            }));
        }
    }

    pub(super) fn close(cx: &mut App) {
        Modals::global(cx).update(cx, |modals, cx| modals.set_profile_open(false, cx));
    }

    /// Escape and the backdrop leave the editor first, a second press closes the profile.
    fn dismiss(&mut self, cx: &mut Context<Self>) {
        if self.editor.is_some() {
            self.cancel_edit(cx);
        } else {
            // the store's observer of this view runs after this update
            cx.defer(Self::close);
        }
    }

    fn discard_prompt(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.weak_entity();
        let keep = view.clone();
        let discard = view.clone();
        let close = view;
        let stay = move |cx: &mut App| {
            keep.update(cx, |this, cx| {
                this.confirm_discard = false;
                cx.notify();
            })
            .ok();
        };
        Dialog::new("profile-discard")
            .open(self.confirm_discard)
            .max_width(px(400.))
            .priority(280)
            .on_close(move |_, cx| {
                close
                    .update(cx, |this, cx| {
                        this.confirm_discard = false;
                        cx.notify();
                    })
                    .ok();
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(20.))
                    .px(px(20.))
                    .pb(px(20.))
                    .child(
                        DialogHeader::new(t("profile.unsaved_title"))
                            .description(t("profile.unsaved_description")),
                    )
                    .child(
                        DialogActions::new()
                            .child(
                                DialogButton::new("keep")
                                    .label(t("profile.unsaved_keep"))
                                    .on_click(move |_, _, cx| stay(cx)),
                            )
                            .child(
                                DialogButton::new("discard")
                                    .danger()
                                    .label(t("profile.unsaved_discard"))
                                    .on_click(move |_, _, cx| {
                                        discard
                                            .update(cx, |this, cx| {
                                                this.confirm_discard = false;
                                                this.editor = None;
                                                cx.notify();
                                            })
                                            .ok();
                                    }),
                            ),
                    ),
            )
    }
}

impl Render for ProfileModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.weak_entity();
        let editing = self.editor.is_some();
        let max_width = if editing {
            MODAL_WIDTH + EDIT_PANEL_WIDTH + CARD_GAP
        } else {
            MODAL_WIDTH
        };
        let mut frame = Dialog::new("profile-modal")
            .open(self.open)
            .max_width(px(max_width))
            .backdrop(theme::black(0.4))
            .bare()
            .bg(gpui::transparent_black())
            .rounded(px(0.))
            .shadow(Vec::new())
            .on_close(move |_, cx| {
                view.update(cx, |this, cx| this.dismiss(cx)).ok();
            });
        // the two cards cast their own shadows
        frame.style().overflow.x = Some(Overflow::Visible);
        frame.style().overflow.y = Some(Overflow::Visible);
        if !self.open {
            return div().child(frame);
        }
        self.settle_drag(cx);

        let extra = if editing {
            EDIT_PANEL_WIDTH + CARD_GAP
        } else {
            0.
        };
        self.card_width = MODAL_WIDTH.min(f32::from(window.viewport_size().width) - 32. - extra);
        let surface = card_surface(cx);
        let card = move || {
            div()
                .flex()
                .flex_col()
                .flex_none()
                .min_h_0()
                .rounded(px(16.))
                .bg(surface)
                .overflow_hidden()
                .shadow(theme::dialog_shadow())
        };
        let header = self.header(window, cx);
        let overview = super::overview::overview(&self.data, cx);
        let modules = self.modules(cx);
        let profile_card = card().w(px(self.card_width)).child(
            div()
                .id("profile-scroll")
                .min_h_0()
                .overflow_y_scroll()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(20.))
                        .p(px(20.))
                        .font_weight(FontWeight::NORMAL)
                        .child(header)
                        .child(overview)
                        .child(modules),
                ),
        );
        let editor_card = editing.then(|| {
            let panel = self.edit_panel(cx);
            card().w(px(EDIT_PANEL_WIDTH)).ml(px(CARD_GAP)).child(panel)
        });
        let bio = self.bio_dialog(cx);
        let discard = self.discard_prompt(cx);
        let pickers = self.picker_dialog(cx);
        let menus = self.menus(cx);
        let floating: Option<AnyElement> = self.floating_card(cx);

        div().child(
            frame
                .child(
                    div()
                        .flex()
                        .items_stretch()
                        .min_h_0()
                        .child(profile_card)
                        .when_some(editor_card, |row, editor| row.child(editor)),
                )
                .child(bio)
                .child(pickers)
                .child(discard)
                .children(menus)
                .children(floating),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::{path::PathBuf, time::Duration};

    use gpui::{AppContext as _, Entity};

    use super::*;
    use crate::{
        models::{Cover, Track, TrackArtist},
        snapshot::Snapshot,
        state::{
            library::{SavedItem, SavedKind},
            profile::{ProfileDraft, ProfileImage},
        },
        theme::ThemeMode,
    };

    fn picture(name: &str, color: [u8; 3]) -> PathBuf {
        let path = std::env::temp_dir().join(format!("resonance-shot-{name}.png"));
        image::RgbImage::from_fn(400, 400, |x, y| {
            image::Rgb(color.map(|c| (u32::from(c) * (500 - (x + y) / 4) / 500) as u8))
        })
        .save(&path)
        .unwrap();
        path
    }

    fn track(ix: usize, title: &str, artist: &str) -> Track {
        let colors = [
            [220, 90, 70],
            [70, 130, 220],
            [90, 190, 120],
            [200, 160, 60],
            [160, 100, 210],
        ];
        let cover = picture(&format!("c{ix}"), colors[ix % colors.len()]);
        Track {
            id: format!("track{ix}"),
            title: title.into(),
            artists: vec![TrackArtist {
                id: None,
                name: artist.into(),
            }],
            duration_ms: 200_000 + ix as u64 * 11_000,
            cover: Some(Cover {
                url: format!("file://{}", cover.display()),
                width: None,
                height: None,
            }),
            ..Default::default()
        }
    }

    fn fill(cx: &mut App) {
        let tracks = [
            track(0, "Glimpse of Us", "Joji"),
            track(1, "Ночь", "Кино"),
            track(2, "Teardrop", "Massive Attack"),
            track(3, "Midnight City", "M83"),
            track(
                4,
                "A very long title of a song that cannot fit into its row at all",
                "Aphex Twin",
            ),
        ];
        History::global(cx).update(cx, |history, cx| {
            for (ix, track) in tracks.iter().enumerate() {
                for _ in 0..(6 - ix) {
                    history.record(track.clone(), cx);
                }
            }
        });
        Library::global(cx).update(cx, |library, cx| {
            for (ix, title) in ["Evening", "Focus"].into_iter().enumerate() {
                let id = library.create_playlist(title, None, cx);
                library.add_tracks(&id, tracks[ix..ix + 3].to_vec(), cx);
            }
            for (ix, track) in tracks.iter().take(3).enumerate() {
                library.toggle_saved(
                    SavedItem {
                        id: format!("MPREb_{ix}"),
                        kind: SavedKind::Album,
                        title: format!("Album {ix}"),
                        subtitle: Some("Artist".into()),
                        cover_url: track.cover_url().to_owned(),
                        ..Default::default()
                    },
                    cx,
                );
            }
        });
        let playlists: Vec<String> = Library::global(cx)
            .read(cx)
            .playlists()
            .iter()
            .map(|p| p.id.clone())
            .collect();
        Profile::global(cx).update(cx, |profile, cx| {
            profile
                .save_draft(
                    &ProfileDraft {
                        display_name: "Mira Kovač".into(),
                        username: "mira_k".into(),
                        bio: "Collecting night drives and slow mornings. Mostly trip hop, some post punk, and whatever the wave brings up after two in the morning. Recommendations are welcome, long albums even more so.".into(),
                    },
                    cx,
                )
                .unwrap();
            profile.set_pinned_playlists(playlists, cx);
            profile.set_saved_albums(vec!["MPREb_0".into(), "MPREb_1".into(), "MPREb_2".into()], cx);
            let avatar = std::fs::read(picture("avatar", [120, 90, 230])).unwrap();
            profile
                .set_image(ProfileImage::Avatar, Some((&avatar, "png")), cx)
                .unwrap();
        });
    }

    fn open(mode: ThemeMode, height: f32) -> (Snapshot, Entity<ProfileModal>) {
        let mut view = None;
        let shot = Snapshot::open(1280., height, mode, |window, cx| {
            let entity = cx.new(|cx| ProfileModal::new(window, cx));
            view = Some(entity.clone());
            entity
        });
        (shot, view.unwrap())
    }

    fn show(shot: &mut Snapshot, name: &str) {
        shot.update(|_, cx| {
            Modals::global(cx).update(cx, |modals, cx| modals.set_profile_open(true, cx));
        });
        shot.settle(Duration::from_millis(1500));
        shot.save(name);
    }

    #[test]
    #[ignore = "draws pictures"]
    fn snapshot_profile() {
        let (mut shot, _) = open(ThemeMode::Dark, 900.);
        show(&mut shot, "profile-empty");

        let (mut shot, view) = open(ThemeMode::Dark, 1400.);
        shot.update(|_, cx| fill(cx));
        show(&mut shot, "profile-dark");
        shot.update(|window, cx| view.update(cx, |this, cx| this.start_edit(window, cx)));
        shot.settle(Duration::from_millis(1000));
        shot.save("profile-edit");
        shot.update(|_, cx| {
            view.update(cx, |this, cx| {
                this.editor = None;
                this.open_picker(super::super::data::PINNED, cx)
            })
        });
        shot.settle(Duration::from_millis(1000));
        shot.save("profile-picker");

        let (mut shot, view) = open(ThemeMode::Light, 1400.);
        show(&mut shot, "profile-light");
        shot.update(|_, cx| {
            view.update(cx, |this, cx| {
                this.bio_open = true;
                cx.notify();
            })
        });
        shot.settle(Duration::from_millis(800));
        shot.save("profile-bio");
    }

    /// The card of a person signed in to YouTube Music.
    #[test]
    #[ignore = "draws pictures"]
    fn snapshot_profile_youtube() {
        let (mut shot, view) = open(ThemeMode::Dark, 1400.);
        shot.update(|_, cx| fill(cx));
        shot.update(|_, cx| {
            Modals::global(cx).update(cx, |modals, cx| modals.set_profile_open(true, cx));
        });
        shot.settle(Duration::from_millis(1500));
        // the sync that fills this in needs the network, so the store takes the account as is
        shot.update(|_, cx| {
            let avatar = picture("yt-avatar", [70, 150, 120]);
            // the last two are the playlists YouTube keeps for everyone
            let playlists = ["PL Evening", "PL Focus", "LM", "VLSE"]
                .map(|id| crate::models::Release {
                    id: id.into(),
                    title: id.trim_start_matches("PL ").into(),
                    ..Default::default()
                })
                .to_vec();
            let liked: Vec<Track> = (0..3).map(|ix| track(ix, "Liked", "Joji")).collect();
            YoutubeLibrary::global(cx).update(cx, |library, _| {
                library.with_account_for_tests(
                    crate::innertube::account::AccountInfo {
                        name: "Mira Kovač".into(),
                        handle: Some("@mira_k".into()),
                        avatar_url: Some(format!("file://{}", avatar.display())),
                        has_channel: true,
                        ..Default::default()
                    },
                    playlists,
                    liked,
                );
            });
            view.update(cx, |this, cx| this.refresh(cx));
        });
        shot.settle(Duration::from_millis(800));
        shot.save("profile-youtube");
        shot.update(|window, cx| view.update(cx, |this, cx| this.start_edit(window, cx)));
        shot.settle(Duration::from_millis(1000));
        shot.save("profile-edit-youtube");
    }

    fn mouse(shot: &mut Snapshot, event: impl gpui::InputEvent) {
        shot.update(|window, cx| {
            window.dispatch_event(event.to_platform_input(), cx);
        });
        shot.settle(Duration::from_millis(250));
    }

    /// Drags "Top tracks" into the hidden section with real input events.
    #[test]
    #[ignore = "draws pictures"]
    fn snapshot_profile_drag() {
        use gpui::{MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, point};
        let (mut shot, view) = open(ThemeMode::Dark, 1400.);
        shot.update(|_, cx| fill(cx));
        show(&mut shot, "profile-drag-before");
        let start = point(px(350.), px(385.));
        let end = point(px(640.), px(1130.));
        mouse(
            &mut shot,
            MouseDownEvent {
                button: MouseButton::Left,
                position: start,
                click_count: 1,
                ..Default::default()
            },
        );
        for step in [0.02, 0.1, 0.5, 0.9, 1.0, 1.0] {
            mouse(
                &mut shot,
                MouseMoveEvent {
                    position: point(
                        start.x + (end.x - start.x) * step,
                        start.y + (end.y - start.y) * step,
                    ),
                    pressed_button: Some(MouseButton::Left),
                    ..Default::default()
                },
            );
        }
        shot.save("profile-drag");
        mouse(
            &mut shot,
            MouseUpEvent {
                button: MouseButton::Left,
                position: end,
                click_count: 1,
                ..Default::default()
            },
        );
        shot.settle(Duration::from_millis(500));
        shot.save("profile-dropped");
        shot.update(|_, cx| {
            let layout = view.read(cx).layout(cx);
            assert!(
                super::super::layout::is_hidden(&layout, super::super::data::TOP_TRACKS),
                "{layout:?}"
            );
            assert_eq!(Profile::global(cx).read(cx).layout, layout);
        });
        mouse(
            &mut shot,
            MouseDownEvent {
                button: MouseButton::Right,
                position: point(px(850.), px(385.)),
                click_count: 1,
                ..Default::default()
            },
        );
        shot.settle(Duration::from_millis(500));
        shot.save("profile-menu");
    }
}
