//! Reading Cloudflare's reply, and checking it against what the application expects.

use std::collections::BTreeSet;
use std::fmt;

use serde_json::{Number, Value};

use crate::{Error, ErrorCode, MAX_RESPONSE_BYTES, Messages};
use serde::Deserializer;

/// Cloudflare's answer to a `siteverify` request.
///
/// PHP: `Responses\SiteverifyResponse`, which keeps `success` and `error-codes`. This type also
/// keeps the fields Cloudflare sends with a success (`hostname`, `action`, `cdata`, `challenge_ts`,
/// `metadata`), so an application can check that the token is the one it expects.
///
/// The only way in from the wire is [`parse`](Self::parse), which is strict, so a reply that does not
/// look like a `siteverify` reply cannot become a success.
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use = "a siteverify response says whether the token passed: check it"]
pub struct SiteverifyResponse {
    success: bool,
    error_codes: Vec<ErrorCode>,
    /// Set on a pass that carries no claims because a test made it. Claim checks do not apply
    /// to it. Nothing read from the wire ever sets this.
    unclaimed: bool,
    hostname: Option<String>,
    action: Option<String>,
    cdata: Option<String>,
    challenge_ts: Option<String>,
    metadata: Option<Value>,
}

impl SiteverifyResponse {
    /// A passing response, as Cloudflare sends it. PHP: `SiteverifyResponse::success()`.
    pub fn success() -> Self {
        Self {
            success: true,
            error_codes: Vec::new(),
            unclaimed: false,
            hostname: None,
            action: None,
            cdata: None,
            challenge_ts: None,
            metadata: None,
        }
    }

    /// A failing response with these codes, in this order. PHP: `SiteverifyResponse::failure($codes)`.
    pub fn failure<I, C>(error_codes: I) -> Self
    where
        I: IntoIterator<Item = C>,
        C: Into<ErrorCode>,
    {
        Self {
            success: false,
            error_codes: error_codes.into_iter().map(Into::into).collect(),
            ..Self::success()
        }
    }

    /// A pass for a test, which carries no claims. A check against expectations accepts it
    /// whatever it expects, as a test double should.
    pub fn unclaimed_pass() -> Self {
        Self {
            unclaimed: true,
            ..Self::success()
        }
    }

    /// The failure this crate uses when it could not get an answer: `internal-error`.
    ///
    /// PHP: what `Client::siteverify()` returns after a connection error or a non-200 reply.
    pub fn internal_error() -> Self {
        Self::failure([ErrorCode::InternalError])
    }

    /// Reads a `siteverify` reply from the wire.
    ///
    /// A reply is read only when all of this holds:
    ///
    /// - the status is `200`;
    /// - the body is at most [`MAX_RESPONSE_BYTES`] bytes of UTF-8;
    /// - it is one JSON object with nothing after it, and no key appears twice at any depth;
    /// - `success` is present and is a boolean, and it is not `true` next to a non-empty
    ///   `error-codes`;
    /// - `error-codes`, when present, is an array of strings;
    /// - `hostname`, `action`, `cdata` and `challenge_ts`, when present, are strings or `null`, and
    ///   `metadata` is an object or `null`.
    ///
    /// Any other key is ignored, so a field Cloudflare adds later does not break verification.
    ///
    /// Anything else is an error, and the caller fails closed. In particular, a reply that does not
    /// parse is never a success.
    ///
    /// # Errors
    ///
    /// [`Error::ResponseStatus`], [`Error::ResponseTooLarge`] or [`Error::MalformedResponse`].
    pub fn parse(status: u16, body: &[u8]) -> Result<Self, Error> {
        if status != 200 {
            return Err(Error::ResponseStatus(status));
        }
        if body.len() > MAX_RESPONSE_BYTES {
            return Err(Error::ResponseTooLarge);
        }
        let text = std::str::from_utf8(body).map_err(|_| Error::MalformedResponse)?;
        let mut de = serde_json::Deserializer::from_str(text);
        let response = de
            .deserialize_map(ResponseVisitor)
            .map_err(|_| Error::MalformedResponse)?;
        // One object, and nothing after it.
        de.end().map_err(|_| Error::MalformedResponse)?;
        // A passing reply has no codes: "success": true next to error codes is not a shape
        // Cloudflare sends, so it is not read as a pass.
        if response.success && !response.error_codes.is_empty() {
            return Err(Error::MalformedResponse);
        }
        Ok(response)
    }

    /// Whether the token passed.
    #[must_use]
    pub fn is_success(&self) -> bool {
        self.success
    }

    /// The codes Cloudflare sent, in their order.
    #[must_use]
    pub fn error_codes(&self) -> &[ErrorCode] {
        &self.error_codes
    }

