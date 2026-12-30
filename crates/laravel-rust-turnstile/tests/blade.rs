//! Blade rendering with a standalone engine and a booted Laravel application.
#![cfg(feature = "oxblade")]

use laravel::{Application, testing::MakesHttpRequests as _, view::view};
use laravel_rust_turnstile::{SCRIPT_URL, SiteKey, TurnstileConfig, TurnstileServiceProvider, blade};
use oxblade::{
    engine::Environment,
    error::Result,
    loader::MemoryLoader,
    value::{Value, ValueMap},
};
use oxblade_laravel::{BladeEngine, BladeServiceProvider};

const SITE_KEY: &str = "1x00000000000000000000AA";
const SCRIPT_TAG: &str =
    r#"<script src="https://challenges.cloudflare.com/turnstile/v0/api.js" async defer></script>"#;

fn engine() -> Result<Environment<MemoryLoader>> {
    blade::register(
        Environment::builder(MemoryLoader::new()).helper(
            "value_kind",
            std::sync::Arc::new(|args| {
                Ok(Value::string(match args.first() {
                    Some(Value::Html(_)) => "html",
                    Some(Value::Str(_)) => "string",
                    _ => "other",
                }))
            }),
        ),
        SiteKey::new(SITE_KEY).ok().as_ref(),
    )
    .map(|builder| builder.build())
}

#[test]
fn helpers_mark_only_completed_markup_as_html() -> Result<()> {
    let env = engine()?;
    let html = env.render_str(
        "{{ value_kind(turnstile_widget()) }}|{{ value_kind(turnstile_scripts()) }}|{{ value_kind(turnstile_site_key()) }}|{{ turnstile_widget({'data-action': 'contact'}) }}|{{ turnstile_scripts() }}|{{ turnstile_site_key() }}",
        Default::default(),
    )?;
    assert_eq!(
        html,
        format!(
            r#"html|html|string|<div data-sitekey="{SITE_KEY}" class="cf-turnstile" data-action="contact"></div>|{SCRIPT_TAG}|{SITE_KEY}"#
        )
    );
    let absent = blade::register(Environment::builder(MemoryLoader::new()), None)?.build();
    assert_eq!(
        absent.render_str("{{ turnstile_site_key() }}", Default::default())?,
        ""
    );
    for template in ["{{ turnstile_widget() }}", "<x-turnstile />"] {
        assert!(absent.render_str(template, Default::default()).is_err());
    }
    Ok(())
}

