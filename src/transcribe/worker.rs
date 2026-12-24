//! One background thread runs one recognition at a time and keeps the model it used last.

use std::{
    ffi::c_void,
    sync::{
        Arc, LazyLock,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    time::{Duration, Instant},
};

use parking_lot::Mutex;
use tokio::sync::oneshot;
use whisper_rs::{
    DtwMode, DtwModelPreset, DtwParameters, FullParams, SamplingStrategy, WhisperContext,
    WhisperContextParameters,
};

use super::{
    lines::{self, Segment, Token},
    models::Model,
};
use crate::models::LyricLine;

/// A model takes up to a gigabyte, so it is let go this long after the last job.
const KEEP_MODEL: Duration = Duration::from_secs(30);

pub struct Job {
    pub model: Model,
    pub threads: usize,
    /// An ISO code or `auto`.
    pub language: &'static str,
    /// 16 kHz mono.
    pub samples: Vec<f32>,
}

type Answer = Result<Vec<LyricLine>, String>;

enum Message {
    Run(Job, Arc<AtomicBool>, oneshot::Sender<Answer>),
    /// Lets the model go and answers when its file is free.
    Unload(oneshot::Sender<()>),
}

static WORKER: LazyLock<Mutex<Sender<Message>>> = LazyLock::new(|| {
    let (sender, receiver) = mpsc::channel();
    let started = std::thread::Builder::new()
        .name("whisper".into())
        .spawn(move || work(&receiver));
    if let Err(error) = started {
        log::error!("the recognition thread did not start: {error}");
    }
    Mutex::new(sender)
});

struct CancelOnDrop(Arc<AtomicBool>);

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// Recognizes the words of a song; dropping the future stops the work.
pub async fn run(job: Job) -> Answer {
    let cancel = CancelOnDrop(Arc::default());
    let (reply, answer) = oneshot::channel();
    let stopped = |_| "the recognition thread stopped".to_owned();
    WORKER
        .lock()
        .send(Message::Run(job, cancel.0.clone(), reply))
        .map_err(|error| error.to_string())?;
    answer.await.map_err(stopped)?
}

/// Frees the file of the loaded model, which Windows would not delete otherwise.
pub async fn unload() {
    let (reply, done) = oneshot::channel();
    if WORKER.lock().send(Message::Unload(reply)).is_ok() {
        let _ = done.await;
    }
}

/// Playback and the window go first. Only this thread is lowered on Windows, because the sound
/// comes from the same process; on Linux its helpers inherit it.
fn lower_priority() {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentThread() -> isize;
            fn SetThreadPriority(thread: isize, priority: i32) -> i32;
        }
        const BELOW_NORMAL: i32 = -1;
        // SAFETY: the pseudo handle of the calling thread is always valid.
        unsafe { SetThreadPriority(GetCurrentThread(), BELOW_NORMAL) };
    }
    #[cfg(target_os = "linux")]
    {
        unsafe extern "C" {
            fn setpriority(which: i32, who: u32, priority: i32) -> i32;
        }
        // SAFETY: plain numbers; 0 and 0 name the calling thread.
        unsafe { setpriority(0, 0, 10) };
    }
}

/// whisper.cpp asks this while it works; `true` stops it.
unsafe extern "C" fn should_stop(cancel: *mut c_void) -> bool {
    // SAFETY: `recognize` passes a flag that outlives the call to `full`.
    unsafe { &*cancel.cast::<AtomicBool>() }.load(Ordering::Relaxed)
}

