//! The `turnstile` configuration section. PHP: `services.turnstile` in `config/services.php`.

use std::time::{Duration, Instant};

use laravel::config::{Env, Section};
use laravel::time::ExactDuration;
use laravel_rust_turnstile_core::{Locale, Messages, SecretKey, SiteKey};

/// The variable the secret key comes from.
const SECRET_VARIABLE: &str = "TURNSTILE_SECRET_KEY";
/// The variable the hostnames come from.
const HOSTNAMES_VARIABLE: &str = "TURNSTILE_HOSTNAMES";

/// The secret key setting: unset, unusable, or ready.
///
/// The value of an unusable key is not kept. It is never shown: not by `Debug`, not in the
/// application's startup error. PHP: `config('services.turnstile.secret')`, which gives no way to
/// tell a missing key from an unusable one.
///
/// ```
/// use laravel_rust_turnstile::{SecretKeySetting, TurnstileConfig};
///
/// assert!(matches!(TurnstileConfig::default().secret_key, SecretKeySetting::Missing));
/// ```
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub enum SecretKeySetting {
    /// `TURNSTILE_SECRET_KEY` is not set.
    #[default]
    Missing,
    /// It is set, but it is not a usable key: empty, over 256 bytes, or not printable ASCII.
    Invalid,
    /// The key.
    Set(SecretKey),
}

impl SecretKeySetting {
    /// Whether a key is ready to use.
    #[must_use]
    pub fn is_set(&self) -> bool {
        matches!(self, Self::Set(_))
    }

    /// The key, when one is ready to use.
    #[must_use]
    pub fn key(&self) -> Option<&SecretKey> {
        match self {
            Self::Set(key) => Some(key),
            _ => None,
        }
    }
}

/// Reads the secret key as text, then checks it.
///
/// The framework's typed reader reports a value it cannot parse by printing the value. For a
/// secret that would put the key, or a near miss of it, in the application's startup error. Text
/// always parses, so nothing is reported; an unusable key is recorded in the setting instead.
fn read_secret(env: &Env) -> Option<SecretKeySetting> {
    let text: String = env.get(SECRET_VARIABLE)?;
    Some(match SecretKey::new(text) {
        Ok(key) => SecretKeySetting::Set(key),
        Err(_) => SecretKeySetting::Invalid,
    })
}

/// The package's settings, read from the environment.
///
/// PHP reads two values, `services.turnstile.key` and `services.turnstile.secret`. This section has
/// the same two, with the names the PHP README gives its environment variables, and the settings of
/// the request this package makes.
///
/// ```
/// use laravel::Application;
/// use laravel_rust_turnstile::TurnstileConfig;
///
/// let _builder = Application::configure().with_config(|config, env| {
///     config.section_mut::<TurnstileConfig>().timeout = std::time::Duration::from_secs(2).into();
/// });
/// ```
#[derive(Debug, Clone, Section)]
#[non_exhaustive]
pub struct TurnstileConfig {
    pub(crate) follow_language: bool,
    /// The public site key: the widget's `data-sitekey` (`TURNSTILE_SITE_KEY`). PHP:
    /// `services.turnstile.key`.
    #[env("TURNSTILE_SITE_KEY")]
    pub site_key: Option<SiteKey>,
    /// The secret key that signs every verification (`TURNSTILE_SECRET_KEY`). PHP:
    /// `services.turnstile.secret`. It is not shown by `Debug`.
    #[env(with = read_secret)]
    pub secret_key: SecretKeySetting,
    /// The hostnames a token has to come from, separated by commas (`TURNSTILE_HOSTNAMES`). Empty
    /// accepts any hostname. Hostnames compare without regard to ASCII case.
    #[env("TURNSTILE_HOSTNAMES", separator = ",", default = Vec::new())]
    pub hostnames: Vec<String>,
    /// The hostname setting as it was written (`TURNSTILE_HOSTNAMES`), or `None` when it is unset.
    /// It tells a setting of separators alone, which gives no hostname, from an unset one.
    #[env("TURNSTILE_HOSTNAMES")]
    pub hostnames_setting: Option<String>,
    /// Send the visitor's address to Cloudflare as `remoteip` (`TURNSTILE_SEND_REMOTE_IP`). The
    /// default is not to send it: it is personal data in some places, and Cloudflare uses it only
    /// as a hint.
    #[env("TURNSTILE_SEND_REMOTE_IP", default = false)]
    pub send_remote_ip: bool,
    /// The language of the validation messages (`TURNSTILE_LOCALE`): `en`, the default, or `ar`.
    /// Any other value falls back to `en`.
    #[env("TURNSTILE_LOCALE", default = Locale::En)]
    pub locale: Locale,
    /// How long one attempt may take, connection and reply (`TURNSTILE_TIMEOUT`). The default is
    /// 5 seconds.
    #[env("TURNSTILE_TIMEOUT", seconds, default = 5)]
    pub timeout: ExactDuration,
    /// How long connecting may take (`TURNSTILE_CONNECT_TIMEOUT`). The default is 3 seconds.
    #[env("TURNSTILE_CONNECT_TIMEOUT", seconds, default = 3)]
    pub connect_timeout: ExactDuration,
    /// How long the whole verification may take, with every attempt and the waits between them
    /// (`TURNSTILE_TOTAL_TIMEOUT`). The default is 10 seconds.
    #[env("TURNSTILE_TOTAL_TIMEOUT", seconds, default = 10)]
    pub total_timeout: ExactDuration,
    /// How many attempts a verification gets in total (`TURNSTILE_ATTEMPTS`). PHP's
    /// `Http::retry(3, 100)` makes three. From 1 to 5.
    #[env("TURNSTILE_ATTEMPTS", default = 3)]
    pub attempts: u32,
    /// How long to wait before the next attempt. The default is 100 milliseconds, as PHP.
    #[section(default = Duration::from_millis(100).into())]
    pub retry_delay: ExactDuration,
    /// Where to send the request. The default is Cloudflare's endpoint. It has to be `https`, or
    /// `http` to a loopback address, so a local test server can stand in for Cloudflare.
    #[section(default = laravel_rust_turnstile_core::SITEVERIFY_URL.to_owned())]
    pub endpoint: String,
    /// The validation messages. `None` uses the locale's messages. PHP: publishing
    /// `resources/lang` and editing the files.
    pub messages: Option<Messages>,
}

