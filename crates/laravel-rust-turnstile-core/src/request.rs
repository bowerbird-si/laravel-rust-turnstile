//! The request to `siteverify`. PHP: the form `Client::siteverify()` posts.

use std::fmt;
use std::net::IpAddr;

use serde::Serialize;
use serde::ser::SerializeMap;

use crate::keys::SecretKey;
use crate::{Error, MAX_IDEMPOTENCY_KEY_BYTES, MAX_TOKEN_BYTES};

/// A verified token, and what else to send with it.
///
/// PHP sends only `secret` and `response`. `remoteip` and `idempotency_key` are Cloudflare's other
/// two parameters.
///
/// ```
/// use laravel_rust_turnstile_core::{SiteverifyRequest, DUMMY_TOKEN};
///
/// let request = SiteverifyRequest::new(DUMMY_TOKEN)
///     .unwrap()
///     .with_idempotency_key("6f1c1b2e-4d0a-4c1e-9a4b-000000000001")
///     .unwrap();
/// assert_eq!(request.token(), DUMMY_TOKEN);
/// ```
#[derive(Clone, PartialEq, Eq)]
pub struct SiteverifyRequest {
    token: String,
    remote_ip: Option<IpAddr>,
    idempotency_key: Option<String>,
}

impl SiteverifyRequest {
    /// A request for `token`, checked before it goes on the wire.
    ///
    /// A token is 1 to [`MAX_TOKEN_BYTES`] bytes of printable ASCII. Anything else cannot be a
    /// Turnstile token, so it is rejected here instead of being sent: no request is made for it.
    ///
    /// For borrowed text, [`Self::from_token`] validates before allocating.
    ///
    /// # Errors
    ///
    /// [`Error::MissingToken`] when `token` is empty, and [`Error::InvalidToken`] when it is too
    /// long or not printable ASCII.
    pub fn new(token: impl Into<String>) -> Result<Self, Error> {
        let token = token.into();
        validate_token(&token)?;
        Ok(Self {
            token,
            remote_ip: None,
            idempotency_key: None,
        })
    }

    /// Build a request from borrowed text, copying the token only after validation.
    ///
    /// PHP: the `response` parameter to `Client::siteverify()`.
    ///
    /// ```
    /// use laravel_rust_turnstile_core::SiteverifyRequest;
    ///
    /// let request = SiteverifyRequest::from_token("a-token").unwrap();
    /// assert_eq!(request.token(), "a-token");
    /// ```
    ///
    /// # Errors
    ///
    /// The same errors as [`Self::new`].
    pub fn from_token(token: &str) -> Result<Self, Error> {
        validate_token(token)?;
        Ok(Self {
            token: token.to_owned(),
            remote_ip: None,
            idempotency_key: None,
        })
    }

    /// The token, as it will be sent.
    #[must_use]
    pub fn token(&self) -> &str {
        &self.token
    }

    /// The `idempotency_key` that will be sent, when one is set.
    #[must_use]
    pub fn idempotency_key(&self) -> Option<&str> {
        self.idempotency_key.as_deref()
    }

    /// Send the visitor's address as `remoteip`. Cloudflare uses it as a hint.
    #[must_use]
    pub fn with_remote_ip(mut self, ip: IpAddr) -> Self {
        self.remote_ip = Some(ip);
        self
    }

    /// Send an `idempotency_key`, so a retried request is not reported as a reused token.
    ///
    /// Cloudflare asks for a UUID, so `key` has to be one in its hyphenated form: five groups of
    /// hexadecimal digits, 8, 4, 4, 4 and 12 long. The Laravel adapter makes one itself when a
    /// verification gets more than one attempt and none was set here.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidIdempotencyKey`] when `key` is not a UUID.
    pub fn with_idempotency_key(mut self, key: impl Into<String>) -> Result<Self, Error> {
        let key = key.into();
        if !is_uuid(&key) {
            return Err(Error::InvalidIdempotencyKey);
        }
        self.idempotency_key = Some(key);
        Ok(self)
    }

