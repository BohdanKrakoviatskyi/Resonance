//! The public commands of [`Player`]: `playerEngine.ts`.

use gpui::{Context, SharedString};

use super::{
    hooks,
    player::{Player, PlayerEvent, dsp_params},
    queue::{Core, Failure},
    state::{
        AudioQuality, DoubleClick, MiniPlayerStyle, PlayerStatus, Repeat, SYSTEM_DEFAULT_DEVICE_ID,
    },
    volume,
};
use crate::{innertube, models::Track, runtime};
use std::time::Duration;

impl Player {
    pub(super) fn start(&mut self, cx: &mut Context<Self>) {
        self.load(0, false, cx);
        self.after_change(cx);
    }

    /// Plays `track` in `queue`. A `playlist:` context shuffles lazily.
    pub fn play_track(
        &mut self,
        track: Track,
        queue: Vec<Track>,
        context: Option<SharedString>,
        cover: Option<SharedString>,
        cx: &mut Context<Self>,
    ) {
        if self
            .core
            .play_track(track, queue, None, context, cover, false)
        {
            self.start(cx);
        }
    }

    pub fn play_queue(
        &mut self,
        queue: Vec<Track>,
        start: usize,
        context: Option<SharedString>,
        cover: Option<SharedString>,
        cx: &mut Context<Self>,
    ) {
        let Some(track) = queue.get(start).or_else(|| queue.first()).cloned() else {
            return;
        };
        if self
            .core
            .play_track(track, queue, Some(start), context, cover, false)
        {
            self.start(cx);
        }
    }

    /// A row of the queue panel: the order stays.
    pub fn play_from_queue(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.core.play_index(index) {
            self.start(cx);
        }
    }

    pub fn play_shuffled(
        &mut self,
        tracks: Vec<Track>,
        context: Option<SharedString>,
        cover: Option<SharedString>,
        start: Option<usize>,
        cx: &mut Context<Self>,
    ) {
        if self.core.play_shuffled(tracks, context, cover, start) {
            self.start(cx);
        }
    }

    fn drop_extension(&mut self) {
        self.extend_task = None;
        self.fetching = false;
    }

    /// An endless station seeded by `track`.
    pub fn start_radio_station(&mut self, track: Track, cx: &mut Context<Self>) {
        if track.is_local() {
            return;
        }
        self.drop_extension();
        let context = format!("{}{}", super::radio::RADIO_CONTEXT_PREFIX, track.id);
        self.core.start_station(vec![track], context);
        self.load(0, false, cx);
        self.schedule_extension(Duration::ZERO, cx);
    }

    /// "My wave": the radio of a random one of `seeds` (likes, history). False without a seed.
    pub fn start_wave(&mut self, seeds: Vec<Track>, cx: &mut Context<Self>) -> bool {
        let seeds: Vec<Track> = seeds.into_iter().filter(|t| !t.is_local()).collect();
        if seeds.is_empty() {
            return false;
        }
        let seed = seeds[rand::random_range(0..seeds.len())].id.clone();
        self.drop_extension();
        self.unload();
        self.core.session += 1;
        let session = self.core.session;
        self.core.state.status = PlayerStatus::Loading;
        self.load_task = Some(cx.spawn(async move |this, cx| {
            let result = runtime::io(async move { innertube::catalog::radio(&seed).await }).await;
            let _ = this.update(cx, |this, cx| {
                this.load_task = None;
                if this.core.session != session {
                    return;
                }
                match result.map_err(innertube::Error::from).and_then(|r| r) {
                    Ok(tracks) => {
                        let queue: Vec<Track> = tracks
                            .into_iter()
                            .filter(|t| !t.unavailable && !hooks::is_hidden(t))
                            .collect();
                        if queue.is_empty() {
                            this.core.stop();
                            return this.commit(cx);
                        }
                        let context = format!(
                            "{}{:016x}",
                            super::radio::WAVE_CONTEXT_PREFIX,
                            rand::random::<u64>()
                        );
                        this.core.start_station(queue, context);
                        this.start(cx);
                    }
                    Err(error) => {
                        this.core.stop();
                        cx.emit(PlayerEvent::Error(Failure {
                            title_key: error.message_key(),
                            description_key: None,
                            description: None,
                            skip: false,
                        }));
                        this.commit(cx);
                    }
                }
            });
        }));
        self.commit(cx);
        true
    }

    /// Call after a track or artist was hidden.
    pub fn drop_hidden(&mut self, cx: &mut Context<Self>) {
        if self.core.drop_hidden(hooks::is_hidden) {
            self.advance(false, cx);
        } else {
            self.after_change(cx);
            self.commit(cx);
        }
    }

    /// More of the playing playlist has loaded.
    pub fn sync_playlist_tracks(
        &mut self,
        context: &str,
        tracks: &[Track],
        cx: &mut Context<Self>,
    ) {
        self.core.sync_playlist_tracks(context, tracks);
        self.preload(cx);
        self.commit(cx);
    }

