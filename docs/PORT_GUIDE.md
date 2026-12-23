# Port guide (read fully before writing code)

We port the original Electron/React music player to Rust + GPUI 0.3.0, with YouTube InnerTube as the only backend.

- Original source (READ ONLY): `/Users/user/Downloads/desktop-main/` (`src/`, `packages/`, `electron/`).
- GPUI source, the truth about its API: `~/.cargo/registry/src/*/gpui-0.3.0/` (`examples/`, `src/elements/`, `src/styled.rs`, `src/window.rs`). Your memory of GPUI is for other versions: grep before you use an API.
- Architecture and what replaces the original server: `docs/PORTING.md`. File table: `docs/MAPPING.md`.

## Fidelity

Port file by file, component by component. Open every original file in your scope and carry over every
class: sizes, paddings, gaps, radii, font sizes and weights, colors, opacity, hover/active/disabled/focus
states, skeletons, empty and error states, conditional branches, menus, keyboard handling.
Tailwind → GPUI: `h-[36px]` → `.h(px(36.))`, `px-[14px]` → `.px(px(14.))`, `gap-1.5` → 6px (1 unit = 4px).
Colors only through `cx.colors()` (`src/theme.rs`); arbitrary ones (`bg-white/[0.06]`) through `theme::white(0.06)`.
Text only through `i18n::t("key")` / `t_with`, with the same keys as the original. No hard-coded UI text.
Icons: `assets/icons/INDEX.tsv` maps every original import to a file. Monochrome: `svg().path("icons/mingcute/x.svg").size(px(18.)).text_color(c)`
(`svg()` paints a mask in the text color and does NOT inherit color: always set it). Colored svg/png: `img("images/…")`.
Font weight 350 → `FontWeight::NORMAL`. Text ≥ 20px uses `theme::font::DISPLAY`.

`letter-spacing` does not exist in GPUI: big headings use the cuts in `theme::font` (HEADING, WAVE, MIX_LABEL, MIX_NUMBER, DISPLAY_TIGHT); drop it elsewhere.

What GPUI has no equivalent for, and the agreed substitute (do not invent others):
- `backdrop-blur` → the same background at higher opacity (`surface_glass` ≥ 0.96, `bg_panel` solid).
- `filter: blur` on an image → a blurred copy made off-thread (`util::blur`, `image::imageops::fast_blur` on a ≤64px thumbnail).
- `mask-image` edge fades → a gradient overlay (`linear_gradient`) in the background color.
- CSS `scale` on hover/press → leave out, keep the color change.
- framer-motion → `with_animation` / `with_spring`; cubic-bezier through `util::ease::cubic_bezier`. Exit animations are optional.

## Rules

- Complete code: no `todo!()`, `unimplemented!()`, "// ..." or stub branches. No `unwrap()`/`expect()` outside tests (poisoned std locks: use parking_lot).
- A control whose backend does not exist in InnerTube keeps its look and does the documented local substitute. Never fake data or invent InnerTube fields.
- The UI thread never blocks: `cx.spawn(async move |this, cx| { let r = runtime::io(future).await; … })`. Keep the returned `Task` in a field; replacing it cancels the stale request. Do not `.detach()` loads tied to a page.
- Every load has loading, empty and error states. Paging follows `continuation`.
- Views observe stores: `cx.observe(&store, |_, _, cx| cx.notify())`; keep the `Subscription`. Never update an entity while it is already being updated or read (it panics): in listeners read what you need, then update.
- Long lists (> 50 rows) use `uniform_list` or `list`.
- `rustfmt` style, no needless comments; one doc line per public item. Name files as in MAPPING.md (snake_case). Split files over ~700 lines.
- Edit ONLY the files you own. If you need something from a file you do not own, work around it locally and report it.

## Your workspace

You get a private copy of the crate. Work and run cargo only there. Never touch the original project or the main crate, except to copy your finished files to the main crate as your brief says.
Check with `cargo check --message-format short 2>&1 | grep -E '^(src|error)' | head -40`. The machine has 16 GB of RAM and is shared: one cargo process at a time, no `cargo clean`, no release builds, never kill processes you did not start.
Tests: `cargo test <filter>`; use small ones for logic, none for layout.
Finish only when `cargo check` has no errors and no warnings from your files (dead_code for API used later is fine).
Report in under 250 words: files written, the public API others need, differences from the original, anything not ported and why.

## Contracts (names and signatures are fixed; add more as needed)