    /// The form body, borrowing the secret so no second copy of it is made.
    #[must_use]
    #[doc(hidden)]
    pub fn form<'a>(&'a self, secret: &'a SecretKey) -> SiteverifyForm<'a> {
        SiteverifyForm {
            request: self,
            secret,
        }
    }
}

fn validate_token(token: &str) -> Result<(), Error> {
    if token.is_empty() {
        return Err(Error::MissingToken);
    }
    if token.len() > MAX_TOKEN_BYTES || !token.bytes().all(|byte| byte.is_ascii_graphic()) {
        return Err(Error::InvalidToken);
    }
    Ok(())
}

/// Whether `text` is a UUID in its hyphenated form: 8, 4, 4, 4 and 12 hexadecimal digits, in
/// that order and separated by `-`. That is [`MAX_IDEMPOTENCY_KEY_BYTES`] bytes.
fn is_uuid(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == MAX_IDEMPOTENCY_KEY_BYTES
        && bytes.iter().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => *byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        })
}

impl fmt::Debug for SiteverifyRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // A token is the visitor's proof; keep it out of logs.
        f.debug_struct("SiteverifyRequest")
            .field("token", &format!("{} bytes", self.token.len()))
            .field("remote_ip", &self.remote_ip)
            .field("idempotency_key", &self.idempotency_key)
            .finish()
    }
}

/// The `application/x-www-form-urlencoded` body of a [`SiteverifyRequest`].
///
/// It serializes in the order Cloudflare documents: `secret`, `response`, `remoteip`,
/// `idempotency_key`, each present only when set.
#[derive(Clone, Copy)]
#[doc(hidden)]
pub struct SiteverifyForm<'a> {
    request: &'a SiteverifyRequest,
    secret: &'a SecretKey,
}

impl Serialize for SiteverifyForm<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let remote_ip = self.request.remote_ip;
        let idempotency_key = self.request.idempotency_key.as_deref();
        let len = 2 + usize::from(remote_ip.is_some()) + usize::from(idempotency_key.is_some());
        let mut map = serializer.serialize_map(Some(len))?;
        map.serialize_entry("secret", self.secret.expose_secret())?;
        map.serialize_entry("response", &self.request.token)?;
        if let Some(ip) = remote_ip {
            map.serialize_entry("remoteip", &ip.to_string())?;
        }
        if let Some(key) = idempotency_key {
            map.serialize_entry("idempotency_key", key)?;
        }
        map.end()
    }
}

