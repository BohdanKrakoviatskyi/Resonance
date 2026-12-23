//! `edit/useProfileEditor.tsx` and `edit/ProfileEditPanel.tsx`, with the banner and the name font.

use std::path::{Path, PathBuf};

use gpui::{
    AnyElement, App, AppContext as _, Context, ElementId, Entity, Focusable as _, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, PathPromptOptions, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window, div,
    prelude::FluentBuilder as _, px, rgb, svg,
};

use super::{
    header::{NAME_FONTS, Shown, name_family},
    modal::ProfileModal,
    modules::{heading, surface},
};
use crate::{
    i18n::t,
    state::{
        Profile,
        profile::{
            BIO_MAX, DISPLAY_NAME_MAX, ProfileDraft, ProfileDraftError, ProfileImage, bio_fits,
            file_url, validate_draft,
        },
    },
    theme::{self, ActiveTheme as _, font, radius, text},
    ui::{
        CoverImage, Spinner, TextInput, TextInputEvent, ToastOptions, ToastVariant, UserAvatar,
        show_toast, tooltip,
    },
    util::cover,
};

/// The largest picture the editor takes.
const IMAGE_MAX_BYTES: u64 = 8 * 1024 * 1024;
const USERNAME_MAX: usize = 30;

/// What the draft does with a picture.
#[derive(Clone, Debug, Default, PartialEq)]
enum ImageEdit {
    #[default]
    Keep,
    Remove,
    /// A cropped copy in the temporary directory.
    New(PathBuf),
}

/// The draft behind the edit panel.
pub(super) struct Editor {
    name: Entity<TextInput>,
    username: Entity<TextInput>,
    bio: Entity<TextInput>,
    initial: ProfileDraft,
    initial_font: Option<String>,
    font: Option<String>,
    avatar: ImageEdit,
    banner: ImageEdit,
    /// The name, handle and picture belong to the signed-in YouTube Music account.
    connected: bool,
    /// A picture being cropped.
    preparing: Option<Task<()>>,
    _changes: [Subscription; 3],
}

impl Editor {
    fn draft(&self, cx: &App) -> ProfileDraft {
        ProfileDraft {
            display_name: self.name.read(cx).text().to_owned(),
            username: self.username.read(cx).text().to_owned(),
            bio: self.bio.read(cx).text().to_owned(),
        }
    }

    fn dirty(&self, cx: &App) -> bool {
        self.draft(cx) != self.initial
            || self.font != self.initial_font
            || self.avatar != ImageEdit::Keep
            || self.banner != ImageEdit::Keep
    }

    /// The profile as it will look once saved.
    pub(super) fn preview(&self, shown: &mut Shown, cx: &App) {
        let draft = self.draft(cx);
        if !self.connected {
            if !draft.display_name.trim().is_empty() {
                shown.name = draft.display_name.trim().to_owned();
            }
            if !draft.username.trim().is_empty() {
                shown.username = draft.username.trim().to_lowercase();
            }
        }
        shown.bio = draft.bio.trim().to_owned();
        let apply = |edit: &ImageEdit, slot: &mut Option<SharedString>| match edit {
            ImageEdit::Keep => {}
            ImageEdit::Remove => *slot = None,
            ImageEdit::New(path) => *slot = Some(file_url(path).into()),
        };
        if !self.connected {
            apply(&self.avatar, &mut shown.avatar);
        }
        apply(&self.banner, &mut shown.banner);
        shown.font = name_family(self.font.as_deref());
    }
}

