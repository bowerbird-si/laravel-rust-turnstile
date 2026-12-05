//! Error codes and their messages. PHP: `resources/lang/en/errors.php` and `resources/lang/ar/errors.php`.

use std::borrow::Cow;
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Every code Cloudflare documents for `error-codes`, plus the ones it keeps for any other string.
///
/// PHP: the `match` arms in `Rules\Turnstile::validate()`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ErrorCode {
    /// `missing-input-secret`
    MissingInputSecret,
    /// `invalid-input-secret`
    InvalidInputSecret,
    /// `missing-input-response`
    MissingInputResponse,
    /// `invalid-input-response`
    InvalidInputResponse,
    /// `bad-request`
    BadRequest,
    /// `timeout-or-duplicate`
    TimeoutOrDuplicate,
    /// `internal-error`
    InternalError,
    /// Any other code, kept as Cloudflare sent it. Its message is the `unexpected` one.
    Unknown(String),
}

impl ErrorCode {
    /// The code as it appears on the wire.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::MissingInputSecret => "missing-input-secret",
            Self::InvalidInputSecret => "invalid-input-secret",
            Self::MissingInputResponse => "missing-input-response",
            Self::InvalidInputResponse => "invalid-input-response",
            Self::BadRequest => "bad-request",
            Self::TimeoutOrDuplicate => "timeout-or-duplicate",
            Self::InternalError => "internal-error",
            Self::Unknown(code) => code,
        }
    }

    /// Whether the code says the server's secret is missing or wrong, so the application is
    /// misconfigured rather than the visitor at fault.
    #[must_use]
    pub fn is_configuration_error(&self) -> bool {
        matches!(self, Self::MissingInputSecret | Self::InvalidInputSecret)
    }
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl From<&str> for ErrorCode {
    fn from(code: &str) -> Self {
        Self::from_owned(code.to_owned())
    }
}

impl From<String> for ErrorCode {
    fn from(code: String) -> Self {
        Self::from_owned(code)
    }
}

impl FromStr for ErrorCode {
    type Err = std::convert::Infallible;

    fn from_str(code: &str) -> Result<Self, Self::Err> {
        Ok(Self::from_owned(code.to_owned()))
    }
}

impl ErrorCode {
    fn from_owned(code: String) -> Self {
        match code.as_str() {
            "missing-input-secret" => Self::MissingInputSecret,
            "invalid-input-secret" => Self::InvalidInputSecret,
            "missing-input-response" => Self::MissingInputResponse,
            "invalid-input-response" => Self::InvalidInputResponse,
            "bad-request" => Self::BadRequest,
            "timeout-or-duplicate" => Self::TimeoutOrDuplicate,
            "internal-error" => Self::InternalError,
            _ => Self::Unknown(code),
        }
    }
}

/// The code is the string Cloudflare sends, whatever the variant: `"bad-request"`, and
/// `"new-code"` for one this crate does not know.
impl Serialize for ErrorCode {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for ErrorCode {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Self::from(String::deserialize(deserializer)?))
    }
}

/// A locale with messages from the PHP package.
///
/// PHP: the `resources/lang/<locale>/errors.php` folders.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Locale {
    /// English.
    #[default]
    En,
    /// Arabic.
    Ar,
}

