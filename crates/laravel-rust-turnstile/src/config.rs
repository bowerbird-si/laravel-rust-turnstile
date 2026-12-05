//! The `turnstile` configuration section. PHP: `services.turnstile` in `config/services.php`.

use std::time::Duration;

use laravel::config::Section;
use laravel::time::ExactDuration;
use laravel_rust_turnstile_core::{Locale, Messages, SecretKey, SiteKey};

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
    /// The public site key: the widget's `data-sitekey` (`TURNSTILE_SITE_KEY`). PHP:
    /// `services.turnstile.key`.
    #[env("TURNSTILE_SITE_KEY")]
    pub site_key: Option<SiteKey>,
    /// The secret key that signs every verification (`TURNSTILE_SECRET_KEY`). PHP:
    /// `services.turnstile.secret`. It is not shown by `Debug`.
    #[env("TURNSTILE_SECRET_KEY")]
    pub secret_key: Option<SecretKey>,
    /// The hostnames a token has to come from, separated by commas (`TURNSTILE_HOSTNAMES`). Empty
    /// accepts any hostname. Hostnames compare without regard to ASCII case.
    #[env("TURNSTILE_HOSTNAMES", separator = ",", default = Vec::new())]
    pub hostnames: Vec<String>,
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
    /// The messages to show: this section's, or the locale's.
    #[must_use]
    pub fn effective_messages(&self) -> Messages {
        self.messages
            .clone()
            .unwrap_or_else(|| Messages::for_locale(self.locale))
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
    /// In production (`APP_ENV=production`) both keys have to be set, and neither may be one of
    /// Cloudflare's published test keys: a test key passes every token, so it would protect nothing.
    ///
    /// # Errors
    ///
    /// [`ConfigError`] naming the first setting that is wrong.
    pub fn validate(&self, production: bool) -> Result<(), ConfigError> {
        if !is_allowed_endpoint(&self.endpoint) {
            return Err(ConfigError(
                "`turnstile.endpoint` has to be an https URL, or http on a loopback address".to_owned(),
            ));
        }
        if self.timeout.is_zero() || self.connect_timeout.is_zero() || self.total_timeout.is_zero() {
            return Err(ConfigError(
                "`turnstile.timeout`, `connect_timeout` and `total_timeout` have to be above zero".to_owned(),
            ));
        }
        if self.connect_timeout > self.timeout || self.timeout > self.total_timeout {
            return Err(ConfigError(
                "`turnstile` needs connect_timeout <= timeout <= total_timeout".to_owned(),
            ));
        }
        if !(1..=5).contains(&self.attempts) {
            return Err(ConfigError(
                "`turnstile.attempts` has to be between 1 and 5".to_owned(),
            ));
        }
        for hostname in &self.hostnames {
            if hostname.trim() != hostname || hostname.is_empty() || hostname.contains(' ') {
                return Err(ConfigError(
                    "`turnstile.hostnames` entries have to be hostnames without spaces".to_owned(),
                ));
            }
        }
        if !production {
            return Ok(());
        }
        match (&self.site_key, &self.secret_key) {
            (Some(site_key), Some(secret)) if !site_key.is_test_key() && !secret.is_test_key() => Ok(()),
            (Some(site_key), Some(secret)) if site_key.is_test_key() || secret.is_test_key() => Err(ConfigError(
                "`turnstile` uses one of Cloudflare's test keys in production; a test key passes every token"
                    .to_owned(),
            )),
            _ => Err(ConfigError(
                "`TURNSTILE_SITE_KEY` and `TURNSTILE_SECRET_KEY` have to be set in production".to_owned(),
            )),
        }
    }
}

/// A setting that cannot verify a token. The message names the setting, and never a key.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct ConfigError(pub String);

