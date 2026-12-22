//! The connection: handshake, rate-limited updates and reconnecting, on the network runtime.

use std::{io, time::Duration};

use parking_lot::Mutex;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    sync::watch,
    time::{Instant, sleep, sleep_until, timeout},
};

use super::ipc;

const RECONNECT_AFTER: Duration = Duration::from_secs(15);
const DEBOUNCE: Duration = Duration::from_secs(1);
const MIN_INTERVAL: Duration = Duration::from_secs(4);
const ANSWER_WITHIN: Duration = Duration::from_secs(10);

/// What the app wants Discord to show.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Desired {
    pub enabled: bool,
    pub activity: Option<Value>,
    /// The app is closing: clear and stop.
    pub quit: bool,
}

/// Whether the Discord app answers, and who is signed in there.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConnectionStatus {
    pub connected: bool,
    pub username: Option<String>,
    pub via_arrpc: bool,
}

pub static STATUS: Mutex<ConnectionStatus> = Mutex::new(ConnectionStatus {
    connected: false,
    username: None,
    via_arrpc: false,
});

fn set_activity(activity: Option<&Value>, nonce: u64) -> Value {
    let mut args = json!({ "pid": std::process::id() });
    // without an activity the presence is cleared
    if let Some(activity) = activity {
        args["activity"] = activity.clone();
    }
    json!({ "cmd": "SET_ACTIVITY", "args": args, "nonce": nonce.to_string() })
}

async fn handshake(
    stream: &mut (impl AsyncRead + AsyncWrite + Unpin),
    buffer: &mut Vec<u8>,
    application_id: &str,
) -> io::Result<ConnectionStatus> {
    ipc::write(
        stream,
        ipc::HANDSHAKE,
        &json!({ "v": 1, "client_id": application_id }),
    )
    .await?;
    let (opcode, body) = timeout(ANSWER_WITHIN, ipc::read(stream, buffer)).await??;
    if opcode != ipc::FRAME || body["evt"] != "READY" {
        return Err(io::Error::other(format!(
            "Discord refused the handshake: {body}"
        )));
    }
    let username = body["data"]["user"]["username"].as_str().map(str::to_owned);
    let via_arrpc = username.as_deref() == Some("arrpc");
    Ok(ConnectionStatus {
        connected: true,
        username: username.filter(|_| !via_arrpc),
        via_arrpc,
    })
}

/// Serves one connection until it breaks (`Err`) or is no longer wanted (`Ok`).
pub async fn session(
    mut stream: impl AsyncRead + AsyncWrite + Unpin,
    application_id: &str,
    desired: &mut watch::Receiver<Desired>,
) -> io::Result<()> {
    let mut buffer = Vec::with_capacity(4096);
    *STATUS.lock() = handshake(&mut stream, &mut buffer, application_id).await?;
    let mut shown: Option<Value> = None;
    let mut nonce = 0;
    let mut last_sent: Option<Instant> = None;
    let mut due: Option<Instant> = desired.borrow().activity.is_some().then(Instant::now);
    loop {
        let wanted = desired.borrow().clone();
        if !wanted.enabled || wanted.quit {
            if shown.is_some() {
                ipc::write(&mut stream, ipc::FRAME, &set_activity(None, nonce + 1)).await?;
            }
            return Ok(());
        }
        let wake = due.unwrap_or_else(Instant::now);
        tokio::select! {
            changed = desired.changed() => {
                if changed.is_err() {
                    return Ok(());
                }
                let earliest = last_sent.map(|at| at + MIN_INTERVAL);
                let soon = Instant::now() + DEBOUNCE;
                due = Some(earliest.map_or(soon, |earliest| earliest.max(soon)));
            }
            () = sleep_until(wake), if due.is_some() => {
                due = None;
                if wanted.activity != shown {
                    nonce += 1;
                    let message = set_activity(wanted.activity.as_ref(), nonce);
                    ipc::write(&mut stream, ipc::FRAME, &message).await?;
                    shown = wanted.activity;
                    last_sent = Some(Instant::now());
                }
            }
            frame = ipc::read(&mut stream, &mut buffer) => {
                match frame? {
                    (ipc::PING, body) => ipc::write(&mut stream, ipc::PONG, &body).await?,
                    (ipc::CLOSE, body) => {
                        return Err(io::Error::other(format!("Discord closed: {body}")));
                    }
                    (_, body) if body["evt"] == "ERROR" => {
                        log::debug!("discord: {}", body["data"]);
                    }
                    _ => {}
                }
            }
        }
    }
}

/// Keeps a connection while presence is enabled, until told to quit.
pub async fn run(application_id: String, mut desired: watch::Receiver<Desired>) {
    loop {
        let wanted = desired.borrow_and_update().clone();
        if wanted.quit {
            return;
        }
        // Discord is only looked for once there is something to show
        if !wanted.enabled || wanted.activity.is_none() {
            if desired.changed().await.is_err() {
                return;
            }
            continue;
        }
        let ended = match ipc::connect().await {
            Ok(stream) => session(stream, &application_id, &mut desired).await,
            Err(error) => Err(error),
        };
        *STATUS.lock() = ConnectionStatus::default();
        if let Err(error) = ended {
            log::debug!("discord: {error}");
            tokio::select! {
                () = sleep(RECONNECT_AFTER) => {}
                // switching off or quitting does not wait for the retry
                stopped = desired.wait_for(|wanted| wanted.quit || !wanted.enabled) => {
                    if stopped.is_err() {
                        return;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pretend Discord on an in-memory pipe.
    #[tokio::test]
    async fn greets_sends_answers_pings_and_clears() {
        let (ours, mut discord) = tokio::io::duplex(4096);
        let (sender, mut receiver) = watch::channel(Desired {
            enabled: true,
            activity: Some(json!({ "details": "Song" })),
            quit: false,
        });
        let client = tokio::spawn(async move { session(ours, "42", &mut receiver).await });
        let mut buffer = Vec::new();

        let hello = ipc::read(&mut discord, &mut buffer).await.unwrap();
        assert_eq!(
            hello,
            (ipc::HANDSHAKE, json!({ "v": 1, "client_id": "42" }))
        );
        let ready = json!({ "cmd": "DISPATCH", "evt": "READY", "data": { "user": { "username": "someone" } } });
        ipc::write(&mut discord, ipc::FRAME, &ready).await.unwrap();

        let (_, set) = ipc::read(&mut discord, &mut buffer).await.unwrap();
        assert_eq!(set["cmd"], "SET_ACTIVITY");
        assert_eq!(set["args"]["activity"]["details"], "Song");
        assert_eq!(STATUS.lock().username.as_deref(), Some("someone"));

        ipc::write(&mut discord, ipc::PING, &json!({ "n": 1 }))
            .await
            .unwrap();
        let pong = ipc::read(&mut discord, &mut buffer).await.unwrap();
        assert_eq!(pong, (ipc::PONG, json!({ "n": 1 })));

        sender.send_modify(|wanted| wanted.quit = true);
        let (_, clear) = ipc::read(&mut discord, &mut buffer).await.unwrap();
        assert_eq!(clear["cmd"], "SET_ACTIVITY");
        assert!(clear["args"].get("activity").is_none());
        assert!(client.await.unwrap().is_ok());
    }
}
