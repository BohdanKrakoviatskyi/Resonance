# Public interfaces of the finished modules

Read the source for the details; this is the index.

## util
- `ease`, `format`, `cover::sized`. `cover::{check_picked_file, render_cover (blocking), center_crop_of, output_side_of}`
- `blur::blurred(url, sigma)`: sigma in pixels of a <=64px thumbnail
- `color::{dominant(url), banner(url) -> BannerColors, cached_banner, rgb_alpha, rgb_to_hsl, hsl_to_rgb, Hsv, hsv_to_hex, hex_to_hsv, is_hex_color, relative_luminance}`

## ui, display parts (`new(..)`, then builder methods)
- `CoverImage::new(url).size|display_size(px).radius(px).corners(c).grayscale(b).opacity(f).placeholder(c).pulse().wide().fallback(|w,cx| el).fallback_icon(path).hover_group(name)`. Round the image itself: GPUI does not clip children to rounded parents.
- `CoverCollage::new(urls).radius().display_size().hover_group()`; `LibraryCover::new(LibraryCoverKind::{Likes,Cached,LocalFiles,AllOffline}).size().radius()`
- `UserAvatar::new().name().url(Option).size().radius().borderless().background()`; `user_display_name(..)`
- `ExplicitBadge::new().md()`, `SourceBadge::new().md()`, `IconBadge::new(icon,label).md().glyph()`, `RoleBadge::new(ProfileBadge{id,name}).size()`, `RoleBadges::new(vec).size().fit(font_px)`
- `EntityHero::new().cover().cover_background().title().subtitle().meta().action().trailing()`; `hero_title(s,cx)`, `hero_subtitle_line(s,cx)`, `HeroSubtitle::new(id,s)`, `HeroMeta::new().text().item()`, `hero_button(el)`, `hero_glass_colors(cx) -> (rest,hover)`, `hero_glass_button(el,cx)` (only for elements without a hover style, else GPUI panics), `hero_glass(cx)`
- `EntityHeroSkeleton::new().cover().title(Option).subtitle(Option)`
- `CoverBanner::new(id).artwork().color_source(Option).title(banner_title(s,cx)).byline().subtitle().meta().action().trailing()`; `CoverBannerSkeleton::new(id).artwork().color_source().title(Option).subtitle(Option)`
- `StickyHeader::new(id).scrolled(b).title().thumbnail().show_back(b).on_back(f).right().fallback_route()`: over the scroller, inside a `relative` box
- `ScrollableRow::new(id).state(&Entity<ScrollRowState>).fade_color().no_fade().child()`; `ScrollRowState::{scroll_prev, scroll_next, can_scroll_left, can_scroll_right}`
- `ScrollableText::new(id,s).parent_hovered(b).fade_color().no_fade()` + text styles
- `OverlayScrollbar::new(id,&ScrollHandle)` / `::for_uniform_list(id,&h)`: placed like StickyHeader
- `Skeleton::new()` + size/rounded; `pulse(id,el)`; `Spinner::new().size().thickness().color().track().id()`
- `QrCode::new(v).size().color()`; `CircleDither::new(id,url)`; `HighlightedText::new(text,query)`
- `UsageOverview::new(id,value,Vec<UsageSegment{key,value,color,label}>).unit().meta()`; `SegmentBar::new(id,segments)`
- `AccountCard::new(icon,title).media().title_accessory().subtitle().loading().action()`; `account_card_action(el)`
- `Notch::new(NotchAlign).tone(NotchTone).child()`; `GrabberIcon`, `ReorderDropPlaceholder::new()`, `FloatingDragCard::new(pointer,grab,width).child()`, `PlayIcon::new().size().color()`

## innertube
- `audio::{resolve, download_range, download_all(url,len,on_progress), forget(id), to_video_id}`
- `catalog::{search(query, SearchType), suggestions, track, tracks, radio, radio_with(id, limit), artist, artist_image, album, playlist, more_tracks(token), is_album_playlist_id, home, charts, without_repeated_recordings}`; `playlist::{playlist_id_from_youtube, video_id_from_youtube, is_youtube_host}`. `catalog::playlist` reads public pages only: the signed-in user's own go through `account::playlist`.
- `lyrics::fetch(id)`: line timings only when YouTube enables them for the session, else plain untimed lines (`synced == false`)
- `auth::{start, poll, refresh, sign_out, access_token, tokens, is_signed_in, page_id, select_page_id, preferences, decline_sign_in}`, `DeviceCode::activation_url()`; `poll` fails with `Unplayable("access_denied")` or `Unplayable(CODE_EXPIRED)`
- `account::{info, accounts, liked(Option<String>) -> (Vec<Track>, Option<String>), playlists, playlist(id)}`

