//! One Laravel application per fixture case, with a view the template tests can render.

use std::path::{Path, PathBuf};

use laravel::foundation::{Application, ApplicationBuilder};
use laravel_rust_turnstile::TurnstileServiceProvider;

/// The published test secret, as the fixtures use it.
pub const TEST_SECRET: &str = "1x0000000000000000000000000000000AA";

/// The published test site key, as the fixtures use it.
pub const TEST_SITE_KEY: &str = "1x00000000000000000000AA";

/// An application with the provider registered, one view named `probe` whose text is `template`,
/// and the `TURNSTILE_*` variables from `vars`.
///
/// No variable reaches it from the process, so a case sees only what it sets.
pub fn app(vars: &[(&str, &str)], template: &str) -> Application {
    let root = std::env::temp_dir().join(format!(
        "laravel-rust-turnstile-test-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    write_view(&root, template);
    builder(vars, &root).create()
}

static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn builder(vars: &[(&str, &str)], root: &Path) -> ApplicationBuilder {
    Application::configure()
        .replace_env(laravel::config::Env::from_iter([
            ("APP_BASE_PATH", root.to_string_lossy().to_string()),
            (
                "APP_KEY",
                "base64:AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=".to_owned(),
            ),
            ("APP_ENV", "testing".to_owned()),
        ]))
        .with_envs(vars.iter().copied())
        .with_providers(|providers| {
            providers.add(TurnstileServiceProvider::new());
        })
}

fn write_view(root: &Path, template: &str) {
    let views = root.join("resources/views");
    std::fs::create_dir_all(&views).expect("a view directory");
    std::fs::write(views.join("probe.html"), template).expect("a view file");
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
