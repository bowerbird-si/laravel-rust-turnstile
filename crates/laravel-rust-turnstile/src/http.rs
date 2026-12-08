//! Sending the request to Cloudflare. PHP: `Client::siteverify()`.

use std::time::{Duration, Instant};

use laravel::http::client::reqwest;
use laravel_rust_turnstile_core::{
    MAX_RESPONSE_BYTES, SiteverifyRequest, SiteverifyResponse, is_loopback_endpoint,
};

use crate::TurnstileConfig;

/// Builds the HTTP client the verification is sent with.
///
/// It is this package's own, so nothing of the application's client applies to it: no hook, no
/// fake and no setting can see the request or answer it. A request is never redirected, and one
/// attempt is one request on the wire: this crate alone decides what is tried again.
///
/// # Errors
///
/// The client could not be built.
pub(crate) fn transport(config: &TurnstileConfig) -> Result<reqwest::Client, reqwest::Error> {
    install_tls_provider();
    let mut builder = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .connect_timeout(*config.connect_timeout);
    // A loopback endpoint is a local server standing in for Cloudflare. A proxy the environment
    // names would come between the two, and read the request.
    if is_loopback_endpoint(&config.endpoint) {
        builder = builder.no_proxy();
    }
    builder.build()
}

/// Makes sure the process has a TLS crypto provider, as Laravel does when it creates an
/// application.
///
/// The framework's reqwest comes without one, and building any client without it panics, for a
/// plain `http` address as much as for `https`. A client made by hand, before or without an
/// application, would meet that. The provider is the framework's own, and it is installed only
/// when the process has none, so one the application chose first stays.
fn install_tls_provider() {
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        // Another thread may have installed one in between. Then this call is not needed, and
        // its refusal is not an error.
        //
        // rustls deprecates `ring` for having no post-quantum algorithms. It is the provider the
        // framework installs, and a process should keep to one TLS stack.
        #[allow(deprecated, reason = "the provider the framework installs")]
        let provider = rustls::crypto::ring::default_provider();
        let _ = provider.install_default();
    }
}