/// `https` anywhere, or `http` on a loopback address.
fn is_allowed_endpoint(endpoint: &str) -> bool {
    let Some((scheme, rest)) = endpoint.split_once("://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority.rsplit_once('@').map_or(authority, |(_, host)| host);
    let host = host.rsplit_once(':').map_or(host, |(host, _)| host);
    match scheme {
        "https" => !host.is_empty(),
        "http" => matches!(host, "127.0.0.1" | "::1" | "[::1]" | "localhost"),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn config() -> TurnstileConfig {
        TurnstileConfig::default()
    }

    #[test]
    fn the_defaults_are_php_s_and_sane() {
        let config = config();
        assert!(config.hostnames.is_empty());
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
            secret_key: Some(SecretKey::new("s3cret-key").unwrap()),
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

    #[test]
    fn production_requires_real_keys() {
        let test_keys = TurnstileConfig {
            site_key: Some(SiteKey::new(laravel_rust_turnstile_core::test_keys::SITE_KEY_PASSES).unwrap()),
            secret_key: Some(
                SecretKey::new(laravel_rust_turnstile_core::test_keys::SECRET_KEY_PASSES).unwrap(),
            ),
            ..config()
        };
        // Outside production the test keys are what a local build uses.
        assert!(test_keys.validate(false).is_ok());
        let error = test_keys.validate(true).unwrap_err().0;
        assert!(error.contains("test keys"), "{error}");

        let real = TurnstileConfig {
            site_key: Some(SiteKey::new("0x4AAAAAAAreal-site-key".replace(' ', "")).unwrap()),
            secret_key: Some(SecretKey::new("0x4AAAAAAAreal-secret-key".replace(' ', "")).unwrap()),
            ..config()
        };
        assert!(real.validate(true).is_ok());

        let error = config().validate(true).unwrap_err().0;
        assert!(error.contains("have to be set in production"), "{error}");
        // Outside production, missing keys are allowed: every verification then fails closed.
        assert!(config().validate(false).is_ok());
    }

    #[test]
    fn the_endpoint_has_to_be_https_or_loopback() {
        for good in [
            "https://challenges.cloudflare.com/turnstile/v0/siteverify",
            "https://challenges.cloudflare-cn.com/turnstile/v0/siteverify",
            "http://127.0.0.1:8080/siteverify",
            "http://[::1]:8080/siteverify",
            "http://localhost/siteverify",
            "http://user:pw@127.0.0.1:8080/x",
        ] {
            assert!(is_allowed_endpoint(good), "{good}");
        }
        for bad in [
            "",
            "http://example.com/siteverify",
            "http://192.168.1.2/siteverify",
            "ftp://127.0.0.1/x",
            "challenges.cloudflare.com/turnstile/v0/siteverify",
            "https:///x",
            "http://127.0.0.1.evil.example/x",
            "http://evil@localhost.evil.example/x",
            "http://127.0.0.1@evil.example/x",
        ] {
            assert!(!is_allowed_endpoint(bad), "{bad}");
            let error = TurnstileConfig {
                endpoint: bad.to_owned(),
                ..config()
            }
            .validate(false)
            .unwrap_err()
            .0;
            assert!(error.contains("endpoint"), "{bad}: {error}");
        }
    }

    #[test]
    fn the_timeouts_have_to_be_ordered_and_positive() {
        let too_tight = TurnstileConfig {
            connect_timeout: Duration::from_secs(6).into(),
            ..config()
        };
        assert!(
            too_tight
                .validate(false)
                .unwrap_err()
                .0
                .contains("connect_timeout")
        );

        let too_short = TurnstileConfig {
            total_timeout: Duration::from_secs(4).into(),
            ..config()
        };
        assert!(too_short.validate(false).unwrap_err().0.contains("total_timeout"));

        let zero = TurnstileConfig {
            timeout: Duration::ZERO.into(),
            ..config()
        };
        assert!(zero.validate(false).unwrap_err().0.contains("above zero"));
    }

    #[test]
    fn attempts_are_bounded() {
        for attempts in [0, 6, 100] {
            let error = TurnstileConfig { attempts, ..config() }
                .validate(false)
                .unwrap_err()
                .0;
            assert!(error.contains("attempts"), "{attempts}: {error}");
        }
        for attempts in [1, 3, 5] {
            let config = TurnstileConfig { attempts, ..config() };
            assert!(config.validate(false).is_ok());
        }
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