impl TurnstileConfig {
    /// The messages to show: this section's, or the locale's. The section's own messages are
    /// the field `messages`.
    #[must_use]
    pub fn effective_messages(&self) -> Messages {
        if let Some(custom) = &self.messages {
            return custom.clone();
        }
        if !self.follow_language
            || self.locale != Locale::En
            || laravel::context::Context::current().is_none()
        {
            return Messages::for_locale(self.locale);
        }
        let mut messages = Messages::for_locale(Locale::for_language(&laravel::lang::locale()));
        let en = Messages::en();
        for (target, key) in [
            (&mut messages.missing_input_secret, en.missing_input_secret),
            (&mut messages.invalid_input_secret, en.invalid_input_secret),
            (&mut messages.missing_input_response, en.missing_input_response),
            (&mut messages.invalid_input_response, en.invalid_input_response),
            (&mut messages.bad_request, en.bad_request),
            (&mut messages.timeout_or_duplicate, en.timeout_or_duplicate),
            (&mut messages.internal_error, en.internal_error),
            (&mut messages.unexpected, en.unexpected),
        ] {
            let text = laravel::lang::get!(key.as_ref());
            if text != key {
                *target = text.into();
            }
        }
        messages
    }

    /// The hostnames a token has to come from, as [`Expectations`] wants them.
    ///
    /// [`Expectations`]: laravel_rust_turnstile_core::Expectations
    #[must_use]
    pub fn expectations(&self) -> laravel_rust_turnstile_core::Expectations {
        self.hostnames.iter().map(String::as_str).fold(
            laravel_rust_turnstile_core::Expectations::new(),
            |expect, hostname| expect.hostname(hostname),
        )
    }

