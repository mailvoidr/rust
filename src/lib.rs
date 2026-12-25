//! The official Mailvoidr SDK for Rust: send email, test in the sandbox, and manage
//! audiences and campaigns.
//!
//! ```no_run
//! use mailvoidr::{Client, SendEmail};
//!
//! # async fn run() -> mailvoidr::Result<()> {
//! let mailvoidr = Client::from_env()?; // reads MAILVOIDR_API_KEY
//! let email = SendEmail::new("Acme <hello@yourdomain.com>", ["jane@example.com"])
//!     .subject("Welcome to Acme")
//!     .html("<p>Thanks for signing up!</p>");
//! let sent = mailvoidr.emails().send(&email).await?;
//! println!("{} {}", sent.id, sent.status);
//! # Ok(())
//! # }
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod client;
mod error;
mod types;

pub use client::{Audiences, Campaigns, Client, ClientBuilder, Emails, Sandbox, SandboxMessages};
pub use error::Error;
pub use types::*;

/// Result of a Mailvoidr call.
pub type Result<T> = std::result::Result<T, Error>;
