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
    .timeout(Duration::from_secs(10)) // per attempt, default 30s
    .max_retries(3)                   // for network errors, 429 and 5xx, default 2
    .base_url("https://api.mailvoidr.com/api/v1")
    .build()?;
```

Only reads and sends with an idempotency key are retried, so an email is never sent twice by accident.
