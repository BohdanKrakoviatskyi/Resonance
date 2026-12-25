# Resonance

A native desktop music player for YouTube Music, SoundCloud and local files, written in Rust with [GPUI](https://github.com/zed-industries/zed/tree/main/crates/gpui).

<img width="1312" height="892" alt="image" src="https://github.com/user-attachments/assets/022019ad-c3cb-46a6-bee7-964b739b8f9b" />

## Features

- **YouTube Music** — search, home shelves, artists, albums, playlists, liked songs and your library, signed in through the built-in sign-in window.
- **SoundCloud** — search, playlists, liked tracks and stream playback.
- **Local files** — import folders and playlists from your own disk, with embedded cover art and metadata.
- **Player** — queue, shuffle and repeat, seek, volume, playback speed, pitch, reverb, a 10-band equalizer and a fullscreen player with animated artwork.
- **Lyrics** — synced lyrics from lyric providers, plus on-device transcription of any track with Whisper (models are downloaded on demand).
- **Caching** — tracks you play are cached for offline listening and the cache can be limited in settings.
- **Extras** — Discord presence, global shortcuts, multiple languages, background updates and remembered window state.

## Requirements

- Rust `1.100.1` (installed automatically by [rustup](https://rustup.rs/) through `rust-toolchain.toml`).
- macOS 12 or newer, Linux, or Windows. macOS is the primary target; the bundle script below is macOS-only.
- A C/C++ toolchain and CMake for building `whisper.cpp`.
- On Linux, the usual GPUI system libraries (X11 or Wayland development headers).

## Running

```bash
# development build
cargo run

# release build
cargo build --release
```

On macOS you can package a clickable app bundle:

```bash
scripts/bundle-macos.sh            # release
scripts/bundle-macos.sh debug      # development

open target/Resonance.app
```

Logging is controlled with `RUST_LOG` (defaults to `warn,resonance=info`). The data directory is `~/Library/Application Support/resonance-gpui` on macOS (the platform data directory elsewhere); set `RESONANCE_DATA_DIR` to override it. Settings, the storage cache, downloaded Whisper models and cached audio live there.

## Testing

```bash
cargo test                  # unit and headless UI tests
scripts/test-all.sh         # includes the network and snapshot tests (needs network)
```

The headless UI tests render individual views without opening a window; their snapshots are written to `target/snapshots/`.

## Project layout

```text
src/
├── features/   # pages and widgets: home, library, search, artist, player, lyrics, settings, ...
├── innertube/  # YouTube Music API, audio streams and auth
├── soundcloud/ # SoundCloud API and HLS playback
├── player/     # state, queue, audio engine, DSP, caching
├── transcribe/ # Whisper worker and model management
├── shell/      # app frame, sidebar, headers
├── ui/         # shared GPUI components
├── state/      # application stores and persistence
├── storage.rs  # JSON storage and data directory
└── util/       # image loading, covers, formatting, easing
assets/         # icons, images, fonts and translations
scripts/        # macOS bundle, test and walkthrough helpers
docs/           # porting notes and API/design documentation
```

## License

Resonance is free software, licensed under the [GNU General Public License v3.0](LICENSE).
