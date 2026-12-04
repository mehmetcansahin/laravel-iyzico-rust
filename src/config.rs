use std::fmt;

use laravel::config::Section;

use crate::model::Locale;

/// iyzico's sandbox API, the default endpoint.
pub const SANDBOX_URL: &str = "https://sandbox-api.iyzipay.com";

/// iyzico's live API.
pub const PRODUCTION_URL: &str = "https://api.iyzipay.com";

/// Credentials and endpoint for the iyzico API, read from the environment.
///
/// Missing credentials don't stop the application from starting; every API call then
/// fails with [`Error::NotConfigured`](crate::Error::NotConfigured). `Debug` output
/// never shows the keys.
#[derive(Clone, Section)]
pub struct IyzicoConfig {
    /// The merchant's API key from the iyzico merchant panel.
    #[env("IYZICO_API_KEY")]
    pub api_key: Option<String>,

    /// The merchant's secret key. It signs every request and verifies every signature.
    #[env("IYZICO_SECRET_KEY")]
    pub secret_key: Option<String>,

    /// The API endpoint: [`SANDBOX_URL`] unless set, [`PRODUCTION_URL`] in production.
    #[env("IYZICO_BASE_URL", default = "https://sandbox-api.iyzipay.com")]
    pub base_url: String,

    /// The language of iyzico's messages and hosted pages, `tr` or `en`.
    #[env("IYZICO_LOCALE", default = Locale::Tr)]
    pub locale: Locale,
}

impl IyzicoConfig {
    /// The API key, unless it's unset or empty.
    pub(crate) fn api_key(&self) -> Option<&str> {
        self.api_key.as_deref().filter(|key| !key.is_empty())
    }

    /// The secret key, unless it's unset or empty.
    pub(crate) fn secret_key(&self) -> Option<&str> {
        self.secret_key.as_deref().filter(|key| !key.is_empty())
    }

    /// The base URL without a trailing slash, or why it can't be used.
    ///
    /// Plain `http` is only accepted for local servers, so credentials and card data never
    /// leave the machine unencrypted.
    pub(crate) fn validated_base_url(&self) -> Result<&str, String> {
        let url = self.base_url.trim_end_matches('/');
        let local = ["http://127.0.0.1", "http://localhost", "http://[::1]"]
            .iter()
            .any(|prefix| {
                url.strip_prefix(prefix)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with([':', '/']))
            });

        if url.starts_with("https://") && url.len() > "https://".len() || local {
            Ok(url)
        } else {
            Err(format!(
                "`IYZICO_BASE_URL` is set to `{}`, which isn't an https URL",
                self.base_url
            ))
        }
    }
}

impl fmt::Debug for IyzicoConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let redacted = |value: &Option<String>| value.as_ref().map(|_| "[redacted]");

        formatter
            .debug_struct("IyzicoConfig")
            .field("api_key", &redacted(&self.api_key))
            .field("secret_key", &redacted(&self.secret_key))
            .field("base_url", &self.base_url)
            .field("locale", &self.locale)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(base_url: &str) -> IyzicoConfig {
        IyzicoConfig {
            base_url: base_url.to_owned(),
            ..IyzicoConfig::default()
        }
    }

    #[test]
    fn https_and_local_http_urls_are_accepted_without_a_trailing_slash() {
        for (url, expected) in [
            (SANDBOX_URL, SANDBOX_URL),
            ("https://api.iyzipay.com/", PRODUCTION_URL),
            ("http://127.0.0.1:9090", "http://127.0.0.1:9090"),
            ("http://localhost/", "http://localhost"),
            ("http://[::1]:8080/iyzico", "http://[::1]:8080/iyzico"),
        ] {
            assert_eq!(config(url).validated_base_url(), Ok(expected), "{url}");
        }
    }

    #[test]
    fn remote_http_and_hostless_urls_are_refused() {
        for url in [
            "http://api.iyzipay.com",
            "http://localhost.attacker.example",
            "http://127.0.0.10",
            "https://",
            "api.iyzipay.com",
            "",
        ] {
            assert!(config(url).validated_base_url().is_err(), "{url}");
        }
    }

    #[test]
    fn the_default_endpoint_is_the_sandbox() {
        assert_eq!(IyzicoConfig::default().base_url, SANDBOX_URL);
        assert_eq!(IyzicoConfig::default().locale, Locale::Tr);
    }
}
