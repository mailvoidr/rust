use std::collections::BTreeMap;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

/// The API returns `[]` instead of `{}` when there are no fields.
fn map_or_empty_list<'de, D: Deserializer<'de>>(d: D) -> Result<Map<String, Value>, D::Error> {
    Ok(match Value::deserialize(d)? {
        Value::Object(map) => map,
        _ => Map::new(),
    })
}

/// A file on an email.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[non_exhaustive]
pub struct Attachment {
    /// Name the recipient sees, e.g. `"invoice.pdf"`.
    pub filename: String,
    /// The file, as base64.
    pub content: String,
    /// Worked out from the filename when not set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_type: Option<String>,
    /// Shows the file inside the HTML instead, as `<img src="cid:your-id">`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_id: Option<String>,
}

impl Attachment {
    /// A file from its bytes, for example from `std::fs::read("invoice.pdf")?`.
    pub fn new(filename: impl Into<String>, bytes: impl AsRef<[u8]>) -> Self {
        Self {
            filename: filename.into(),
            content: STANDARD.encode(bytes),
            ..Self::default()
        }
    }

    /// Worked out from the filename when not set.
    pub fn content_type(mut self, content_type: impl Into<String>) -> Self {
        self.content_type = Some(content_type.into());
        self
    }

    /// Shows the file inside the HTML instead, as `<img src="cid:your-id">`.
    pub fn content_id(mut self, content_id: impl Into<String>) -> Self {
        self.content_id = Some(content_id.into());
        self
    }
}

/// An email to send. Set `html`, `text` or both, or use `template_id` instead.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[non_exhaustive]
pub struct SendEmail {
    /// Sender address, with or without a name.
    pub from: String,
    /// Sender name. Wins over a name written inside `from`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from_name: Option<String>,
    /// Recipients. Up to 50 together with `cc` and `bcc`.
    pub to: Vec<String>,
    /// Copied recipients.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cc: Vec<String>,
    /// Hidden recipients.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bcc: Vec<String>,
    /// Where replies go.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<String>,
    /// Subject line. Required unless you send a template.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    /// HTML content.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub html: Option<String>,
    /// Plain text content.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Sends a saved template.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub template_id: Option<String>,
    /// Pins a template version. Defaults to the current one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub template_version_id: Option<String>,
    /// Values for the template's placeholders.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variables: Option<Map<String, Value>>,
    /// Open tracking. Off by default.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track_opens: Option<bool>,
    /// Click tracking. Off by default.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track_clicks: Option<bool>,
    /// Extra headers, e.g. `List-Unsubscribe`. Up to 50.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
    /// Files, up to 10 MB in total.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<Attachment>,
}

impl SendEmail {
    /// Starts an email. `from` is `"hello@yourdomain.com"` or `"Acme <hello@yourdomain.com>"`.
    pub fn new<T: Into<String>>(from: impl Into<String>, to: impl IntoIterator<Item = T>) -> Self {
        Self {
            from: from.into(),
            to: to.into_iter().map(Into::into).collect(),
            ..Self::default()
        }
    }

    /// Sender name. Wins over a name written inside `from`.
    pub fn from_name(mut self, from_name: impl Into<String>) -> Self {
        self.from_name = Some(from_name.into());
        self
    }

    /// Copied recipients.
    pub fn cc<T: Into<String>>(mut self, cc: impl IntoIterator<Item = T>) -> Self {
        self.cc = cc.into_iter().map(Into::into).collect();
        self
    }

    /// Hidden recipients.
    pub fn bcc<T: Into<String>>(mut self, bcc: impl IntoIterator<Item = T>) -> Self {
        self.bcc = bcc.into_iter().map(Into::into).collect();
        self
    }

    /// Where replies go.
    pub fn reply_to(mut self, reply_to: impl Into<String>) -> Self {
        self.reply_to = Some(reply_to.into());
        self
    }

    /// Subject line. Required unless you send a template.
    pub fn subject(mut self, subject: impl Into<String>) -> Self {
        self.subject = Some(subject.into());
        self
    }

    /// HTML content.
    pub fn html(mut self, html: impl Into<String>) -> Self {
        self.html = Some(html.into());
        self
    }

    /// Plain text content.
    pub fn text(mut self, text: impl Into<String>) -> Self {
        self.text = Some(text.into());
        self
    }

    /// Sends a saved template.
    pub fn template_id(mut self, template_id: impl Into<String>) -> Self {
        self.template_id = Some(template_id.into());
        self
    }

    /// Pins a template version. Defaults to the current one.
    pub fn template_version_id(mut self, template_version_id: impl Into<String>) -> Self {
        self.template_version_id = Some(template_version_id.into());
        self
    }

