//! The service provider. PHP: `LaravelCloudflareTurnstileServiceProvider`.

use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::foundation::ServiceProvider;

#[cfg(feature = "minijinja")]
use crate::views;
use crate::{TurnstileClient, TurnstileConfig};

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
        config.section_mut::<TurnstileConfig>().follow_language =
            env.get::<String>("TURNSTILE_LOCALE").is_none();

        #[cfg(feature = "oxblade")]
        oxblade_laravel::try_register_blade_extensions(config, |builder, config| {
            crate::blade::register(builder, config.section::<TurnstileConfig>().site_key.as_ref())
        });
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(|app: Container| async move {
            let config = app.config().section::<TurnstileConfig>().clone();
            TurnstileClient::new(config).map_err(|error| laravel::abort_with(500, error.to_string()))
        });

        let token_field = laravel_rust_turnstile_core::RESPONSE_FIELD.to_owned();
        app.errors().dont_flash([token_field]);

        #[cfg(feature = "minijinja")]
        {
            // The template functions need only the public site key.
            let site_key = app.config().section::<TurnstileConfig>().site_key.clone();
            app.views()
                .minijinja(move |env| views::register(env, site_key.as_ref()));
        }
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        let production = app.config().app.env.is_production();
        // Resolving the client builds it, so a setting it refuses stops the application here.
        app.resolve::<TurnstileClient>().await?;
        let turnstile = app.config().section::<TurnstileConfig>();
        turnstile
            .validate(production)
            .map_err(|error| laravel::abort_with(500, error.to_string()))
    }
}
