//! The site key and the secret key.

use std::fmt;
use std::str::FromStr;

use zeroize::Zeroize;
use zeroize::Zeroizing;

use crate::Error;

/// The public site key: the widget's `data-sitekey`. PHP: `config('services.turnstile.key')`.
///
/// It is public by design, so it prints, serializes and compares normally.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct SiteKey(String);

impl SiteKey {
    /// A site key: 1 to 256 bytes of printable ASCII.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidSiteKey`] when `key` is empty, longer than 256 bytes or outside printable
    /// ASCII.
    pub fn new(key: impl Into<String>) -> Result<Self, Error> {
        let key = key.into();
        if is_printable_ascii(&key, 256) {
            Ok(Self(key))
        } else {
            Err(Error::InvalidSiteKey)
        }
    }

    /// The key.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether this is one of Cloudflare's published test site keys, which pass or fail on purpose.
    #[must_use]
    pub fn is_test_key(&self) -> bool {
        crate::test_keys::SITE_KEYS.contains(&self.0.as_str())
    }
}

impl fmt::Display for SiteKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for SiteKey {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl FromStr for SiteKey {
    type Err = Error;

    fn from_str(key: &str) -> Result<Self, Self::Err> {
        Self::new(key)
    }
}

impl TryFrom<String> for SiteKey {
    type Error = Error;

    fn try_from(key: String) -> Result<Self, Self::Error> {
        Self::new(key)
    }
}

impl From<SiteKey> for String {
    fn from(key: SiteKey) -> Self {
        key.0
    }
}

/// The secret key that signs every `siteverify` request. PHP: `config('services.turnstile.secret')`.
///
/// It never prints: `Debug` shows `SecretKey(<redacted>)`, and there is no `Display` or
/// `Serialize`. The only way to read it is [`expose_secret`](Self::expose_secret), so a leak is
/// easy to search for. The key is zeroed when dropped.
#[derive(Clone)]
pub struct SecretKey(Zeroizing<String>);

impl SecretKey {
    /// A secret key: 1 to 256 bytes of printable ASCII.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidSecretKey`] when `key` is empty, longer than 256 bytes or outside printable
    /// ASCII.
    pub fn new(key: impl Into<String>) -> Result<Self, Error> {
        // Wrap first, so a candidate that is refused is zeroed when it is dropped too.
        let key = Zeroizing::new(key.into());
        if is_printable_ascii(&key, 256) {
            Ok(Self(key))
        } else {
            Err(Error::InvalidSecretKey)
        }
    }

    /// The key, for building the request. Name it in a call, and nowhere else.
    #[must_use]
    pub fn expose_secret(&self) -> &str {
        &self.0
    }

    /// Whether this is one of Cloudflare's published test secret keys.
    #[must_use]
    pub fn is_test_key(&self) -> bool {
        crate::test_keys::SECRET_KEYS.contains(&self.0.as_str())
    }
}

impl fmt::Debug for SecretKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretKey(<redacted>)")
    }
}

impl FromStr for SecretKey {
    type Err = Error;

    fn from_str(key: &str) -> Result<Self, Self::Err> {
        Self::new(key)
    }
}

impl TryFrom<String> for SecretKey {
    type Error = Error;

    fn try_from(key: String) -> Result<Self, Self::Error> {
        Self::new(key)
    }
}

impl Drop for SecretKey {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

fn is_printable_ascii(value: &str, max_bytes: usize) -> bool {
    !value.is_empty() && value.len() <= max_bytes && value.bytes().all(|byte| byte.is_ascii_graphic())
}