/// What went wrong before a verdict could be read. None of it is shown to a visitor: every case
/// becomes `internal-error`.
#[derive(Debug)]
#[non_exhaustive]
pub(crate) enum AttemptError {
    /// No verdict arrived: the host could not be reached, TLS failed, the connection broke, or the
    /// attempt ran out of time.
    Connection,
    /// A reply arrived with this status. `retry_after` is what its `Retry-After` header asks for,
    /// when that is a number of seconds.
    Status {
        status: u16,
        retry_after: Option<Duration>,
    },
    /// The reply could not be read as a `siteverify` reply. The text says which rule it broke.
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

/// The moment a span of time starting at `start` ends. A span too long for the clock ends at
/// once, so a verification fails closed where an unchecked sum would panic.
fn deadline(start: Instant, span: Duration) -> Instant {
    start.checked_add(span).unwrap_or(start)
}

/// A verdict counts only when it was read before the deadline. One that is back after it fails
/// closed, so a verification ends within the total time at the verdict too, and not only at the
/// last byte of the reply.
fn verdict(response: SiteverifyResponse, deadline: Instant, now: Instant) -> SiteverifyResponse {
    if now > deadline {
        tracing::warn!("turnstile: a verdict was read after the total time; failing closed");
        SiteverifyResponse::internal_error()
    } else {
        response
    }
}

/// One attempt: send the form, read the reply. It ends within `budget`.
async fn attempt(
    transport: &reqwest::Client,
    endpoint: &str,
    request: &SiteverifyRequest,
    secret: &laravel_rust_turnstile_core::SecretKey,
    budget: Duration,
) -> Result<SiteverifyResponse, AttemptError> {
    // The form borrows the secret, so no second copy of it is made. It is the encoding PHP's
    // `Http::asForm()->post()` makes, and the one the framework's own client uses.
    let form =
        serde_urlencoded::to_string(request.form(secret)).map_err(|_| AttemptError::Malformed("form"))?;
    let mut response = transport
        .post(endpoint)
        .header(reqwest::header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        // The two headers PHP sends: `Http::asForm()->acceptJson()`.
        .header(reqwest::header::ACCEPT, "application/json")
        .body(form)
        // The whole attempt: connecting, the reply's head and its body.
        .timeout(budget)
        .send()
        .await
        .map_err(|_| AttemptError::Connection)?;
    let status = response.status().as_u16();
    if status != 200 {
        // A verdict is read only from 200, so the body is not read.
        return Err(AttemptError::Status {
            status,
            retry_after: retry_after_seconds(
                response
                    .headers()
                    .get("retry-after")
                    .and_then(|value| value.to_str().ok()),
            ),
        });
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| AttemptError::Connection)? {
        if body.len() + chunk.len() > MAX_RESPONSE_BYTES {
            // Stop reading: what is left may be far larger than the cap.
            return Err(AttemptError::Malformed("larger than 64 KiB"));
        }
        body.extend_from_slice(&chunk);
    }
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
    transport: &reqwest::Client,
    request: SiteverifyRequest,
    secret: &laravel_rust_turnstile_core::SecretKey,
    config: &TurnstileConfig,
) -> SiteverifyResponse {
    let request = if config.attempts > 1 && request.idempotency_key().is_none() {
        // One key for every attempt of this verification.
        match request.with_idempotency_key(laravel::str::uuid().to_string()) {
            Ok(request) => request,
            // Not reached: a UUID is one of the shapes the key takes. Without its key a retried
            // request would read as a reused token, so the token fails here instead.
            Err(_) => {
                tracing::error!("turnstile: a made idempotency key was refused; failing closed");
                return SiteverifyResponse::internal_error();
            }
        }
    } else {
        request
    };

    // One deadline for the whole verification. Every attempt is cut short by it.
    let deadline = deadline(Instant::now(), *config.total_timeout);
    let mut last = AttemptError::Connection;
    for number in 1..=config.attempts {
        let left = deadline.saturating_duration_since(Instant::now());
        let result = if left.is_zero() {
            Err(AttemptError::Connection)
        } else {
            attempt(
                transport,
                &config.endpoint,
                &request,
                secret,
                (*config.timeout).min(left),
            )
            .await
        };
        match result {
            Ok(response) => return verdict(response, deadline, Instant::now()),
            Err(error) => {
                // The reason is a fixed word or number, and never a byte of the reply.
                let reason = match &error {
                    AttemptError::Malformed(reason) => *reason,
                    AttemptError::Connection => "no verdict arrived",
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

    #[test]
    fn a_deadline_no_clock_can_count_to_is_now() {
        let start = Instant::now();
        assert_eq!(
            deadline(start, Duration::from_secs(30)),
            start + Duration::from_secs(30)
        );
        assert_eq!(deadline(start, Duration::MAX), start);
    }

    #[test]
    fn a_verdict_read_after_the_total_time_is_not_a_pass() {
        let start = Instant::now();
        let deadline = start + Duration::from_secs(30);
        let passed = SiteverifyResponse::success();

        // Read in time, and on the deadline itself: the verdict counts.
        assert_eq!(verdict(passed.clone(), deadline, start), passed);
        assert_eq!(verdict(passed.clone(), deadline, deadline), passed);
        // Read after it: the token fails, whatever the reply said.
        let late = deadline + Duration::from_millis(1);
        assert_eq!(
            verdict(passed.clone(), deadline, late),
            SiteverifyResponse::internal_error()
        );
    }

    #[test]
    fn a_transport_never_redirects_and_ignores_a_proxy_on_loopback() {
        let config = |endpoint: &str| TurnstileConfig {
            endpoint: endpoint.to_owned(),
            ..TurnstileConfig::default()
        };
        // The client builds for the endpoint Cloudflare names and for a loopback one. The rules
        // it is built with are proven by the tests against a local server.
        assert!(transport(&config(laravel_rust_turnstile_core::SITEVERIFY_URL)).is_ok());
        assert!(transport(&config("http://127.0.0.1:9/siteverify")).is_ok());
        assert!(transport(&config("http://[::1]:9/siteverify")).is_ok());
    }
}
