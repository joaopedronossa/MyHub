use super::*;
use serde_json::json;

#[test]
fn playing_paused_episodes_empty_and_recent() -> Result<()> {
    let track = json!({
        "type":"track","id":"abc","name":"Faixa","artists":[{"name":"Ana"},{"name":"Bia"}],
        "duration_ms":150000,"external_urls":{"spotify":"https://open.spotify.com/track/abc"},
        "album":{"name":"Disco","images":[{"url":"https://i.scdn.co/image/abc","height":640,"width":640}]}
    });
    for playing in [true, false] {
        let data = json!({"currently_playing_type":"track","is_playing":playing,"progress_ms":5000,"item":track});
        let now = parse_now(StatusCode::OK, &serde_json::to_vec(&data)?)?.unwrap();
        assert_eq!(now.is_playing, playing);
        assert_eq!(now.progress_ms, Some(5000));
        assert_eq!(now.artist, "Ana, Bia");
        assert_eq!(now.album.as_deref(), Some("Disco"));
        assert_eq!(
            now.external_url.as_deref(),
            Some("https://open.spotify.com/track/abc")
        );
    }
    assert!(parse_now(StatusCode::NO_CONTENT, b"")?.is_none());
    for data in [
        json!({"item":null}),
        json!({"currently_playing_type":"episode","item":{"type":"episode","id":"xyz"}}),
    ] {
        assert!(parse_now(StatusCode::OK, &serde_json::to_vec(&data)?)?.is_none());
    }
    let data = json!({"items":[{"track":track,"played_at":"2026-12-17T22:00:00.000Z","context":null},{"track":null}],"next":null});
    let recent = parse_recent(&serde_json::to_vec(&data)?)?;
    assert_eq!(recent.len(), 1);
    assert_eq!(recent[0].track_id, "abc");
    assert_eq!(recent[0].played_at, "2026-12-17T22:00:00.000Z");
    Ok(())
}