## state (`X::global(cx)`, then `.read(cx)` / `.update(cx, |s, cx| ..)`; mutators take `cx` last; re-exported from `crate::state`)
- `Library`: playlists, playlist, liked, is_liked, toggle_like->bool, set_liked, create_playlist(title, Option<&str>)->id, update_playlist, set_playlist_cover, delete_playlist, add_tracks->AddResult, add_to_playlist->usize, remove_from_playlist, move_playlist_item, saved, is_saved, toggle_saved, hidden, is_hidden, is_track_hidden, hide, hide_track, unhide; emits `LibraryEvent`
- `History`: items, record, clear. `SearchHistory`: items, add_item, remove_item, clear
- `LocalTracks`: records, tracks, importing, path_for, is_missing, usage, refresh_missing, import_paths, pick_files, remove, remove_all; emits `LocalImported`
- `CachedTracks`: items, total_bytes, limit_bytes, visible_online, is_cached, path_for, store(track, Vec<u8>), touch, remove, clear, set_limit_bytes, set_visible_online
- `SavedTracks` (contains the sync engine): records, tracks, is_saved, path_for, lyrics_reader(id) (closure for a background thread), total_bytes, enabled, limit_bytes, status, sign_out_choice, set_sign_out_choice, set_enabled, set_limit_bytes, set_playing, set_player_busy, remove_all
- `Modals`: fields open: Option<Modal>, search_open, settings_open, right_drawer_open, profile_open; show, close, open_add_to_library, open_add_to_playlist, open_add_album_to_playlist, open_create_playlist, open/close/toggle_search, open/close/toggle_settings, set/toggle right drawer, set_profile_open
- `SidebarPrefs`: pinned_playlist_ids, is_pinned, show_cached, show_local, pinned_only, toggle_pin, set_show_cached, set_show_local, set_pinned_only; fn `pinned_first`
- `Accent`: accent, set_accent; fn `accented`. `MotionPrefs`: popup_morph, set_popup_morph
- `Shortcuts`: bindings, get, toggle_overlay, conflict, is_recording, volume_step, volume_hold_repeats, global_status, rejected_global, set_*, set_shortcut, commit_global_shortcut, reset_shortcut, reset_section, reset_all; parsing/formatting in `shortcut_matching`
- `OverlaySettings`, `DiscordSettings`: values, update_values(closure). `DiscordLink`: always empty
- `WavePrefs`: style_id, discovery, set_prefs. `LyricsPrefs`: current_track_id, offset, set_current_track, set_offset, adjust_offset, reset_offset
- `YoutubeAuth`: fields status, open, reason, requesting, error; preferences, set_preferences, is_signed_in, refresh_account, show, start_sign_in, dismiss, sign_out; emits `YoutubeAuthEvent`
- `Notifications`: items, unread_count, close, close_for_actor, close_all. `Friends`: always empty
- `Updater`: check_for_updates, download, install, skip_update, close_dialog, reset
- `Connectivity`: fields active_issue, modal_open, checking, checked_at; is_online, youtube_reachable, check, record_failure, open_modal, close_modal
- `Import`: fields job, error, pending_track, review_items, approved_tracks; is_polling, start_import(url, pending), cancel, reset, finalize, open_review; emits `ImportEvent`
- `PageBackdrop`: set_cover_url; fn `page_backdrop::has_page_backdrop`
- `Profile`: draft, save_draft, set_image, set_name_font, set_layout, set_pinned_playlists, set_saved_albums, set_range
- `Share`: field item; fn `share_store::open_share(item, cx)`, `share_url`
- `lyrics_library::{read, store, mark_stale, remove, clear, usage, needs_check}`: plain blocking functions
- Views show the toasts for store events; the state shows none. Local and downloaded covers are `file://` urls.