    /// Adds one entry to `variables`.
    pub fn variable(mut self, name: impl Into<String>, value: impl Into<Value>) -> Self {
        self.variables
            .get_or_insert_with(Map::new)
            .insert(name.into(), value.into());
        self
    }

    /// Open tracking. Off by default.
    pub fn track_opens(mut self, track_opens: bool) -> Self {
        self.track_opens = Some(track_opens);
        self
    }

    /// Click tracking. Off by default.
    pub fn track_clicks(mut self, track_clicks: bool) -> Self {
        self.track_clicks = Some(track_clicks);
        self
    }

    /// Adds a header, e.g. `List-Unsubscribe`. Up to 50.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.insert(name.into(), value.into());
        self
    }

    /// Adds a file. Up to 10 MB in total.
    pub fn attachment(mut self, attachment: Attachment) -> Self {
        self.attachments.push(attachment);
        self
    }
}

/// Your plan's email use.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct EmailUsage {
    /// Emails used this month.
    pub used: u64,
    /// Monthly limit. `None` means unlimited.
    pub limit: Option<u64>,
    /// Emails left. `None` means unlimited.
    pub remaining: Option<u64>,
}

/// The result of a send.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct SendEmailResponse {
    /// Send id.
    pub id: String,
    /// Message-ID header.
    pub message_id: Option<String>,
    /// `"captured"` with a test key, otherwise the live status, e.g. `"queued"`.
    pub status: String,
    /// Live keys only.
    pub email_usage: Option<EmailUsage>,
}

/// The result of one email in a batch.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct BatchEmailResult {
    /// Position of the email in the list you sent, from 0.
    pub index: usize,
    /// Whether it was accepted.
    pub success: bool,
    /// Send id, if it was accepted.
    pub id: Option<String>,
    /// Message-ID header, if it was accepted.
    pub message_id: Option<String>,
    /// `"captured"` with a test key, otherwise the live status, e.g. `"queued"`.
    pub status: Option<String>,
    /// If it was refused, the status it would have had if sent alone, e.g. 402 or 422.
    pub status_code: Option<u16>,
    /// Why it was refused.
    pub error: Option<String>,
    /// Validation messages per field.
    pub errors: BTreeMap<String, Vec<String>>,
}

/// The result of a batch.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct SendBatchResponse {
    /// True only when every email was accepted.
    pub success: bool,
    /// How many emails were accepted.
    pub accepted: u32,
    /// How many emails were refused.
    pub rejected: u32,
    /// One result per email, in the order you sent them.
    pub results: Vec<BatchEmailResult>,
    /// Live keys only.
    pub email_usage: Option<EmailUsage>,
}

/// Delivery state of one recipient.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct EmailRecipient {
    /// Email address.
    pub address: String,
    /// `"to"`, `"cc"` or `"bcc"`.
    #[serde(rename = "type")]
    pub kind: String,
    /// Delivery status.
    pub status: String,
    /// Delivery attempts so far.
    pub attempts: u32,
    /// Last SMTP code.
    pub smtp_code: Option<u16>,
    /// Last server response.
    pub response: Option<String>,
    /// When it was delivered.
    pub delivered_at: Option<String>,
    /// When it failed.
    pub failed_at: Option<String>,
    /// When it bounced.
    pub bounced_at: Option<String>,
}

/// A live send and its delivery state.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Email {
    /// Send id.
    pub id: String,
    /// Message-ID header.
    pub message_id: Option<String>,
    /// Overall status.
    pub status: String,
    /// Sender address.
    pub from: String,
    /// Recipient addresses.
    pub to: Vec<String>,
    /// Subject line.
    pub subject: Option<String>,
    /// Why it failed, if it did.
    pub error: Option<String>,
    /// When it was queued.
    pub queued_at: Option<String>,
    /// When it was sent.
    pub sent_at: Option<String>,
    /// When it bounced.
    pub bounced_at: Option<String>,
    /// State per recipient.
    pub recipients: Vec<EmailRecipient>,
}

/// A new audience.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[non_exhaustive]
pub struct CreateAudience {
    /// Audience name.
    pub name: String,
    /// Description.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Ask people to confirm by email. On by default.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub double_opt_in: Option<bool>,
    /// Default sender name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from_name: Option<String>,
    /// Default sender address.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from_email: Option<String>,
}

impl CreateAudience {
    /// Starts an audience with this name.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    /// Description.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Ask people to confirm by email. On by default.
    pub fn double_opt_in(mut self, double_opt_in: bool) -> Self {
        self.double_opt_in = Some(double_opt_in);
        self
    }

