//! `CreatePlaylistModal.tsx`: a playlist from scratch, or imported from a link.

use std::{cell::Cell, path::PathBuf, rc::Rc, time::Duration};

use gpui::{
    AppContext as _, Context, Entity, FontWeight, IntoElement, PathPromptOptions, Render,
    SharedString, Subscription, Task, Window, div, prelude::*, px, svg,
};

use super::{close, item_card, toast};
use crate::{
    features::library::local::text::counted,
    i18n::t,
    innertube::{self, catalog},
    models::Track,
    playlist_import, runtime, soundcloud,
    state::{
        Import, Library,
        import_store::{ImportLink, parse_import_url},
        modal_store::AlbumDetail,
    },
    theme::{ActiveTheme as _, radius, text},
    ui::{
        CoverImage, Dialog, DialogActions, DialogButton, DialogHeader, Skeleton, TextInput,
        TextInputEvent, ToastVariant, tooltip,
    },
    util::cover,
};

const TITLE_MAX: usize = 20;
const DESCRIPTION_MAX: usize = 300;
const PREVIEW_DELAY: Duration = Duration::from_millis(400);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Create,
    Import,
}

/// What the pasted link points at.
#[derive(Clone, PartialEq)]
enum Preview {
    None,
    Loading,
    Ready {
        title: SharedString,
        cover_url: String,
        count: usize,
    },
    Failed(&'static str),
}

/// The form of a new playlist.
pub(super) struct CreatePlaylist {
    tab: Tab,
    title: Entity<TextInput>,
    title_length: Rc<Cell<usize>>,
    description: Entity<TextInput>,
    show_description: bool,
    cover: Option<PathBuf>,
    cover_error: Option<&'static str>,
    link: Entity<TextInput>,
    link_service: Rc<Cell<Option<&'static str>>>,
    preview: Preview,
    preview_task: Option<Task<()>>,
    picking: Option<Task<()>>,
    create_error: Option<&'static str>,
    import_error: Option<&'static str>,
    pending_track: Option<Track>,
    pending_album: Option<AlbumDetail>,
    focus_pending: bool,
    _subscriptions: Vec<Subscription>,
}

/// The service a pasted link belongs to.
fn service_of(raw: &str) -> Option<&'static str> {
    parse_import_url(raw).ok().map(|link| link.service())
}

async fn load_preview(link: ImportLink) -> innertube::Result<Preview> {
    Ok(match link {
        ImportLink::Video(id) => {
            let track = catalog::track(&id).await?;
            Preview::Ready {
                title: track.title.clone().into(),
                cover_url: track.cover_url().to_owned(),
                count: 1,
            }
        }
        ImportLink::Playlist(id) => {
            let details = catalog::playlist(&id).await?;
            let count = details
                .track_count
                .map_or(details.tracks.len(), |count| count as usize);
            Preview::Ready {
                title: details.title.into(),
                cover_url: details.cover.map(|cover| cover.url).unwrap_or_default(),
                count,
            }
        }
        ImportLink::SoundCloud(url) => {
            let found = soundcloud::resolve(&url).await?;
            Preview::Ready {
                title: found.title.into(),
                cover_url: found.cover_url,
                count: found.tracks.len(),
            }
        }
        ImportLink::Named(service, url) => {
            let found = playlist_import::fetch(service, url).await?;
            Preview::Ready {
                title: found.title.into(),
                cover_url: found.cover_url,
                count: found.tracks.len(),
            }
        }
    })
}