    /// The hostname the challenge was solved on.
    #[must_use]
    pub fn hostname(&self) -> Option<&str> {
        self.hostname.as_deref()
    }

    /// The widget's `data-action`, when the application set one.
    #[must_use]
    pub fn action(&self) -> Option<&str> {
        self.action.as_deref()
    }

    /// The widget's `data-cdata`, when the application set one.
    #[must_use]
    pub fn cdata(&self) -> Option<&str> {
        self.cdata.as_deref()
    }

    /// When the challenge was solved, as an ISO 8601 timestamp.
    #[must_use]
    pub fn challenge_ts(&self) -> Option<&str> {
        self.challenge_ts.as_deref()
    }

    /// Cloudflare's `metadata` object, when it sent one.
    #[must_use]
    pub fn metadata(&self) -> Option<&Value> {
        self.metadata.as_ref()
    }

    /// Checks a successful response against `expect`.
    ///
    /// A response that did not pass is rejected whatever its codes say, so a failure with no codes
    /// cannot slip through as a success.
    ///
    /// # Errors
    ///
    /// [`Rejection::Failed`] when the token did not pass, and the other variants when a claim the
    /// application expects is missing or different.
    pub fn check(&self, expect: &Expectations) -> Result<&Self, Rejection> {
        if !self.success {
            return Err(Rejection::Failed(self.error_codes.clone()));
        }
        if self.unclaimed {
            return Ok(self);
        }
        expect.check(self)?;
        Ok(self)
    }
}

impl serde::Serialize for SiteverifyResponse {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut state = serializer.serialize_struct("SiteverifyResponse", 2)?;
        serde::ser::SerializeStruct::serialize_field(&mut state, "success", &self.success)?;
        serde::ser::SerializeStruct::serialize_field(&mut state, "error-codes", &self.error_codes)?;
        serde::ser::SerializeStruct::end(state)
    }
}

/// A JSON tree that refuses an object in which a key appears twice, at any depth.
///
/// `serde_json::Value` lets a repeated key override the one before it. A reply that gives one key
/// two readings is not well formed, so none of it is read.
struct Strict(Value);

impl<'de> serde::Deserialize<'de> for Strict {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct Tree;

        impl<'de> serde::de::Visitor<'de> for Tree {
            type Value = Strict;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("any JSON value")
            }

            fn visit_unit<E>(self) -> Result<Strict, E>
            where
                E: serde::de::Error,
            {
                Ok(Strict(Value::Null))
            }

            fn visit_none<E>(self) -> Result<Strict, E>
            where
                E: serde::de::Error,
            {
                Ok(Strict(Value::Null))
            }

            fn visit_some<D>(self, deserializer: D) -> Result<Strict, D::Error>
            where
                D: serde::Deserializer<'de>,
            {
                serde::Deserialize::deserialize(deserializer)
            }

            fn visit_bool<E>(self, value: bool) -> Result<Strict, E>
            where
                E: serde::de::Error,
            {
                Ok(Strict(Value::Bool(value)))
            }

            fn visit_i64<E>(self, value: i64) -> Result<Strict, E>
            where
                E: serde::de::Error,
            {
                Ok(Strict(Value::Number(value.into())))
            }

            fn visit_u64<E>(self, value: u64) -> Result<Strict, E>
            where
                E: serde::de::Error,
            {
                Ok(Strict(Value::Number(value.into())))
            }

            fn visit_f64<E>(self, value: f64) -> Result<Strict, E>
            where
                E: serde::de::Error,
            {
                Ok(Strict(Number::from_f64(value).map_or(Value::Null, Value::Number)))
            }

            fn visit_str<E>(self, value: &str) -> Result<Strict, E>
            where
                E: serde::de::Error,
            {
                Ok(Strict(Value::String(value.to_owned())))
            }

            fn visit_string<E>(self, value: String) -> Result<Strict, E>
            where
                E: serde::de::Error,
            {
                Ok(Strict(Value::String(value)))
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<Strict, A::Error>
            where
                A: serde::de::SeqAccess<'de>,
            {
                let mut items = Vec::new();
                while let Some(Strict(item)) = seq.next_element::<Strict>()? {
                    items.push(item);
                }
                Ok(Strict(Value::Array(items)))
            }

            fn visit_map<A>(self, mut map: A) -> Result<Strict, A::Error>
            where
                A: serde::de::MapAccess<'de>,
            {
                /// The key `serde_json` gives a number it delivers as a map.
                const NUMBER_TOKEN: &str = "$serde_json::private::Number";

                let mut seen = BTreeSet::new();
                let mut object = serde_json::Map::new();
                while let Some(key) = map.next_key::<String>()? {
                    if seen.is_empty() && key == NUMBER_TOKEN {
                        // With `serde_json`'s `arbitrary_precision` feature on, which any crate in
                        // a build can turn on, a number arrives here as a map with this one key
                        // and the number's text as its value. It is read back as the number it
                        // stands for, so a reply reads the same in every build. Read as an
                        // object, a number passed for a well-typed `metadata`.
                        let digits: String = map.next_value()?;
                        let number = serde_json::from_str::<Number>(&digits)
                            .map_err(|_| serde::de::Error::custom("a number could not be read"))?;
                        return Ok(Strict(Value::Number(number)));
                    }
                    if !seen.insert(key.clone()) {
                        return Err(serde::de::Error::custom(format_args!(
                            "the key `{key}` appears twice"
                        )));
                    }
                    let Strict(value) = map.next_value::<Strict>()?;
                    object.insert(key, value);
                }
                Ok(Strict(Value::Object(object)))
            }
        }

