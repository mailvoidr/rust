# Mailvoidr for Rust

The official Mailvoidr SDK for Rust. It is async and runs on Tokio.

```bash
cargo add mailvoidr
```

## Send an email

```rust
use mailvoidr::{Client, SendEmail};

let mailvoidr = Client::new("mailvoidr_live_...")?; // or Client::from_env() to read MAILVOIDR_API_KEY

let email = SendEmail::new("Acme <hello@yourdomain.com>", ["jane@example.com"])
    .subject("Welcome to Acme")
    .html("<p>Thanks for signing up!</p>");

let sent = mailvoidr.emails().send(&email).await?;
println!("{} {}", sent.id, sent.status); // "queued"
```

The `from` domain must be verified in your workspace. To send a saved template, use `.template_id("...")` and `.variable("name", "Jane")` instead of `.html()` and `.text()`.

### Attachments

```rust
use mailvoidr::Attachment;

let email = SendEmail::new("hello@yourdomain.com", ["jane@example.com"])
    .subject("Your invoice")
    .html("<p>Your invoice is attached.</p>")
    .attachment(Attachment::new("invoice.pdf", std::fs::read("invoice.pdf")?));
mailvoidr.emails().send(&email).await?;
```

Files can be up to 10 MB in total per email, or per batch. To show a picture inside the HTML, give it a `content_id` and use it as the image source: `<img src="cid:logo">`.

### Headers

Add headers of your own, such as `List-Unsubscribe`, or `References` and `In-Reply-To` to keep a reply in its thread:

```rust
let email = SendEmail::new("hello@yourdomain.com", ["jane@example.com"])
    .subject("Our news")
    .html("<p>Hello</p>")
    .header("List-Unsubscribe", "<https://yourdomain.com/unsubscribe/42>");
mailvoidr.emails().send(&email).await?;
```

Up to 50 per email. Headers Mailvoidr sets itself, such as `From`, `Subject` and `Message-ID`, are refused.

### Check delivery

```rust
let status = mailvoidr.emails().get(id).await?;
println!("{} {:?}", status.status, status.recipients);
```

### Avoid double sends

With an idempotency key, a retry returns the first result and doesn't send again:

```rust
mailvoidr.emails().send_with_key(&email, "welcome-42").await?;
```

### Send many emails at once

`send_batch` sends up to 100 separate emails in one request. Each email is checked on its own, so one bad email doesn't stop the rest:

```rust
let emails = [
    SendEmail::new("hello@yourdomain.com", ["jane@example.com"]).subject("Hi Jane").text("Hello"),
    SendEmail::new("hello@yourdomain.com", ["sam@example.com"]).subject("Hi Sam").text("Hello"),
];
let batch = mailvoidr.emails().send_batch(&emails).await?;

for result in &batch.results {
    if result.success {
        println!("{} {:?}", result.index, result.id);
    } else {
        println!("{} {:?}", result.index, result.error);
    }
}
```

Results come back in the order you sent the emails. If no email was accepted, you get an `Err` with the results in `Error::Api { results, .. }`.

A timeout or a lost connection also returns an `Err`, and then some emails may already be on their way. Use `send_batch_with_key(&emails, "welcome-batch-1")`, and send the same batch again with the same key: emails that went out are not sent twice.

## Test in the sandbox

Use a test key (`mailvoidr_test_...`). Every email is caught in your sandbox and never reaches a real inbox:

```rust
let messages = mailvoidr.sandbox().messages();
let page = messages.list(&Default::default()).await?;

if let Some(first) = page.data.first() {
    let message = messages.get(&first.id).await?; // message.html_body, message.analysis
    let source = messages.raw(&first.id).await?;
}
```

`mark_all_read()` marks every message as read and `clear()` deletes them all.

## Audiences and campaigns

These need a live key with the right scopes.

```rust
use mailvoidr::{AddSubscriber, CreateAudience, CreateCampaign};

let audience = mailvoidr.audiences().create(&CreateAudience::new("Newsletter")).await?;

let jane = AddSubscriber::new("jane@example.com").first_name("Jane").tags(["beta"]);
mailvoidr.audiences().add_subscriber(&audience.id, &jane).await?;

// Saved as a draft. You send it from the Mailvoidr dashboard.
let campaign = CreateCampaign::new("March update")
    .audience_id(&audience.id)
    .from("news@yourdomain.com")
    .subject("What we shipped in March")
    .html("<p>...</p>");
mailvoidr.campaigns().create(&campaign).await?;
```

## Errors

```rust
use mailvoidr::Error;

match mailvoidr.emails().send(&email).await {
    Ok(sent) => println!("{}", sent.id),
    // status: 401, 402 (plan limit), 403, 422, 429 ...
    // message: a plain explanation from the API
    // errors: {"from": ["The from field must be a valid email address."]}
    Err(Error::Api { status, message, errors, .. }) => eprintln!("{status} {message} {errors:?}"),
    Err(other) => eprintln!("{other}"), // timeout, no connection ...
}
```

## Options

```rust
use std::time::Duration;

let mailvoidr = mailvoidr::Client::builder("mailvoidr_live_...")
    .timeout(Duration::from_secs(10)) // per attempt, default 30s (120s for send_batch)
    .max_retries(3)                   // for network errors, 429 and 5xx, default 2
    .base_url("https://api.mailvoidr.com/api/v1")
    .build()?;
```

Only reads and sends with an idempotency key are retried, so an email is never sent twice by accident.