    pub fn toggle_play_pause(&mut self, cx: &mut Context<Self>) {
        match self.core.state.status {
            PlayerStatus::Playing | PlayerStatus::Loading => self.pause(cx),
            _ => self.resume(cx),
        }
    }

    pub fn pause(&mut self, cx: &mut Context<Self>) {
        if self.current_track().is_none() {
            return;
        }
        if self.load_task.is_some() {
            // still resolving: cancel, resume loads again
            self.unload();
        } else {
            self.core.state.position_ms = self.position_now();
            self.engine.set_playing(false);
        }
        self.waiting_advance = None;
        self.core.state.status = PlayerStatus::Paused;
        self.commit(cx);
    }

    pub fn resume(&mut self, cx: &mut Context<Self>) {
        if self.current_track().is_none() {
            return;
        }
        let usable = self
            .loaded
            .as_ref()
            .filter(|l| !l.prepared.expired() && self.core.state.status != PlayerStatus::Error)
            .map(|l| l.ready);
        match usable {
            Some(ready) => {
                self.engine.set_playing(true);
                if ready {
                    self.core.playing();
                } else {
                    self.core.state.status = PlayerStatus::Loading;
                }
                self.commit(cx);
            }
            None if self.load_task.is_none() => {
                let position = self.core.state.position_ms;
                self.load(position, false, cx);
            }
            None => {}
        }
    }

    pub fn next(&mut self, cx: &mut Context<Self>) {
        self.advance(false, cx);
    }

    pub fn previous(&mut self, cx: &mut Context<Self>) {
        if self.core.state.queue.is_empty() {
            return;
        }
        let position = self.position_now();
        if self.core.skip_previous(position) {
            self.start(cx);
        } else {
            self.seek(0, cx);
        }
    }

    pub fn seek(&mut self, ms: u64, cx: &mut Context<Self>) {
        let Some(track) = self.current_track() else {
            return;
        };
        let duration = match self.core.state.duration_ms {
            0 => track.duration_ms,
            known => known,
        };
        let ms = if duration > 0 { ms.min(duration) } else { ms };
        self.core.state.position_ms = ms;
        self.start_ms = ms;
        self.stalled_since = None;
        if self.loaded.is_some() {
            self.engine.seek(ms);
        }
        self.commit(cx);
        self.save_resume();
    }

    pub fn set_volume(&mut self, volume: f32, cx: &mut Context<Self>) {
        let volume = volume.clamp(0.0, 1.0);
        if volume > 0.0 {
            self.muted_level = volume::to_level(volume);
        }
        self.core.state.volume = volume;
        self.engine.set_volume(volume);
        self.commit(cx);
    }

    pub fn toggle_mute(&mut self, cx: &mut Context<Self>) {
        let target = if self.core.state.volume > 0.0 {
            0.0
        } else {
            volume::to_gain(self.muted_level)
        };
        self.set_volume(target, cx);
    }

    pub fn set_repeat(&mut self, repeat: Repeat, cx: &mut Context<Self>) {
        self.core.set_repeat(repeat);
        self.commit(cx);
    }

    pub fn cycle_repeat(&mut self, cx: &mut Context<Self>) {
        self.core.cycle_repeat();
        self.commit(cx);
    }

    pub fn set_shuffle(&mut self, shuffle: bool, cx: &mut Context<Self>) {
        self.core.set_shuffle(shuffle);
        self.after_change(cx);
        self.commit(cx);
    }

    pub fn add_to_queue(&mut self, track: Track, cx: &mut Context<Self>) {
        self.core.add_to_queue(track);
        self.preload(cx);
        self.commit(cx);
    }

    pub fn play_next(&mut self, track: Track, cx: &mut Context<Self>) {
        if self.core.play_next(track.clone()) {
            self.preload(cx);
            self.commit(cx);
        } else {
            self.play_track(track.clone(), vec![track], None, None, cx);
        }
    }

    /// The playing track is not removable: skip it instead.
    pub fn remove_from_queue(&mut self, index: usize, cx: &mut Context<Self>) -> Option<Track> {
        let track = self.core.remove_from_queue(index)?;
        self.after_change(cx);
        self.commit(cx);
        Some(track)
    }

    pub fn insert_into_queue(&mut self, index: usize, track: Track, cx: &mut Context<Self>) {
        self.core.insert_into_queue(index, track);
        self.preload(cx);
        self.commit(cx);
    }

    pub fn reorder_queue(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        self.core.reorder_queue(from, to);
        self.preload(cx);
        self.commit(cx);
    }

    pub fn clear_queue(&mut self, cx: &mut Context<Self>) {
        self.core.clear_queue();
        if self.current_track().is_none() {
            self.unload();
        }
        self.commit(cx);
    }