impl CreatePlaylist {
    pub(super) fn new(
        initial_url: String,
        pending_track: Option<Track>,
        pending_album: Option<AlbumDetail>,
        cx: &mut Context<Self>,
    ) -> Self {
        let prefill: String = pending_album
            .as_ref()
            .map(|album| album.title.chars().take(TITLE_MAX).collect())
            .unwrap_or_default();
        let title_length = Rc::new(Cell::new(prefill.encode_utf16().count()));
        let counter = title_length.clone();
        let title = cx.new(|cx| {
            TextInput::new(cx)
                .placeholder(t("common.playlist_name"))
                .max_length(TITLE_MAX)
                .with_text(prefill)
                .suffix(move |_, cx| {
                    div()
                        .text_size(px(12.))
                        .text_color(cx.colors().text_tertiary)
                        .child(format!("{}/{TITLE_MAX}", counter.get()))
                        .into_any_element()
                })
                .rounded(radius::ITEM)
        });
        let description = cx.new(|cx| {
            TextInput::new(cx)
                .placeholder(t("common.description_placeholder"))
                .multiline(2)
                .max_length(DESCRIPTION_MAX)
                .rounded(radius::ITEM)
        });
        let link_service = Rc::new(Cell::new(service_of(&initial_url)));
        let detected = link_service.clone();
        let link = cx.new(|cx| {
            TextInput::new(cx)
                .placeholder(t("common.paste_link_placeholder"))
                .with_text(initial_url.clone())
                .prefix(|_, cx| {
                    svg()
                        .path("icons/mingcute/link-line.svg")
                        .size(px(16.))
                        .flex_none()
                        .text_color(cx.colors().text_secondary)
                        .into_any_element()
                })
                .suffix(move |_, cx| {
                    let Some(service) = detected.get() else {
                        return div().into_any_element();
                    };
                    div()
                        .id("detected-source")
                        .tooltip(tooltip(service))
                        .child(
                            svg()
                                .path("icons/mingcute/check-line.svg")
                                .size(px(16.))
                                .text_color(cx.colors().accent_primary),
                        )
                        .into_any_element()
                })
                .rounded(radius::ITEM)
        });
        let subscriptions = vec![
            cx.subscribe(&title, |this, input, event, cx| match event {
                TextInputEvent::Change(value) => {
                    this.title_length.set(value.encode_utf16().count());
                    if this.create_error.take().is_some() {
                        input.update(cx, |input, cx| input.set_error(false, cx));
                    }
                    cx.notify();
                }
                TextInputEvent::Submit => this.create(cx),
                _ => {}
            }),
            cx.subscribe(&link, |this, input, event, cx| match event {
                TextInputEvent::Change(value) => {
                    this.link_service.set(service_of(value));
                    if this.import_error.take().is_some() {
                        input.update(cx, |input, cx| input.set_error(false, cx));
                    }
                    this.look_up(PREVIEW_DELAY, cx);
                }
                TextInputEvent::Submit => this.import(cx),
                _ => {}
            }),
        ];
        let mut this = Self {
            tab: if initial_url.is_empty() {
                Tab::Create
            } else {
                Tab::Import
            },
            title,
            title_length,
            description,
            show_description: false,
            cover: None,
            cover_error: None,
            link,
            link_service,
            preview: Preview::None,
            preview_task: None,
            picking: None,
            create_error: None,
            import_error: None,
            pending_track,
            pending_album,
            focus_pending: true,
            _subscriptions: subscriptions,
        };
        this.look_up(Duration::ZERO, cx);
        this
    }

