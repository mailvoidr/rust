use std::fmt;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::{header, Method, Url};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::types::*;
use crate::{Error, Result};

const DEFAULT_BASE_URL: &str = "https://api.mailvoidr.com/api/v1";
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
/// A full batch takes longer than a single request.
const DEFAULT_BATCH_TIMEOUT: Duration = Duration::from_secs(120);
const BATCH_PATH: &[&str] = &["mail", "send", "batch"];

/// Talks to the Mailvoidr API. Cloning is cheap and shares connections.
#[derive(Clone)]
pub struct Client {
    inner: Arc<Inner>,
}

struct Inner {
    http: reqwest::Client,
    api_key: String,
    base_url: String,
    timeout: Duration,
    batch_timeout: Duration,
    max_retries: u32,
}

/// Changes client settings. Start with [`Client::builder`].
pub struct ClientBuilder {
    api_key: String,
    base_url: String,
    timeout: Option<Duration>,
    max_retries: u32,
}

impl ClientBuilder {
    /// Points the client at another API address.
    pub fn base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }

    /// Time allowed for each attempt. Default 30 seconds, or 120 for [`Emails::send_batch`].
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = Some(timeout);
        self
    }

    /// Retries after a network error, 429 or 5xx. Default 2. Only reads and sends with
    /// an idempotency key are retried, so an email is never sent twice.
    pub fn max_retries(mut self, max_retries: u32) -> Self {
        self.max_retries = max_retries;
        self
    }

    /// Creates the client.
    pub fn build(self) -> Result<Client> {
        if self.api_key.is_empty() {
            return Err(Error::MissingApiKey);
        }
        let http = reqwest::Client::builder()
            .user_agent(concat!("mailvoidr-rust/", env!("CARGO_PKG_VERSION")))
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .build()
            .map_err(Error::Network)?;
        Ok(Client {
            inner: Arc::new(Inner {
                http,
                api_key: self.api_key,
                base_url: self.base_url.trim_end_matches('/').to_owned(),
                timeout: self.timeout.unwrap_or(DEFAULT_TIMEOUT),
                batch_timeout: self.timeout.unwrap_or(DEFAULT_BATCH_TIMEOUT),
                max_retries: self.max_retries,
            }),
        })
    }
}

/// Never prints the API key.
impl fmt::Debug for Client {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Client")
            .field("base_url", &self.inner.base_url)
            .finish_non_exhaustive()
    }
}

struct Call<'a> {
    method: Method,
    path: &'a [&'a str],
    query: Vec<(&'static str, String)>,
    body: Option<Vec<u8>>,
    idempotency_key: Option<&'a str>,
}

impl<'a> Call<'a> {
    fn new(method: Method, path: &'a [&'a str]) -> Self {
        Call {
            method,
            path,
            query: Vec::new(),
            body: None,
            idempotency_key: None,
        }
    }

    fn json(mut self, body: &impl Serialize) -> Result<Self> {
        self.body = Some(serde_json::to_vec(body)?);
        Ok(self)
    }
}

impl Client {
    /// Creates a client with the default settings.
    pub fn new(api_key: impl Into<String>) -> Result<Self> {
        Self::builder(api_key).build()
    }

    /// Creates a client with the key in the `MAILVOIDR_API_KEY` environment variable.
    pub fn from_env() -> Result<Self> {
        Self::new(std::env::var("MAILVOIDR_API_KEY").unwrap_or_default())
    }

    /// Starts a client with your own settings.
    pub fn builder(api_key: impl Into<String>) -> ClientBuilder {
        ClientBuilder {
            api_key: api_key.into(),
            base_url: DEFAULT_BASE_URL.to_owned(),
            timeout: None,
            max_retries: 2,
        }
    }