    /// Default sender name.
    pub fn from_name(mut self, from_name: impl Into<String>) -> Self {
        self.from_name = Some(from_name.into());
        self
    }

    /// Default sender address.
    pub fn from_email(mut self, from_email: impl Into<String>) -> Self {
        self.from_email = Some(from_email.into());
        self
    }
}

/// A list of subscribers.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Audience {
    /// Audience id.
    pub id: String,
    /// Workspace id.
    pub workspace_id: String,
    /// Audience name.
    pub name: String,
    /// Description.
    pub description: Option<String>,
    /// Public signup slug.
    pub public_slug: Option<String>,
    /// Whether people confirm by email.
    pub double_opt_in: bool,
    /// Default sender name.
    pub from_name: Option<String>,
    /// Default sender address.
    pub from_email: Option<String>,
    /// People who are pending.
    pub pending_count: u64,
    /// People who are subscribed.
    pub subscribed_count: u64,
    /// People who are unsubscribed.
    pub unsubscribed_count: u64,
    /// People whose email bounced.
    pub bounced_count: u64,
    /// People who marked an email as spam.
    pub complained_count: u64,
    /// Share of signups that confirmed.
    pub confirmation_rate: Option<f64>,
    /// When it was created.
    pub created_at: Option<String>,
    /// When it last changed.
    pub updated_at: Option<String>,
}

/// A person to add to an audience.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[non_exhaustive]
pub struct AddSubscriber {
    /// Email address.
    pub email: String,
    /// First name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_name: Option<String>,
    /// Last name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_name: Option<String>,
    /// Your own custom fields.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fields: Option<Map<String, Value>>,
    /// Tags.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// Skips the confirmation email. Only set it when you already have the person's consent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub consent_attested: Option<bool>,
    /// What the person agreed to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub consent_text: Option<String>,
}

impl AddSubscriber {
    /// Starts a subscriber with this address.
    pub fn new(email: impl Into<String>) -> Self {
        Self {
            email: email.into(),
            ..Self::default()
        }
    }

    /// First name.
    pub fn first_name(mut self, first_name: impl Into<String>) -> Self {
        self.first_name = Some(first_name.into());
        self
    }

    /// Last name.
    pub fn last_name(mut self, last_name: impl Into<String>) -> Self {
        self.last_name = Some(last_name.into());
        self
    }

    /// Adds one entry to `fields`.
    pub fn field(mut self, name: impl Into<String>, value: impl Into<Value>) -> Self {
        self.fields
            .get_or_insert_with(Map::new)
            .insert(name.into(), value.into());
        self
    }

    /// Tags.
    pub fn tags<T: Into<String>>(mut self, tags: impl IntoIterator<Item = T>) -> Self {
        self.tags = tags.into_iter().map(Into::into).collect();
        self
    }

    /// Skips the confirmation email. Only set it when you already have the person's consent.
    pub fn consent_attested(mut self, consent_attested: bool) -> Self {
        self.consent_attested = Some(consent_attested);
        self
    }

    /// What the person agreed to.
    pub fn consent_text(mut self, consent_text: impl Into<String>) -> Self {
        self.consent_text = Some(consent_text.into());
        self
    }
}

/// A person in an audience.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Subscriber {
    /// Subscriber id.
    pub id: String,
    /// Workspace id.
    pub workspace_id: String,
    /// Email address.
    pub email: String,
    /// `"pending"` until a double opt-in is confirmed, then `"subscribed"`.
    pub status: String,
    /// First name.
    pub first_name: Option<String>,
    /// Last name.
    pub last_name: Option<String>,
    /// Your own custom fields.
    #[serde(deserialize_with = "map_or_empty_list")]
    pub fields: Map<String, Value>,
    /// How they joined.
    pub source: Option<String>,
    /// Tags.
    pub tags: Vec<String>,
    /// When they confirmed.
    pub confirmed_at: Option<String>,
    /// When they subscribed.
    pub subscribed_at: Option<String>,
    /// When they unsubscribed.
    pub unsubscribed_at: Option<String>,
    /// When they were added.
    pub created_at: Option<String>,
}