    /// Stops and forgets the listening session (sign out).
    pub fn stop_and_clear(&mut self, cx: &mut Context<Self>) {
        self.drop_extension();
        self.unload();
        self.preload_task = None;
        self.preloading = None;
        self.preloaded = None;
        self.waiting_advance = None;
        self.last_loaded_id = None;
        self.core.reset_playback();
        self.commit(cx);
    }

    /// Runs the "double click on a track" setting. On `Play` the caller starts playback itself;
    /// for the others it shows the toast.
    pub fn double_click(&mut self, track: Track, cx: &mut Context<Self>) -> DoubleClick {
        let behavior = self.core.state.double_click;
        match behavior {
            DoubleClick::Play => {}
            DoubleClick::Next => self.play_next(track, cx),
            DoubleClick::Queue => self.add_to_queue(track, cx),
        }
        behavior
    }

    pub fn set_fullscreen(&mut self, fullscreen: bool, cx: &mut Context<Self>) {
        if self.core.state.fullscreen != fullscreen {
            self.core.state.fullscreen = fullscreen;
            cx.notify();
        }
    }

    /// A speed, pitch, reverb or EQ change: apply, tell the engine, persist.
    fn tune(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Core)) {
        change(&mut self.core);
        self.engine.set_params(dsp_params(&self.core.state));
        self.commit(cx);
    }

    pub fn set_playback_rate(&mut self, rate: f32, cx: &mut Context<Self>) {
        self.tune(cx, |core| core.set_playback_rate(rate));
    }

    pub fn set_pitch_semitones(&mut self, semitones: f32, cx: &mut Context<Self>) {
        self.tune(cx, |core| core.set_pitch_semitones(semitones));
    }

    pub fn set_pitch_linked(&mut self, linked: bool, cx: &mut Context<Self>) {
        self.tune(cx, |core| core.set_pitch_linked(linked));
    }

    pub fn set_keep_speed_across_tracks(&mut self, keep: bool, cx: &mut Context<Self>) {
        self.tune(cx, |core| core.state.keep_speed_across_tracks = keep);
    }

    pub fn set_reverb_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.tune(cx, |core| core.set_reverb_enabled(enabled));
    }

    pub fn set_reverb_level(&mut self, level: f32, cx: &mut Context<Self>) {
        self.tune(cx, |core| core.set_reverb_level(level));
    }

    pub fn set_eq_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.tune(cx, |core| core.set_eq_enabled(enabled));
    }

    pub fn set_eq_gains(&mut self, gains: Vec<f32>, cx: &mut Context<Self>) {
        self.tune(cx, |core| core.set_eq_gains(&gains));
    }

    pub fn save_eq_preset(&mut self, name: &str, cx: &mut Context<Self>) {
        self.tune(cx, |core| core.save_eq_preset(name));
    }

    pub fn delete_eq_preset(&mut self, id: &str, cx: &mut Context<Self>) {
        self.tune(cx, |core| core.delete_eq_preset(id));
    }

    pub fn reset_speed_and_pitch(&mut self, cx: &mut Context<Self>) {
        self.tune(cx, Core::reset_speed_and_pitch);
    }

    pub fn set_track_speed_pitch_saved(&mut self, saved: bool, cx: &mut Context<Self>) {
        self.tune(cx, |core| core.set_track_speed_pitch_saved(saved));
    }

    pub fn set_track_eq_saved(&mut self, saved: bool, cx: &mut Context<Self>) {
        self.tune(cx, |core| core.set_track_eq_saved(saved));
    }

    pub fn set_autoplay_similar(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.core.state.autoplay_similar = enabled;
        if enabled {
            self.after_change(cx);
        }
        self.commit(cx);
    }

    pub fn set_output_device(&mut self, device: String, cx: &mut Context<Self>) {
        let device = if device.is_empty() {
            SYSTEM_DEFAULT_DEVICE_ID.to_owned()
        } else {
            device
        };
        if self.core.state.output_device != device {
            self.core.state.output_device = device.clone();
            self.engine.set_device(device);
            self.commit(cx);
        }
    }

    pub fn set_pause_on_device_change(&mut self, pause: bool, cx: &mut Context<Self>) {
        self.core.state.pause_on_device_change = pause;
        self.commit(cx);
    }

    pub fn set_double_click(&mut self, behavior: DoubleClick, cx: &mut Context<Self>) {
        self.core.state.double_click = behavior;
        self.commit(cx);
    }

    pub fn set_resume_on_start(&mut self, resume: bool, cx: &mut Context<Self>) {
        self.core.state.resume_on_start = resume;
        self.commit(cx);
    }

    pub fn set_audio_quality(&mut self, quality: AudioQuality, cx: &mut Context<Self>) {
        self.core.state.audio_quality = quality;
        self.commit(cx);
    }

    pub fn set_mini_player_style(&mut self, style: MiniPlayerStyle, cx: &mut Context<Self>) {
        self.core.state.mini_player_style = style;
        self.commit(cx);
    }
}