    /// Checks that the settings can verify a token.
    ///
    /// Always: the endpoint is `https` or `http` on a loopback address; the timeouts are above
    /// zero, ordered `connect_timeout <= timeout <= total_timeout`, and not longer than a clock can
    /// count to; `attempts` is 1 to 5; the secret key, when set, is usable; the site key and the
    /// secret key are not the same key; a hostname setting that gives no hostname is refused.
    ///
    /// In production (`APP_ENV=production`) both keys have to be set, and neither may be one of
    /// Cloudflare's published test keys: a test key passes every token, so it would protect nothing.
    ///
    /// # Errors
    ///
    /// [`ConfigError`] naming the first setting that is wrong. It never contains a key.
    pub fn validate(&self, production: bool) -> Result<(), ConfigError> {
        if !laravel_rust_turnstile_core::is_allowed_endpoint(&self.endpoint) {
            return Err(ConfigError::new(
                "`turnstile.endpoint` has to be an https URL, or http on a loopback address",
            ));
        }
        if self.timeout.is_zero() || self.connect_timeout.is_zero() || self.total_timeout.is_zero() {
            return Err(ConfigError::new(
                "`turnstile.timeout`, `connect_timeout` and `total_timeout` have to be above zero",
            ));
        }
        if self.connect_timeout > self.timeout || self.timeout > self.total_timeout {
            return Err(ConfigError::new(
                "`turnstile` needs connect_timeout <= timeout <= total_timeout",
            ));
        }
        let now = Instant::now();
        if [
            self.connect_timeout,
            self.timeout,
            self.total_timeout,
            self.retry_delay,
        ]
        .iter()
        .any(|span| now.checked_add(**span).is_none())
        {
            return Err(ConfigError::new(
                "`turnstile` timeouts have to be lengths of time the clock can count to",
            ));
        }
        if !(1..=5).contains(&self.attempts) {
            return Err(ConfigError::new("`turnstile.attempts` has to be between 1 and 5"));
        }
        if matches!(self.secret_key, SecretKeySetting::Invalid) {
            return Err(ConfigError::new(format!(
                "`{SECRET_VARIABLE}` is set, but it is not a usable key. Copy it exactly as Cloudflare gives it."
            )));
        }
        for hostname in &self.hostnames {
            if hostname.trim() != hostname || hostname.is_empty() || hostname.contains(' ') {
                return Err(ConfigError::new(
                    "`turnstile.hostnames` entries have to be hostnames without spaces",
                ));
            }
        }
        // An empty list accepts every hostname. It may come from an unset variable, not from a
        // setting someone meant to restrict. The list reader trims each item and drops the empty
        // ones, so a setting of separators and whitespace alone, or a blank one, gives no
        // hostname. The whitespace that counts here is the whitespace the reader trims.
        if self.hostnames.is_empty()
            && self
                .hostnames_setting
                .as_deref()
                .is_some_and(|setting| setting.chars().all(|c| c == ',' || c.is_whitespace()))
        {
            return Err(ConfigError::new(format!(
                "`{HOSTNAMES_VARIABLE}` gives no hostname. Separate hostnames with commas, or unset it to accept any hostname."
            )));
        }
        // A secret pasted into the site key's variable would be printed by every widget. Either
        // way round, the two are compared without either being shown.
        if let (Some(site_key), SecretKeySetting::Set(secret)) = (&self.site_key, &self.secret_key)
            && site_key.as_str() == secret.expose_secret()
        {
            return Err(ConfigError::new(format!(
                "`TURNSTILE_SITE_KEY` and `{SECRET_VARIABLE}` hold the same key. The site key is public: check which is which."
            )));
        }
        if !production {
            return Ok(());
        }
        match (&self.site_key, &self.secret_key) {
            (Some(site_key), SecretKeySetting::Set(secret))
                if !site_key.is_test_key() && !secret.is_test_key() =>
            {
                Ok(())
            }
            (Some(site_key), SecretKeySetting::Set(secret))
                if site_key.is_test_key() || secret.is_test_key() =>
            {
                Err(ConfigError::new(
                    "`turnstile` uses one of Cloudflare's test keys in production; a test key passes every token",
                ))
            }
            _ => Err(ConfigError::new(format!(
                "`TURNSTILE_SITE_KEY` and `{SECRET_VARIABLE}` have to be set in production"
            ))),
        }
    }
}

/// A setting that cannot verify a token. The message names the setting, and never a key.
#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct ConfigError {
    message: String,
    /// What the HTTP client reported, when it could not be built. `Display` does not print it: a
    /// proxy address in it may carry a credential.
    #[source]
    source: Option<Box<dyn std::error::Error + Send + Sync>>,
}

