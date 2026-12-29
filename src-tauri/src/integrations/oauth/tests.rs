use super::*;
use crate::integrations::{google_calendar::GOOGLE, secrets::MemorySecretStore, spotify::SPOTIFY};
use serde_json::json;
use tokio::net::TcpStream;

#[test]
fn pkce_rfc7636_and_provider_urls() -> Result<()> {
    assert_eq!(
        challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
        "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
    );
    let (verifier, digest) = generate_pkce()?;
    assert_eq!(verifier.len(), 64);
    assert_eq!(digest.len(), 43);
    assert_ne!(verifier, generate_pkce()?.0);
    assert!(URL_SAFE_NO_PAD.decode(verifier).is_ok());
    for p in [GOOGLE, SPOTIFY] {
        let url = p.authorization_url("abc", "xyz", &digest);
        let fields = url
            .query_pairs()
            .collect::<std::collections::HashMap<_, _>>();
        assert_eq!(fields["code_challenge_method"], "S256");
        assert_eq!(fields["code_challenge"], digest);
        assert_eq!(fields["redirect_uri"], p.redirect);
        assert_eq!(fields["state"], "xyz");
        assert_eq!(fields["scope"], p.scope);
        assert!(!fields.contains_key("client_secret"));
        if p.google {
            assert_eq!(fields["access_type"], "offline");
            assert_eq!(fields["prompt"], "consent");
        }
    }
    Ok(())
}

#[test]
fn rejects_ambiguous_or_misdirected_requests() {
    for request in [
        "POST /cb?state=x&code=y",
        "GET /other?state=x&code=y",
        "GET /cb?code=y",
        "GET /cb?code=y&state=x&state=x",
        "GET /cb?code=&state=x",
        "GET /cb?state=x&code=y&code=z",
    ] {
        assert!(parse_callback_request(&format!("{request} HTTP/1.1"), "/cb", "x").is_err())
    }
}

#[tokio::test]
async fn loopback_success_wrong_state_and_oauth_error() -> Result<()> {
    for (query, success) in [
        ("state=abc&code=ok%2B1", true),
        ("state=xyz&code=bad", false),
        ("state=abc&error=access_denied", false),
    ] {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let addr = listener.local_addr()?;
        let server = tokio::spawn(callback(listener, "/cb", "abc"));
        let mut client = TcpStream::connect(addr).await?;
        client
            .write_all(format!("GET /cb?{query} HTTP/1.1\r\nHost: {addr}\r\n\r\n").as_bytes())
            .await?;
        let mut html = String::new();
        timeout(Duration::from_secs(5), client.read_to_string(&mut html))
            .await
            .unwrap()?;
        assert_eq!(html.starts_with("HTTP/1.1 200"), success);
        assert!(html.contains("text/html; charset=utf-8") && html.contains("fechar esta aba"));
        assert!(!html.contains(query));
        assert_eq!(
            server.await.unwrap().ok().as_deref(),
            success.then_some("ok+1")
        );
    }
    Ok(())
}

#[tokio::test]
async fn replacing_a_flow_releases_its_listener() -> Result<()> {
    let flow = std::sync::Arc::new(Flow::default());
    let first = flow.register(&GOOGLE).await;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let guard = flow.clone();
    let running = tokio::spawn(async move {
        let _port = guard.port.lock().await;
        tokio::select! {_=first=>(),_=callback(listener,"/cb","state")=>panic!()}
    });
    let second = flow.register(&SPOTIFY).await;
    timeout(Duration::from_secs(2), running)
        .await
        .unwrap()
        .unwrap();
    let _rebound = TcpListener::bind(address).await?;
    flow.cancel(&SPOTIFY).await;
    assert!(second.await.is_err());
    Ok(())
}

#[tokio::test]
async fn refresh_and_disconnect_keep_private_values_out_of_settings() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Database::open_local(dir.path().join("test.db")).await?;
    let state = IntegrationsState {
        http: reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(4))
            .build()
            .unwrap(),
        secrets: Box::<MemorySecretStore>::default(),
        google: Mutex::default(),
        spotify: Mutex::default(),
        steam: Mutex::default(),
        xbox: Mutex::default(),
        covers: Mutex::default(),
        cover_attempts: Mutex::default(),
        xbox_rate_limit: Mutex::default(),
        xbox_presence_cache: Mutex::default(),
        flow: Flow::default(),
    };
    state.secrets.set(GOOGLE_SECRET, "private-secret")?;
    for mut p in [GOOGLE, SPOTIFY] {
        db.set_setting(p.client, &json!("public-id")).await?;
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        p.token_url =
            Box::leak(format!("http://{}/token", listener.local_addr()?).into_boxed_str());
        let google = p.google;
        let server = tokio::spawn(async move {
            let (socket, _) = listener.accept().await.unwrap();
            let mut stream = BufReader::new(socket);
            let mut len = 0;
            loop {
                let mut line = String::new();
                assert!(stream.read_line(&mut line).await.unwrap() > 0);
                if line == "\r\n" {
                    break;
                }
                if let Some(n) = line.to_lowercase().strip_prefix("content-length: ") {
                    len = n.trim().parse().unwrap()
                }
            }
            let mut bytes = vec![0; len];
            stream.read_exact(&mut bytes).await.unwrap();
            let body = String::from_utf8(bytes).unwrap();
            assert!(
                body.contains("grant_type=refresh_token")
                    && body.contains("refresh_token=private-old")
            );
            assert_eq!(body.contains("client_secret=private-secret"), google);
            let mut json = json!({"access_token":"private-new","expires_in":3600});
            if !google {
                json["refresh_token"] = json!("private-rotated")
            }
            let response = json.to_string();
            stream
                .get_mut()
                .write_all(
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{response}",
                        response.len()
                    )
                    .as_bytes(),
                )
                .await
                .unwrap();
        });
        state.save_tokens(
            &p,
            &OAuthTokens {
                access_token: "private-expired".into(),
                refresh_token: "private-old".into(),
                expires_at: 1,
            },
        )?;
        assert_eq!(state.access_token(&db, &p, false).await?, "private-new");
        server.await.unwrap();
        let tokens = state.tokens(&p)?.unwrap();
        assert_eq!(
            tokens.refresh_token,
            if google {
                "private-old"
            } else {
                "private-rotated"
            }
        );
        assert_eq!(state.access_token(&db, &p, false).await?, "private-new");
    }
    for key in [GOOGLE.tokens, SPOTIFY.tokens, GOOGLE_SECRET] {
        assert!(state.secrets.get(key)?.is_some());
        assert!(db.set_setting(key, &json!("private-unsafe")).await.is_err());
        assert!(db.get_setting(key).await?.is_none());
    }
    assert!(!serde_json::to_string(&db.list_settings().await?)?.contains("private-"));
    state.disconnect_google(&db).await?;
    state.disconnect_spotify(&db).await?;
    for key in [GOOGLE.tokens, SPOTIFY.tokens, GOOGLE_SECRET] {
        assert!(state.secrets.get(key)?.is_none())
    }
    Ok(())
}
