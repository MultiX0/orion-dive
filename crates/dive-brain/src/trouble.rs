//! Sorts failures into the few kinds that a person can do something about.

use std::{fmt, future::{Future, poll_fn}, panic::{AssertUnwindSafe, catch_unwind}, pin::pin, task::Poll};

use anthropic::{ApiErrorKind, Error};
use dive_proto::Trouble;

#[derive(Clone, Debug, PartialEq)]
pub struct Failure { pub what: Trouble, pub detail: String }

impl Failure {
    pub fn new(what: Trouble, detail: impl Into<String>) -> Self { Self { what, detail: detail.into() } }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let words = match self.what {
            Trouble::NoKey => "no key for the model is set",
            Trouble::KeyRefused => "the key for the model was refused",
            Trouble::NoCredit => "the account of this key has no credit left",
            Trouble::Limit => "the spending limit is reached",
            Trouble::Busy => "the model is busy, try again in a moment",
            Trouble::Network => "the model could not be reached",
            Trouble::Declined => "the model declined this request",
            Trouble::TooLong => "this job became too long for one request",
            Trouble::Machine => "this computer did not do what was asked",
            Trouble::Other => "something went wrong",
        };
        if self.detail.is_empty() { f.write_str(words) } else { write!(f, "{words}: {}", self.detail) }
    }
}

impl std::error::Error for Failure {}

impl From<anyhow::Error> for Failure {
    fn from(e: anyhow::Error) -> Self {
        match e.downcast::<Failure>() {
            Ok(f) => f,
            Err(e) => match e.downcast_ref::<Error>() { Some(api) => sort(api), None => Failure::new(Trouble::Machine, format!("{e:#}")) },
        }
    }
}

fn sort(e: &Error) -> Failure {
    let what = match e {
        Error::Api(a) => match a.kind() {
            ApiErrorKind::Authentication | ApiErrorKind::PermissionDenied => Trouble::KeyRefused,
            ApiErrorKind::PaymentRequired => Trouble::NoCredit,
            _ if a.message().is_some_and(|m| m.contains("credit balance")) => Trouble::NoCredit,
            ApiErrorKind::ContentTooLarge => Trouble::TooLong,
            _ if a.is_retryable() => Trouble::Busy,
            _ => Trouble::Other,
        },
        Error::Event(_) => Trouble::Busy,
        Error::Timeout(_) | Error::Connection(_) => Trouble::Network,
        _ => Trouble::Other,
    };
    let detail = match e { Error::Api(a) => a.message().unwrap_or_default().chars().take(300).collect(), _ => String::new() };
    Failure::new(what, detail)
}

/// Runs work to its end. When a mistake in this program breaks it off, the request fails. Otherwise everybody would wait for it for ever, and for the next ones too.
pub async fn guarded<T>(work: impl Future<Output = anyhow::Result<T>>) -> anyhow::Result<T> {
    let mut work = pin!(work);
    poll_fn(|cx| catch_unwind(AssertUnwindSafe(|| work.as_mut().poll(cx))).unwrap_or_else(|_| Poll::Ready(Err(Failure::new(Trouble::Other, "this program has made a mistake").into())))).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_mistake_ends_the_request_and_nothing_else() {
        let broken = guarded::<()>(async { tokio::task::yield_now().await; panic!("on purpose") }).await;
        assert_eq!(Failure::from(broken.unwrap_err()).what, Trouble::Other);
        assert_eq!(guarded(async { tokio::task::yield_now().await; Ok(1) }).await.unwrap(), 1);
    }

    #[test]
    fn our_own_failures_keep_their_kind() {
        let e: anyhow::Error = Failure::new(Trouble::Limit, "1.00").into();
        assert_eq!(Failure::from(e), Failure::new(Trouble::Limit, "1.00"));
        assert_eq!(Failure::from(anyhow::anyhow!("no display")).what, Trouble::Machine);
    }
}
