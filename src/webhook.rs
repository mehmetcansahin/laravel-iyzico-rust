//! Payment notifications iyzico sends to the webhook URL in the merchant panel.

use laravel::axum::extract::{FromRequest, FromRequestParts, Request};
use laravel::container::Inject;
use serde::Deserialize;

use crate::callback::read;
use crate::response::optional_string_or_number;
use crate::{Error, Iyzico, signature};

/// The header carrying a webhook's signature.
const SIGNATURE_HEADER: &str = "x-iyz-signature-v3";

/// A payment notification with its `X-IYZ-SIGNATURE-V3` header verified.
///
/// Take it as a handler argument; a missing or wrong signature rejects the request with
/// `403` before your handler runs. iyzico retries until it gets a `2xx`, so handle each
/// payment once:
///
/// ```rust,ignore
/// pub async fn webhook(webhook: Webhook) -> laravel::Result<StatusCode> {
///     if webhook.is_success() {
///         // Mark the order `webhook.payment_conversation_id` paid, once...
///     }
///     Ok(StatusCode::OK)
/// }
/// ```
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Webhook {
    /// What happened, such as `API_AUTH`, `THREE_DS_AUTH`, or `CHECKOUT_FORM_AUTH`.
    #[serde(rename = "iyziEventType")]
    pub event_type: String,
    /// When it happened, in milliseconds since the Unix epoch.
    #[serde(rename = "iyziEventTime")]
    pub event_time: Option<i64>,
    /// `SUCCESS` or `FAILURE`.
    pub status: String,
    /// iyzico's identifier for the payment.
    #[serde(rename = "iyziPaymentId", default, deserialize_with = "optional_string_or_number")]
    pub iyzi_payment_id: Option<String>,
    /// iyzico's identifier for the payment, on direct API payments.
    #[serde(default, deserialize_with = "optional_string_or_number")]
    pub payment_id: Option<String>,
    /// The checkout form's token, on checkout form payments.
    pub token: Option<String>,
    /// Your identifier from the payment request.
    pub payment_conversation_id: Option<String>,
    /// iyzico's reference for the notification.
    #[serde(rename = "iyziReferenceCode")]
    pub reference_code: Option<String>,
    /// Your merchant number.
    #[serde(default, deserialize_with = "optional_string_or_number")]
    pub merchant_id: Option<String>,
}

impl Webhook {
    /// Whether the payment succeeded.
    #[must_use]
    pub fn is_success(&self) -> bool {
        self.status.eq_ignore_ascii_case("success")
    }

    /// Parses a webhook body and checks its signature: the HMAC, keyed with the secret, of
    /// the secret, event type, payment id (and token, for checkout forms), conversation
    /// id, and status.
    pub(crate) fn verify(body: &[u8], signature: Option<&str>, secret: &str) -> Result<Self, Error> {
        let webhook: Self = serde_json::from_slice(body).map_err(|error| Error::InvalidPayload(error.to_string()))?;
        let iyzi_payment_id = webhook.iyzi_payment_id.as_deref();

        let mut parts = vec![secret, webhook.event_type.as_str()];
        match &webhook.token {
            Some(token) => parts.extend([iyzi_payment_id.unwrap_or_default(), token.as_str()]),
            None => parts.push(webhook.payment_id.as_deref().or(iyzi_payment_id).unwrap_or_default()),
        }
        parts.extend([
            webhook.payment_conversation_id.as_deref().unwrap_or_default(),
            webhook.status.as_str(),
        ]);

        if signature.is_some_and(|signature| signature::verify(secret, &parts, signature)) {
            Ok(webhook)
        } else {
            Err(Error::InvalidSignature)
        }
    }
}

impl<S: Send + Sync> FromRequest<S> for Webhook {
    type Rejection = laravel::Error;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        let (mut parts, body) = request.into_parts();
        let iyzico = Inject::<Iyzico>::from_request_parts(&mut parts, state).await?;
        let signature = parts
            .headers
            .get(SIGNATURE_HEADER)
            .and_then(|value| value.to_str().ok());
        let body = read(body).await?;

        Ok(iyzico.verify_webhook(&body, signature)?)
    }
}