        deserializer.deserialize_any(Tree)
    }
}

/// Reads the reply's object key by key.
///
/// The map is walked by hand, instead of derived, for two checks `serde_json` does not make: a key
/// that appears twice is an error rather than a silent override, and `success` has to be a boolean.
struct ResponseVisitor;

impl<'de> serde::de::Visitor<'de> for ResponseVisitor {
    type Value = SiteverifyResponse;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a siteverify response object")
    }

    fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut seen = BTreeSet::new();
        let mut success = None;
        let mut error_codes = None;
        let mut hostname = None;
        let mut action = None;
        let mut cdata = None;
        let mut challenge_ts = None;
        let mut metadata = None;

        while let Some(key) = map.next_key::<String>()? {
            if !seen.insert(key.clone()) {
                return Err(serde::de::Error::custom(format_args!(
                    "the key `{key}` appears twice"
                )));
            }
            let Strict(value) = map.next_value()?;
            match key.as_str() {
                "success" => success = Some(value),
                "error-codes" => error_codes = Some(value),
                "hostname" => hostname = Some(value),
                "action" => action = Some(value),
                "cdata" => cdata = Some(value),
                "challenge_ts" => challenge_ts = Some(value),
                "metadata" => metadata = Some(value),
                // A key this crate does not know. Cloudflare may add one; it cannot change the
                // verdict, which comes from success alone.
                _ => {}
            }
        }

        let success = match success {
            Some(Value::Bool(success)) => success,
            Some(_) => return Err(serde::de::Error::custom("`success` is not a boolean")),
            None => return Err(serde::de::Error::missing_field("success")),
        };
        let error_codes = match error_codes {
            None => Vec::new(),
            Some(Value::Array(codes)) => codes
                .into_iter()
                .map(|code| match code {
                    Value::String(code) => Ok(ErrorCode::from(code)),
                    _ => Err(serde::de::Error::custom(
                        "`error-codes` has an entry that is not a string",
                    )),
                })
                .collect::<Result<Vec<_>, _>>()?,
            Some(_) => return Err(serde::de::Error::custom("`error-codes` is not an array")),
        };
        let hostname = optional_string(hostname, "hostname")?;
        let action = optional_string(action, "action")?;
        let cdata = optional_string(cdata, "cdata")?;
        let challenge_ts = optional_string(challenge_ts, "challenge_ts")?;
        let metadata = match metadata {
            None | Some(Value::Null) => None,
            Some(value @ Value::Object(_)) => Some(value),
            Some(_) => return Err(serde::de::Error::custom("`metadata` is not an object")),
        };

        Ok(SiteverifyResponse {
            success,
            error_codes,
            unclaimed: false,
            hostname,
            action,
            cdata,
            challenge_ts,
            metadata,
        })
    }
}

fn optional_string<E: serde::de::Error>(value: Option<Value>, field: &str) -> Result<Option<String>, E> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => Ok(Some(value)),
        Some(_) => Err(E::custom(format_args!("`{field}` is not a string"))),
    }
}

/// What a token has to show besides passing: its `hostname`, `action` and `cdata`.
///
/// Each is optional. When one is set, the response has to carry the same value, or it is rejected.
/// Checking these makes a token minted for another page or another site useless here.
///
/// ```
/// use laravel_rust_turnstile_core::Expectations;
///
/// let expect = Expectations::new().action("login").hostname("example.com");
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Expectations {
    action: Option<String>,
    hostnames: BTreeSet<String>,
    cdata: Option<String>,
}

impl Expectations {
    /// No expectations: any passing token is accepted.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The token's `action` must equal `action`, exactly.
    #[must_use]
    pub fn action(mut self, action: impl Into<String>) -> Self {
        self.action = Some(action.into());
        self
    }

    /// The token's `hostname` must equal `hostname`, or one added by another call.
    ///
    /// Hostnames compare without regard to ASCII case, as hostnames do.
    #[must_use]
    pub fn hostname(mut self, hostname: impl Into<String>) -> Self {
        self.hostnames.insert(hostname.into().to_ascii_lowercase());
        self
    }

