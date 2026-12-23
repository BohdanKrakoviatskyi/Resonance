//! Network runs on a tokio runtime of its own; the GPUI thread only awaits the answer.
//!
//! [`io`] returns a future that aborts the tokio task when dropped, so replacing a view's stored
//! `Task` cancels the stale request behind it.

use std::{
    future::Future,
    pin::Pin,
    sync::OnceLock,
    task::{Context, Poll},
};

use tokio::{
    runtime::{Builder, Runtime},
    task::JoinHandle,
};

static RUNTIME: OnceLock<Runtime> = OnceLock::new();

/// Builds the runtime. Call once at startup, before any [`io`].
pub fn init() -> std::io::Result<()> {
    let runtime = Builder::new_multi_thread()
        .worker_threads(4)
        .thread_name("resonance-io")
        .enable_all()
        .build()?;
    RUNTIME.get_or_init(|| runtime);
    Ok(())
}

fn runtime() -> &'static Runtime {
    RUNTIME.get_or_init(|| {
        Builder::new_multi_thread()
            .worker_threads(4)
            .enable_all()
            .build()
            .expect("the tokio runtime starts")
    })
}

#[derive(Debug, thiserror::Error)]
#[error("background task stopped")]
pub struct IoStopped;

/// A running background task; dropping it aborts the work.
pub struct Io<T>(JoinHandle<T>);

impl<T> Future for Io<T> {
    type Output = Result<T, IoStopped>;
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        Pin::new(&mut self.0).poll(cx).map_err(|_| IoStopped)
    }
}

impl<T> Drop for Io<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Runs `future` on the network runtime.
pub fn io<T: Send + 'static>(future: impl Future<Output = T> + Send + 'static) -> Io<T> {
    Io(runtime().spawn(future))
}

/// Fire and forget.
pub fn detach(future: impl Future<Output = ()> + Send + 'static) {
    runtime().spawn(future);
}
