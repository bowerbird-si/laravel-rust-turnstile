//! Sending the request to Cloudflare. PHP: `Client::siteverify()`.

use std::time::{Duration, Instant};

use laravel::http::client;
use laravel_rust_turnstile_core::{MAX_RESPONSE_BYTES, SiteverifyRequest, SiteverifyResponse};
use tokio::time::timeout;

use crate::TurnstileConfig;

/// What went wrong before a verdict could be read. None of it is shown to a visitor: every case
/// becomes `internal-error`.
#[derive(Debug)]
#[non_exhaustive]
pub(crate) enum AttemptError {
    /// No response arrived: the host could not be reached, TLS failed, or the attempt ran out of time.
    Connection,
    /// A response arrived with this status. `retry_after` is what its `Retry-After` header asks
    /// for, when that is a number of seconds.
    Status {
        status: u16,
        retry_after: Option<Duration>,
    },
    /// The reply could not be read as a `siteverify` reply. The text says why, and is logged.
    Malformed(&'static str),
}

impl AttemptError {
    /// How long to wait before another attempt: what a `Retry-After` header asks for, when it is
    /// a number of seconds, and otherwise the configured delay.
    fn delay(&self, default: Duration) -> Duration {
        match self {
            Self::Status {
                retry_after: Some(seconds),
                ..
            } => *seconds,
            _ => default,
        }
    }

    /// Whether another attempt can succeed: a transport failure, or `408`, `429`, a `5xx`.
    fn is_retryable(&self) -> bool {
        match self {
            Self::Connection => true,
            Self::Status { status, .. } => laravel_rust_turnstile_core::is_retryable_status(*status),
            Self::Malformed(_) => false,
        }
    }
}

/// Reads one reply: its status, and a body of at most [`MAX_RESPONSE_BYTES`].
///
/// The framework's stream bounds each wait for a chunk, not the whole body, so this reads under
/// `deadline` and stops at the size cap by itself.
async fn read_reply(
    response: client::StreamedResponse,
    deadline: Instant,
) -> Result<(u16, Vec<u8>), AttemptError> {
    use laravel::stream::StreamExt;

    let status = response.status().as_u16();
    // Not the status this crate reads a verdict from: stop here without the body.
    if status != 200 {
        return Err(AttemptError::Status {
            status,
            retry_after: retry_after_seconds(response.header("retry-after")),
        });
    }
    let left = deadline.saturating_duration_since(Instant::now());
    let mut chunks = response.chunks();
    let mut body = Vec::new();
    let read = timeout(left, async {
        while let Some(chunk) = chunks.next().await {
            let chunk = chunk.map_err(|_| AttemptError::Connection)?;
            if body.len() + chunk.len() > MAX_RESPONSE_BYTES {
                return Err(AttemptError::Malformed("larger than 64 KiB"));
            }
            body.extend_from_slice(&chunk);
        }
        Ok(())
    })
    .await;
    match read {
        Ok(Ok(())) => Ok((status, body)),
        Ok(Err(error)) => Err(error),
        // The whole body did not arrive in time.
        Err(_) => Err(AttemptError::Connection),
    }
}

/// One attempt: send the form, read the reply.
/// One attempt: send the form, read the reply. It takes at most `timeout`, or the time left
/// before `deadline`, whichever is shorter, so a verification ends within its total time.
async fn attempt(
    endpoint: &str,
    request: &SiteverifyRequest,
    secret: &laravel_rust_turnstile_core::SecretKey,
    config: &TurnstileConfig,
    deadline: Instant,
) -> Result<SiteverifyResponse, AttemptError> {
    let left = deadline.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return Err(AttemptError::Connection);
    }
    let budget = (*config.timeout).min(left);
    let attempt_deadline = Instant::now() + budget;
    // A client of its own, so the application's redirects and hooks do not apply to this request.
    let pending = client::Client::new()
        .connect_timeout(*config.connect_timeout)
        .post(endpoint)
        .form(request.form(secret))
        .accept_json()
        // Each wait for a chunk is bounded by the budget; `read_reply` bounds the whole read.
        .timeout(budget)
        .configure_transport(|transport| transport.redirect(client::reqwest::redirect::Policy::none()));

    let response = timeout(budget, pending.stream())
        .await
        .map_err(|_| AttemptError::Connection)?
        .map_err(|_| AttemptError::Connection)?;
    let (status, body) = read_reply(response, attempt_deadline).await?;
    // The status is 200 here, so a status error cannot come back.
    SiteverifyResponse::parse(status, &body).map_err(|_| AttemptError::Malformed("malformed"))
}

