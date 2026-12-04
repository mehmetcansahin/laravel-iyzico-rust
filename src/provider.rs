use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::foundation::ServiceProvider;

use crate::{Iyzico, IyzicoConfig};

/// Registers the [`IyzicoConfig`] section and an [`Iyzico`] singleton.
///
/// ```rust,ignore
/// Application::configure().with_providers(|providers| {
///     providers.add(laravel_iyzico::IyzicoServiceProvider);
/// })
/// ```
///
/// The application refuses to start when `IYZICO_BASE_URL` isn't an https URL or
/// `IYZICO_LOCALE` isn't `tr` or `en`.
#[derive(Debug, Clone, Copy, Default)]
pub struct IyzicoServiceProvider;

impl ServiceProvider for IyzicoServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(async |app| Ok(Iyzico::new(app.config().section::<IyzicoConfig>().clone())));
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        app.config()
            .section::<IyzicoConfig>()
            .validated_base_url()
            .map(drop)
            .map_err(|message| laravel::abort_with(500, message))
    }
}
