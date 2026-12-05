//! The service provider. PHP: `LaravelCloudflareTurnstileServiceProvider`.

use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::foundation::ServiceProvider;

use crate::{TurnstileClient, TurnstileConfig, views};

/// Registers the `turnstile` config section, the [`TurnstileClient`], the token field's protection
/// against old-input flashing, and the template functions.
///
/// ```
/// use laravel::Application;
/// use laravel_rust_turnstile::TurnstileServiceProvider;
///
/// let _builder = Application::configure().with_providers(|providers| {
///     providers.add(TurnstileServiceProvider::new());
/// });
/// ```
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub struct TurnstileServiceProvider;

impl TurnstileServiceProvider {
    /// The provider.
    #[must_use]
    pub fn new() -> Self {
        Self
    }
}

impl ServiceProvider for TurnstileServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(|app: Container| async move {
            let config = app.config().section::<TurnstileConfig>().clone();
            Ok(TurnstileClient::new(config))
        });

        let token_field = laravel_rust_turnstile_core::RESPONSE_FIELD.to_owned();
        app.errors().dont_flash([token_field]);

        #[cfg(feature = "minijinja")]
        {
            let config = app.config().section::<TurnstileConfig>().clone();
            app.views().minijinja(move |env| views::register(env, &config));
        }
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        let config = app.config();
        let turnstile = config.section::<TurnstileConfig>();
        turnstile
            .validate(config.app.env.is_production())
            .map_err(|error| laravel::abort_with(500, error.to_string()))
    }
}