    /// Send email and check delivery.
    pub fn emails(&self) -> Emails<'_> {
        Emails(self)
    }

    /// Newsletter audiences. Needs a live key with the audiences scope.
    pub fn audiences(&self) -> Audiences<'_> {
        Audiences(self)
    }

    /// Newsletter campaigns. Needs a live key with the campaigns scope.
    pub fn campaigns(&self) -> Campaigns<'_> {
        Campaigns(self)
    }

    /// Email caught by a test key (`mailvoidr_test_...`).
    pub fn sandbox(&self) -> Sandbox<'_> {
        Sandbox(self)
    }

    async fn call<T: DeserializeOwned>(&self, call: Call<'_>) -> Result<T> {
        let inner = &*self.inner;
        let timeout = if call.path == BATCH_PATH {
            inner.batch_timeout
        } else {
            inner.timeout
        };
        let mut path = String::new();
        for segment in call.path {
            path.push('/');
            path.push_str(&escape(segment));
        }

        // Url validates the address, so a bad base_url surfaces as a network error below.
        let mut request = inner
            .http
            .request(call.method.clone(), format!("{}{path}", inner.base_url))
            .timeout(timeout)
            .bearer_auth(&inner.api_key)
            .header(header::ACCEPT, "application/json");
        if let Some(key) = call.idempotency_key {
            request = request.header("Idempotency-Key", key);
        }
        if let Some(body) = call.body {
            request = request
                .header(header::CONTENT_TYPE, "application/json")
                .body(body);
        }
        let mut request = request.build().map_err(Error::Network)?;
        if !call.query.is_empty() {
            let url: &mut Url = request.url_mut();
            url.query_pairs_mut().extend_pairs(&call.query);
        }

        let retries = if call.method == Method::GET || call.idempotency_key.is_some() {
            inner.max_retries
        } else {
            0
        };

        let mut attempt = 0;
        loop {
            attempt += 1;
            let copy = request.try_clone().expect("the body is held in memory");
            let result = self.attempt(copy, timeout).await;

            let retry_after = match &result {
                // 409: an earlier attempt with the same idempotency key is still running.
                Ok((status, retry_after, _)) if matches!(status, 409 | 429 | 500..) => *retry_after,
                Err(_) => None,
                Ok((status, _, body)) => return finish(*status, body),
            };
            if attempt > retries {
                return result.and_then(|(status, _, body)| finish(status, &body));
            }
            let wait = retry_after
                .map(|seconds| Duration::from_secs(seconds.min(30)))
                .unwrap_or_else(|| backoff(attempt));
            tokio::time::sleep(wait).await;
        }
    }

    async fn attempt(
        &self,
        request: reqwest::Request,
        timeout: Duration,
    ) -> Result<(u16, Option<u64>, Vec<u8>)> {
        let failed = |e: reqwest::Error| {
            if e.is_timeout() {
                Error::Timeout(timeout)
            } else {
                Error::Network(e)
            }
        };
        let response = self.inner.http.execute(request).await.map_err(failed)?;
        let status = response.status().as_u16();
        let retry_after = response
            .headers()
            .get(header::RETRY_AFTER)
            .and_then(|value| value.to_str().ok()?.trim().parse().ok());
        let body = response.bytes().await.map_err(failed)?;
        Ok((status, retry_after, body.to_vec()))
    }
}

fn finish<T: DeserializeOwned>(status: u16, body: &[u8]) -> Result<T> {
    if (200..300).contains(&status) {
        Ok(serde_json::from_slice(body)?)
    } else {
        Err(Error::from_response(status, body))
    }
}

/// 0.5s, 1s, 2s ... up to 8s, plus up to 250ms so clients don't retry in step.
fn backoff(attempt: u32) -> Duration {
    let base = 500u64 << (attempt - 1).min(4);
    let jitter = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |now| u64::from(now.subsec_nanos()) % 250);
    Duration::from_millis(base + jitter)
}

/// The API ignores a blank key, so retrying with one could send twice.
fn usable_key(key: &str) -> Option<&str> {
    Some(key).filter(|key| !key.trim().is_empty())
}

fn escape(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    for byte in segment.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(char::from(byte));
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Sends email and checks delivery. From [`Client::emails`].
#[derive(Clone, Copy)]
pub struct Emails<'a>(&'a Client);

impl Emails<'_> {
    /// Sends an email. With a test key it is caught in your sandbox and never
    /// delivered; with a live key it goes to real inboxes.
    pub async fn send(&self, email: &SendEmail) -> Result<SendEmailResponse> {
        let call = Call::new(Method::POST, &["mail", "send"]).json(email)?;
        self.0.call(call).await
    }

    /// Like [`send`](Self::send), but safe to repeat: the same key returns the first
    /// result for 24 hours and doesn't send again.
    pub async fn send_with_key(
        &self,
        email: &SendEmail,
        idempotency_key: &str,
    ) -> Result<SendEmailResponse> {
        let mut call = Call::new(Method::POST, &["mail", "send"]).json(email)?;
        call.idempotency_key = usable_key(idempotency_key);
        self.0.call(call).await
    }

    /// Sends up to 100 separate emails in one request. Each one is checked on its own, so
    /// some can be accepted while others are refused: `Ok` doesn't mean that every email
    /// was accepted, so look at [`results`](SendBatchResponse::results). If no email was
    /// accepted, it fails with the reasons in [`Error::Api`]'s `results`. After a timeout or
    /// lost connection some may have gone out, so prefer
    /// [`send_batch_with_key`](Self::send_batch_with_key).
    pub async fn send_batch(&self, emails: &[SendEmail]) -> Result<SendBatchResponse> {
        self.send_batch_with_key(emails, "").await
    }

    /// Like [`send_batch`](Self::send_batch), but safe to repeat: for 24 hours, the same key
    /// doesn't send the emails that already went out again.
    pub async fn send_batch_with_key(
        &self,
        emails: &[SendEmail],
        idempotency_key: &str,
    ) -> Result<SendBatchResponse> {
        #[derive(Serialize)]
        struct Batch<'a> {
            emails: &'a [SendEmail],
        }
        let mut call = Call::new(Method::POST, BATCH_PATH).json(&Batch { emails })?;
        call.idempotency_key = usable_key(idempotency_key);
        self.0.call(call).await
    }

    /// Delivery status of a live send. Needs a live key.
    pub async fn get(&self, id: &str) -> Result<Email> {
        self.0
            .call(Call::new(Method::GET, &["mail", "sends", id]))
            .await
    }
}