## player (`Player::global(cx)`)
- `PlayerEvent::{TrackStarted(Track), TrackFinished, Error(Failure{title_key, description_key, description, skip})}`: the shell shows the error toasts. `src/bridge.rs` already connects history, cache, downloads, local files and hidden tracks.
- Position: `position_now()`; the entity does not notify on every tick, so timelines redraw with their own animation frame/timer.
```rust
 pub fn init(cx: &mut App);
 pub fn global(cx: &App) -> Entity<Player>;
 pub fn state(&self) -> &PlayerState;
 pub fn current_track(&self) -> Option<&Track>;
 pub fn position_now(&self) -> u64;
 pub fn output_devices(&self) -> &[output::OutputDevice];
 pub fn default_output_label(&self) -> Option<&str>;
 pub fn play_track( &mut self, track: Track, queue: Vec<Track>, context: Option<SharedString>, cover: Option<SharedString>, cx: &mut Context<Self>, );
 pub fn play_queue( &mut self, queue: Vec<Track>, start: usize, context: Option<SharedString>, cover: Option<SharedString>, cx: &mut Context<Self>, );
 pub fn play_from_queue(&mut self, index: usize, cx: &mut Context<Self>);
 pub fn play_shuffled( &mut self, tracks: Vec<Track>, context: Option<SharedString>, cover: Option<SharedString>, start: Option<usize>, cx: &mut Context<Self>, );
 pub fn start_radio_station(&mut self, track: Track, cx: &mut Context<Self>);
 pub fn start_wave(&mut self, seeds: Vec<Track>, cx: &mut Context<Self>) -> bool;
 pub fn drop_hidden(&mut self, cx: &mut Context<Self>);
 pub fn sync_playlist_tracks( &mut self, context: &str, tracks: &[Track], cx: &mut Context<Self>, );
 pub fn toggle_play_pause(&mut self, cx: &mut Context<Self>);
 pub fn pause(&mut self, cx: &mut Context<Self>);
 pub fn resume(&mut self, cx: &mut Context<Self>);
 pub fn next(&mut self, cx: &mut Context<Self>);
 pub fn previous(&mut self, cx: &mut Context<Self>);
 pub fn seek(&mut self, ms: u64, cx: &mut Context<Self>);
 pub fn set_volume(&mut self, volume: f32, cx: &mut Context<Self>);
 pub fn toggle_mute(&mut self, cx: &mut Context<Self>);
 pub fn set_repeat(&mut self, repeat: Repeat, cx: &mut Context<Self>);
 pub fn cycle_repeat(&mut self, cx: &mut Context<Self>);
 pub fn set_shuffle(&mut self, shuffle: bool, cx: &mut Context<Self>);
 pub fn add_to_queue(&mut self, track: Track, cx: &mut Context<Self>);
 pub fn play_next(&mut self, track: Track, cx: &mut Context<Self>);
 pub fn remove_from_queue(&mut self, index: usize, cx: &mut Context<Self>) -> Option<Track>;
 pub fn insert_into_queue(&mut self, index: usize, track: Track, cx: &mut Context<Self>);
 pub fn reorder_queue(&mut self, from: usize, to: usize, cx: &mut Context<Self>);
 pub fn clear_queue(&mut self, cx: &mut Context<Self>);
 pub fn stop_and_clear(&mut self, cx: &mut Context<Self>);
 pub fn double_click(&mut self, track: Track, cx: &mut Context<Self>) -> DoubleClick;
 pub fn set_fullscreen(&mut self, fullscreen: bool, cx: &mut Context<Self>);
 pub fn set_playback_rate(&mut self, rate: f32, cx: &mut Context<Self>);
 pub fn set_pitch_semitones(&mut self, semitones: f32, cx: &mut Context<Self>);
 pub fn set_pitch_linked(&mut self, linked: bool, cx: &mut Context<Self>);
 pub fn set_keep_speed_across_tracks(&mut self, keep: bool, cx: &mut Context<Self>);
 pub fn set_reverb_enabled(&mut self, enabled: bool, cx: &mut Context<Self>);
 pub fn set_reverb_level(&mut self, level: f32, cx: &mut Context<Self>);
 pub fn set_eq_enabled(&mut self, enabled: bool, cx: &mut Context<Self>);
 pub fn set_eq_gains(&mut self, gains: Vec<f32>, cx: &mut Context<Self>);
 pub fn save_eq_preset(&mut self, name: &str, cx: &mut Context<Self>);
 pub fn delete_eq_preset(&mut self, id: &str, cx: &mut Context<Self>);
 pub fn reset_speed_and_pitch(&mut self, cx: &mut Context<Self>);
 pub fn set_track_speed_pitch_saved(&mut self, saved: bool, cx: &mut Context<Self>);
 pub fn set_track_eq_saved(&mut self, saved: bool, cx: &mut Context<Self>);
 pub fn set_autoplay_similar(&mut self, enabled: bool, cx: &mut Context<Self>);
 pub fn set_output_device(&mut self, device: String, cx: &mut Context<Self>);
 pub fn set_pause_on_device_change(&mut self, pause: bool, cx: &mut Context<Self>);
 pub fn set_double_click(&mut self, behavior: DoubleClick, cx: &mut Context<Self>);
 pub fn set_resume_on_start(&mut self, resume: bool, cx: &mut Context<Self>);
 pub fn set_audio_quality(&mut self, quality: AudioQuality, cx: &mut Context<Self>);
 pub fn set_mini_player_style(&mut self, style: MiniPlayerStyle, cx: &mut Context<Self>);
```
```rust
```

