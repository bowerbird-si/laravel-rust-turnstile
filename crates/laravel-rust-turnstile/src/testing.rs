//! Helpers for testing forms that use Turnstile. PHP: `Testing\FakeClient` and `Turnstile::fake()`.
//!
//! Each test's application has its own client, so a fake never reaches another test. A fake
//! installs only in the testing environment, `APP_ENV=testing`.
//!
//! ```
//! use laravel::validation::{Rule, Rules};
//! use laravel_rust_turnstile::{testing, DUMMY_TOKEN, Turnstile};
//!
//! # async fn example() -> laravel::Result<()> {
//! testing::fake().await?.fail();
//!
//! let rules = Rules::new().field("cf-turnstile-response", [Turnstile::new()]);
//! let input = serde_json::from_value(serde_json::json!({ "cf-turnstile-response": DUMMY_TOKEN }))?;
//!
//! assert!(rules.validate(&input).await.is_err());
//! # Ok(())
//! # }
//! ```

use laravel_rust_turnstile_core::{ErrorCode, SiteverifyRequest, SiteverifyResponse};

use crate::TurnstileClient;

/// What the fake answers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
enum Mode {
    /// Every token passes.
    #[default]
    Pass,
    /// Every token fails with `invalid-input-response`.
    Fail,
    /// Every token fails with `timeout-or-duplicate`.
    Expired,
    /// Every token gets this exact response.
    Respond(SiteverifyResponse),
}

/// The fake's state, shared between the client and the handle a test holds.
#[derive(Debug, Clone, Default)]
pub(crate) struct FakeState {
    mode: Mode,
    /// The tokens the fake was asked to verify, after their checks.
    pub(crate) verified: Vec<String>,
}

impl FakeState {
    /// The answer for a request.
    ///
    /// [`TurnstileClient::siteverify_with`](crate::TurnstileClient::siteverify_with) validates a
    /// request before it looks for a fake, so the fake is asked only for tokens it would have sent.
    pub(crate) fn answer(&self, request: &SiteverifyRequest) -> SiteverifyResponse {
        let _ = request;
        match &self.mode {
            // A pass made here carries no claims, so claim checks do not apply to it. A test
            // whose rule expects an action still passes, as it does with PHP's fake.
            Mode::Pass => SiteverifyResponse::unclaimed_pass(),
            Mode::Fail => SiteverifyResponse::failure([ErrorCode::InvalidInputResponse]),
            Mode::Expired => SiteverifyResponse::failure([ErrorCode::TimeoutOrDuplicate]),
            Mode::Respond(response) => response.clone(),
        }
    }
}

/// A handle to the fake installed on an application's client.
///
/// It is not removed when the handle is dropped: each test's application has its own client.
#[derive(Debug, Clone)]
pub struct TurnstileFake {
    client: TurnstileClient,
}

impl TurnstileFake {
    /// Every token passes. This is what a fresh fake does.
    ///
    /// The pass carries no claims, so it satisfies a rule's [`expect_action`] and the other
    /// expectation builders whatever they ask for, as PHP's fake does. To test a reply whose claims
    /// are wrong, give the reply with [`respond_with`](Self::respond_with).
    ///
    /// [`expect_action`]: crate::Turnstile::expect_action
    pub fn pass(&self) -> &Self {
        self.set(Mode::Pass);
        self
    }

    /// Every token fails with `invalid-input-response`. PHP: `FakeClient::fail()`.
    pub fn fail(&self) -> &Self {
        self.set(Mode::Fail);
        self
    }

    /// Every token fails with `timeout-or-duplicate`. PHP: `FakeClient::expired()`.
    pub fn expired(&self) -> &Self {
        self.set(Mode::Expired);
        self
    }

    /// Every token fails with these codes.
    pub fn fail_with<I, C>(&self, error_codes: I) -> &Self
    where
        I: IntoIterator<Item = C>,
        C: Into<ErrorCode>,
    {
        self.set(Mode::Respond(SiteverifyResponse::failure(error_codes)));
        self
    }

    /// Every token gets exactly this response. Unlike [`pass`](Self::pass), its claims are
    /// checked, so it is how to test a pass with the wrong `action`, `hostname` or `cdata`:
    ///
    /// ```
    /// # use laravel_rust_turnstile::{SiteverifyResponse, testing};
    /// # async fn example() -> laravel::Result<()> {
    /// let wrong_action = SiteverifyResponse::parse(200, br#"{"success":true,"action":"login"}"#)
    ///     .expect("a well-formed reply");
    /// testing::fake().await?.respond_with(wrong_action);
    /// # Ok(())
    /// # }
    /// ```
    pub fn respond_with(&self, response: SiteverifyResponse) -> &Self {
        self.set(Mode::Respond(response));
        self
    }

    /// The tokens the fake was asked to verify, in order.
    #[must_use]
    pub fn verified(&self) -> Vec<String> {
        self.client.verified()
    }

    /// Panics unless the fake was asked to verify exactly `count` tokens.
    #[track_caller]
    pub fn assert_verified_times(&self, count: usize) -> &Self {
        let verified = self.verified();
        assert_eq!(
            verified.len(),
            count,
            "expected the fake to verify {count} token(s), got {}: {:?}",
            verified.len(),
            verified
        );
        self
    }

    /// Panics unless the fake was not asked to verify any token.
    #[track_caller]
    pub fn assert_nothing_verified(&self) -> &Self {
        self.assert_verified_times(0)
    }

    fn set(&self, mode: Mode) {
        self.client.retarget_fake(|state| state.mode = mode);
    }
}

/// Installs a passing fake on this application's client.
///
/// It refuses outside the testing environment (`APP_ENV=testing`): a fake passes every token,
/// so a call left in a route would open the form to everyone. A name that is merely not
/// `production`, such as a misspelt one, does not take a fake either.
///
/// # Errors
///
/// The client cannot be resolved, or the application does not run in the testing environment.
pub async fn fake() -> laravel::Result<TurnstileFake> {
    let client = (*laravel::resolve::<TurnstileClient>().await?).clone();
    if !matches!(
        laravel::config().app.env,
        laravel::config::app::Environment::Testing
    ) {
        return Err(laravel::abort_with(
            500,
            "the Turnstile fake can only be installed in the testing environment (APP_ENV=testing)",
        ));
    }
    client.set_fake(Some(FakeState::default()));
    Ok(TurnstileFake { client })
}

/// Removes the fake, so requests go to Cloudflare again.
///
/// # Errors
///
/// The client cannot be resolved.
pub async fn restore() -> laravel::Result<()> {
    let client = (*laravel::resolve::<TurnstileClient>().await?).clone();
    client.set_fake(None);
    Ok(())
}
