use std::sync::{Arc, Mutex};
use std::time::Duration;

use mailvoidr::*;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

struct Request {
    line: String,
    headers: String,
    body: Value,
}

type Calls = Arc<Mutex<Vec<Request>>>;

/// A real local HTTP server that gives one canned `(status, body, extra headers)` per
/// request. Status 0 closes the connection and status 1 never answers.
async fn server(replies: Vec<(u16, String, &'static str)>) -> (String, Calls) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/api/v1/", listener.local_addr().unwrap());
    let calls = Calls::default();
    let log = calls.clone();
    tokio::spawn(async move {
        let mut open = Vec::new();
        for (status, body, extra) in replies {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut raw = Vec::new();
            let request = loop {
                let mut chunk = [0; 4096];
                let n = socket.read(&mut chunk).await.unwrap();
                raw.extend_from_slice(&chunk[..n]);
                let text = String::from_utf8_lossy(&raw).into_owned();
                let Some((head, body)) = text.split_once("\r\n\r\n") else {
                    continue;
                };
                let (line, headers) = head.split_once("\r\n").unwrap();
                let headers = headers.to_lowercase();
                let length: usize = headers
                    .lines()
                    .find_map(|h| h.strip_prefix("content-length: "))
                    .map_or(0, |v| v.parse().unwrap());
                if body.len() >= length {
                    break Request {
                        line: line.to_owned(),
                        body: serde_json::from_str(body).unwrap_or(Value::Null),
                        headers,
                    };
                }
            };
            log.lock().unwrap().push(request);
            match status {
                0 => drop(socket),
                1 => open.push(socket),
                _ => {
                    let reply = format!(
                        "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n{extra}\r\n{body}",
                        body.len()
                    );
                    socket.write_all(reply.as_bytes()).await.unwrap();
                }
            }
        }
        // Keep hung connections open until the test ends.
        std::future::pending::<()>().await;
        drop(open);
    });
    (url, calls)
}

async fn client(replies: Vec<(u16, Value, &'static str)>) -> (Client, Calls) {
    let replies = replies
        .into_iter()
        .map(|(status, body, extra)| match body {
            Value::String(text) => (status, text, extra),
            other => (status, other.to_string(), extra),
        })
        .collect();
    let (url, calls) = server(replies).await;
    let client = Client::builder("mailvoidr_live_abc").base_url(url);
    (client.build().unwrap(), calls)
}

fn msg() -> SendEmail {
    SendEmail::new("Acme <a@b.com>", ["c@d.com"])
        .subject("s")
        .text("t")
}

#[tokio::test]
async fn sends_an_email() {
    let reply = json!({"success": true, "id": "e1", "message_id": null, "status": "queued",
        "email_usage": {"used": 3, "limit": null, "remaining": null}});
    let (c, calls) = client(vec![(202, reply, "")]).await;
    let sent = c.emails().send_with_key(&msg(), "order-1").await.unwrap();
    assert_eq!((sent.id.as_str(), sent.status.as_str()), ("e1", "queued"));
    assert_eq!(sent.email_usage.unwrap().used, 3);

    let calls = calls.lock().unwrap();
    assert_eq!(calls[0].line, "POST /api/v1/mail/send HTTP/1.1");
    for header in [
        "authorization: bearer mailvoidr_live_abc",
        "accept: application/json",
        "content-type: application/json",
        "idempotency-key: order-1",
        concat!("user-agent: mailvoidr-rust/", env!("CARGO_PKG_VERSION")),
    ] {
        assert!(calls[0].headers.contains(header), "missing {header}");
    }
    let expected =
        json!({"from": "Acme <a@b.com>", "to": ["c@d.com"], "subject": "s", "text": "t"});
    assert_eq!(calls[0].body, expected);
}

#[tokio::test]
async fn explains_errors_and_never_retries_a_plain_send() {
    for (status, body, want) in [
        (402, json!({"error": "Plan limit."}), "Plan limit."),
        (
            422,
            json!({"message": "Bad.", "errors": {"from": ["Bad."]}}),
            "Bad.",
        ),
        (422, json!({"errors": {"from": ["Bad."]}}), "Bad."),
        (422, json!({"error": "Nope", "errors": []}), "Nope"),
        (500, json!("<html>"), "the request failed"),
        (
            302,
            json!(""),
            "unexpected redirect: check that base_url points at the Mailvoidr API",
        ),
    ] {
        let (c, calls) = client(vec![(status, body, "Location: /x\r\n")]).await;
        let err = c.emails().send(&msg()).await.unwrap_err();
        assert_eq!(err.status(), Some(status));
        assert_eq!(err.to_string(), format!("{want} (HTTP {status})"));
        assert_eq!(calls.lock().unwrap().len(), 1);
    }
    let (c, calls) = client(vec![(0, json!(""), "")]).await;
    assert!(matches!(
        c.emails().send(&msg()).await,
        Err(Error::Network(_))
    ));
    assert_eq!(calls.lock().unwrap().len(), 1);

    let (c, _) = client(vec![(200, json!("<html>"), "")]).await;
    assert!(matches!(c.emails().send(&msg()).await, Err(Error::Json(_))));
}

#[tokio::test]
async fn retries_reads_and_keyed_sends() {
    let now = "Retry-After: 0\r\n";
    let (c, calls) = client(vec![
        (429, json!(""), now),
        (503, json!(""), now),
        (202, json!({"id": "x"}), ""),
    ])
    .await;
    assert_eq!(c.emails().send_with_key(&msg(), "k").await.unwrap().id, "x");
    assert_eq!(calls.lock().unwrap().len(), 3);

    let (c, calls) = client(vec![
        (0, json!(""), ""),
        (200, json!({"status": "sent"}), ""),
    ])
    .await;
    assert_eq!(c.emails().get("e/1 2").await.unwrap().status, "sent");
    assert_eq!(
        calls.lock().unwrap()[1].line,
        "GET /api/v1/mail/sends/e%2F1%202 HTTP/1.1"
    );

    let (c, _) = client(vec![
        (500, json!(""), now),
        (500, json!(""), now),
        (500, json!(""), now),
    ])
    .await;
    assert_eq!(c.emails().get("e1").await.unwrap_err().status(), Some(500));
}

#[tokio::test]
async fn sends_a_batch() {
    let reply = json!({"success": false, "accepted": 1, "rejected": 1, "results": [
        {"index": 0, "success": true, "id": "e1", "message_id": null, "status": "queued"},
        {"index": 1, "success": false, "status_code": 422, "error": "Bad.", "errors": {"from": ["Bad."]}},
    ]});
    let (c, calls) = client(vec![
        (409, json!(""), "Retry-After: 0\r\n"),
        (202, reply, ""),
    ])
    .await;
    let emails = [msg(), SendEmail::new("bad", ["c@d.com"])];
    let batch = c.emails().send_batch_with_key(&emails, "b1").await.unwrap();
    assert_eq!(
        (batch.success, batch.accepted, batch.rejected),
        (false, 1, 1)
    );
    assert_eq!(batch.results[0].id.as_deref(), Some("e1"));
    assert_eq!(batch.results[1].index, 1);
    assert_eq!(batch.results[1].status_code, Some(422));
    assert_eq!(batch.results[1].errors["from"], ["Bad."]);

    let calls = calls.lock().unwrap();
    assert_eq!(calls[1].line, "POST /api/v1/mail/send/batch HTTP/1.1");
    assert!(calls[1].headers.contains("idempotency-key: b1"));
    assert_eq!(calls[1].body, json!({"emails": emails}));
}

#[tokio::test]
async fn explains_a_refused_batch_and_never_retries_a_plain_one() {
    let refused = json!({"success": false, "accepted": 0, "rejected": 1, "results": [
        {"index": 0, "success": false, "status_code": 402, "error": "Plan limit reached."},
    ]});
    let (c, _) = client(vec![(402, refused, "")]).await;
    match c.emails().send_batch(&[msg()]).await.unwrap_err() {
        Error::Api {
            status,
            message,
            results,
            ..
        } => {
            assert_eq!((status, message.as_str()), (402, "Plan limit reached."));
            assert_eq!(results[0].status_code, Some(402));
        }
        other => panic!("{other:?}"),
    }

    let (c, calls) = client(vec![(503, json!(""), "")]).await;
    let blank = c.emails().send_batch_with_key(&[msg()], " ").await;
    assert!(blank.is_err());
    let calls = calls.lock().unwrap();
    assert_eq!(calls.len(), 1);
    assert!(!calls[0].headers.contains("idempotency-key"));
}

#[tokio::test]
async fn times_out() {
    let (url, _) = server(vec![(1, String::new(), "")]).await;
    let c = Client::builder("k")
        .base_url(url)
        .timeout(Duration::from_millis(50));
    let err = c.build().unwrap().emails().send(&msg()).await.unwrap_err();
    assert!(matches!(err, Error::Timeout(_)), "{err:?}");
}

#[tokio::test]
async fn manages_newsletters() {
    let (c, calls) = client(vec![
        (
            201,
            json!({"audience": {"id": "a1", "description": null, "confirmation_rate": 0}}),
            "",
        ),
        (
            201,
            json!({"subscriber": {"id": "s1", "status": "pending", "fields": []}}),
            "",
        ),
        (
            201,
            json!({"subscriber": {"id": "s2", "fields": {"plan": "pro"}}}),
            "",
        ),
        (
            201,
            json!({"campaign": {"id": "c1", "audience_id": null}}),
            "",
        ),
    ])
    .await;
    let audience = CreateAudience::new("News").double_opt_in(false);
    assert_eq!(c.audiences().create(&audience).await.unwrap().id, "a1");
    let jane = AddSubscriber::new("j@x.com")
        .field("plan", "pro")
        .tags(["beta"]);
    let first = c.audiences().add_subscriber("a1", &jane).await.unwrap();
    assert_eq!(first.status, "pending");
    assert!(first.fields.is_empty());
    let second = c.audiences().add_subscriber("a1", &jane).await.unwrap();
    assert_eq!(second.fields["plan"], "pro");
    let campaign = CreateCampaign::new("Launch");
    assert_eq!(c.campaigns().create(&campaign).await.unwrap().id, "c1");

    let calls = calls.lock().unwrap();
    assert_eq!(
        calls[0].body,
        json!({"name": "News", "double_opt_in": false})
    );
    assert_eq!(
        calls[1].line,
        "POST /api/v1/mail/audiences/a1/subscribers HTTP/1.1"
    );
    let expected = json!({"email": "j@x.com", "fields": {"plan": "pro"}, "tags": ["beta"]});
    assert_eq!(calls[1].body, expected);
}

#[tokio::test]
async fn reads_the_sandbox() {
    let (c, calls) = client(vec![
        (200, json!({"inbox": {"id": "i1", "smtp_port": 587}, "stats": {"messages_last_24h": 4}}), ""),
        (202, json!({"id": "m1", "status": "captured"}), ""),
        (200, json!({"data": [{"id": "m1", "spam_score": 0}], "meta": {"per_page": 30, "next_cursor": null}}), ""),
        (200, json!({"message": {"id": "m1", "html_body": "<p>é</p>", "analysis": null}}), ""),
        (200, json!({"raw": "From: a@b.com\r\n\r\nhello"}), ""),
        (200, json!({"success": true, "count": 2}), ""),
        (200, json!({"success": true, "count": 3}), ""),
    ])
    .await;
    let sandbox = c.sandbox();
    assert_eq!(
        sandbox.get().await.unwrap().inbox.unwrap().smtp_port,
        Some(587)
    );
    assert_eq!(sandbox.send(&msg()).await.unwrap().status, "captured");
    let filters = ListSandboxMessages {
        search: Some("hi you".into()),
        unread: true,
        ..Default::default()
    };
    let messages = sandbox.messages();
    assert_eq!(messages.list(&filters).await.unwrap().data[0].id, "m1");
    assert_eq!(
        messages.get("m1").await.unwrap().html_body.unwrap(),
        "<p>é</p>"
    );
    assert_eq!(
        messages.raw("m1").await.unwrap(),
        "From: a@b.com\r\n\r\nhello"
    );
    assert_eq!(messages.mark_all_read().await.unwrap(), 2);
    assert_eq!(messages.clear().await.unwrap(), 3);

    let calls = calls.lock().unwrap();
    assert_eq!(
        calls[2].line,
        "GET /api/v1/sandbox/messages?search=hi+you&unread=true HTTP/1.1"
    );
    assert_eq!(calls[6].line, "DELETE /api/v1/sandbox/messages HTTP/1.1");
}

#[test]
fn guards_the_api_key() {
    assert!(matches!(Client::new(""), Err(Error::MissingApiKey)));
    let client = Client::new("mailvoidr_live_secret").unwrap();
    assert!(!format!("{client:?}").contains("secret"));
}

#[tokio::test]
async fn sends_attachments() {
    let reply = json!({"success": true, "id": "e1", "message_id": null, "status": "queued"});
    let (client, calls) = client(vec![(202, reply.clone(), ""), (202, reply, "")]).await;
    let email = SendEmail::new("a@b.com", ["c@d.com"])
        .subject("s")
        .text("t");
    let with_files = email
        .clone()
        .attachment(Attachment::new("a.pdf", [0u8, 255]))
        .attachment(
            Attachment::new("b.png", "hi")
                .content_type("image/png")
                .content_id("logo"),
        );

    client.emails().send(&with_files).await.unwrap();
    client.emails().send(&email).await.unwrap();

    let calls = calls.lock().unwrap();
    assert_eq!(
        calls[0].body["attachments"],
        json!([
            {"filename": "a.pdf", "content": "AP8="},
            {"filename": "b.png", "content": "aGk=", "content_type": "image/png", "content_id": "logo"},
        ])
    );
    assert_eq!(calls[1].body.get("attachments"), None);
}

#[tokio::test]
async fn sends_custom_headers() {
    let reply = json!({"success": true, "id": "e1", "message_id": null, "status": "queued"});
    let (client, calls) = client(vec![(202, reply.clone(), ""), (202, reply, "")]).await;
    let email = SendEmail::new("a@b.com", ["c@d.com"])
        .subject("s")
        .text("t");

    let with_header = email.clone().header("References", "<1@b.com>");
    client.emails().send(&with_header).await.unwrap();
    client.emails().send(&email).await.unwrap();

    let calls = calls.lock().unwrap();
    assert_eq!(calls[0].body["headers"], json!({"References": "<1@b.com>"}));
    assert_eq!(calls[1].body.get("headers"), None);
}