/// The toast of a refused picture: its key and, for a large one, the file name.
type Refusal = (&'static str, Option<String>);

/// Checks a picked file and writes the cropped copy that will be saved. Blocking.
fn prepare(source: &Path, which: ProfileImage, target_dir: &Path) -> Result<PathBuf, Refusal> {
    let extension = source
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase);
    match extension.as_deref() {
        Some("gif") => return Err(("profile.edit.errors.image_animated", None)),
        Some("png" | "jpg" | "jpeg" | "webp") => {}
        _ => return Err(("profile.edit.errors.image_type", None)),
    }
    let failed = ("profile.edit.errors.upload_failed", None);
    if std::fs::metadata(source).map_err(|_| failed.clone())?.len() > IMAGE_MAX_BYTES {
        let name = source.file_name().map(|n| n.to_string_lossy().into_owned());
        return Err(("profile.edit.image_too_big", name));
    }
    let name = format!("resonance-profile-{}", crate::state::uuid_v4());
    match which {
        ProfileImage::Avatar => {
            let target = target_dir.join(format!("{name}.png"));
            cover::render_cover(source, &target)
                .map_err(|_| ("profile.edit.errors.image_type", None))
        }
        ProfileImage::Banner => {
            let target = target_dir.join(format!("{name}.jpg"));
            let image = image::ImageReader::open(source)
                .and_then(|reader| reader.with_guessed_format())
                .map_err(|_| failed.clone())?
                .decode()
                .map_err(|_| ("profile.edit.errors.image_type", None))?;
            let (x, y, width, height) = banner_crop(image.width(), image.height());
            let out = width.min(1600);
            image
                .crop_imm(x, y, width, height)
                .resize_exact(out, (out / 4).max(1), image::imageops::FilterType::Lanczos3)
                .to_rgb8()
                .save_with_format(&target, image::ImageFormat::Jpeg)
                .map_err(|_| failed)?;
            Ok(target)
        }
    }
}

/// The centred 4:1 part of a picture: x, y, width, height.
fn banner_crop(width: u32, height: u32) -> (u32, u32, u32, u32) {
    let crop_width = width.min(height.saturating_mul(4)).max(1);
    let crop_height = (crop_width / 4).clamp(1, height.max(1));
    (
        (width - crop_width.min(width)) / 2,
        (height - crop_height.min(height)) / 2,
        crop_width,
        crop_height,
    )
}

/// The darkened camera over a picture, which picks a new avatar.
pub(super) fn camera_overlay(
    id: &'static str,
    size: f32,
    cx: &mut Context<ProfileModal>,
) -> AnyElement {
    div()
        .id(id)
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .rounded(radius::ITEM)
        .bg(theme::black(0.45))
        .cursor_pointer()
        .opacity(0.)
        .hover(|s| s.opacity(1.))
        .on_click(cx.listener(|this, _, _, cx| this.pick_image(ProfileImage::Avatar, cx)))
        .child(
            svg()
                .path("icons/mingcute/camera-line.svg")
                .size(px(size))
                .text_color(theme::white(1.)),
        )
        .into_any_element()
}

/// The shape of the editor's buttons, without colors.
fn button(id: impl Into<ElementId>) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .h(px(28.))
        .px(px(10.))
        .rounded(radius::CONTROL)
        .cursor_pointer()
        .text_size(text::BODY)
        .font_weight(FontWeight::MEDIUM)
}

/// A filled button of the editor.
fn press(id: impl Into<ElementId>, cx: &App) -> gpui::Stateful<gpui::Div> {
    let colors = cx.colors();
    let (hover, color) = (colors.fill_strong, colors.text_primary);
    button(id)
        .bg(colors.fill_hover)
        .text_color(color)
        .hover(move |s| s.bg(hover))
}

/// The filled button in the brand color.
fn primary(id: impl Into<ElementId>, cx: &App) -> gpui::Stateful<gpui::Div> {
    let colors = cx.colors();
    button(id)
        .bg(colors.btn_primary_bg)
        .text_color(colors.btn_primary_text)
        .hover(|s| s.opacity(0.9))
}

fn icon(path: &'static str, size: f32, cx: &App) -> gpui::Svg {
    svg()
        .path(path)
        .flex_none()
        .size(px(size))
        .text_color(cx.colors().text_primary)
}

/// A labelled plate around an input, with a counter and a note under it.
fn field(
    label: SharedString,
    counter: Option<String>,
    note: Option<SharedString>,
    input: AnyElement,
    cx: &App,
) -> gpui::Div {
    let colors = cx.colors();
    let red = rgb(if cx.theme().is_dark {
        0xf87171
    } else {
        0xef4444
    });
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .px(px(12.))
                .py(px(8.))
                .rounded(radius::ITEM)
                .bg(colors.fill)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.))
                        .text_size(text::CAPTION)
                        .text_color(colors.text_secondary)
                        .child(label)
                        .children(
                            counter.map(|counter| {
                                div().text_color(colors.text_tertiary).child(counter)
                            }),
                        ),
                )
                .child(input),
        )
        .children(note.map(|note| {
            div()
                .px(px(4.))
                .text_size(text::CAPTION)
                .text_color(red)
                .child(note)
        }))
}