/// Sends the request until a verdict is read, the attempts run out, or the total time is up.
///
/// The whole call ends within `total_timeout`: an attempt that starts near the end gets only the
/// time left.
///
/// A retry sends the same `idempotency_key`, so Cloudflare can tell a repeated request from a reused
/// token. The key is made here when the caller gave none and there is more than one attempt.
pub(crate) async fn siteverify(
    request: SiteverifyRequest,
    secret: &laravel_rust_turnstile_core::SecretKey,
    config: &TurnstileConfig,
) -> SiteverifyResponse {
    // One key for every attempt of this verification, so Cloudflare can tell a repeated request
    // from a reused token. A UUID is 36 bytes of ASCII, which is always a valid key.
    let request = if config.attempts > 1 && request.idempotency_key().is_none() {
        match request
            .clone()
            .with_idempotency_key(laravel::str::uuid().to_string())
        {
            Ok(request) => request,
            Err(error) => {
                // Cannot happen with a UUID; if it does, go on without a key rather than without
                // a verification.
                tracing::debug!(?error, "turnstile: sending without an idempotency key");
                request
            }
        }
    } else {
        request
    };

    // One deadline for the whole verification. Every attempt is cut short by it.
    let start = Instant::now();
    let deadline = start + *config.total_timeout;
    let mut last = AttemptError::Connection;
    for number in 1..=config.attempts {
        match attempt(&config.endpoint, &request, secret, config, deadline).await {
            Ok(response) => return response,
            Err(error) => {
                // The reason is logged, and never a byte of the reply.
                let reason = match &error {
                    AttemptError::Malformed(reason) => *reason,
                    AttemptError::Connection => "no reply",
                    AttemptError::Status { .. } => "status",
                };
                tracing::debug!(attempt = number, reason, "turnstile: attempt failed");
                // The wait, and with it the next attempt, has to fit in the remaining time.
                let wait = error.delay(*config.retry_delay);
                let fits = deadline.saturating_duration_since(Instant::now()) > wait;
                let again = error.is_retryable() && number < config.attempts && fits;
                last = error;
                if !again {
                    break;
                }
                tokio::time::sleep(wait).await;
            }
        }
    }
    tracing::warn!(?last, "turnstile: no verdict could be read; failing closed");
    SiteverifyResponse::internal_error()
}

/// How long a `Retry-After` header asks to wait. Cloudflare sends seconds.
pub(crate) fn retry_after_seconds(value: Option<&str>) -> Option<Duration> {
    value
        .and_then(|seconds| seconds.trim().parse::<u64>().ok())
        .map(Duration::from_secs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_transient_failures_are_retried() {
        assert!(AttemptError::Connection.is_retryable());
        let status = |status| AttemptError::Status {
            status,
            retry_after: None,
        };
        for code in [408u16, 429, 500, 502, 503, 599] {
            assert!(status(code).is_retryable(), "{code}");
        }
        for code in [400u16, 401, 403, 404, 422, 301, 302, 201, 204] {
            assert!(!status(code).is_retryable(), "{code}");
        }
        // A permanent status with a Retry-After header is still not retried.
        let refused = AttemptError::Status {
            status: 403,
            retry_after: Some(Duration::from_secs(1)),
        };
        assert!(!refused.is_retryable());
        assert!(!AttemptError::Malformed("malformed").is_retryable());
    }

    #[test]
    fn the_wait_is_the_header_s_or_the_default() {
        let default = Duration::from_millis(100);
        assert_eq!(
            AttemptError::Status {
                status: 429,
                retry_after: Some(Duration::from_secs(2))
            }
            .delay(default),
            Duration::from_secs(2)
        );
        assert_eq!(
            AttemptError::Status {
                status: 503,
                retry_after: None
            }
            .delay(default),
            default
        );
        assert_eq!(AttemptError::Connection.delay(default), default);
    }

    #[test]
    fn retry_after_is_seconds_only() {
        assert_eq!(retry_after_seconds(Some("2")), Some(Duration::from_secs(2)));
        assert_eq!(retry_after_seconds(Some(" 7 ")), Some(Duration::from_secs(7)));
        assert_eq!(retry_after_seconds(Some("Wed, 21 Oct 2026 07:28:00 GMT")), None);
        assert_eq!(retry_after_seconds(Some("-1")), None);
        assert_eq!(retry_after_seconds(None), None);
    }
}
