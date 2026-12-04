//! Configuration and boot checks.

mod common;

use laravel_iyzico::{IyzicoConfig, Locale, PRODUCTION_URL};

#[laravel::test]
async fn a_plain_http_base_url_stops_the_application_from_booting() {
    let error = common::configure()
        .with_env("IYZICO_BASE_URL", "http://api.iyzipay.com")
        .create()
        .boot()
        .await
        .expect_err("booting should fail")
        .to_string();

    assert!(error.contains("IYZICO_BASE_URL"), "{error}");
}

#[laravel::test]
async fn the_environment_selects_the_endpoint_and_locale() {
    let app = common::configure()
        .with_envs([("IYZICO_BASE_URL", PRODUCTION_URL), ("IYZICO_LOCALE", "EN")])
        .create();
    app.boot().await.unwrap();

    let config = app.config().section::<IyzicoConfig>();
    assert_eq!(config.base_url, PRODUCTION_URL);
    assert_eq!(config.locale, Locale::En);
}

#[test]
fn debug_output_never_shows_the_keys() {
    let app = common::create();
    let debug = format!("{:?}", app.config().section::<IyzicoConfig>());

    assert!(!debug.contains(common::SECRET), "{debug}");
    assert!(!debug.contains(common::API_KEY), "{debug}");
}