    /// Reads what the link points at, after a pause in typing.
    fn look_up(&mut self, delay: Duration, cx: &mut Context<Self>) {
        self.preview_task = None;
        let Ok(link) = parse_import_url(self.link.read(cx).text()) else {
            self.preview = Preview::None;
            cx.notify();
            return;
        };
        self.preview = Preview::Loading;
        self.preview_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let answer = runtime::io(load_preview(link)).await;
            let _ = this.update(cx, |this, cx| {
                this.preview = match answer {
                    Ok(Ok(preview)) => preview,
                    Ok(Err(error)) => Preview::Failed(error.message_key()),
                    Err(_) => Preview::Failed("common.failed_import_playlist"),
                };
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn create(&mut self, cx: &mut Context<Self>) {
        let title = self.title.read(cx).text().trim().to_owned();
        if title.is_empty() {
            self.create_error = Some("common.name_required");
            self.title.update(cx, |input, cx| input.set_error(true, cx));
            cx.notify();
            return;
        }
        let description = self.description.read(cx).text().trim().to_owned();
        let cover = self.cover.clone();
        let (track, album) = (self.pending_track.take(), self.pending_album.take());
        let library = Library::global(cx);
        let (track_added, album_added) = library.update(cx, |library, cx| {
            let text = Some(description.as_str()).filter(|text| !text.is_empty());
            let id = library.create_playlist(&title, text, cx);
            if let Some(cover) = cover {
                library.set_playlist_cover(&id, Some(cover), cx);
            }
            let track = track.map(|track| library.add_to_playlist(&id, vec![track], cx));
            let album = album.map(|album| library.add_to_playlist(&id, album.tracks, cx));
            (track, album)
        });
        match track_added {
            Some(0) => toast(
                cx,
                t("common.failed_add_playlist"),
                ToastVariant::Error,
                None,
            ),
            Some(_) => {
                let name = Some(title.clone());
                toast(
                    cx,
                    t("common.added_to_playlist"),
                    ToastVariant::Checkmark,
                    name,
                );
            }
            None => {}
        }
        match album_added {
            Some(0) => toast(
                cx,
                t("common.failed_add_playlist"),
                ToastVariant::Error,
                None,
            ),
            Some(added) => {
                let name = format!("{} · {title}", counted("common.tracks", added));
                toast(
                    cx,
                    t("common.added_to_playlist"),
                    ToastVariant::Checkmark,
                    Some(name),
                );
            }
            None => {}
        }
        close(cx);
    }

    fn import(&mut self, cx: &mut Context<Self>) {
        let url = self.link.read(cx).text().trim().to_owned();
        let error = if url.is_empty() {
            Some("common.paste_link_first")
        } else if parse_import_url(&url).is_err() {
            Some("common.unsupported_link")
        } else {
            let pending = self.pending_track.clone();
            Import::global(cx)
                .update(cx, |import, cx| import.start_import(&url, pending, cx))
                .err()
                .map(|_| "common.failed_import_playlist")
        };
        match error {
            Some(error) => {
                self.import_error = Some(error);
                self.link.update(cx, |input, cx| input.set_error(true, cx));
                cx.notify();
            }
            None => close(cx),
        }
    }

    fn pick_cover(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        self.picking = Some(cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = picked.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = this.update(cx, |this, cx| this.set_cover(path, cx));
            }
        }));
    }

    fn set_cover(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        match cover::check_picked_file(&path) {
            Ok(()) => {
                self.cover = Some(path);
                self.cover_error = None;
            }
            Err(error) => self.cover_error = Some(error),
        }
        cx.notify();
    }

    fn link_button(
        id: &'static str,
        label: SharedString,
        cx: &Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let colors = cx.colors();
        let hover = colors.text_primary;
        div()
            .id(id)
            .cursor_pointer()
            .text_size(text::CAPTION)
            .text_color(colors.text_tertiary)
            .hover(move |s| s.text_color(hover))
            .child(label)
    }

    fn error_line(key: &'static str, cx: &Context<Self>) -> gpui::Div {
        div()
            .text_size(text::CAPTION)
            .text_color(cx.colors().accent_primary)
            .child(t(key))
    }

    fn cancel_button() -> DialogButton {
        DialogButton::new("cancel")
            .label(t("common.cancel"))
            .on_click(|_, _, cx| close(cx))
    }