/// Manages newsletter audiences. From [`Client::audiences`].
#[derive(Clone, Copy)]
pub struct Audiences<'a>(&'a Client);

impl Audiences<'_> {
    /// Creates an audience.
    pub async fn create(&self, audience: &CreateAudience) -> Result<Audience> {
        #[derive(Deserialize)]
        struct Wrapper {
            audience: Audience,
        }
        let call = Call::new(Method::POST, &["mail", "audiences"]).json(audience)?;
        Ok(self.0.call::<Wrapper>(call).await?.audience)
    }

    /// Adds someone to an audience. With double opt-in they get a confirmation
    /// email and stay `"pending"` until they confirm.
    pub async fn add_subscriber(
        &self,
        audience_id: &str,
        subscriber: &AddSubscriber,
    ) -> Result<Subscriber> {
        #[derive(Deserialize)]
        struct Wrapper {
            subscriber: Subscriber,
        }
        let path = ["mail", "audiences", audience_id, "subscribers"];
        let call = Call::new(Method::POST, &path).json(subscriber)?;
        Ok(self.0.call::<Wrapper>(call).await?.subscriber)
    }
}

/// Creates campaigns. From [`Client::campaigns`].
#[derive(Clone, Copy)]
pub struct Campaigns<'a>(&'a Client);

impl Campaigns<'_> {
    /// Saves a draft campaign. You send it from the Mailvoidr dashboard.
    pub async fn create(&self, campaign: &CreateCampaign) -> Result<Campaign> {
        #[derive(Deserialize)]
        struct Wrapper {
            campaign: Campaign,
        }
        let call = Call::new(Method::POST, &["mail", "campaigns"]).json(campaign)?;
        Ok(self.0.call::<Wrapper>(call).await?.campaign)
    }
}

/// Reads the email caught by a test key. From [`Client::sandbox`].
#[derive(Clone, Copy)]
pub struct Sandbox<'a>(&'a Client);

impl<'a> Sandbox<'a> {
    /// Your sandbox inbox and its SMTP credentials.
    pub async fn get(&self) -> Result<SandboxOverview> {
        self.0.call(Call::new(Method::GET, &["sandbox"])).await
    }

    /// Puts a test email in the sandbox. It is caught, never delivered.
    pub async fn send(&self, email: &SendEmail) -> Result<SendEmailResponse> {
        let call = Call::new(Method::POST, &["sandbox", "send"]).json(email)?;
        self.0.call(call).await
    }

    /// The caught messages.
    pub fn messages(&self) -> SandboxMessages<'a> {
        SandboxMessages(self.0)
    }
}

/// Reads and clears caught messages. From [`Sandbox::messages`].
#[derive(Clone, Copy)]
pub struct SandboxMessages<'a>(&'a Client);

#[derive(Deserialize)]
struct Count {
    count: u64,
}

impl SandboxMessages<'_> {
    /// One page of messages, newest first.
    pub async fn list(&self, filters: &ListSandboxMessages) -> Result<SandboxMessageList> {
        let mut call = Call::new(Method::GET, &["sandbox", "messages"]);
        if let Some(search) = &filters.search {
            call.query.push(("search", search.clone()));
        }
        if filters.unread {
            call.query.push(("unread", "true".into()));
        }
        if filters.read {
            call.query.push(("read", "true".into()));
        }
        if let Some(cursor) = &filters.cursor {
            call.query.push(("cursor", cursor.clone()));
        }
        self.0.call(call).await
    }

    /// One message with its content and spam check. Marks it as read.
    pub async fn get(&self, id: &str) -> Result<SandboxMessage> {
        #[derive(Deserialize)]
        struct Wrapper {
            message: SandboxMessage,
        }
        let path = ["sandbox", "messages", id];
        let call = Call::new(Method::GET, &path);
        Ok(self.0.call::<Wrapper>(call).await?.message)
    }

    /// The full MIME source of a message.
    pub async fn raw(&self, id: &str) -> Result<String> {
        #[derive(Deserialize)]
        struct Wrapper {
            raw: String,
        }
        let path = ["sandbox", "messages", id, "raw"];
        let call = Call::new(Method::GET, &path);
        Ok(self.0.call::<Wrapper>(call).await?.raw)
    }

    /// Marks every message as read. Returns how many changed.
    pub async fn mark_all_read(&self) -> Result<u64> {
        let call = Call::new(Method::POST, &["sandbox", "messages", "mark-all-read"]);
        Ok(self.0.call::<Count>(call).await?.count)
    }

    /// Deletes every message in the sandbox. Returns how many were deleted.
    pub async fn clear(&self) -> Result<u64> {
        let call = Call::new(Method::DELETE, &["sandbox", "messages"]);
        Ok(self.0.call::<Count>(call).await?.count)
    }
}