/// A draft campaign. Without `audience_id`, only the name is saved.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[non_exhaustive]
pub struct CreateCampaign {
    /// Campaign name.
    pub name: String,
    /// Who it goes to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audience_id: Option<String>,
    /// Plain sender address. Required with `audience_id`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// Sender name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from_name: Option<String>,
    /// Where replies go.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<String>,
    /// Subject line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    /// Text shown after the subject in the inbox.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview_text: Option<String>,
    /// HTML content.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub html: Option<String>,
    /// Plain text content.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Uses a saved template.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub template_id: Option<String>,
    /// Values for the template's placeholders.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variables: Option<Map<String, Value>>,
    /// Time zone, e.g. `"Africa/Lagos"`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    /// Whether it goes to people in the US.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub targets_us: Option<bool>,
    /// Turns on subject testing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ab_enabled: Option<bool>,
    /// First subject to test.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ab_subject_a: Option<String>,
    /// Second subject to test.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ab_subject_b: Option<String>,
    /// Percentage of people in the test, 1 to 100.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ab_test_share: Option<u8>,
    /// Minutes to wait before picking a winner.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ab_wait_minutes: Option<u32>,
}

impl CreateCampaign {
    /// Starts a campaign with this name.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    /// Who it goes to.
    pub fn audience_id(mut self, audience_id: impl Into<String>) -> Self {
        self.audience_id = Some(audience_id.into());
        self
    }

    /// Plain sender address. Required with `audience_id`.
    pub fn from(mut self, from: impl Into<String>) -> Self {
        self.from = Some(from.into());
        self
    }

    /// Sender name.
    pub fn from_name(mut self, from_name: impl Into<String>) -> Self {
        self.from_name = Some(from_name.into());
        self
    }

    /// Where replies go.
    pub fn reply_to(mut self, reply_to: impl Into<String>) -> Self {
        self.reply_to = Some(reply_to.into());
        self
    }

    /// Subject line.
    pub fn subject(mut self, subject: impl Into<String>) -> Self {
        self.subject = Some(subject.into());
        self
    }

    /// Text shown after the subject in the inbox.
    pub fn preview_text(mut self, preview_text: impl Into<String>) -> Self {
        self.preview_text = Some(preview_text.into());
        self
    }

    /// HTML content.
    pub fn html(mut self, html: impl Into<String>) -> Self {
        self.html = Some(html.into());
        self
    }

    /// Plain text content.
    pub fn text(mut self, text: impl Into<String>) -> Self {
        self.text = Some(text.into());
        self
    }

    /// Uses a saved template.
    pub fn template_id(mut self, template_id: impl Into<String>) -> Self {
        self.template_id = Some(template_id.into());
        self
    }

    /// Adds one entry to `variables`.
    pub fn variable(mut self, name: impl Into<String>, value: impl Into<Value>) -> Self {
        self.variables
            .get_or_insert_with(Map::new)
            .insert(name.into(), value.into());
        self
    }

    /// Time zone, e.g. `"Africa/Lagos"`.
    pub fn timezone(mut self, timezone: impl Into<String>) -> Self {
        self.timezone = Some(timezone.into());
        self
    }

    /// Whether it goes to people in the US.
    pub fn targets_us(mut self, targets_us: bool) -> Self {
        self.targets_us = Some(targets_us);
        self
    }

    /// Turns on subject testing.
    pub fn ab_enabled(mut self, ab_enabled: bool) -> Self {
        self.ab_enabled = Some(ab_enabled);
        self
    }

    /// First subject to test.
    pub fn ab_subject_a(mut self, ab_subject_a: impl Into<String>) -> Self {
        self.ab_subject_a = Some(ab_subject_a.into());
        self
    }

    /// Second subject to test.
    pub fn ab_subject_b(mut self, ab_subject_b: impl Into<String>) -> Self {
        self.ab_subject_b = Some(ab_subject_b.into());
        self
    }

    /// Percentage of people in the test, 1 to 100.
    pub fn ab_test_share(mut self, ab_test_share: u8) -> Self {
        self.ab_test_share = Some(ab_test_share);
        self
    }

    /// Minutes to wait before picking a winner.
    pub fn ab_wait_minutes(mut self, ab_wait_minutes: u32) -> Self {
        self.ab_wait_minutes = Some(ab_wait_minutes);
        self
    }
}

/// A newsletter campaign.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Campaign {
    /// Campaign id.
    pub id: String,
    /// Workspace id.
    pub workspace_id: String,
    /// Audience id.
    pub audience_id: Option<String>,
    /// Campaign name.
    pub name: String,
    /// Status, e.g. `"draft"`.
    pub status: String,
    /// Subject line.
    pub subject: Option<String>,
    /// Preview text.
    pub preview_text: Option<String>,
    /// Sender address.
    pub from_address: Option<String>,
    /// Sender name.
    pub from_name: Option<String>,
    /// Where replies go.
    pub reply_to: Option<String>,
    /// When it was created.
    pub created_at: Option<String>,
    /// When it last changed.
    pub updated_at: Option<String>,
}