    /// The two-way switch under the header.
    fn tabs(&self, cx: &mut Context<Self>) -> gpui::Div {
        let colors = cx.colors().clone();
        let tab = |tab: Tab, id: &'static str, label: &str| {
            let active = self.tab == tab;
            div()
                .id(id)
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .h(px(34.))
                .rounded(crate::theme::radius::CONTROL)
                .cursor_pointer()
                .text_size(text::BODY)
                .font_weight(FontWeight::MEDIUM)
                .text_color(if active {
                    colors.text_primary
                } else {
                    colors.text_secondary
                })
                .when(active, |d| d.bg(colors.fill_hover))
                .hover(|s| s.text_color(colors.text_primary))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.tab != tab {
                        this.tab = tab;
                        this.focus_pending = true;
                        cx.notify();
                    }
                }))
                .child(t(label))
        };
        div()
            .flex()
            .p(px(4.))
            .rounded(radius::ITEM)
            .bg(colors.fill)
            .child(tab(Tab::Create, "tab-create", "common.from_scratch"))
            .child(tab(Tab::Import, "tab-import", "common.import"))
    }

    fn create_form(&self, cx: &mut Context<Self>) -> gpui::Div {
        let cover = self
            .cover
            .as_ref()
            .map(|path| format!("file://{}", path.display()));
        let extras = div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(8.))
            .when(!self.show_description, |column| {
                column.child(
                    Self::link_button(
                        "add-description",
                        format!("+ {}", t("common.description_placeholder")).into(),
                        cx,
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.show_description = true;
                        this.description
                            .update(cx, |input, cx| input.focus(window, cx));
                        cx.notify();
                    })),
                )
            })
            .child(match cover {
                None => Self::link_button(
                    "add-cover",
                    format!("+ {}", t("playlist.cover.change")).into(),
                    cx,
                )
                .on_click(cx.listener(|this, _, _, cx| this.pick_cover(cx)))
                .into_any_element(),
                Some(url) => div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .id("cover")
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| this.pick_cover(cx)))
                            .child(CoverImage::new(url).size(px(52.)).radius(radius::CONTROL)),
                    )
                    .child(
                        Self::link_button("remove-cover", t("playlist.cover.remove"), cx).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.cover = None;
                                cx.notify();
                            }),
                        ),
                    )
                    .into_any_element(),
            });
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(self.title.clone())
            .when(self.show_description, |form| {
                form.child(self.description.clone())
            })
            .child(extras)
            .children(self.cover_error.map(|key| Self::error_line(key, cx)))
            .children(self.create_error.map(|key| Self::error_line(key, cx)))
            .child(
                DialogActions::new()
                    .mt(px(6.))
                    .child(Self::cancel_button())
                    .child(
                        DialogButton::new("create")
                            .primary()
                            .label(t("common.create"))
                            .on_click(cx.listener(|this, _, _, cx| this.create(cx))),
                    ),
            )
    }

    fn import_form(&self, cx: &mut Context<Self>) -> gpui::Div {
        let colors = cx.colors().clone();
        let preview = match &self.preview {
            Preview::None => None,
            Preview::Loading => Some(
                div()
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .p(px(10.))
                    .rounded(radius::XL2)
                    .bg(colors.fill)
                    .child(Skeleton::new().size(px(52.)).rounded(radius::CONTROL))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .child(Skeleton::new().w(px(160.)).h(px(14.)))
                            .child(Skeleton::new().w(px(80.)).h(px(12.))),
                    )
                    .into_any_element(),
            ),
            Preview::Ready {
                title,
                cover_url,
                count,
            } => Some(
                item_card(
                    cover_url.clone(),
                    radius::CONTROL,
                    title.clone(),
                    counted("common.tracks", *count).into_any_element(),
                    cx,
                )
                .into_any_element(),
            ),
            Preview::Failed(key) => Some(Self::error_line(key, cx).into_any_element()),
        };
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(self.link.clone())
            .children(self.import_error.map(|key| Self::error_line(key, cx)))
            .children(preview)
            .child(
                DialogActions::new()
                    .mt(px(6.))
                    .child(Self::cancel_button())
                    .child(
                        DialogButton::new("import")
                            .primary()
                            .label(t("common.import"))
                            .on_click(cx.listener(|this, _, _, cx| this.import(cx))),
                    ),
            )
    }
}

impl Render for CreatePlaylist {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.focus_pending) {
            let input = match self.tab {
                Tab::Create => &self.title,
                Tab::Import => &self.link,
            };
            input.update(cx, |input, cx| input.focus(window, cx));
        }
        let create = self.tab == Tab::Create;
        let header = if create {
            DialogHeader::new(t("common.from_scratch"))
                .description(t("common.create_empty_playlist"))
        } else {
            DialogHeader::new(t("common.import_playlist"))
                .description(t("common.import_sources_hint"))
        };
        let tabs = self.tabs(cx);
        let form = if create {
            self.create_form(cx)
        } else {
            self.import_form(cx)
        };
        Dialog::new("create-playlist")
            .open(true)
            .max_width(px(440.))
            .animate_height()
            .on_close(|_, cx| close(cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .px(px(20.))
                    .pb(px(20.))
                    .font_weight(FontWeight::NORMAL)
                    .child(header)
                    .child(tabs)
                    .child(form),
            )
    }
}
