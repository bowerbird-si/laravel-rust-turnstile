//! The validation rule. PHP: `Rules\Turnstile`.

use laravel::validation::{Field, Rule, RuleError, ValidationRule};
use laravel_http::validation::FieldInternals as _;

use laravel_rust_turnstile_core::{Expectations, Messages, SiteverifyRequest};

use crate::TurnstileClient;

/// The Turnstile validation rule.
///
/// ```
/// use laravel_rust_turnstile::Turnstile;
///
/// #[laravel::input]
/// #[validate(anyone)]
/// struct ContactRequest {
///     #[serde(rename = "cf-turnstile-response")]
///     #[validate(Turnstile::new().expect_action("contact"))]
///     turnstile: String,
/// }
/// ```
///
/// The rule is implicit: a missing, blank or non-string token fails it, whether or not `required`
/// is also given. Put `required` first when a missing token should get its own message.
///
/// - [`expect_action`](Self::expect_action), [`expect_hostname`](Self::expect_hostname) and
///   [`expect_cdata`](Self::expect_cdata) check the passing reply's claims. [`expect_hostname`]
///   replaces `TURNSTILE_HOSTNAMES` for this rule; the others add to it.
/// - A token that is not 1 to 2048 bytes of printable ASCII fails without a request.
/// - When verification did not succeed, the message is the first error code's, and `unexpected`
///   when there is no code or a claim does not match.
///
/// [`expect_hostname`]: Self::expect_hostname
#[derive(Debug, Clone, Default)]
pub struct Turnstile {
    expect: Expectations,
    messages: Option<Messages>,
    send_remote_ip: Option<bool>,
}

impl Turnstile {
    /// The rule with no expectations of its own.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The token's `action` has to be this value.
    #[must_use]
    pub fn expect_action(mut self, action: impl Into<String>) -> Self {
        self.expect = self.expect.action(action);
        self
    }

    /// The token's `hostname` has to be this one, or one added by another call. This replaces the
    /// `TURNSTILE_HOSTNAMES` setting for this rule.
    #[must_use]
    pub fn expect_hostname(mut self, hostname: impl Into<String>) -> Self {
        self.expect = self.expect.hostname(hostname);
        self
    }

    /// The token's `cdata` has to be this value.
    #[must_use]
    pub fn expect_cdata(mut self, cdata: impl Into<String>) -> Self {
        self.expect = self.expect.cdata(cdata);
        self
    }

    /// The messages for this rule, in place of the configured ones. PHP: a route that shows another
    /// language's published translations.
    #[must_use]
    pub fn with_messages(mut self, messages: Messages) -> Self {
        self.messages = Some(messages);
        self
    }

    /// Send the visitor's address to Cloudflare for this rule, in place of the
    /// `TURNSTILE_SEND_REMOTE_IP` setting.
    #[must_use]
    pub fn send_remote_ip(mut self, send: bool) -> Self {
        self.send_remote_ip = Some(send);
        self
    }

    /// Overrides the validation message for this rule.
    #[must_use]
    pub fn message(self, message: impl Into<String>) -> Rule {
        Rule::custom(self).message(message)
    }
}

impl From<Turnstile> for Rule {
    fn from(rule: Turnstile) -> Self {
        Self::custom(rule)
    }
}

impl ValidationRule for Turnstile {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        let client = (*laravel::resolve::<TurnstileClient>().await?).clone();
        let messages = self
            .messages
            .clone()
            .unwrap_or_else(|| client.config().effective_messages());

        // A missing field is what Cloudflare's `missing-input-response` means. A value that is
        // present but not a string, such as the `null` and arrays PHP throws a TypeError on, is an
        // invalid token.
        let Some(raw) = field.value else {
            return Err(field.reject(messages.missing_input_response.as_ref()));
        };
        let Some(token) = raw.as_str() else {
            return Err(field.reject(messages.invalid_input_response.as_ref()));
        };
        let token = token.to_owned();

        // The address comes from the framework's request, which has already applied the trusted
        // proxies. Without a request, or when it is unspecified, none is sent.
        // A token of only whitespace is no token, as the framework's `blank` reads it.
        if token.trim().is_empty() {
            return Err(field.reject(messages.missing_input_response.as_ref()));
        }
        // A token that is not printable ASCII or is over 2048 bytes fails here, and nothing is sent.
        let mut request = SiteverifyRequest::new(token)
            .map_err(|_| field.reject(messages.invalid_input_response.as_ref()))?;
        // The address comes from the framework's request, which has applied the trusted proxies.
        // When the server does not know the peer it is the unspecified address, and none is sent.
        if self.send_remote_ip.unwrap_or(client.config().send_remote_ip)
            && let Ok(request_of_field) = field.request("turnstile")
        {
            let ip = request_of_field.ip();
            if !ip.is_unspecified() {
                request = request.with_remote_ip(ip);
            }
        }

        match client.verify_with(request, &self.expect).await {
            Ok(_) => Ok(()),
            Err(rejection) => {
                let code = rejection.error_code();
                if code.is_some_and(laravel_rust_turnstile_core::ErrorCode::is_configuration_error) {
                    tracing::error!(code = ?code, "turnstile: the secret key is missing or wrong");
                } else {
                    tracing::debug!(?rejection, "turnstile: token rejected");
                }
                Err(field.reject(rejection.message(&messages)))
            }
        }
    }

    fn implicit(&self) -> bool {
        true
    }
}
