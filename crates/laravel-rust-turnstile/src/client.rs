//! The service that verifies tokens. PHP: the `ClientInterface` binding and `Client::siteverify()`.

use std::sync::{Arc, Mutex};

use laravel_rust_turnstile_core::{
    Error, ErrorCode, Expectations, Rejection, SiteverifyRequest, SiteverifyResponse,
};

use crate::{ConfigError, SecretKeySetting, TurnstileConfig, http, testing::FakeState};

/// Verifies Turnstile tokens for an application.
///
/// PHP: `Client`, resolved through `ClientInterface`. It never fails with an error: a verification
/// that could not be completed is a failure with the `internal-error` code, so `?` cannot turn an
/// outage into a bypass.
///
/// ```
/// use laravel_rust_turnstile::{TurnstileClient, TurnstileConfig, DUMMY_TOKEN};
///
/// # async fn example() {
/// let client = TurnstileClient::new(TurnstileConfig::default()).expect("the default settings are valid");
/// let response = client.siteverify(DUMMY_TOKEN).await;
/// assert_eq!(response.error_codes(), [laravel_rust_turnstile::ErrorCode::MissingInputSecret]);
/// # }
/// ```
#[derive(Clone)]
pub struct TurnstileClient {
    inner: Arc<Inner>,
}

struct Inner {
    config: TurnstileConfig,
    /// This package's own HTTP client, built from the settings. Nothing of the application's
    /// client applies to it.
    transport: laravel::http::client::reqwest::Client,
    /// The fake a test installed, and the tokens it was asked to verify.
    fake: Mutex<Option<FakeState>>,
}

impl std::fmt::Debug for TurnstileClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The config's Debug output leaves the secret out.
        f.debug_struct("TurnstileClient")
            .field("config", &self.inner.config)
            .finish_non_exhaustive()
    }
}

impl TurnstileClient {
    /// A client for an application with these settings.
    ///
    /// The settings are checked, so no client can be made that would send the secret to an
    /// endpoint the rule in [`TurnstileConfig::validate`] refuses. The checks that depend on the
    /// environment are left to the service provider, which runs them when the application boots.
    ///
    /// # Errors
    ///
    /// [`ConfigError`] when a setting is wrong, or when the HTTP client could not be built.
    pub fn new(config: TurnstileConfig) -> Result<Self, ConfigError> {
        config.validate(false)?;
        // The endpoint has just been checked, so its proxy rule is applied to an endpoint that
        // passed.
        let transport = http::transport(&config).map_err(ConfigError::transport)?;
        Ok(Self {
            inner: Arc::new(Inner {
                transport,
                config,
                fake: Mutex::new(None),
            }),
        })
    }

    /// The settings.
    #[must_use]
    pub fn config(&self) -> &TurnstileConfig {
        &self.inner.config
    }

    /// The configured site key, for the widget.
    #[must_use]
    pub fn site_key(&self) -> Option<&laravel_rust_turnstile_core::SiteKey> {
        self.inner.config.site_key.as_ref()
    }

    /// Verifies a token. PHP: `Client::siteverify($response)`.
    ///
    /// Nothing is sent when the token is empty, not printable ASCII, longer than 2048 bytes, or
    /// when no secret is configured. The token fails in each case.
    ///
    /// It needs no application, only an async runtime: a command or a queue job can call it.
    pub async fn siteverify(&self, token: &str) -> SiteverifyResponse {
        match SiteverifyRequest::from_token(token) {
            Ok(request) => self.siteverify_with(request).await,
            Err(Error::MissingToken) => SiteverifyResponse::failure([ErrorCode::MissingInputResponse]),
            Err(_) => SiteverifyResponse::failure([ErrorCode::InvalidInputResponse]),
        }
    }

    /// Verifies a request built by hand, with a remote address or an idempotency key.
    ///
    /// A request that does not validate fails as Cloudflare would answer it: with
    /// `missing-input-response` when its token is empty, and `invalid-input-response` otherwise.
    /// Nothing is sent.
    pub async fn siteverify_with(&self, request: SiteverifyRequest) -> SiteverifyResponse {
        // One lock: answer from the fake and record the token together. A lock that cannot be
        // taken is treated as no fake, so the request goes to Cloudflare instead of being answered
        // from a state this client could not read.
        let faked = self.inner.fake.lock().ok().and_then(|mut fake| {
            fake.as_mut().map(|state| {
                state.verified.push(request.token().to_owned());
                state.answer(&request)
            })
        });
        if let Some(response) = faked {
            return response;
        }

        let secret = match &self.inner.config.secret_key {
            SecretKeySetting::Set(secret) => secret,
            // PHP: resolving the client without a secret throws. Here every token fails instead.
            SecretKeySetting::Missing => {
                tracing::error!("turnstile: no secret key is configured; every token fails");
                return SiteverifyResponse::failure([ErrorCode::MissingInputSecret]);
            }
            SecretKeySetting::Invalid => {
                // The value is never logged.
                tracing::error!(
                    "turnstile: TURNSTILE_SECRET_KEY is set, but it is not a usable key; every token fails"
                );
                return SiteverifyResponse::failure([ErrorCode::InvalidInputSecret]);
            }
        };
        http::siteverify(&self.inner.transport, request, secret, &self.inner.config).await
    }

    /// [`siteverify`](Self::siteverify), then checks a pass against `expect`.
    ///
    /// # Errors
    ///
    /// [`Rejection::Failed`] when the token did not pass, and the other variants when a claim the
    /// application expects is missing or different.
    pub async fn verify(&self, token: &str, expect: &Expectations) -> Result<SiteverifyResponse, Rejection> {
        let response = self.siteverify(token).await;
        self.checked(response, expect)
    }

    /// [`siteverify_with`](Self::siteverify_with), then checks a pass against `expect`.
    ///
    /// The hostnames from `TURNSTILE_HOSTNAMES` apply as well, unless `expect` names a hostname
    /// of its own. Its action and cdata always apply.
    ///
    /// # Errors
    ///
    /// [`Rejection::Failed`] when the token did not pass, and the other variants when a claim the
    /// application expects is missing or different.
    pub async fn verify_with(
        &self,
        request: SiteverifyRequest,
        expect: &Expectations,
    ) -> Result<SiteverifyResponse, Rejection> {
        let response = self.siteverify_with(request).await;
        self.checked(response, expect)
    }

    fn checked(
        &self,
        response: SiteverifyResponse,
        expect: &Expectations,
    ) -> Result<SiteverifyResponse, Rejection> {
        let effective = expect.or_hostnames_from(&self.inner.config.expectations());
        response.check(&effective).cloned()
    }

    /// Installs a fake, or removes it with `None`, so requests go to Cloudflare again.
    pub(crate) fn set_fake(&self, state: Option<FakeState>) {
        if let Ok(mut fake) = self.inner.fake.lock() {
            *fake = state;
        }
    }

    /// Replaces what the fake answers and keeps the tokens it recorded.
    pub(crate) fn retarget_fake(&self, replace: impl FnOnce(&mut FakeState)) {
        if let Ok(mut fake) = self.inner.fake.lock()
            && let Some(state) = fake.as_mut()
        {
            replace(state);
        }
    }

    /// The tokens the fake was asked to verify, in order.
    pub(crate) fn verified(&self) -> Vec<String> {
        self.inner
            .fake
            .lock()
            .ok()
            .and_then(|fake| fake.as_ref().map(|fake| fake.verified.clone()))
            .unwrap_or_default()
    }
}