#[test]
fn components_and_directive_render_the_widget_and_script() -> Result<()> {
    let env = engine()?;
    let widget = env.render_str(
        r#"<x-turnstile class="extra" data-theme="dark" data-size="compact" data-action="contact" data-cdata="reference" data-callback="onSolved" data-language="en" :tabindex="0" data-test :data-hidden="false" />"#,
        Default::default(),
    )?;
    assert_eq!(
        widget,
        format!(
            r#"<div data-sitekey="{SITE_KEY}" class="cf-turnstile extra" data-theme="dark" data-size="compact" data-action="contact" data-cdata="reference" data-callback="onSolved" data-language="en" tabindex="0" data-test></div>"#
        )
    );
    for template in [
        r#"<x-turnstile.scripts onload="initWidget" crossorigin />"#,
        "@turnstileScripts({'onload': 'initWidget', 'crossorigin': true})",
        "{{ turnstile_scripts({'onload': 'initWidget', 'crossorigin': true}) }}",
    ] {
        assert_eq!(
            env.render_str(template, Default::default())?,
            format!(r#"<script src="{SCRIPT_URL}?onload=initWidget" async defer crossorigin></script>"#),
            "{template}"
        );
    }
    Ok(())
}

#[test]
fn attribute_values_are_escaped_even_when_marked_as_html() -> Result<()> {
    let env = engine()?;
    let text = r#"" onclick="run()"><script>&'"#;
    let escaped = r#"&quot; onclick=&quot;run()&quot;&gt;&lt;script&gt;&amp;&#39;"#;
    for value in [Value::string(text), Value::html(text)] {
        let data = ValueMap::from([("payload".into(), value)]);
        for template in [
            r#"<x-turnstile :data-cdata="payload" />"#,
            r#"<x-turnstile data-cdata="{{ payload }}" />"#,
            "{{ turnstile_widget({'data-cdata': payload}) }}",
        ] {
            assert_eq!(
                env.render_str(template, data.clone())?,
                format!(
                    r#"<div data-sitekey="{SITE_KEY}" class="cf-turnstile" data-cdata="{escaped}"></div>"#
                ),
                "{template}"
            );
        }
    }

    // Entity-containing values preserve identical browser-visible text across components and helpers.
    let plain_entity = ValueMap::from([("payload".into(), Value::string("a &amp; b &quot;c&quot;"))]);
    for template in [
        r#"<x-turnstile :data-cdata="payload" />"#,
        r#"<x-turnstile data-cdata="{{ payload }}" />"#,
        "{{ turnstile_widget({'data-cdata': payload}) }}",
    ] {
        assert_eq!(
            env.render_str(template, plain_entity.clone())?,
            format!(
                r#"<div data-sitekey="{SITE_KEY}" class="cf-turnstile" data-cdata="a &amp;amp; b &amp;quot;c&amp;quot;"></div>"#
            ),
            "{template}"
        );
    }

    let html_entity = ValueMap::from([("payload".into(), Value::html("a &amp; b"))]);
    for template in [
        r#"<x-turnstile :data-cdata="payload" />"#,
        r#"<x-turnstile data-cdata="{{ payload }}" />"#,
        "{{ turnstile_widget({'data-cdata': payload}) }}",
    ] {
        assert_eq!(
            env.render_str(template, html_entity.clone())?,
            format!(r#"<div data-sitekey="{SITE_KEY}" class="cf-turnstile" data-cdata="a &amp; b"></div>"#),
            "{template}"
        );
    }

    // With double_encode(false), interpolated {{ ... }} preserves existing entities just like
    // standard Oxblade components, while bound attributes and helpers preserve literal text.
    let no_double_encode = blade::register(
        Environment::builder(MemoryLoader::new())
            .options(oxblade::engine::Options::new().with_double_encode(false)),
        SiteKey::new(SITE_KEY).ok().as_ref(),
    )?
    .build();
    let entity_str = ValueMap::from([("payload".into(), Value::string("a &amp; b"))]);
    assert_eq!(
        no_double_encode.render_str(
            r#"<x-turnstile data-cdata="{{ payload }}" />"#,
            entity_str.clone()
        )?,
        format!(r#"<div data-sitekey="{SITE_KEY}" class="cf-turnstile" data-cdata="a &amp; b"></div>"#),
    );
    for template in [
        r#"<x-turnstile :data-cdata="payload" />"#,
        "{{ turnstile_widget({'data-cdata': payload}) }}",
    ] {
        assert_eq!(
            no_double_encode.render_str(template, entity_str.clone())?,
            format!(
                r#"<div data-sitekey="{SITE_KEY}" class="cf-turnstile" data-cdata="a &amp;amp; b"></div>"#
            ),
            "{template}"
        );
    }
    Ok(())
}

#[test]
fn invalid_csp_nonces_are_rejected_and_valid_base64_nonces_pass() -> Result<()> {
    let env = engine()?;
    for valid in ["from-request", "Abc123+/=", "xyz_99=="] {
        let data = ValueMap::from([("nonce".into(), Value::string(valid))]);
        for template in [
            r#"<x-turnstile.scripts :nonce="nonce" />"#,
            "{{ turnstile_scripts({'nonce': nonce}) }}",
            "@turnstileScripts({'nonce': nonce})",
        ] {
            assert_eq!(
                env.render_str(template, data.clone())?,
                format!(r#"<script src="{SCRIPT_URL}" async defer nonce="{valid}"></script>"#),
                "{template} ({valid})"
            );
        }
    }
    for invalid in [
        "",
        "=",
        "abc===",
        "has space",
        r#"" onclick="run()"#,
        "bad;nonce",
        "non-ascii-é",
    ] {
        let data = ValueMap::from([("nonce".into(), Value::string(invalid))]);
        for template in [
            r#"<x-turnstile.scripts :nonce="nonce" />"#,
            "{{ turnstile_scripts({'nonce': nonce}) }}",
            "@turnstileScripts({'nonce': nonce})",
        ] {
            let Err(error) = env.render_str(template, data.clone()) else {
                panic!("rendered invalid nonce {invalid:?} in {template}");
            };
            assert!(
                error.to_string().contains("CSP nonce"),
                "{template} ({invalid:?}): {error}"
            );
        }
    }
    Ok(())
}

#[test]
fn unsafe_names_and_callbacks_are_render_errors() -> Result<()> {
    let env = engine()?;
    for (template, expected) in [
        (r#"<x-turnstile onclick="run()" />"#, "not allowed"),
        (
            r#"<x-turnstile data-sitekey="replacement" />"#,
            "cannot be overridden",
        ),
        (
            r#"<x-turnstile data-callback="run()" />"#,
            "a callback name must match",
        ),
        ("<x-turnstile data-callback />", "needs a function name"),
        (
            r#"<x-turnstile.scripts src="https://example.test/other.js" />"#,
            "cannot be overridden",
        ),
        (
            r#"<x-turnstile.scripts onload="run()" />"#,
            "a callback name must match",
        ),
        (
            r#"<x-turnstile.scripts NONCE="replacement" />"#,
            "not a valid HTML attribute name",
        ),
        (
            r#"{{ turnstile_widget({'data-x" onmouseover': 'run()'}) }}"#,
            "not a valid HTML attribute name",
        ),
        (
            "{{ turnstile_widget({'data-error-callback': 'run()'}) }}",
            "a callback name must match",
        ),
        ("{{ turnstile_scripts({'onerror': 'run()'}) }}", "not allowed"),
        (
            "@turnstileScripts({'onload': 'run()'})",
            "a callback name must match",
        ),
        (
            "@turnstileScripts({'src': 'https://example.test/other.js'})",
            "cannot be overridden",
        ),
    ] {
        let Err(error) = env.render_str(template, Default::default()) else {
            panic!("rendered invalid template {template}");
        };
        assert!(error.to_string().contains(expected), "{template}: {error}");
    }
    Ok(())
}

#[tokio::test]
async fn provider_registers_blade_with_final_config_and_request_nonce() -> laravel::Result<()> {
    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(TurnstileServiceProvider::new());
            providers.add(BladeServiceProvider::new(|_| BladeEngine::new()));
        })
        .with_config(|config, _| {
            config.section_mut::<TurnstileConfig>().site_key = SiteKey::new(SITE_KEY).ok();
        })
        .with_views(|views, _| {
            views.namespace("turnstile-test", laravel::embed!("tests/views"));
        })
        .with_routing(|routing, _| {
            routing.web(|router| {
                router.get("/with-nonce", || async {
                    laravel::view::use_csp_nonce("from-request");
                    view("turnstile-test::turnstile", ())
                });
                router.get("/without-nonce", || async {
                    view("turnstile-test::turnstile", ())
                });
                router.get("/bad-request-nonce", || async {
                    laravel::view::use_csp_nonce(r#"bad" nonce"#);
                    view("turnstile-test::turnstile", ())
                });
            });
        })
        .create();
    app.boot().await?;
    let response = app.get("/with-nonce").await;
    response.assert_ok().assert_see_html(&format!(
        r#"<div data-sitekey="{SITE_KEY}" class="cf-turnstile" data-theme="dark" data-size="compact" data-action="contact" data-language="en"></div>"#
    ));
    let body = response.text();
    assert_eq!(body.matches(r#" nonce="from-request""#).count(), 3);
    assert_eq!(body.matches(r#" nonce="explicit""#).count(), 1);
    assert_eq!(body.matches(SCRIPT_TAG).count(), 1);

    let response = app.get("/without-nonce").await;
    response.assert_ok().assert_dont_see("from-request");
    assert_eq!(response.text().matches(SCRIPT_TAG).count(), 4);

    let response = app.get("/bad-request-nonce").await;
    assert_eq!(response.status(), 500);
    Ok(())
}