/// The length as `maxLength` counts it.
fn units(value: &str) -> usize {
    value.encode_utf16().count()
}

impl ProfileModal {
    pub(super) fn start_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let profile = Profile::global(cx).read(cx);
        let initial = profile.draft();
        let font = profile.name_font.clone();
        let input = |value: &str, max: usize, cx: &mut Context<Self>| {
            let value = value.to_owned();
            cx.new(|cx| TextInput::new(cx).with_text(value).max_length(max).bare())
        };
        let name = input(&initial.display_name, DISPLAY_NAME_MAX, cx);
        let username = input(&initial.username, USERNAME_MAX, cx);
        let bio_text = initial.bio.clone();
        let bio = cx.new(|cx| {
            TextInput::new(cx)
                .with_text(bio_text)
                .max_length(BIO_MAX)
                .placeholder(t("profile.no_bio"))
                .multiline(3)
                .bare()
        });
        let changed = |this: &mut Self,
                       input: Entity<TextInput>,
                       event: &TextInputEvent,
                       cx: &mut Context<Self>| {
            match event {
                TextInputEvent::Submit => this.save(cx),
                TextInputEvent::Change(value)
                    if this.editor.as_ref().is_some_and(|e| e.username == input) =>
                {
                    let lower = value.to_lowercase();
                    if lower != *value {
                        input.update(cx, |input, cx| input.set_text(lower, cx));
                    }
                }
                _ => {}
            }
            cx.notify();
        };
        let changes = [
            cx.subscribe(&name, changed),
            cx.subscribe(&username, changed),
            cx.subscribe(&bio, changed),
        ];
        // the account's own name and handle cannot be edited here, so the cursor starts in the bio
        let connected = self.shown(cx).on_youtube;
        let focus = if connected {
            bio.focus_handle(cx)
        } else {
            name.focus_handle(cx)
        };
        window.focus(&focus, cx);
        self.card_menu = None;
        self.editor = Some(Editor {
            name,
            username,
            bio,
            initial,
            initial_font: font.clone(),
            font,
            avatar: ImageEdit::Keep,
            banner: ImageEdit::Keep,
            connected,
            preparing: None,
            _changes: changes,
        });
        cx.notify();
    }

    /// Leaves the editor, asking first when something changed.
    pub(super) fn cancel_edit(&mut self, cx: &mut Context<Self>) {
        if self.editor.as_ref().is_some_and(|editor| editor.dirty(cx)) {
            self.confirm_discard = true;
        } else {
            self.editor = None;
        }
        cx.notify();
    }

    fn can_save(&self, cx: &App) -> bool {
        self.editor.as_ref().is_some_and(|editor| {
            let draft = editor.draft(cx);
            let valid = if editor.connected {
                bio_fits(&draft.bio)
            } else {
                validate_draft(&draft).is_empty()
            };
            editor.preparing.is_none() && editor.dirty(cx) && valid
        })
    }

    pub(super) fn save(&mut self, cx: &mut Context<Self>) {
        if !self.can_save(cx) {
            return;
        }
        let Some(editor) = self.editor.as_ref() else {
            return;
        };
        let draft = editor.draft(cx);
        let font = editor.font.clone();
        let connected = editor.connected;
        let images = [
            (ProfileImage::Avatar, editor.avatar.clone()),
            (ProfileImage::Banner, editor.banner.clone()),
        ];
        let saved = Profile::global(cx).update(cx, |profile, cx| {
            for (which, edit) in images {
                match edit {
                    ImageEdit::Keep => {}
                    ImageEdit::Remove => profile.set_image(which, None, cx)?,
                    ImageEdit::New(path) => {
                        let bytes = std::fs::read(&path)?;
                        let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("png");
                        profile.set_image(which, Some((&bytes, extension)), cx)?;
                        if let Err(error) = std::fs::remove_file(&path) {
                            log::warn!("temporary profile picture: {error}");
                        }
                    }
                }
            }
            profile.set_name_font(font, cx);
            if connected {
                profile.set_bio(&draft.bio, cx);
            } else if profile.save_draft(&draft, cx).is_err() {
                // checked by `can_save`
                log::warn!("the profile draft stopped being valid");
            }
            std::io::Result::Ok(())
        });
        match saved {
            Ok(()) => self.editor = None,
            Err(error) => {
                log::warn!("saving the profile: {error}");
                show_toast(
                    cx,
                    t("profile.edit.errors.save_failed"),
                    ToastVariant::Error,
                    ToastOptions::default(),
                );
            }
        }
        cx.notify();
    }

    pub(super) fn pick_image(&mut self, which: ProfileImage, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            this.update(cx, |this, cx| this.use_image(which, path, cx))
                .ok();
        })
        .detach();
    }

    /// Crops the picked file off the UI thread and puts it into the draft.
    pub(super) fn use_image(&mut self, which: ProfileImage, path: PathBuf, cx: &mut Context<Self>) {
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        let work = cx.background_spawn(async move { prepare(&path, which, &std::env::temp_dir()) });
        editor.preparing = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            this.update(cx, |this, cx| {
                let Some(editor) = this.editor.as_mut() else {
                    return;
                };
                editor.preparing = None;
                match result {
                    Ok(path) => match which {
                        ProfileImage::Avatar => editor.avatar = ImageEdit::New(path),
                        ProfileImage::Banner => editor.banner = ImageEdit::New(path),
                    },
                    Err((key, file)) => {
                        let options = match file {
                            Some(file) => ToastOptions::default().description(file),
                            None => ToastOptions::default(),
                        };
                        show_toast(cx, t(key), ToastVariant::Error, options);
                    }
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn remove_image(&mut self, which: ProfileImage, cx: &mut Context<Self>) {
        let profile = Profile::global(cx).read(cx);
        let stored = match which {
            ProfileImage::Avatar => profile.avatar_path.is_some(),
            ProfileImage::Banner => profile.banner_path.is_some(),
        };
        let edit = if stored {
            ImageEdit::Remove
        } else {
            ImageEdit::Keep
        };
        if let Some(editor) = self.editor.as_mut() {
            match which {
                ProfileImage::Avatar => editor.avatar = edit,
                ProfileImage::Banner => editor.banner = edit,
            }
        }
        cx.notify();
    }

    fn set_font(&mut self, font: Option<String>, cx: &mut Context<Self>) {
        if let Some(editor) = self.editor.as_mut() {
            editor.font = font;
        }
        cx.notify();
    }

    fn media_header(&mut self, shown: &Shown, cx: &mut Context<Self>) -> gpui::Div {
        let colors = cx.colors().clone();
        let avatar = div()
            .relative()
            .flex_none()
            .child(
                UserAvatar::new()
                    .name(shown.name.clone())
                    .url(shown.avatar.clone())
                    .size(px(64.))
                    .borderless()
                    .background(colors.bg_panel),
            )
            .when(!shown.on_youtube, |avatar| {
                avatar.child(camera_overlay("editor-avatar", 20., cx))
            });
        let remove = (shown.avatar.is_some() && !shown.on_youtube).then(|| {
            press("remove-avatar", cx)
                .w(px(28.))
                .px(px(0.))
                .tooltip(tooltip(t("common.remove")))
                .on_click(cx.listener(|this, _, _, cx| this.remove_image(ProfileImage::Avatar, cx)))
                .child(icon("icons/mingcute/delete2-line.svg", 14., cx))
        });
        let beside = if shown.on_youtube {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(6.))
                .pb(px(2.))
                .child(
                    div()
                        .line_clamp(2)
                        .text_size(text::LABEL)
                        .line_height(px(18.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.text_tertiary)
                        .child(t("profile.edit.avatar_from_youtube")),
                )
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(6.))
                .pb(px(2.))
                .child(
                    div()
                        .flex()
                        .gap(px(6.))
                        .child(
                            press("change-avatar", cx)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.pick_image(ProfileImage::Avatar, cx)
                                }))
                                .child(icon("icons/mingcute/camera-line.svg", 14., cx))
                                .child(t("profile.edit.change_avatar")),
                        )
                        .children(remove),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(text::CAPTION)
                        .text_color(colors.text_tertiary)
                        .child(t("profile.edit.image_hint")),
                )
                .into_any_element()
        };
        surface(cx)
            .flex_row()
            .items_end()
            .child(avatar)
            .child(beside)
    }

    /// The banner and the font of the name.
    fn look(&mut self, shown: &Shown, cx: &mut Context<Self>) -> gpui::Div {
        let selected = self.editor.as_ref().and_then(|editor| editor.font.clone());
        let preview = shown.banner.clone().map(|url| {
            // the panel less its paddings, 4:1
            div().h(px(78.)).child(
                CoverImage::new(url)
                    .wide()
                    .display_size(px(312.))
                    .radius(radius::CONTROL),
            )
        });
        let remove = shown.banner.is_some().then(|| {
            press("remove-banner", cx)
                .w(px(28.))
                .px(px(0.))
                .tooltip(tooltip(t("profile.edit.remove_banner")))
                .on_click(cx.listener(|this, _, _, cx| this.remove_image(ProfileImage::Banner, cx)))
                .child(icon("icons/mingcute/delete2-line.svg", 14., cx))
        });
        let banner_label = if shown.banner.is_some() {
            "profile.edit.change_banner"
        } else {
            "profile.edit.add_banner"
        };
        let sample: SharedString = if shown.name.is_empty() {
            t("profile.title")
        } else {
            shown.name.chars().take(12).collect::<String>().into()
        };
        let fonts =
            std::iter::once((None, font::DISPLAY))
                .chain(NAME_FONTS.map(|(key, family)| (Some(key), family)))
                .enumerate()
                .map(|(ix, (key, family))| {
                    let active = selected.as_deref() == key;
                    let pill = if active {
                        primary(("name-font", ix), cx)
                    } else {
                        press(("name-font", ix), cx)
                    };
                    pill.h(px(36.))
                        .font_family(family)
                        .text_size(text::HEADING)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.set_font(key.map(str::to_owned), cx)
                        }))
                        .child(sample.clone())
                })
                .collect::<Vec<_>>();
        surface(cx)
            .child(heading(t("profile.edit.section_look"), None, None, cx))
            .children(preview)
            .child(
                div()
                    .flex()
                    .gap(px(6.))
                    .child(
                        press("change-banner", cx)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.pick_image(ProfileImage::Banner, cx)
                            }))
                            .child(icon("icons/mingcute/camera-line.svg", 14., cx))
                            .child(t(banner_label)),
                    )
                    .children(remove),
            )
            .child(div().flex().flex_wrap().gap(px(6.)).children(fonts))
    }

    pub(super) fn edit_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(editor) = self.editor.as_ref() else {
            return div().into_any_element();
        };
        let colors = cx.colors().clone();
        let (name, username, bio) = (
            editor.name.clone(),
            editor.username.clone(),
            editor.bio.clone(),
        );
        let preparing = editor.preparing.is_some();
        let draft = editor.draft(cx);
        let errors = validate_draft(&draft);
        let dirty = editor.dirty(cx);
        let name_error = (dirty && errors.contains(&ProfileDraftError::DisplayNameEmpty))
            .then(|| t("profile.edit.display_name_empty"));
        let username_error = (dirty && errors.contains(&ProfileDraftError::UsernameInvalid))
            .then(|| t("profile.edit.username_invalid"));
        let can_save = self.can_save(cx);
        let shown = self.shown(cx);

        let value = |input: Entity<TextInput>| {
            div()
                .text_size(text::LABEL)
                .line_height(px(18.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text_primary)
                .child(input)
        };
        let name_field = field(
            t("profile.edit.display_name"),
            Some(format!("{}/{DISPLAY_NAME_MAX}", units(&draft.display_name))),
            name_error,
            value(name).into_any_element(),
            cx,
        );
        let username_field = field(
            t("profile.edit.username"),
            None,
            username_error,
            div()
                .flex()
                .items_center()
                .gap(px(2.))
                .text_size(text::LABEL)
                .font_weight(FontWeight::SEMIBOLD)
                .child(div().text_color(colors.text_tertiary).child("@"))
                .child(value(username).flex_1().min_w_0())
                .into_any_element(),
            cx,
        );
        let connected = editor.connected;
        let about = surface(cx)
            .child(heading(t("profile.edit.section_about"), None, None, cx))
            // the account owns its name and handle
            .when(!connected, |card| {
                card.child(name_field).child(username_field)
            })
            .child(field(
                t("profile.edit.bio"),
                Some(format!("{}/{BIO_MAX}", units(&draft.bio))),
                None,
                value(bio)
                    .font_weight(FontWeight::MEDIUM)
                    .into_any_element(),
                cx,
            ));
        // Discord is proven with OAuth on the original app's server: there is nothing to connect here
        let integrations = surface(cx)
            .child(heading(
                t("profile.edit.section_integrations"),
                None,
                None,
                cx,
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .h(px(44.))
                    .p(px(6.))
                    .rounded(radius::ITEM)
                    .bg(colors.fill)
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .size(px(32.))
                            .rounded(radius::CONTROL)
                            .bg(colors.fill)
                            .child(
                                svg()
                                    .path("icons/mingcute/discord-line.svg")
                                    .size(px(20.))
                                    .text_color(colors.text_tertiary),
                            ),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(text::LABEL)
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(colors.text_tertiary)
                            .child(t("profile.edit.discord_not_connected")),
                    ),
            );

        let media = self.media_header(&shown, cx);
        let look = self.look(&shown, cx);
        let large = |button: gpui::Stateful<gpui::Div>| {
            button
                .flex_1()
                .h(px(44.))
                .rounded(radius::ITEM)
                .text_size(text::LABEL)
        };
        let save = large(primary("save", cx))
            .when(!can_save, |button| button.opacity(0.4).cursor_default())
            .on_click(cx.listener(|this, _, _, cx| this.save(cx)))
            .child(if preparing {
                Spinner::new()
                    .size(px(16.))
                    .color(colors.btn_primary_text)
                    .into_any_element()
            } else {
                div().child(t("profile.edit.save")).into_any_element()
            });
        div()
            .flex()
            .flex_col()
            .min_h_0()
            .h_full()
            .child(
                div()
                    .id("editor-scroll")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .gap(px(10.))
                    .p(px(12.))
                    .child(div().flex_none().child(media))
                    .child(div().flex_none().child(about))
                    .child(div().flex_none().child(look))
                    .child(div().flex_none().child(integrations)),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .gap(px(8.))
                    .px(px(12.))
                    .pt(px(4.))
                    .pb(px(12.))
                    .child(
                        large(press("cancel-edit", cx))
                            .on_click(cx.listener(|this, _, _, cx| this.cancel_edit(cx)))
                            .child(t("common.cancel")),
                    )
                    .child(save),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crops_the_banner_to_four_by_one() {
        assert_eq!(banner_crop(1000, 1000), (0, 375, 1000, 250));
        assert_eq!(banner_crop(4000, 500), (1000, 0, 2000, 500));
    }

    #[test]
    fn refuses_what_is_not_a_picture_and_crops_what_is() {
        let dir = std::env::temp_dir();
        let refused = prepare(Path::new("a.gif"), ProfileImage::Avatar, &dir);
        assert_eq!(refused.unwrap_err().0, "profile.edit.errors.image_animated");
        let refused = prepare(Path::new("a.txt"), ProfileImage::Banner, &dir);
        assert_eq!(refused.unwrap_err().0, "profile.edit.errors.image_type");

        let source = dir.join(format!("resonance-test-{}.png", std::process::id()));
        image::RgbImage::new(600, 400).save(&source).unwrap();
        let avatar = prepare(&source, ProfileImage::Avatar, &dir).unwrap();
        assert_eq!(image::image_dimensions(&avatar).unwrap(), (400, 400));
        let banner = prepare(&source, ProfileImage::Banner, &dir).unwrap();
        assert_eq!(image::image_dimensions(&banner).unwrap(), (600, 150));
        for path in [source, avatar, banner] {
            std::fs::remove_file(path).unwrap();
        }
    }
}