    /// The token's `cdata` must equal `cdata`, exactly.
    #[must_use]
    pub fn cdata(mut self, cdata: impl Into<String>) -> Self {
        self.cdata = Some(cdata.into());
        self
    }

    /// Whether no expectation is set, so every passing token is accepted.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.action.is_none() && self.hostnames.is_empty() && self.cdata.is_none()
    }

    /// Whether a hostname was added with [`hostname`](Self::hostname). When none was, a caller
    /// adds its own configured hostnames rather than replacing them.
    #[must_use]
    pub fn names_hostname(&self) -> bool {
        !self.hostnames.is_empty()
    }

    /// These expectations together with the hostnames of `other`, for a caller that has hostnames
    /// configured and is handed a rule's expectations: the rule's action and cdata, and both
    /// hostname lists unless the rule names a hostname of its own.
    #[must_use]
    pub fn or_hostnames_from(&self, other: &Expectations) -> Expectations {
        if self.names_hostname() {
            self.clone()
        } else {
            Expectations {
                action: self.action.clone(),
                hostnames: other.hostnames.clone(),
                cdata: self.cdata.clone(),
            }
        }
    }

    fn check(&self, response: &SiteverifyResponse) -> Result<(), Rejection> {
        if let Some(action) = &self.action
            && response.action.as_deref() != Some(action)
        {
            return Err(Rejection::Action {
                expected: action.clone(),
            });
        }
        if !self.hostnames.is_empty()
            && !response
                .hostname
                .as_deref()
                .is_some_and(|hostname| self.hostnames.contains(&hostname.to_ascii_lowercase()))
        {
            return Err(Rejection::Hostname);
        }
        if let Some(cdata) = &self.cdata
            && response.cdata.as_deref() != Some(cdata)
        {
            return Err(Rejection::Cdata);
        }
        Ok(())
    }
}

/// Why a response was rejected.
#[derive(Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum Rejection {
    /// The token did not pass. The codes are Cloudflare's, possibly empty.
    #[error("Turnstile rejected the token")]
    Failed(Vec<ErrorCode>),
    /// The token's `action` is not the expected one.
    #[error("the token's action is not the expected one")]
    Action {
        /// The action the application expected.
        expected: String,
    },
    /// The token's `hostname` is not one of the expected ones.
    #[error("the token's hostname is not one of the expected ones")]
    Hostname,
    /// The token's `cdata` is not the expected one. The value is not shown: it is often a session id.
    #[error("the token's cdata is not the expected one")]
    Cdata,
}

impl fmt::Debug for Rejection {
    /// Shows the kind of rejection and the codes Cloudflare documents. An unknown code is shown
    /// as `Unknown(..)`, and the action the application expected is not shown, so a log line
    /// carries neither text from the reply nor the application's own.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Failed(codes) => f.debug_tuple("Failed").field(&Codes(codes)).finish(),
            Self::Action { .. } => f.write_str("Action { expected: .. }"),
            Self::Hostname => f.write_str("Hostname"),
            Self::Cdata => f.write_str("Cdata"),
        }
    }
}

/// A rejection's codes, each as its own `Debug` shows it but an unknown one, which is only named.
struct Codes<'a>(&'a [ErrorCode]);

impl fmt::Debug for Codes<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut list = f.debug_list();
        for code in self.0 {
            list.entry(&Shown(code));
        }
        list.finish()
    }
}

/// One code of a rejection. An unknown one is text from the reply, so only its kind is written.
struct Shown<'a>(&'a ErrorCode);

impl fmt::Debug for Shown<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            ErrorCode::Unknown(_) => f.write_str("Unknown(..)"),
            known => fmt::Debug::fmt(known, f),
        }
    }
}

impl Rejection {
    /// The first of Cloudflare's codes, when it sent one.
    #[must_use]
    pub fn error_code(&self) -> Option<&ErrorCode> {
        match self {
            Self::Failed(codes) => codes.first(),
            _ => None,
        }
    }

