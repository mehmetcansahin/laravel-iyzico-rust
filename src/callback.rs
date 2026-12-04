//! The forms iyzico posts back to your callback URLs.

use laravel::axum::body::{Body, Bytes, to_bytes};
use laravel::axum::extract::{FromRequest, FromRequestParts, Request};
use laravel::container::Inject;
use serde::Deserialize;

use crate::{Error, Iyzico, signature};

/// The largest callback or webhook body read, far above what iyzico sends.
const MAX_BODY: usize = 64 * 1024;

/// The form the bank's 3D Secure page posts to your callback URL, with its signature
/// verified.
///
/// Take it as a handler argument; a missing or wrong signature rejects the request with
/// `403` before your handler runs. Then complete the payment with
/// [`Iyzico::complete_threeds`]:
///
/// ```rust,ignore
/// pub async fn callback(iyzico: Inject<Iyzico>, callback: ThreedsCallback) -> laravel::Result<Redirect> {
///     let payment = iyzico.complete_threeds(&callback).await?;
///     // Mark the order `payment.conversation_id` paid...
///     Ok(Redirect::to("/orders"))
/// }
/// ```
///
/// The bank posts from another site, so register the route outside CSRF protection,
/// such as in the `api` group, and don't expect the buyer's session cookie on it.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct ThreedsCallback {
    /// `success` when the bank authenticated the buyer.
    pub status: String,
    /// iyzico's identifier for the pending payment.
    pub payment_id: String,
    /// Your identifier from the initialize request.
    pub conversation_id: Option<String>,
    /// Opaque data [`Iyzico::complete_threeds`] sends back to iyzico.
    pub conversation_data: Option<String>,
    /// The 3D Secure result: `1` is authenticated; `0` and `2` to `8` are failures.
    pub md_status: Option<String>,
}

impl ThreedsCallback {
    /// Whether the buyer passed 3D Secure, so the payment can be completed.
    #[must_use]
    pub fn is_authenticated(&self) -> bool {
        self.status == "success" && self.md_status.as_deref() == Some("1")
    }

    /// Parses a callback form and checks its signature: the HMAC of `conversationData`,
    /// `conversationId`, `mdStatus`, `paymentId`, and `status`, joined with `:`.
    pub(crate) fn verify(body: &[u8], secret: &str) -> Result<Self, Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Form {
            #[serde(default)]
            status: String,
            #[serde(default)]
            payment_id: String,
            conversation_id: Option<String>,
            conversation_data: Option<String>,
            md_status: Option<String>,
            signature: Option<String>,
        }

        let form: Form =
            serde_urlencoded::from_bytes(body).map_err(|error| Error::InvalidPayload(error.to_string()))?;
        let fields = [
            form.conversation_data.as_deref().unwrap_or_default(),
            form.conversation_id.as_deref().unwrap_or_default(),
            form.md_status.as_deref().unwrap_or_default(),
            form.payment_id.as_str(),
            form.status.as_str(),
        ];

        if !form
            .signature
            .as_deref()
            .is_some_and(|signature| signature::verify_joined(secret, &fields, signature))
        {
            return Err(Error::InvalidSignature);
        }

        Ok(Self {
            status: form.status,
            payment_id: form.payment_id,
            conversation_id: form.conversation_id,
            conversation_data: form.conversation_data,
            md_status: form.md_status,
        })
    }
}

impl<S: Send + Sync> FromRequest<S> for ThreedsCallback {
    type Rejection = laravel::Error;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        let (mut parts, body) = request.into_parts();
        let iyzico = Inject::<Iyzico>::from_request_parts(&mut parts, state).await?;
        let body = read(body).await?;

        Ok(iyzico.verify_threeds_callback(&body)?)
    }
}

/// The form iyzico's hosted checkout form posts to your callback URL.
///
/// It only carries the form's token, which isn't signed: retrieve the outcome with
/// [`Iyzico::retrieve_checkout_form`], whose response is.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct CheckoutFormCallback {
    /// The form's token.
    pub token: String,
}

impl<S: Send + Sync> FromRequest<S> for CheckoutFormCallback {
    type Rejection = laravel::Error;

    async fn from_request(request: Request, _state: &S) -> Result<Self, Self::Rejection> {
        let body = read(request.into_body()).await?;

        serde_urlencoded::from_bytes(&body).map_err(|error| Error::InvalidPayload(error.to_string()).into())
    }
}

pub(crate) async fn read(body: Body) -> Result<Bytes, Error> {
    to_bytes(body, MAX_BODY)
        .await
        .map_err(|error| Error::InvalidPayload(error.to_string()))
}
