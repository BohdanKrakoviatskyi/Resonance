# Porting a screen (wave 2)

Read `docs/PORT_GUIDE.md` first (fidelity, code rules, report), then `docs/API.md`, then the originals named in your task, whole. The original project is `/Users/user/Downloads/desktop-main` and is read-only. What is described here wins over the guide.

## Workspace
- Work only in your private copy of the crate. Edit only the files your task lists; new files go next to them, under your own modules. A file `x.rs` may have children in `x/`.
- Run cargo only as `/private/tmp/claude-501/s/828225863749/scratchpad/tools/cargo-slot <args>` (e.g. `cargo-slot check`): it limits how many builds run at once. Never `clean`, never `--release`.
- Something missing or wrong in a file you do not own: work around it in your code if you can and report it. Never copy such a file back.
- When finished: `rsync` or `cp` only your files to `/Users/user/Downloads/desktop-main/resonance-gpui` at the same paths. Do not run cargo there. Remove files of yours that you replaced.

## Look at what you draw
`src/snapshot.rs` (test only, not yours to edit) draws a view into a PNG without opening a window:

```rust
#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "draws pictures"]
    fn snapshot_home() {
        let mut shot = crate::snapshot::Snapshot::open(900., 700., ThemeMode::Dark, |window, cx| cx.new(|cx| HomePage::new(window, cx)));
        shot.update(|_, cx| { /* fill stores, open a modal */ });
        shot.settle(std::time::Duration::from_secs(4)); // requests and animations run in real time
        shot.save("home-dark");
    }
}
```

`cargo-slot test snapshot_home -- --ignored --test-threads=1`, then open `target/snapshots/home-dark.png` with the Read tool (2x pixels). Look at every screen and dialog of yours in dark and at least the main one in light, with real data and in its empty, loading and error states where they exist. Compare against the JSX and Tailwind values: position, size, gap, radius, font size and weight, color. Fix what differs, then look again. Keep at most three snapshot tests per feature.
Components owned by other agents (SongCard, AlbumCard, ArtistLink, …) draw nothing in your copy: that is expected. To judge your layout, leave their place empty; do not write your own version.

Never open a real window, never play sound (do not call play in snapshots), never sign in to an account, never write to the real data directory.

## Conventions
- The page entities get their size from the parent: `size_full()`, their own scroller, their own StickyHeader. The sidebar, header and player around them belong to the shell. The original leaves room for the player and header through padding: keep those paddings.
- Every request is `runtime::io(..)` awaited inside `cx.spawn`, with the `Task` stored in the view, so that a new request or closing the page cancels the old one. Loading → skeleton as in the original, error → the original's error state with retry, empty → the original's empty state. Append pages through the `continuation`.
- Subscribe to stores with `cx.observe(&X::global(cx), |_, _, cx| cx.notify())` in `new` and keep the subscription. Do not update an entity while it is being updated or rendered: GPUI panics.
- Long lists use `uniform_list` or `list`.
- Navigation: `router::navigate(Route::…, cx)`. Texts: `i18n::t`, only keys that exist in `assets/locales/en.json` (check each).
- No `unwrap`/`expect` outside tests, no `todo!()`, no placeholders, no shortened code. Anything not ported is named in the report with its reason.
- `gpui` specifics: `hover`/`active` need an `.id()` for clicks and state; `overflow_scroll` needs an id; a second `.hover()` on one element panics; rounded parents do not clip children.

## Report (at most 250 words)
Files → original files; public additions; differences and what was not ported; problems in other modules; what you looked at in snapshots.