impl Locale {
    /// The locale's code.
    #[must_use]
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Ar => "ar",
        }
    }

    /// The locale for a language tag: `en`, `ar`, `ar_EG` and `ar-EG` all resolve by their language part.
    /// Any other tag falls back to [`Locale::En`], as PHP's translator falls back to `app.fallback_locale`.
    #[must_use]
    pub fn for_language(tag: &str) -> Self {
        let language = tag
            .split(['-', '_'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        if language == "ar" { Self::Ar } else { Self::En }
    }
}

impl fmt::Display for Locale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Locale {
    type Err = std::convert::Infallible;

    fn from_str(tag: &str) -> Result<Self, Self::Err> {
        Ok(Self::for_language(tag))
    }
}

/// The eight validation messages, one per error code and one for anything else.
///
/// PHP: one `errors.php` file. Each field can be replaced, which is what publishing and editing the
/// translations does in PHP.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Messages {
    /// For `missing-input-secret`.
    pub missing_input_secret: Cow<'static, str>,
    /// For `invalid-input-secret`.
    pub invalid_input_secret: Cow<'static, str>,
    /// For `missing-input-response`.
    pub missing_input_response: Cow<'static, str>,
    /// For `invalid-input-response`.
    pub invalid_input_response: Cow<'static, str>,
    /// For `bad-request`.
    pub bad_request: Cow<'static, str>,
    /// For `timeout-or-duplicate`.
    pub timeout_or_duplicate: Cow<'static, str>,
    /// For `internal-error`.
    pub internal_error: Cow<'static, str>,
    /// For an unknown code, and for a failure that names no code.
    pub unexpected: Cow<'static, str>,
}

impl Messages {
    /// The PHP package's English messages, as its `resources/lang/en/errors.php` has them.
    #[must_use]
    pub fn en() -> Self {
        Self {
            missing_input_secret: Cow::Borrowed("The secret parameter was not passed."),
            invalid_input_secret: Cow::Borrowed("The secret parameter was invalid or did not exist."),
            missing_input_response: Cow::Borrowed("The response parameter was not passed."),
            invalid_input_response: Cow::Borrowed("The response parameter is invalid or has expired."),
            bad_request: Cow::Borrowed("The request was rejected because it was malformed."),
            timeout_or_duplicate: Cow::Borrowed("The response parameter has already been validated before."),
            internal_error: Cow::Borrowed("An internal error happened while validating the response."),
            unexpected: Cow::Borrowed("An unexpected error occurred."),
        }
    }

    /// The PHP package's Arabic messages, as its `resources/lang/ar/errors.php` has them.
    #[must_use]
    pub fn ar() -> Self {
        Self {
            missing_input_secret: Cow::Borrowed("لم يتم إرسال البيانات اللازمة للتحقق من Captcha."),
            invalid_input_secret: Cow::Borrowed("البيانات اللازمة للتحقق من Captcha غير صحيحة أو غير موجودة."),
            missing_input_response: Cow::Borrowed("لم يتم إرسال الرد المطلوب للتحقق من Captcha."),
            invalid_input_response: Cow::Borrowed("الرد المطلوب للتحقق من Captcha غير صالح أو انتهت صلاحيته."),
            bad_request: Cow::Borrowed("تم رفض الطلب لأنه غير مكتمل أو يحتوي على خطأ."),
            timeout_or_duplicate: Cow::Borrowed("تم استخدام رد Captcha هذا مسبقًا."),
            internal_error: Cow::Borrowed("حدث خطأ داخلي أثناء التحقق من Captcha."),
            unexpected: Cow::Borrowed("حدث خطأ غير متوقع أثناء التحقق من Captcha."),
        }
    }

    /// The messages of a locale.
    #[must_use]
    pub fn for_locale(locale: Locale) -> Self {
        match locale {
            Locale::En => Self::en(),
            Locale::Ar => Self::ar(),
        }
    }

    /// The message for an error code; `unexpected` for an unknown one.
    #[must_use]
    pub fn for_code(&self, code: &ErrorCode) -> &str {
        match code {
            ErrorCode::MissingInputSecret => &self.missing_input_secret,
            ErrorCode::InvalidInputSecret => &self.invalid_input_secret,
            ErrorCode::MissingInputResponse => &self.missing_input_response,
            ErrorCode::InvalidInputResponse => &self.invalid_input_response,
            ErrorCode::BadRequest => &self.bad_request,
            ErrorCode::TimeoutOrDuplicate => &self.timeout_or_duplicate,
            ErrorCode::InternalError => &self.internal_error,
            ErrorCode::Unknown(_) => &self.unexpected,
        }
    }
}

impl Default for Messages {
    fn default() -> Self {
        Self::en()
    }
}

impl Serialize for Locale {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for Locale {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Self::for_language(&String::deserialize(deserializer)?))
    }
}