    /// The message for this rejection. It is the first code's message, and `unexpected` when there is
    /// no code.
    ///
    /// PHP: `Rules\Turnstile::validate()` reports one message per code. A caller that can show
    /// several messages reads them from [`error_codes`](SiteverifyResponse::error_codes) itself.
    #[must_use]
    pub fn message<'a>(&self, messages: &'a Messages) -> &'a str {
        self.error_code()
            .map_or(&messages.unexpected, |code| messages.for_code(code))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Locale, MAX_RESPONSE_BYTES, Messages};

    fn ok(body: &str) -> Result<SiteverifyResponse, Error> {
        SiteverifyResponse::parse(200, body.as_bytes())
    }

    #[test]
    fn reads_a_pass() {
        // siteverify_success_minimal, siteverify_success_full_metadata
        let response = ok(r#"{"success":true,"error-codes":[]}"#).unwrap();
        assert!(response.is_success());
        assert_eq!(
            serde_json::to_string(&response).unwrap(),
            r#"{"success":true,"error-codes":[]}"#
        );

        let response = ok(
            r#"{"success":true,"challenge_ts":"2026-12-04T12:00:00.000Z","hostname":"example.com","error-codes":[],"action":"login","cdata":"session-123","metadata":{"ephemeral_id":"x:9f78e0ed210960d7693b167e"}}"#,
        )
        .unwrap();
        assert_eq!(response.hostname(), Some("example.com"));
        assert_eq!(response.action(), Some("login"));
        assert_eq!(response.cdata(), Some("session-123"));
        assert_eq!(response.challenge_ts(), Some("2026-12-04T12:00:00.000Z"));
        assert_eq!(
            response.metadata().unwrap()["ephemeral_id"],
            "x:9f78e0ed210960d7693b167e"
        );
    }

    #[test]
    fn reads_a_failure_with_codes_in_order() {
        // siteverify_failure_invalid_response, siteverify_failure_multiple_codes
        let response =
            ok(r#"{"success":false,"error-codes":["missing-input-secret","bad-request"]}"#).unwrap();
        assert_eq!(
            response.error_codes(),
            [ErrorCode::MissingInputSecret, ErrorCode::BadRequest]
        );
        assert_eq!(
            ok(r#"{"success":false,"error-codes":["timeout-or-duplicate"]}"#)
                .unwrap()
                .error_codes(),
            [ErrorCode::TimeoutOrDuplicate]
        );
        assert_eq!(
            ok(r#"{"success":false,"error-codes":["custom-unknown-code"]}"#)
                .unwrap()
                .error_codes(),
            [ErrorCode::Unknown("custom-unknown-code".into())]
        );
    }

    #[test]
    fn a_failure_without_codes_is_a_failure() {
        // siteverify_failure_empty_error_codes, siteverify_failure_missing_error_codes
        for body in [r#"{"success":false,"error-codes":[]}"#, r#"{"success":false}"#] {
            let response = ok(body).unwrap();
            assert!(!response.is_success());
            assert!(response.error_codes().is_empty());
        }
    }

    #[test]
    fn a_number_that_arrives_as_a_map_stays_a_number() {
        // Not a fixture case. With `serde_json`'s `arbitrary_precision` feature on, a number is
        // delivered to a visitor as a map with one key, the number's text as its value.
        let Strict(value) =
            serde_json::from_str::<Strict>(r#"{"$serde_json::private::Number":"1.5"}"#).unwrap();
        assert_eq!(value.as_f64(), Some(1.5));
        // Only that one entry, and only a number's text.
        assert!(serde_json::from_str::<Strict>(r#"{"$serde_json::private::Number":"x"}"#).is_err());
        assert!(
            serde_json::from_str::<Strict>(r#"{"$serde_json::private::Number":"1","success":true}"#).is_err()
        );
        // So a number is never taken for an object, whatever features the build has.
        assert_eq!(
            ok(r#"{"success":false,"metadata":1.5}"#),
            Err(Error::MalformedResponse)
        );
        let response = ok(r#"{"success":false,"metadata":{"ratio":1.5}}"#).unwrap();
        let ratio = response
            .metadata()
            .and_then(|m| m.get("ratio"))
            .and_then(Value::as_f64);
        assert_eq!(ratio, Some(1.5));
    }

    #[test]
    fn anything_but_a_boolean_true_is_not_a_pass() {
        // siteverify_strict_bool_*, siteverify_wrong_case_key
        for body in [
            r#"{"success":"true","error-codes":[]}"#,
            r#"{"success":1,"error-codes":[]}"#,
            r#"{"success":null,"error-codes":[]}"#,
            r#"{"error-codes":[]}"#,
            r#"{"Success":true,"error-codes":[]}"#,
            r#"{"success":{}}"#,
            r#"{"success":[]}"#,
        ] {
            assert_eq!(ok(body), Err(Error::MalformedResponse), "{body}");
        }
    }

    #[test]
    fn an_unreadable_reply_is_an_error() {
        // siteverify_malformed_json, siteverify_empty_body_200, siteverify_trailing_json,
        // siteverify_json_array_body, siteverify_invalid_utf8_body
        for body in [
            "not valid json",
            "",
            r#"{"success":true,"error-codes":[]} {"success":false}"#,
            r#"[{"success":true}]"#,
            r#"{"success":true,"error-codes":[]},"#,
            r#""success""#,
            r#"{"success":true"#,
        ] {
            assert_eq!(ok(body), Err(Error::MalformedResponse), "{body}");
        }
        assert_eq!(
            SiteverifyResponse::parse(200, b"{\"success\":true}\xff"),
            Err(Error::MalformedResponse)
        );
    }

    #[test]
    fn a_misshapen_reply_is_an_error() {
        // siteverify_scalar_error_codes, siteverify_object_error_codes,
        // siteverify_error_code_non_string, siteverify_non_empty_metadata_types
        for body in [
            r#"{"success":false,"error-codes":"bad-request"}"#,
            r#"{"success":false,"error-codes":{"a":"bad-request"}}"#,
            r#"{"success":false,"error-codes":[123]}"#,
            r#"{"success":false,"error-codes":[null]}"#,
            r#"{"success":true,"hostname":123}"#,
            r#"{"success":true,"action":["a"]}"#,
            r#"{"success":true,"challenge_ts":true}"#,
            r#"{"success":true,"metadata":"text"}"#,
        ] {
            assert_eq!(ok(body), Err(Error::MalformedResponse), "{body}");
        }
    }

    #[test]
    fn success_next_to_codes_is_not_a_shape_cloudflare_sends() {
        // siteverify_contradictory_success_with_codes
        assert_eq!(
            ok(r#"{"success":true,"error-codes":["bad-request"]}"#),
            Err(Error::MalformedResponse)
        );
        // An empty list is the documented success shape.
        assert!(ok(r#"{"success":true,"error-codes":[]}"#).is_ok());
    }

    #[test]
    fn a_repeated_key_is_an_error() {
        // siteverify_duplicate_success_keys_true, siteverify_duplicate_success_keys_last_false
        for body in [
            r#"{"success":true,"success":true,"error-codes":[]}"#,
            r#"{"\u0073uccess":true,"success":false,"error-codes":[]}"#,
            r#"{"success":true,"hostname":"a","hostname":"b"}"#,
            r#"{"success":true,"extra":1,"extra":2}"#,
        ] {
            assert_eq!(ok(body), Err(Error::MalformedResponse), "{body}");
        }
    }

    #[test]
    fn a_key_this_crate_does_not_know_is_ignored() {
        // Cloudflare may add a field. It cannot change the verdict, so it must not block verification.
        let response = ok(r#"{"success":true,"error-codes":[],"a_field_added_later":{"x":1}}"#).unwrap();
        assert!(response.is_success());
    }

    #[test]
    fn null_optional_fields_read_as_absent() {
        let response = ok(r#"{"success":true,"hostname":null,"action":null,"cdata":null,"challenge_ts":null,"metadata":null}"#)
            .unwrap();
        assert!(response.is_success());
        assert_eq!(response.hostname(), None);
        assert_eq!(response.metadata(), None);
    }

    #[test]
    fn the_body_size_is_bounded() {
        // siteverify_oversized_body
        let padding = "x".repeat(MAX_RESPONSE_BYTES);
        let body = format!(r#"{{"success":true,"error-codes":[],"padding":"{padding}"}}"#);
        assert_eq!(ok(&body), Err(Error::ResponseTooLarge));

        // Just under the cap, and well-formed: read.
        let filler = "x".repeat(MAX_RESPONSE_BYTES - 64);
        let body = format!(r#"{{"success":true,"a":"{filler}"}}"#);
        assert!(body.len() <= MAX_RESPONSE_BYTES);
        assert!(ok(&body).is_ok());
    }

    #[test]
    fn only_status_200_carries_a_verdict() {
        // siteverify_http_201, siteverify_http_400, siteverify_http_500_exhausted
        for status in [201u16, 204, 301, 302, 400, 401, 403, 408, 429, 500, 503, 599] {
            assert_eq!(
                SiteverifyResponse::parse(status, br#"{"success":true}"#),
                Err(Error::ResponseStatus(status))
            );
        }
        assert!(SiteverifyResponse::parse(200, br#"{"success":true}"#).is_ok());
    }

    #[test]
    fn a_deeply_nested_reply_does_not_overflow_the_stack() {
        let deep = format!(
            r#"{{"success":true,"metadata":{}{}}}{}"#,
            "[".repeat(10_000),
            "]".repeat(10_000),
            ""
        );
        let body = deep.as_bytes();
        let too_long = body.len() > MAX_RESPONSE_BYTES;
        let result = SiteverifyResponse::parse(200, &body[..body.len().min(MAX_RESPONSE_BYTES + 1)]);
        assert!(
            matches!(
                result,
                Err(Error::ResponseTooLarge) | Err(Error::MalformedResponse)
            ),
            "too_long={too_long}: {result:?}"
        );
    }

    #[test]
    fn a_test_pass_satisfies_any_expectation() {
        // A fake's pass carries no claims, so it is not held to an action or a hostname.
        let pass = SiteverifyResponse::unclaimed_pass();
        assert!(
            pass.check(
                &Expectations::new()
                    .action("contact")
                    .hostname("example.com")
                    .cdata("s1")
            )
            .is_ok()
        );
        // A pass read from the wire is.
        let wire = ok(r#"{"success":true,"action":"login"}"#).unwrap();
        assert!(wire.check(&Expectations::new().action("contact")).is_err());
        // The flag never reaches the wire in either direction.
        let json = serde_json::to_string(&pass).unwrap();
        assert_eq!(json, r#"{"success":true,"error-codes":[]}"#);
        assert!(!ok(&json).unwrap().unclaimed);
    }

    #[test]
    fn check_fails_closed_without_codes() {
        // validation_fail_empty_error_codes
        let response = SiteverifyResponse::failure(Vec::<ErrorCode>::new());
        assert_eq!(
            response.check(&Expectations::new()),
            Err(Rejection::Failed(vec![]))
        );
        assert_eq!(
            Rejection::Failed(vec![]).message(&Messages::en()),
            Messages::en().unexpected
        );
    }

    #[test]
    fn check_requires_the_expected_claims() {
        let passed =
            ok(r#"{"success":true,"hostname":"Example.com","action":"login","cdata":"s1"}"#).unwrap();

        assert!(passed.check(&Expectations::new()).is_ok());
        assert!(
            passed
                .check(
                    &Expectations::new()
                        .hostname("example.com")
                        .action("login")
                        .cdata("s1")
                )
                .is_ok()
        );
        assert_eq!(
            passed.check(&Expectations::new().action("register")),
            Err(Rejection::Action {
                expected: "register".into()
            })
        );
        assert_eq!(
            passed.check(&Expectations::new().hostname("other.example")),
            Err(Rejection::Hostname)
        );
        assert_eq!(
            passed.check(&Expectations::new().cdata("s2")),
            Err(Rejection::Cdata)
        );

        // A claim that is expected but absent is a rejection, not a pass.
        let bare = ok(r#"{"success":true}"#).unwrap();
        assert_eq!(
            bare.check(&Expectations::new().action("login")),
            Err(Rejection::Action {
                expected: "login".into()
            })
        );
        assert_eq!(
            bare.check(&Expectations::new().hostname("example.com")),
            Err(Rejection::Hostname)
        );
        assert_eq!(
            bare.check(&Expectations::new().cdata("s1")),
            Err(Rejection::Cdata)
        );
    }

    #[test]
    fn the_message_is_the_first_code_s() {
        let messages = Messages::for_locale(Locale::Ar);
        let response =
            ok(r#"{"success":false,"error-codes":["invalid-input-response","bad-request"]}"#).unwrap();
        let rejection = response.check(&Expectations::new()).unwrap_err();
        assert_eq!(
            rejection.message(&messages),
            "الرد المطلوب للتحقق من Captcha غير صالح أو انتهت صلاحيته."
        );
        assert_eq!(
            Rejection::Failed(vec![ErrorCode::Unknown("custom-unknown-code".into())])
                .message(&Messages::en()),
            "An unexpected error occurred."
        );
        // A claim mismatch names no code, so its message is the unexpected one.
        let mismatch = ok(r#"{"success":true,"action":"login"}"#)
            .unwrap()
            .check(&Expectations::new().action("register"))
            .unwrap_err();
        assert_eq!(mismatch.message(&Messages::en()), "An unexpected error occurred.");
    }

    #[test]
    fn the_message_tables_are_the_php_package_s() {
        // translations.json: every catalog entry, both locales.
        let fixtures = include_str!("../../../conformance/fixtures/translations.json");
        let group: serde_json::Value = serde_json::from_str(fixtures).unwrap();
        let cases = group["cases"].as_array().unwrap();
        assert_eq!(cases.len(), 16);
        for case in cases {
            let locale = case["locale"].as_str().unwrap();
            let key = case["key"].as_str().unwrap();
            let expected = case["message"].as_str().unwrap();
            let messages = Messages::for_locale(Locale::for_language(locale));
            let code = ErrorCode::from(key);
            assert_eq!(messages.for_code(&code), expected, "{locale}/{key}");
        }
        // The unknown code's message, in both locales.
        let unknown = ErrorCode::Unknown("no-such-code".into());
        assert_eq!(Messages::en().for_code(&unknown), Messages::en().unexpected);
        assert_eq!(Messages::ar().for_code(&unknown), Messages::ar().unexpected);
    }

    #[test]
    fn a_code_is_the_string_cloudflare_sends() {
        // Known, unknown, in a list and alone: the wire shape is the plain string.
        assert_eq!(
            serde_json::to_string(&ErrorCode::BadRequest).unwrap(),
            r#""bad-request""#
        );
        let unknown = ErrorCode::Unknown("new-code".into());
        assert_eq!(serde_json::to_string(&unknown).unwrap(), r#""new-code""#);
        assert_eq!(
            serde_json::to_string(&SiteverifyResponse::failure(["new-code"])).unwrap(),
            r#"{"success":false,"error-codes":["new-code"]}"#
        );
        // A code Cloudflare adds later reads back unchanged.
        let read: ErrorCode = serde_json::from_str(r#""new-code""#).unwrap();
        assert_eq!(read, unknown);
        let read: ErrorCode = serde_json::from_str(r#""timeout-or-duplicate""#).unwrap();
        assert_eq!(read, ErrorCode::TimeoutOrDuplicate);
    }

    #[test]
    fn serializes_like_php_to_array() {
        // response.to_array fixtures: success and error-codes, in that order
        let json = serde_json::to_string(&SiteverifyResponse::success()).unwrap();
        assert_eq!(json, r#"{"success":true,"error-codes":[]}"#);
        let json = serde_json::to_string(&SiteverifyResponse::failure(["bad-request"])).unwrap();
        assert_eq!(json, r#"{"success":false,"error-codes":["bad-request"]}"#);
    }

    #[test]
    fn a_repeated_key_is_refused_at_any_depth() {
        for body in [
            r#"{"success":true,"metadata":{"a":1,"a":2}}"#,
            // The same key twice as text, and once escaped.
            r#"{"success":true,"metadata":{"a":1,"\u0061":2}}"#,
            r#"{"success":true,"metadata":{"inner":{"a":1,"a":2}}}"#,
            r#"{"success":true,"metadata":{"inner":[{"a":1,"a":2}]}}"#,
            // Inside a key this crate does not read.
            r#"{"success":true,"future":{"a":1,"a":2}}"#,
        ] {
            assert_eq!(ok(body), Err(Error::MalformedResponse), "{body}");
        }
        // The same key in two different objects is two keys.
        let response =
            ok(r#"{"success":true,"metadata":{"a":1,"b":{"a":2}},"future":{"a":3}}"#).expect("well formed");
        assert!(response.is_success());
        assert_eq!(
            response.metadata(),
            Some(&serde_json::json!({ "a": 1, "b": { "a": 2 } }))
        );
    }

    #[test]
    fn debug_shows_neither_the_reply_s_text_nor_the_expected_action() {
        // An unknown code is text from the reply.
        let response =
            ok(r#"{"success":false,"error-codes":["private text from the reply"]}"#).expect("well formed");
        let rejection = response.check(&Expectations::new()).unwrap_err().clone();
        assert_eq!(format!("{rejection:?}"), "Failed([Unknown(..)])");
        // The action the application expected is the application's own.
        let response = ok(r#"{"success":true,"action":"contact"}"#).expect("well formed");
        let rejection = response
            .check(&Expectations::new().action("private expected action"))
            .unwrap_err()
            .clone();
        assert_eq!(format!("{rejection:?}"), "Action { expected: .. }");
        // A documented code is shown, which is what a log needs to be useful.
        let response =
            ok(r#"{"success":false,"error-codes":["invalid-input-response","timeout-or-duplicate"]}"#)
                .expect("well formed");
        let rejection = response.check(&Expectations::new()).unwrap_err();
        assert_eq!(
            format!("{rejection:?}"),
            "Failed([InvalidInputResponse, TimeoutOrDuplicate])"
        );
    }

    #[test]
    fn a_deeply_nested_body_is_refused_without_exhausting_the_stack() {
        // The JSON parser stops at 128 levels of nesting, so that a hostile body cannot exhaust
        // the stack. RUSTSEC-2026-0650 described a way around that limit in serde_json before
        // 1.0.157, with a crafted `$serde_json::private::RawValue` key. These bodies are under
        // the size cap, so the parser meets them, and each has to come back as an error.
        let depth = 30_000;
        let deep_array = format!("{}{}", "[".repeat(depth), "]".repeat(depth));
        assert_eq!(ok(&deep_array), Err(Error::MalformedResponse));

        let crafted_key = format!(r#"{{"success":true,"$serde_json::private::RawValue":{deep_array}}}"#);
        assert_eq!(ok(&crafted_key), Err(Error::MalformedResponse));

        // Each level of this one is 37 bytes, so fewer of them fit under the cap.
        let objects = 1_700;
        let nested_objects = format!(
            "{}{}",
            r#"{"$serde_json::private::RawValue":"#.repeat(objects),
            "\"x\"}".repeat(objects)
        );
        assert!(nested_objects.len() < MAX_RESPONSE_BYTES);
        assert_eq!(ok(&nested_objects), Err(Error::MalformedResponse));
    }
}
