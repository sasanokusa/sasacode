//! Command Code's generation routes, exercised through each adapter without any network traffic.

mod common;

use common::*;
use sasacode_ai::Request;
use serde_json::{Value, json};

const SESSION: &str = "commandcode-session-id";

#[tokio::test(start_paused = true)]
async fn command_code_routes_send_the_conversation_id_on_retries() {
    for (api, suffix, path) in [
        ("openai-chat", "/v1", "/chat/completions"),
        ("openai-responses", "/v1", "/responses"),
        ("anthropic", "", "/v1/messages"),
    ] {
        let base = format!("https://api.commandcode.ai/provider{suffix}/");
        let m = model(json!({
            "id": "m", "provider": "custom-alias", "api": api, "baseUrl": base,
            "contextWindow": 100000, "maxOutput": 1000
        }));
        let (fetch, sent) = fake(|_, n| match n {
            1 => Reply::WithHeaders(429, "{}".into(), vec![("retry-after-ms", "1".into())]),
            _ => Reply::Status(400, "{}".into()),
        });
        let r = Request {
            api_key: Some("mock".into()),
            conversation_id: Some("conversation-1".into()),
            max_retries: Some(1),
            ..request(m, fetch)
        };
        assert!(run(provider(api).as_ref(), r).await.is_err());
        let sent = sent.lock().unwrap();
        assert_eq!(sent.len(), 2, "{api}");
        for r in &*sent {
            assert_eq!(r.url, format!("{}{path}", base.trim_end_matches('/')));
            assert_eq!(r.header(SESSION).as_deref(), Some("conversation-1"), "{api}");
        }
    }
}

#[tokio::test]
async fn command_code_session_header_is_default_only_and_scoped_to_exact_https_routes() {
    for (base, headers, expected) in [
        (
            "https://api.commandcode.ai/provider/v1",
            json!({"CoMmAnDcOdE-SeSsIoN-Id": "override", "x-session-id": "secondary"}),
            Some("override"),
        ),
        (
            "https://api.commandcode.ai/provider/v1",
            json!({"X-SeSsIoN-Id": "alias"}),
            Some("alias"),
        ),
        (
            "https://api.commandcode.ai/provider/v1",
            json!({"CommandCode-Session-Id": ""}),
            Some("auto"),
        ),
        ("https://api.commandcode.ai.evil.example/provider/v1", Value::Null, None),
        ("https://api.commandcode.ai:10443/provider/v1", Value::Null, None),
        ("http://api.commandcode.ai/provider/v1", Value::Null, None),
        ("https://api.commandcode.ai/elsewhere/v1", Value::Null, None),
        ("https://api.openai.com/v1", Value::Null, None),
    ] {
        let m = model(json!({
            "id": "m", "provider": "commandcode", "api": "openai-chat", "baseUrl": base,
            "contextWindow": 100000, "maxOutput": 1000, "headers": headers,
        }));
        let (fetch, sent) = fixed(|| Reply::Status(400, "{}".into()));
        let r = Request {
            conversation_id: Some("auto".into()),
            ..request(m, fetch)
        };
        assert!(run(provider("openai-chat").as_ref(), r).await.is_err());
        let sent = sent.lock().unwrap();
        assert_eq!(sent.len(), 1, "{base}");
        assert_eq!(sent[0].header(SESSION).as_deref(), expected, "{base}");
        assert!(sent[0].headers.get_all(SESSION).iter().count() <= 1);
    }
}
