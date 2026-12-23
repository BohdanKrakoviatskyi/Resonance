use std::{cell::RefCell, collections::VecDeque};

use super::*;

#[test]
fn finds_the_base_script_and_its_first_client() {
    let page = "s.src = '/s/_/kabuki/_/js/k=kabuki.base.en_US.x/d=1/m=base';";
    assert_eq!(
        parse_base_script_url(page).as_deref(),
        Some("https://www.youtube.com/s/_/kabuki/_/js/k=kabuki.base.en_US.x/d=1/m=base")
    );
    let script =
        r#"a={clientId:"first.apps.googleusercontent.com",bi:"s1"};b={clientId:"second",bi:"s2"}"#;
    let client = parse_oauth_client(script).unwrap();
    assert_eq!(
        (client.id.as_str(), client.secret.as_str()),
        ("first.apps.googleusercontent.com", "s1")
    );
    assert_eq!(parse_oauth_client("nothing here"), None);
}

#[test]
fn reads_a_device_code() {
    let body = json!({
        "device_code": "dc", "user_code": "HSD-DPH-YKQX", "expires_in": 1800, "interval": 5,
        "verification_url": "https://www.google.com/device",
    });
    let code = parse_device_code(200, &body).unwrap();
    assert_eq!(
        code.activation_url(),
        "https://www.google.com/device?user_code=HSD-DPH-YKQX"
    );
    assert_eq!((code.interval, code.expires_in), (5, 1800));
    assert!(parse_device_code(400, &json!({ "error": "invalid_client" })).is_err());
}

#[test]
fn token_answers() {
    let next = json!({ "access_token": "next", "expires_in": 3600 });
    let tokens = parse_token_answer(200, &next, Some("rt")).unwrap();
    assert_eq!(
        (tokens.access_token.as_str(), tokens.refresh_token.as_str()),
        ("next", "rt")
    );
    assert_eq!(tokens.token_type, "Bearer");
    assert!(!near_expiry(&tokens, now_ms()));
    assert!(near_expiry(&tokens, tokens.expires_at - REFRESH_MARGIN_MS));
    assert_eq!(
        parse_token_answer(200, &next, None),
        Err("invalid_response".into())
    );
    assert_eq!(
        parse_token_answer(400, &json!({ "error": "invalid_grant" }), Some("rt")),
        Err("invalid_grant".into())
    );
    assert_eq!(
        parse_token_answer(500, &next, Some("rt")),
        Err("http_500".into())
    );
}

fn answers(list: Vec<TokenAnswer>) -> (RefCell<VecDeque<TokenAnswer>>, RefCell<u32>) {
    (RefCell::new(list.into()), RefCell::new(0))
}

async fn run(
    state: &(RefCell<VecDeque<TokenAnswer>>, RefCell<u32>),
    life: Duration,
) -> Result<Tokens> {
    let (queue, calls) = state;
    let step = Duration::from_millis(1);
    poll_until(Instant::now() + life, step, step, || {
        *calls.borrow_mut() += 1;
        let next = queue
            .borrow_mut()
            .pop_front()
            .unwrap_or(Err("authorization_pending".into()));
        async move { Ok(next) }
    })
    .await
}

fn some_tokens(expires_at: u64) -> Tokens {
    Tokens {
        access_token: "at".into(),
        refresh_token: "rt".into(),
        token_type: "Bearer".into(),
        expires_at,
        scope: None,
    }
}

#[tokio::test]
async fn polls_through_pending_and_slow_down() {
    let state = answers(vec![
        Err("authorization_pending".into()),
        Err("slow_down".into()),
        Ok(some_tokens(1)),
    ]);
    assert_eq!(
        run(&state, Duration::from_secs(60))
            .await
            .unwrap()
            .access_token,
        "at"
    );
    assert_eq!(*state.1.borrow(), 3);
}

#[tokio::test]
async fn polling_stops_on_denial_and_expiry() {
    let denied = answers(vec![Err("access_denied".into())]);
    assert_eq!(
        run(&denied, Duration::from_secs(60)).await,
        Err(Error::Unplayable("access_denied".into()))
    );
    let expired = answers(vec![]);
    assert_eq!(
        run(&expired, Duration::ZERO).await,
        Err(Error::Unplayable(CODE_EXPIRED.into()))
    );
    assert_eq!(*expired.1.borrow(), 0);
}

#[test]
fn a_late_refresh_does_not_undo_sign_out() {
    let mut session = Session {
        loaded: true,
        generation: 2,
        ..Session::default()
    };
    assert_eq!(
        apply_refresh(&mut session, 1, Ok(some_tokens(1))),
        Err(Error::SignInRequired)
    );
    assert_eq!(session.tokens, None);
    assert!(!is_terminal("temporarily_unavailable") && is_terminal("unauthorized_client"));
}

#[test]
fn the_session_file_is_private_and_round_trips() {
    let dir = std::env::temp_dir().join(format!("resonance-auth-test-{}", std::process::id()));
    let path = dir.join(SESSION_FILE);
    storage::write_private(&path, &some_tokens(7)).unwrap();
    storage::write_private(&path, &some_tokens(8)).unwrap();
    assert_eq!(storage::read_private(&path), Some(some_tokens(8)));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn reads_the_previous_sign_out_preference() {
    let old: Preferences = serde_json::from_str(r#"{"signOutWithLiner":true}"#).unwrap();
    assert!(old.sign_out_with_resonance);
    let new: Preferences = serde_json::from_str(r#"{"signOutWithResonance":true}"#).unwrap();
    assert!(new.sign_out_with_resonance);
}

#[test]
fn spots_bot_checks() {
    assert!(is_bot_check_error(&Error::Unplayable(
        "Sign in to confirm you\u{2019}re not a bot".into()
    )));
    assert!(!is_bot_check_error(&Error::NotFound));
}

#[tokio::test]
#[ignore = "network"]
async fn the_tv_page_still_carries_an_oauth_client_live() {
    // reads the public script only; no sign-in is started
    let client = oauth_client().await.unwrap();
    assert!(client.id.ends_with(".apps.googleusercontent.com"));
    assert!(!client.secret.is_empty());
}