impl ConfigError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            source: None,
        }
    }

    /// The HTTP client could not be built. Its own error is kept as the source.
    pub(crate) fn transport(source: laravel::http::client::reqwest::Error) -> Self {
        Self {
            message: "`turnstile` could not build its HTTP client".to_owned(),
            source: Some(Box::new(source)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use laravel_rust_turnstile_core::test_keys;

    fn config() -> TurnstileConfig {
        TurnstileConfig::default()
    }

    fn error(config: &TurnstileConfig, production: bool) -> String {
        config.validate(production).unwrap_err().to_string()
    }

    #[test]
    fn the_defaults_are_php_s_and_sane() {
        let config = config();
        assert_eq!(config.site_key, None);
        assert!(matches!(config.secret_key, SecretKeySetting::Missing));
        assert!(config.hostnames.is_empty());
        assert_eq!(config.hostnames_setting, None);
        assert!(!config.send_remote_ip);
        assert_eq!(config.locale, Locale::En);
        assert_eq!(config.timeout.as_secs(), 5);
        assert_eq!(config.connect_timeout.as_secs(), 3);
        assert_eq!(config.total_timeout.as_secs(), 10);
        assert_eq!(config.attempts, 3, "Http::retry(3, 100) makes three attempts");
        assert_eq!(*config.retry_delay, Duration::from_millis(100));
        assert_eq!(config.endpoint, laravel_rust_turnstile_core::SITEVERIFY_URL);
        assert!(config.messages.is_none());
        assert_eq!(config.effective_messages(), Messages::en());
    }

    #[test]
    fn the_secret_is_not_in_debug_output() {
        let config = TurnstileConfig {
            secret_key: SecretKeySetting::Set(SecretKey::new("s3cret-key").unwrap()),
            site_key: Some(SiteKey::new("1x00000000000000000000AA").unwrap()),
            ..config()
        };
        let debug = format!("{config:?}");
        assert!(!debug.contains("s3cret-key"), "{debug}");
        assert!(
            debug.contains("1x00000000000000000000AA"),
            "the site key is public"
        );
    }

    /// A marker inside each unusable key, which no error message may contain.
    const PRIVATE: &str = "0x4AAAAAAA-private-4e2f";

    #[test]
    fn an_unusable_secret_is_reported_without_its_value() {
        // Each of these would be printed in full by the framework's typed reader.
        for raw in [
            format!("{PRIVATE} with a space"),
            format!("{PRIVATE}\n"),
            format!("{PRIVATE}\tsecond line"),
            format!("t\u{f8}ken-{PRIVATE}"),
            PRIVATE.repeat(13),
            "   ".to_owned(),
        ] {
            let env = Env::from_iter([(SECRET_VARIABLE, raw.as_str())]);
            let setting = read_secret(&env).expect("the variable is set");
            assert!(matches!(setting, SecretKeySetting::Invalid), "{raw:?}");
            let config = TurnstileConfig {
                secret_key: setting,
                ..config()
            };
            let error = error(&config, false);
            assert!(error.contains(SECRET_VARIABLE), "{error}");
            assert!(!error.contains(PRIVATE), "the value is in the error: {error}");
            assert!(
                !format!("{config:?}").contains(PRIVATE),
                "the value is in the Debug output"
            );
        }
        // An empty value counts as unset, as the framework reads any variable.
        let env = Env::from_iter([(SECRET_VARIABLE, "")]);
        assert!(read_secret(&env).is_none());
    }

    #[test]
    fn a_set_secret_is_read() {
        let env = Env::from_iter([(SECRET_VARIABLE, "0x4AAAAAAA_s3cret")]);
        let setting = read_secret(&env).expect("set");
        assert!(setting.is_set());
    }

    #[test]
    fn production_requires_real_keys() {
        let test_keys = TurnstileConfig {
            site_key: Some(SiteKey::new(test_keys::SITE_KEY_PASSES).unwrap()),
            secret_key: SecretKeySetting::Set(SecretKey::new(test_keys::SECRET_KEY_PASSES).unwrap()),
            ..config()
        };
        // Outside production the test keys are what a local build uses.
        assert!(test_keys.validate(false).is_ok());
        let shown = error(&test_keys, true);
        assert!(shown.contains("test keys"), "{shown}");

        let real = TurnstileConfig {
            site_key: Some(SiteKey::new("0x4AAAAAAAreal-site-key").unwrap()),
            secret_key: SecretKeySetting::Set(SecretKey::new("0x4AAAAAAAreal-secret-key").unwrap()),
            ..config()
        };
        assert!(real.validate(true).is_ok());

        let shown = error(&config(), true);
        assert!(shown.contains("have to be set in production"), "{shown}");
        // Outside production, missing keys are allowed: every verification then fails closed.
        assert!(config().validate(false).is_ok());
    }

    #[test]
    fn the_endpoint_has_to_be_https_or_loopback() {
        // The rule itself is tested in the core crate. Here: a refused endpoint is a config error
        // that names the setting, and an accepted one is not.
        for good in [
            "https://challenges.cloudflare.com/turnstile/v0/siteverify",
            "http://127.0.0.1:8080/siteverify",
            "http://[::1]:8080/siteverify",
        ] {
            let config = TurnstileConfig {
                endpoint: good.to_owned(),
                ..config()
            };
            assert!(config.validate(false).is_ok(), "{good}");
        }
        for bad in [
            "",
            "http://example.com/siteverify",
            "ftp://127.0.0.1/x",
            "http://127.0.0.1@evil.example/x",
        ] {
            let error = error(
                &TurnstileConfig {
                    endpoint: bad.to_owned(),
                    ..config()
                },
                false,
            );
            assert!(error.contains("endpoint"), "{bad}: {error}");
        }
    }

    #[test]
    fn the_timeouts_have_to_be_ordered_and_representable() {
        let too_tight = TurnstileConfig {
            connect_timeout: Duration::from_secs(6).into(),
            ..config()
        };
        assert!(error(&too_tight, false).contains("connect_timeout"));

        let too_short = TurnstileConfig {
            total_timeout: Duration::from_secs(4).into(),
            ..config()
        };
        assert!(error(&too_short, false).contains("total_timeout"));

        let zero = TurnstileConfig {
            timeout: Duration::ZERO.into(),
            ..config()
        };
        assert!(error(&zero, false).contains("above zero"));

        // A span no clock can count to would overflow when a deadline is made from it.
        let endless = TurnstileConfig {
            total_timeout: Duration::MAX.into(),
            ..config()
        };
        assert!(
            error(&endless, false).contains("count to"),
            "a total timeout no clock can count to"
        );
        let endless = TurnstileConfig {
            retry_delay: Duration::MAX.into(),
            ..config()
        };
        assert!(
            error(&endless, false).contains("count to"),
            "a retry delay no clock can count to"
        );
    }

    #[test]
    fn attempts_are_bounded() {
        for attempts in [0, 6, 100] {
            let error = error(&TurnstileConfig { attempts, ..config() }, false);
            assert!(error.contains("attempts"), "{attempts}: {error}");
        }
        for attempts in [1, 3, 5] {
            let config = TurnstileConfig { attempts, ..config() };
            assert!(config.validate(false).is_ok());
        }
    }

    #[test]
    fn a_hostname_setting_with_no_hostname_is_refused() {
        // An empty list accepts every hostname. It may come from an unset variable, not from a
        // setting someone meant to restrict.
        // The reader trims every kind of whitespace, a line break and a non-breaking space
        // included, so each of these gives an empty list.
        assert!(laravel::config::__split(",\n", ",").is_empty());
        assert!(laravel::config::__split(",\u{a0}", ",").is_empty());
        for setting in [",", " , ", ",,", ",\n", "\r,\t", ",\u{a0}"] {
            let config = TurnstileConfig {
                hostnames_setting: Some(setting.to_owned()),
                ..config()
            };
            assert!(config.hostnames.is_empty(), "{setting:?}");
            let error = error(&config, false);
            assert!(error.contains(HOSTNAMES_VARIABLE), "{setting:?}: {error}");
        }
        // A set value that is blank gives no hostname either, so it is refused the same way.
        for setting in ["", "  ", "\t\n", " , "] {
            let config = TurnstileConfig {
                hostnames_setting: Some(setting.to_owned()),
                ..config()
            };
            assert!(config.hostnames.is_empty(), "{setting:?}");
            let error = error(&config, false);
            assert!(error.contains(HOSTNAMES_VARIABLE), "{setting:?}: {error}");
        }
        // Unset: fine.
        let config = TurnstileConfig {
            hostnames_setting: None,
            ..config()
        };
        assert!(config.validate(false).is_ok());
    }

    #[test]
    fn the_secret_given_as_the_site_key_is_refused() {
        // A key pasted into both variables would be printed by every widget, and by `Debug`.
        let key = "0x4AAAAAAAexample-key";
        let same = TurnstileConfig {
            site_key: Some(SiteKey::new(key).unwrap()),
            secret_key: SecretKeySetting::Set(SecretKey::new(key).unwrap()),
            ..config()
        };
        for production in [false, true] {
            let error = error(&same, production);
            assert!(error.contains("TURNSTILE_SITE_KEY") && error.contains(SECRET_VARIABLE));
            assert!(!error.contains(key), "the message shows the key");
        }
        // Two different keys are fine.
        let apart = TurnstileConfig {
            site_key: Some(SiteKey::new("0x4AAAAAAAexample-key").unwrap()),
            secret_key: SecretKeySetting::Set(SecretKey::new("0x4AAAAAAAexample-secret").unwrap()),
            ..config()
        };
        assert!(apart.validate(false).is_ok());
        assert!(apart.validate(true).is_ok());
    }

    #[test]
    fn hostnames_are_trimmed_by_the_env_reader() {
        let expect = TurnstileConfig {
            hostnames: vec!["Example.COM".to_owned(), "other.example".to_owned()],
            ..config()
        }
        .expectations();
        let reply = laravel_rust_turnstile_core::SiteverifyResponse::parse(
            200,
            br#"{"success":true,"hostname":"example.com"}"#,
        )
        .unwrap();
        assert!(reply.check(&expect).is_ok(), "hostnames compare without case");
    }
}
