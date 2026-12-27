use std::collections::BTreeMap;
use std::fmt;
use std::time::Duration;

use serde_json::Value;

use crate::BatchEmailResult;

/// What went wrong with a request.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// No API key was given and `MAILVOIDR_API_KEY` is not set.
    MissingApiKey,
    /// Mailvoidr rejected the request.
    Api {
        /// HTTP status: 401, 402 (plan limit), 403, 422, 429 and so on.
        status: u16,
        /// A plain explanation from the API.
        message: String,
        /// Validation messages per field.
        errors: BTreeMap<String, Vec<String>>,
        /// Why each email was refused, when a batch had none accepted.
        results: Vec<BatchEmailResult>,
    },
    /// No answer arrived in time.
    Timeout(Duration),
    /// Mailvoidr could not be reached, or the request could not be built.
    Network(reqwest::Error),
    /// The request or response was not valid JSON for its type.
    Json(serde_json::Error),
}

impl Error {
    /// The HTTP status, if Mailvoidr answered with an error.
    pub fn status(&self) -> Option<u16> {
        match self {
            Error::Api { status, .. } => Some(*status),
            _ => None,
        }
    }

    pub(crate) fn from_response(status: u16, body: &[u8]) -> Self {
        let data: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
        let errors: BTreeMap<String, Vec<String>> =
            serde_json::from_value(data["errors"].clone()).unwrap_or_default();
        let results: Vec<BatchEmailResult> =
            serde_json::from_value(data["results"].clone()).unwrap_or_default();

        let message = if (300..400).contains(&status) {
            "unexpected redirect: check that base_url points at the Mailvoidr API".to_owned()
        } else {
            [data["error"].as_str(), data["message"].as_str()]
                .into_iter()
                .flatten()
                .chain(errors.values().flatten().map(String::as_str))
                .chain(results.iter().filter_map(|result| result.error.as_deref()))
                .find(|message| !message.is_empty())
                .unwrap_or("the request failed")
                .to_owned()
        };

        Error::Api {
            status,
            message,
            errors,
            results,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::MissingApiKey => {
                f.write_str("missing API key: pass it to Client::new or set MAILVOIDR_API_KEY")
            }
            Error::Api {
                status, message, ..
            } => write!(f, "{message} (HTTP {status})"),
            Error::Timeout(after) => write!(f, "request timed out after {after:?}"),
            Error::Network(_) => f.write_str("could not reach Mailvoidr"),
            Error::Json(_) => f.write_str("could not read or write JSON"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Network(e) => Some(e),
            Error::Json(e) => Some(e),
            _ => None,
        }
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Json(e)
    }
}