```rust
// util/mod.rs
util::ease::cubic_bezier(x1, y1, x2, y2) -> impl Fn(f32) -> f32 + Clone;  util::ease::out_quint_ui() // (0.22,1,0.36,1)
util::format::{duration(ms: u64) -> String /*"3:05"*/, total_duration(ms) -> String, compact_count(u64) -> String}
util::cover::sized(url: &str, px: u32) -> String   // rewrites =wN-hN / =sN of googleusercontent/ggpht urls
util::blur::blurred(url: String, sigma: f32) -> impl Future<Output = anyhow::Result<Arc<gpui::RenderImage>>>  // cached
util::color::dominant(url: String) -> impl Future<Output = anyhow::Result<[u8; 3]>>                        // cached

// innertube (async fns run inside runtime::io; all return Result<_, innertube::Error>)
innertube::Error { Network(String), Http { endpoint, status }, Parse(String), NotFound, Unplayable(String), SignInRequired }  // Clone; .message_key() -> i18n key
innertube::catalog::{search(query, SearchType) -> Vec<SearchResult>, suggestions(query) -> Vec<String>,
  track(id) -> Track, tracks(ids: Vec<String>) -> Vec<Track>, radio(id) -> Vec<Track>, album(id) -> CollectionDetails,
  playlist(id) -> CollectionDetails, more_tracks(continuation) -> (Vec<Track>, Option<String>), artist(id) -> ArtistDetails,
  home() -> Vec<Shelf>, charts() -> Vec<Shelf>}
innertube::audio::{resolve(video_id) -> AudioStream { url, mime_type, bitrate, content_length: u64, itag, client: &'static str, expires_at }, download_range(url, start, end) -> Bytes}
innertube::lyrics::fetch(video_id) -> Lyrics
innertube::auth::{start() -> DeviceCode { user_code, verification_url, device_code, interval, expires_in }, poll(&DeviceCode) -> Tokens, refresh, sign_out}
innertube::account::{info() -> AccountInfo { name, handle, avatar_url }, liked(continuation), playlists() -> Vec<Release>}

// player: Entity<Player> through Player::global(cx)
pub struct PlayerState { status: PlayerStatus{Idle,Loading,Playing,Paused,Error}, error: Option<SharedString>, position_ms, duration_ms,
  queue: Vec<Track>, current_index: Option<usize>, context: Option<SharedString>, context_cover: Option<SharedString>,
  volume: f32, repeat: Repeat{Off,All,One}, shuffle: bool, fullscreen: bool, playback_rate: f32, pitch_semitones: f32, pitch_linked: bool,
  keep_speed_across_tracks, reverb_enabled, reverb_level, eq_enabled, eq_gains: Vec<f32>, eq_custom_presets, autoplay_similar,
  audio_quality, output_device: String, pause_on_device_change, double_click: DoubleClick{Play,Next,Queue}, resume_on_start, buffered: f32, .. }
player.read(cx).state() -> &PlayerState;  .current_track() -> Option<&Track>
Player methods (&mut self, .., cx: &mut Context<Self>): play_track(track, queue: Vec<Track>, context: Option<SharedString>, cover: Option<SharedString>),
  play_queue(queue, start: usize, context, cover), toggle_play_pause, pause, resume, next, previous, seek(ms), set_volume(f32), toggle_mute, set_repeat, cycle_repeat,
  set_shuffle(bool), add_to_queue(track), play_next(track), remove_from_queue(ix) -> Option<Track>, insert_into_queue(ix, track), reorder_queue(from, to), clear_queue,
  set_fullscreen(bool), set_playback_rate, set_pitch_semitones, set_pitch_linked, set_keep_speed_across_tracks, set_reverb_enabled, set_reverb_level, set_eq_enabled,
  set_eq_gains(Vec<f32>), save_eq_preset(name), delete_eq_preset(id), reset_speed_and_pitch, set_autoplay_similar, set_output_device(String), set_double_click, nerd_stats() -> NerdStats
Position changes notify `Player` at most 4 times a second; `Player::position_now(&self) -> u64` is exact (for lyrics animation).

// state: each `X::global(cx) -> Entity<X>`, persisted through storage.rs, created in state::init
Library: playlists() -> &[UserPlaylist { id, title, description, cover_path, tracks: Vec<Track>, created_at, updated_at }], liked() -> &[Track], is_liked(id), toggle_like(track),
  create_playlist(title, description, cx) -> String, update_playlist(id, title, description), set_playlist_cover(id, Option<PathBuf>), delete_playlist(id), add_to_playlist(id, Vec<Track>) -> usize,
  remove_from_playlist(id, item_id), move_playlist_item(id, from, to), saved(kind) -> &[SavedItem { id, kind: SavedKind{Album,Artist,Playlist}, title, subtitle, cover_url, track_count, added_at }],
  is_saved(kind, id), toggle_saved(item), hidden tracks/artists: is_hidden(id), hide(id, label), unhide(id)
History: items() -> &[HistoryItem { track, played_at }], record(track), clear()
SearchHistory (search history store of features/search), LocalTracks (files on disk), CachedTracks (audio cache on disk)
Modals: mirrors modalStore.ts: `open: Option<Modal>` enum plus search_open, settings_open, right_drawer_open, profile_open
Settings: accent, popup_morph, sidebar prefs, shortcuts, overlay, discord, storage prefs (one entity per original store, same storage keys)
YoutubeAuth: status{SignedOut,Pending(DeviceCode),SignedIn(AccountInfo)}, start_sign_in, sign_out
Toasts: ui::toast::show(cx, text, ToastVariant, options)

// ui: builders (RenderOnce) unless they hold state (Entity)
ui::{Button, IconButton, Dialog, DropdownMenu, MenuItem, Tooltip helper `ui::tooltip(text)`, TextInput (Entity, emits Change/Submit/Blur), Slider, ToggleSwitch, SegmentedControl,
 PillTabs, Select, CoverImage, UserAvatar, ExplicitBadge, Skeleton, EntityHero, CoverBanner, StickyHeader, ScrollableRow, OverlayScrollbar, QrCode, ConfirmPill, Spinner}
```