fn work(messages: &Receiver<Message>) {
    // whisper.cpp writes a lot to the console otherwise
    whisper_rs::install_logging_hooks();
    lower_priority();
    let mut loaded: Option<(Model, WhisperContext)> = None;
    let mut loaded_at: Option<Instant> = None;
    loop {
        let message = if loaded.is_some() {
            // the hold is absolute: frequent jobs cannot keep the model alive forever
            let wait = loaded_at.map_or(KEEP_MODEL, |at| {
                KEEP_MODEL.saturating_sub(at.elapsed())
            });
            messages.recv_timeout(wait)
        } else {
            messages.recv().map_err(Into::into)
        };
        match message {
            Ok(Message::Run(mut job, cancel, reply)) => {
                let recognized = if !cancel.load(Ordering::Relaxed) {
                    Some(recognize(&mut job, &cancel, &mut loaded, &mut loaded_at))
                } else {
                    None
                };
                if let Some(answer) = recognized {
                    // the model stays warm for the next song, then goes after an idle wait
                    if loaded.is_some() {
                        loaded_at = Some(Instant::now());
                    }
                    let _ = reply.send(answer);
                }
            }
            Ok(Message::Unload(done)) => {
                loaded = None;
                loaded_at = None;
                let _ = done.send(());
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                loaded = None;
                loaded_at = None;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn load(model: Model) -> Result<WhisperContext, String> {
    let mut parameters = WhisperContextParameters::default();
    // word times by alignment follow the voice; the plain ones drift over long intros
    parameters.dtw_parameters(DtwParameters {
        mode: DtwMode::ModelPreset {
            model_preset: match model {
                Model::Base => DtwModelPreset::Base,
                Model::Small => DtwModelPreset::Small,
                Model::Medium => DtwModelPreset::Medium,
            },
        },
        ..Default::default()
    });
    WhisperContext::new_with_params(model.path(), parameters).map_err(|error| error.to_string())
}

fn recognize(
    job: &mut Job,
    cancel: &Arc<AtomicBool>,
    loaded: &mut Option<(Model, WhisperContext)>,
    loaded_at: &mut Option<Instant>,
) -> Answer {
    if loaded.as_ref().is_none_or(|(model, _)| *model != job.model) {
        // the old one is let go before the new one takes its memory
        *loaded = None;
        *loaded_at = None;
        *loaded = Some((job.model, load(job.model)?));
        *loaded_at = Some(Instant::now());
    }
    let Some((_, context)) = loaded else {
        return Err("the model is not loaded".into());
    };
    let mut state = context.create_state().map_err(|error| error.to_string())?;
    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    params.set_n_threads(i32::try_from(job.threads.clamp(1, 64)).unwrap_or(1));
    params.set_language(Some(job.language));
    params.set_token_timestamps(true);
    params.set_suppress_blank(true);
    // without this every sung part comes back as "[Music]"
    params.set_suppress_nst(true);
    params.set_print_special(false);
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_timestamps(false);
    // `set_abort_callback_safe` of whisper-rs 0.16 reads the closure as another type and stops at
    // random, so the plain callback is used
    unsafe {
        params.set_abort_callback(Some(should_stop));
        params.set_abort_callback_user_data(Arc::as_ptr(cancel).cast_mut().cast());
    }
    state
        .full(params, &job.samples)
        .map_err(|error| error.to_string())?;
    // the audio is no longer needed once the decoder has read it
    job.samples = Vec::new();
    let segments: Vec<Segment> = state
        .as_iter()
        .map(|segment| Segment {
            start: segment.start_timestamp(),
            end: segment.end_timestamp(),
            silence: segment.no_speech_probability(),
            tokens: (0..segment.n_tokens())
                .filter_map(|index| segment.get_token(index))
                .map(|token| {
                    let data = token.token_data();
                    Token {
                        text: token
                            .to_str_lossy()
                            .map(|text| text.into_owned())
                            .unwrap_or_default(),
                        start: data.t0,
                        end: data.t1,
                        aligned: data.t_dtw,
                    }
                })
                .collect(),
        })
        .collect();
    Ok(lines::build(&segments))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Finds `WHISPER_TEST_SONG` on SoundCloud and recognizes it. The base model must be in
    /// `RESONANCE_DATA_DIR`.
    #[tokio::test]
    #[ignore = "network and a model"]
    async fn recognizes_a_song() {
        let song = std::env::var("WHISPER_TEST_SONG").unwrap();
        let found = crate::soundcloud::search(&song).await.unwrap();
        for track in found.into_iter().filter(|t| t.duration_ms < 300_000) {
            println!("{} · {} · {} ms", track.id, track.title, track.duration_ms);
            let started = std::time::Instant::now();
            let samples = match crate::player::analysis::samples(track, None).await {
                Ok(samples) => samples,
                Err(error) => {
                    println!("  {error}");
                    continue;
                }
            };
            let seconds = samples.len() / 16_000;
            println!("  {seconds} s of audio in {:?}", started.elapsed());
            let started = std::time::Instant::now();
            let job = |samples| Job {
                model: Model::Base,
                threads: 3,
                language: "en",
                samples,
            };
            let lines = run(job(samples.clone())).await.unwrap();
            println!("  {} lines in {:?}", lines.len(), started.elapsed());
            for line in &lines {
                println!("  {:>6} {}", line.start_ms, line.text);
            }
            assert!(!lines.is_empty());

            // a dropped job stops, and the next one does not wait for it
            let dropped = tokio::time::timeout(Duration::from_millis(500), run(job(samples)));
            assert!(dropped.await.is_err());
            let started = std::time::Instant::now();
            unload().await;
            println!("  stopped in {:?}", started.elapsed());
            assert!(started.elapsed() < Duration::from_secs(5));
            return;
        }
        panic!("no song could be read");
    }
}