/// Your sandbox inbox and its SMTP credentials.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct SandboxInbox {
    /// Inbox id.
    pub id: String,
    /// Inbox name.
    pub name: Option<String>,
    /// SMTP username.
    pub username: Option<String>,
    /// SMTP password.
    pub password: Option<String>,
    /// SMTP host.
    pub smtp_host: Option<String>,
    /// SMTP port.
    pub smtp_port: Option<u16>,
    /// Messages in the inbox.
    pub messages_count: u64,
    /// Unread messages.
    pub unread_count: u64,
    /// Whether it is on.
    pub is_active: bool,
    /// When it was created.
    pub created_at: Option<String>,
}

/// Recent sandbox activity.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct SandboxStats {
    /// Messages caught in the last 24 hours.
    pub messages_last_24h: u64,
}

/// Sandbox state. Both fields are `None` until the sandbox is enabled.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct SandboxOverview {
    /// The inbox.
    pub inbox: Option<SandboxInbox>,
    /// Recent activity.
    pub stats: Option<SandboxStats>,
}

/// Filters for the message list. `Default::default()` lists everything.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ListSandboxMessages {
    /// Searches subject, sender and recipient.
    pub search: Option<String>,
    /// Only unread messages.
    pub unread: bool,
    /// Only read messages.
    pub read: bool,
    /// `meta.next_cursor` from the previous page.
    pub cursor: Option<String>,
}

/// One row of the message list.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct SandboxMessageSummary {
    /// Message id.
    pub id: String,
    /// Subject line.
    pub subject: Option<String>,
    /// Sender.
    pub from: Option<String>,
    /// Recipients, separated by commas.
    pub to: Option<String>,
    /// Start of the text.
    pub preview: Option<String>,
    /// Whether it was opened.
    pub is_read: bool,
    /// Number of attachments.
    pub attachments_count: u64,
    /// When it was caught.
    pub created_at: Option<String>,
    /// Spam score.
    pub spam_score: Option<f64>,
    /// How well email apps support its HTML.
    pub html_support_score: Option<f64>,
}

/// Page position in a list.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct PageMeta {
    /// Rows per page.
    pub per_page: u64,
    /// Cursor for the next page. `None` on the last page.
    pub next_cursor: Option<String>,
    /// Cursor for the previous page.
    pub prev_cursor: Option<String>,
}

/// One page of messages.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct SandboxMessageList {
    /// The messages.
    pub data: Vec<SandboxMessageSummary>,
    /// Cursors.
    pub meta: PageMeta,
}

/// An attachment.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct SandboxAttachment {
    /// Attachment id.
    pub id: String,
    /// File name.
    pub filename: Option<String>,
    /// Content type.
    pub content_type: Option<String>,
    /// Size in bytes.
    pub size: Option<u64>,
    /// Readable size.
    pub formatted_size: Option<String>,
}

/// An email header.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct SandboxHeader {
    /// Header name.
    pub key: String,
    /// Header value.
    pub value: Option<String>,
}

/// Spam and HTML check of a message.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct SandboxAnalysis {
    /// Check status.
    pub status: Option<String>,
    /// Spam score.
    pub spam_score: Option<f64>,
    /// Spam rating.
    pub spam_rating: Option<String>,
    /// Spam rules that matched.
    pub spam_rules: Value,
    /// How well email apps support its HTML.
    pub html_support_score: Option<f64>,
    /// Number of HTML problems.
    pub html_issues_count: Option<u64>,
    /// HTML checks that ran.
    pub html_checks: Value,
    /// HTML problems found.
    pub html_issues: Value,
    /// When it was checked.
    pub analyzed_at: Option<String>,
}

/// A caught message with its content.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct SandboxMessage {
    /// Message id.
    pub id: String,
    /// Subject line.
    pub subject: Option<String>,
    /// Sender.
    pub from: Option<String>,
    /// Recipients, separated by commas.
    pub to: Option<String>,
    /// Copied recipients.
    pub cc: Option<String>,
    /// Hidden recipients.
    pub bcc: Option<String>,
    /// HTML content.
    pub html_body: Option<String>,
    /// Plain text content.
    pub text_body: Option<String>,
    /// Size in bytes.
    pub size: Option<u64>,
    /// Readable size.
    pub formatted_size: Option<String>,
    /// Whether it was opened.
    pub is_read: bool,
    /// When it was caught.
    pub created_at: Option<String>,
    /// Attachments.
    pub attachments: Vec<SandboxAttachment>,
    /// Headers.
    pub headers: Vec<SandboxHeader>,
    /// Spam and HTML check, once it is ready.
    pub analysis: Option<SandboxAnalysis>,
}