## ui, controls (signatures)
```rust
// button
pub enum ButtonVariant
pub enum ButtonSize
pub struct Button
    pub fn new(id: impl Into<ElementId>) -> Self
    pub fn id(mut self, id: impl Into<ElementId>) -> Self
    pub fn variant(mut self, variant: ButtonVariant) -> Self
    pub fn ghost(self) -> Self
    pub fn secondary(self) -> Self
    pub fn outline(self) -> Self
    pub fn button_size(mut self, size: ButtonSize) -> Self
    pub fn sm(self) -> Self
    pub fn lg(self) -> Self
    pub fn label(mut self, label: impl Into<SharedString>) -> Self
    pub fn icon(mut self, path: impl Into<SharedString>) -> Self
    pub fn trailing_icon(mut self, path: impl Into<SharedString>) -> Self
    pub fn icon_size(mut self, size: Pixels) -> Self
    pub fn icon_color(mut self, color: Hsla) -> Self
    pub fn hover_bg(mut self, color: Hsla) -> Self
    pub fn hover_text_color(mut self, color: Hsla) -> Self
    pub fn disabled(mut self, disabled: bool) -> Self
    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self
    pub fn on_click(
pub struct IconButton
    pub fn new(id: impl Into<ElementId>, icon: impl Into<SharedString>) -> Self
    pub fn id(mut self, id: impl Into<ElementId>) -> Self
    pub fn box_size(mut self, size: Pixels) -> Self
    pub fn icon_size(mut self, size: Pixels) -> Self
    pub fn color(mut self, color: Hsla) -> Self
    pub fn hover_color(mut self, color: Hsla) -> Self
    pub fn hover_bg(mut self, color: Hsla) -> Self
    pub fn disabled(mut self, disabled: bool) -> Self
    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self
    pub fn on_click(
// panel
pub struct Panel
    pub fn glass() -> Self
    pub fn fill() -> Self
pub struct ListPanel
    pub fn new() -> Self
// dialog
pub fn set_escape_guard(cx: &mut App, guarded: bool)
pub struct Dialog
    pub fn new(id: impl Into<ElementId>) -> Self
    pub fn open(mut self, open: bool) -> Self
    pub fn on_close(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self
    pub fn max_width(mut self, width: Pixels) -> Self
    pub fn min_height(mut self, height: Pixels) -> Self
    pub fn max_height(mut self, height: Pixels) -> Self
    pub fn animate_height(mut self) -> Self
    pub fn bare(mut self) -> Self
    pub fn backdrop(mut self, color: Hsla) -> Self
    pub fn priority(mut self, priority: usize) -> Self
// dialog_actions
pub struct DialogHeader
    pub fn new(title: impl Into<SharedString>) -> Self
    pub fn description(mut self, description: impl Into<SharedString>) -> Self
    pub fn trailing(mut self, trailing: impl IntoElement) -> Self
pub struct DialogActions
    pub fn new() -> Self
pub enum DialogButtonVariant
pub struct DialogButton
    pub fn new(id: impl Into<ElementId>) -> Self
    pub fn id(mut self, id: impl Into<ElementId>) -> Self
    pub fn variant(mut self, variant: DialogButtonVariant) -> Self
    pub fn primary(self) -> Self
    pub fn danger(self) -> Self
    pub fn loading(mut self, loading: bool) -> Self
    pub fn disabled(mut self, disabled: bool) -> Self
    pub fn label(mut self, label: impl Into<SharedString>) -> Self
    pub fn icon(mut self, path: impl Into<SharedString>) -> Self
    pub fn on_click(
// dropdown_menu
pub enum MenuIcon
pub struct MenuItem
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self
    pub fn icon(mut self, path: impl Into<SharedString>) -> Self
    pub fn leading(mut self, icon: Option<MenuIcon>) -> Self
    pub fn icon_size(mut self, size: Pixels) -> Self
    pub fn danger(mut self, danger: bool) -> Self
    pub fn disabled(mut self, disabled: bool) -> Self
    pub fn active(mut self, active: bool) -> Self
    pub fn on_click(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self
pub enum MenuSide
pub enum MenuAlign
pub struct DropdownMenu
    pub fn new(id: impl Into<ElementId>) -> Self
    pub fn trigger(mut self, trigger: impl IntoElement) -> Self
    pub fn items(mut self, items: impl IntoIterator<Item = MenuItem>) -> Self
    pub fn open(mut self, open: bool) -> Self
    pub fn on_open_change(
    pub fn position(mut self, position: Option<Point<Pixels>>) -> Self
    pub fn side(mut self, side: MenuSide) -> Self
    pub fn align(mut self, align: MenuAlign) -> Self
    pub fn match_trigger_width(mut self) -> Self
// select
pub struct SelectOption<T>
    pub fn new(value: T, label: impl Into<SharedString>) -> Self
    pub fn icon(mut self, icon: MenuIcon) -> Self
pub enum SelectAlign
pub struct Select<T: Clone + PartialEq + 'static>
    pub fn new(id: impl Into<ElementId>, value: T) -> Self
    pub fn options(mut self, options: impl IntoIterator<Item = SelectOption<T>>) -> Self
    pub fn on_change(mut self, handler: impl Fn(&T, &mut Window, &mut App) + 'static) -> Self
    pub fn align(mut self, align: SelectAlign) -> Self
    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self
    pub fn disabled(mut self, disabled: bool) -> Self
    pub fn transparent(mut self) -> Self
// menu_select
pub struct MenuSelect<T: Clone + PartialEq + 'static>
    pub fn new(id: impl Into<ElementId>, value: T) -> Self
    pub fn options(mut self, options: impl IntoIterator<Item = SelectOption<T>>) -> Self
    pub fn on_change(mut self, handler: impl Fn(&T, &mut Window, &mut App) + 'static) -> Self
    pub fn side(mut self, side: MenuSide) -> Self
    pub fn align(mut self, align: MenuAlign) -> Self
    pub fn disabled(mut self, disabled: bool) -> Self
// tooltip
pub struct FloatPlacement
pub fn float_placement(
pub fn tooltip(
pub fn tooltip_box(
pub fn tooltip_element(
pub trait TooltipExt: StatefulInteractiveElement
// text_input
pub enum TextInputEvent
pub enum InputSize
pub struct TextInput
    pub fn new(cx: &mut Context<Self>) -> Self
    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self
    pub fn with_text(mut self, text: impl Into<String>) -> Self
    pub fn multiline(mut self, rows: usize) -> Self
    pub fn submit_on_enter(mut self) -> Self
    pub fn password(mut self) -> Self
    pub fn max_length(mut self, max: usize) -> Self
    pub fn input_size(mut self, size: InputSize) -> Self
    pub fn transparent(mut self) -> Self
    pub fn bare(mut self) -> Self
    pub fn prefix(mut self, slot: impl Fn(&mut Window, &mut App) -> AnyElement + 'static) -> Self
    pub fn suffix(mut self, slot: impl Fn(&mut Window, &mut App) -> AnyElement + 'static) -> Self
    pub fn text(&self) -> &str
    pub fn set_text(&mut self, text: impl Into<String>, cx: &mut Context<Self>)
    pub fn set_placeholder(
    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>)
    pub fn set_error(&mut self, error: bool, cx: &mut Context<Self>)
    pub fn set_revealed(&mut self, revealed: bool, cx: &mut Context<Self>)
    pub fn is_revealed(&self) -> bool
    pub fn focus(&self, window: &mut Window, cx: &mut App)
    pub fn select_everything(&mut self, cx: &mut Context<Self>)
// toast
pub enum ToastVariant
pub struct ToastAction
    pub fn new(
    pub fn icon(mut self, path: impl Into<SharedString>) -> Self
pub struct ToastOptions
    pub fn id(mut self, id: impl Into<SharedString>) -> Self
    pub fn duration(mut self, duration: Duration) -> Self
    pub fn persistent(self) -> Self
    pub fn description(mut self, description: impl Into<SharedString>) -> Self
    pub fn action(mut self, action: ToastAction) -> Self
    pub fn icon(mut self, icon: impl Fn(&mut Window, &mut App) -> AnyElement + 'static) -> Self
    pub fn cover(mut self, url: impl Into<SharedString>) -> Self
    pub fn on_click(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self
    pub fn on_dismiss(mut self, handler: impl Fn(&mut App) + 'static) -> Self
pub fn init(cx: &mut App)
pub fn show(
pub fn dismiss(cx: &mut App, id: &str)
pub fn set_toasts_in_settings(cx: &mut App, open: bool)
// confirm_pill
pub struct ConfirmPill
    pub fn new(
    pub fn disabled(mut self, disabled: bool) -> Self
    pub fn on_confirm(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self
// segmented_control
pub struct SegmentedControl<T: Clone + PartialEq + 'static>
    pub fn new(id: impl Into<ElementId>, value: T) -> Self
    pub fn option(mut self, value: T, label: impl Into<SharedString>) -> Self
    pub fn on_change(mut self, handler: impl Fn(&T, &mut Window, &mut App) + 'static) -> Self
    pub fn disabled(mut self, disabled: bool) -> Self
// pill_tabs
pub enum PillVariant
pub enum PillSize
pub struct PillTab<T>
    pub fn new(id: T, label: impl Into<SharedString>) -> Self
    pub fn icon(mut self, path: impl Into<SharedString>) -> Self
    pub fn badge(mut self, badge: impl Into<SharedString>) -> Self
    pub fn disabled(mut self, disabled: bool) -> Self
pub struct PillTabs<T: Clone + PartialEq + 'static>
    pub fn new(id: impl Into<ElementId>, active: T) -> Self
    pub fn tab(mut self, tab: PillTab<T>) -> Self
    pub fn variant(mut self, variant: PillVariant) -> Self
    pub fn pill_size(mut self, size: PillSize) -> Self
    pub fn on_change(mut self, handler: impl Fn(&T, &mut Window, &mut App) + 'static) -> Self
// toggle_switch
pub struct ToggleSwitch
    pub fn new(id: impl Into<ElementId>, checked: bool) -> Self
    pub fn disabled(mut self, disabled: bool) -> Self
    pub fn on_change(mut self, handler: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self
// slider
pub struct Slider
    pub fn new(id: impl Into<ElementId>, value: f32) -> Self
    pub fn min(mut self, min: f32) -> Self
    pub fn max(mut self, max: f32) -> Self
    pub fn step(mut self, step: f32) -> Self
    pub fn unit(mut self, unit: impl Into<SharedString>) -> Self
    pub fn format_value(mut self, format: impl Fn(f32) -> SharedString + 'static) -> Self
    pub fn label(mut self, label: impl Into<SharedString>) -> Self
    pub fn show_value(mut self, show: bool) -> Self
    pub fn disabled(mut self, disabled: bool) -> Self
    pub fn on_change(mut self, handler: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self
    pub fn on_release(mut self, handler: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self
// color_field
pub struct ColorField
    pub fn new(id: impl Into<ElementId>, value: impl Into<SharedString>) -> Self
    pub fn on_change(
// preset_pills
pub enum PresetSize
pub struct PresetPills<T: Clone + PartialEq + 'static>
    pub fn new(id: impl Into<ElementId>, value: T) -> Self
    pub fn option(mut self, value: T, label: impl Into<SharedString>) -> Self
    pub fn option_titled(
    pub fn on_change(mut self, handler: impl Fn(&T, &mut Window, &mut App) + 'static) -> Self
    pub fn is_active(mut self, matcher: impl Fn(&T, &T) -> bool + 'static) -> Self
    pub fn preset_size(mut self, size: PresetSize) -> Self
    pub fn fill(mut self, fill: bool) -> Self
    pub fn disabled(mut self, disabled: bool) -> Self
```
Key bindings such as "space" need the context `!ResonanceTextInput`. Toasts: `show_toast(cx, text, ToastVariant, ToastOptions)`.

## Shared feature parts
`features::player::{SongCard, PlaylistRef, song_menu_items}`, `features::artist::ArtistLink`, `features::collection::AlbumCard`: signatures are at the top of their files and must not change (another agent fills in the drawing). Each modal entity is mounted once by the shell and renders nothing while its flag in `Modals` (or its own store) is off.