impl fmt::Debug for SiteverifyForm<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SiteverifyForm")
            .field("secret", &"SecretKey(<redacted>)")
            .field("response", &format!("{} bytes", self.request.token.len()))
            .field("remote_ip", &self.request.remote_ip)
            .field("idempotency_key", &self.request.idempotency_key)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_keys;

    fn secret() -> SecretKey {
        SecretKey::new(test_keys::SECRET_KEY_PASSES).unwrap()
    }

    #[test]
    fn token_bounds_match_cloudflare() {
        assert_eq!(
            SiteverifyRequest::new(""),
            Err(Error::MissingToken),
            "case validation_input_blank"
        );
        let max = "a".repeat(MAX_TOKEN_BYTES);
        assert!(
            SiteverifyRequest::new(max).is_ok(),
            "case validation_input_max_2048"
        );
        let over = "a".repeat(MAX_TOKEN_BYTES + 1);
        assert_eq!(
            SiteverifyRequest::new(over),
            Err(Error::InvalidToken),
            "case validation_input_overlong_2049"
        );
    }

    #[test]
    fn borrowed_tokens_have_the_same_validation_and_contents_as_owned_tokens() {
        let max = "a".repeat(MAX_TOKEN_BYTES);
        let oversized = "a".repeat(MAX_TOKEN_BYTES * 512);

        assert_eq!(SiteverifyRequest::from_token(&max).unwrap().token(), max);
        assert_eq!(SiteverifyRequest::from_token(""), Err(Error::MissingToken));
        for token in [oversized.as_str(), "a b", "a\t", "tökén"] {
            assert_eq!(SiteverifyRequest::from_token(token), Err(Error::InvalidToken));
        }
    }

    #[test]
    fn non_ascii_and_control_characters_are_not_sent() {
        assert_eq!(
            SiteverifyRequest::new("t\u{f8}k\u{e9}n"),
            Err(Error::InvalidToken),
            "case siteverify_unicode_token"
        );
        assert_eq!(
            SiteverifyRequest::new("a\tb\nc\r\0d\u{b}e"),
            Err(Error::InvalidToken),
            "case siteverify_control_char_token"
        );
        assert!(SiteverifyRequest::new("0.AbC-d_Ef.123").is_ok());
    }

    /// The form as JSON text: `serialize_map` writes its entries in call order.
    fn form_json(request: &SiteverifyRequest) -> String {
        serde_json::to_string(&request.form(&secret())).unwrap()
    }

    #[test]
    fn form_has_secret_and_response_in_that_order() {
        let json = form_json(&SiteverifyRequest::new("tok").unwrap());
        assert_eq!(
            json,
            format!(
                r#"{{"secret":"{}","response":"tok"}}"#,
                test_keys::SECRET_KEY_PASSES
            )
        );
    }

    #[test]
    fn form_adds_only_the_fields_that_are_set() {
        let request = SiteverifyRequest::new("tok")
            .unwrap()
            .with_remote_ip("192.0.2.1".parse().unwrap())
            .with_idempotency_key("6f1c1b2e-4d0a-4c1e-9a4b-000000000001")
            .unwrap();
        assert_eq!(
            form_json(&request),
            format!(
                r#"{{"secret":"{}","response":"tok","remoteip":"192.0.2.1","idempotency_key":"6f1c1b2e-4d0a-4c1e-9a4b-000000000001"}}"#,
                test_keys::SECRET_KEY_PASSES
            )
        );
        // A key that was set is replaced, not repeated.
        let replaced = request
            .clone()
            .with_idempotency_key("00000000-0000-0000-0000-000000000000")
            .unwrap();
        assert_eq!(form_json(&replaced).matches("idempotency_key").count(), 1);
    }

    #[test]
    fn an_idempotency_key_is_a_uuid() {
        let key = |key: &str| SiteverifyRequest::new("tok").unwrap().with_idempotency_key(key);
        for good in [
            "6f1c1b2e-4d0a-4c1e-9a4b-000000000001",
            "00000000-0000-0000-0000-000000000000",
            // Either case of a hexadecimal digit, as a UUID may be written.
            "6F1C1B2E-4D0A-4C1E-9A4B-000000000001",
        ] {
            assert_eq!(key(good).unwrap().idempotency_key(), Some(good), "{good}");
        }
        // Anything else is not a UUID, whatever its length.
        let thirty_six = "k".repeat(MAX_IDEMPOTENCY_KEY_BYTES);
        let thirty_seven = "k".repeat(MAX_IDEMPOTENCY_KEY_BYTES + 1);
        for bad in [
            "",
            thirty_six.as_str(),
            thirty_seven.as_str(),
            "6f1c1b2e4d0a4c1e9a4b000000000001",
            "6f1c1b2e-4d0a-4c1e-9a4b-00000000001",
            "6f1c1b2e-4d0a-4c1e-9a4b-0000000000011",
            "6f1c1b2e_4d0a_4c1e_9a4b_000000000001",
            "6f1c1b2e-4d0a-4c1e-9a4b-00000000000g",
            "{6f1c1b2e-4d0a-4c1e-9a4b-000000000001}",
            "urn:uuid:6f1c1b2e-4d0a-4c1e-9a4b-000000000001",
        ] {
            assert_eq!(key(bad), Err(Error::InvalidIdempotencyKey), "{bad}");
        }
    }

    #[test]
    fn debug_shows_neither_the_token_nor_the_secret() {
        let request = SiteverifyRequest::new("s3cret-token").unwrap();
        let debug = format!("{:?}", request.form(&SecretKey::new("s3cret-key").unwrap()));
        assert!(!debug.contains("s3cret-token"));
        assert!(!debug.contains("s3cret-key"));
    }
}
