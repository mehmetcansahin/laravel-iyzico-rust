use laravel::errors::Status;
use laravel::http::client;

/// Why an iyzico call, callback, or webhook failed.
///
/// Declines and 3D Secure failures are expected outcomes (`402`); forged callbacks and
/// webhooks are rejected with `403`; transport and verification failures of iyzico's
/// own responses are reported as `502`.
#[derive(Debug, thiserror::Error, Status)]
#[non_exhaustive]
pub enum Error {
    /// `IYZICO_API_KEY` or `IYZICO_SECRET_KEY` isn't set.
    #[error("iyzico isn't configured: set IYZICO_API_KEY and IYZICO_SECRET_KEY")]
    NotConfigured,

    /// iyzico answered with `"status": "failure"`, such as a declined card.
    #[error("iyzico declined the request: {message} (error {code})")]
    #[status(402)]
    Api {
        /// iyzico's error code, such as `10051` for insufficient funds.
        code: String,
        /// iyzico's message in the configured locale.
        message: String,
        /// iyzico's error group, such as `NOT_SUFFICIENT_FUNDS`, when it sends one.
        group: Option<String>,
    },

    /// The cardholder didn't pass 3D Secure, so the payment can't be completed.
    #[error("3D Secure authentication failed (status {status}, mdStatus {md_status})")]
    #[status(402)]
    ThreedsNotAuthenticated {
        /// The callback's `status`.
        status: String,
        /// The callback's `mdStatus`; `1` means authenticated.
        md_status: String,
    },

    /// A callback or webhook is missing its signature or carries a wrong one.
    #[error("the iyzico signature is missing or invalid")]
    #[status(403)]
    InvalidSignature,

    /// A callback or webhook body couldn't be read.
    #[error("the iyzico request is malformed: {0}")]
    #[status(400)]
    InvalidPayload(String),

    /// iyzico's response doesn't carry the signature its fields require.
    #[error("the signature of iyzico's response doesn't match its contents")]
    #[status(502)]
    InvalidResponseSignature,

    /// iyzico couldn't be reached or answered with something other than JSON.
    #[error(transparent)]
    #[status(502)]
    Http(#[from] client::Error),

    /// iyzico's JSON doesn't have the fields this package expects.
    #[error("iyzico returned an unexpected response: {0}")]
    #[status(502)]
    UnexpectedResponse(#[from] serde_json::Error),
}
