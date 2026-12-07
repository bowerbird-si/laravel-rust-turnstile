//! One Laravel application per fixture case, with a view the template tests can render.
//!
//! Each test file uses part of this module, so an item one of them leaves out is not dead code.
#![allow(
    dead_code,
    reason = "each test file shares one support module and uses part of it"
)]

use std::path::{Path, PathBuf};

use laravel::config::Env;
use laravel::foundation::{Application, ApplicationBuilder};
use laravel::routing::Router;
use laravel_rust_turnstile::{TurnstileConfig, TurnstileServiceProvider};

pub mod server;

pub use server::Server;

/// The published test secret, as the fixtures use it.
pub const TEST_SECRET: &str = "1x0000000000000000000000000000000AA";

/// The published test site key, as the fixtures use it.
pub const TEST_SITE_KEY: &str = "1x00000000000000000000AA";

/// An application with the provider registered, one view named `probe` whose text is `template`,
/// and the `TURNSTILE_*` variables from `vars`.
///
/// No variable reaches it from the process, so a case sees only what it sets. Its verification
/// goes to Cloudflare's address: a case that needs a server of its own takes [`app_at`].
#[must_use]
pub fn app(vars: &[(&str, &str)], template: &str) -> Application {
    application(None, vars, "probe", template, None)
}

/// [`app`](app), with the verification sent to `server` instead of Cloudflare.
///
/// The endpoint is a setting of the config section, not a variable, so it is set through the
/// application's configuration.
#[must_use]
pub fn app_at(server: &Server, vars: &[(&str, &str)], template: &str) -> Application {
    application(Some(server.endpoint()), vars, "probe", template, None)
}

/// What adds a test's routes to a route group.
pub type Routes = Box<dyn FnOnce(&mut Router)>;

/// The group a test's routes go to.
#[derive(Debug, Clone, Copy)]
pub enum Group {
    /// Browser pages and forms.
    Web,
    /// An API, with no session and no CSRF check.
    Api,
}

/// An application with the provider, the variables `vars`, one view named `view` whose text is
/// `template`, and the routes `routes` adds to the web group. Its verification goes to `endpoint`
/// when one is given, and to Cloudflare otherwise.
pub fn application(
    endpoint: Option<&str>,
    vars: &[(&str, &str)],
    view: &str,
    template: &str,
    routes: Option<Routes>,
) -> Application {
    routed(endpoint, vars, view, template, routes, Group::Web)
}

/// [`application`](application), with the routes in another group.
pub fn routed(
    endpoint: Option<&str>,
    vars: &[(&str, &str)],
    view: &str,
    template: &str,
    routes: Option<Routes>,
    group: Group,
) -> Application {
    application_configured(endpoint, vars, view, template, routes, group, |builder| builder)
}

/// [`application`](application), after `configure` has had the builder: for a setting a test adds
/// to the application itself, such as a field it keeps out of the old input.
#[allow(
    clippy::too_many_arguments,
    reason = "each argument names one thing a test sets"
)]
pub fn application_configured(
    endpoint: Option<&str>,
    vars: &[(&str, &str)],
    view: &str,
    template: &str,
    routes: Option<Routes>,
    group: Group,
    configure: impl FnOnce(ApplicationBuilder) -> ApplicationBuilder,
) -> Application {
    let root = std::env::temp_dir().join(format!(
        "laravel-rust-turnstile-test-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    write_view(&root, view, template);
    configure(builder(endpoint, vars, routes, group, &root)).create()
}

static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn builder(
    endpoint: Option<&str>,
    vars: &[(&str, &str)],
    routes: Option<Routes>,
    group: Group,
    root: &Path,
) -> ApplicationBuilder {
    let endpoint = endpoint.map(str::to_owned);
    let builder = Application::configure()
        .replace_env(Env::from_iter([
            ("APP_BASE_PATH", root.to_string_lossy().to_string()),
            (
                "APP_KEY",
                "base64:AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=".to_owned(),
            ),
            ("APP_ENV", "testing".to_owned()),
        ]))
        .with_envs(vars.iter().copied())
        .with_config(move |config, _env| {
            if let Some(endpoint) = endpoint {
                // The section is there: the providers have added theirs by now.
                config.section_mut::<TurnstileConfig>().endpoint = endpoint;
            }
        })
        .with_providers(|providers| {
            providers.add(TurnstileServiceProvider::new());
        });
    match (routes, group) {
        (Some(routes), Group::Web) => builder.with_routing(move |routing, _config| {
            routing.web(routes);
        }),
        (Some(routes), Group::Api) => builder.with_routing(move |routing, _config| {
            routing.api(routes);
        }),
        (None, _) => builder,
    }
}

fn write_view(root: &Path, name: &str, template: &str) {
    let views = root.join("resources/views");
    std::fs::create_dir_all(&views).expect("a view directory");
    std::fs::write(views.join(format!("{name}.html")), template).expect("a view file");
}

/// Renders the `probe` view, or returns the template error.
pub async fn render(vars: &[(&str, &str)], template: &str) -> Result<String, String> {
    let application = app(vars, template);
    application
        .scope(async || {
            laravel::view::view("probe", ())
                .render()
                .map(|html| html.into_string())
                .map_err(|error| error.to_string())
        })
        .await
}

/// A fixture group, read from the repository's shared fixtures.
pub fn group(name: &str) -> serde_json::Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../conformance/fixtures")
        .join(format!("{name}.json"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// One case of a group, by id. Panics with the id when it is missing, so a failure points at a case.
pub fn case<'a>(group: &'a serde_json::Value, id: &str) -> &'a serde_json::Value {
    group["cases"]
        .as_array()
        .and_then(|cases| cases.iter().find(|case| case["id"] == id))
        .unwrap_or_else(|| panic!("no case {id}"))
}
