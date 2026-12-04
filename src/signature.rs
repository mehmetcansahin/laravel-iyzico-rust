//! iyzico's HMAC-SHA256 schemes: `IYZWSv2` request authorization, `:`-joined response
//! signatures, and `X-IYZ-SIGNATURE-V3` webhook signatures.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

type HmacSha256 = Hmac<Sha256>;

fn mac(secret: &str, parts: &[&str]) -> HmacSha256 {
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes()).expect("HMAC-SHA256 accepts keys of any length");
    for part in parts {
        mac.update(part.as_bytes());
    }
    mac
}

/// The lowercase hex HMAC-SHA256 of `parts` concatenated, keyed with `secret`.
pub(crate) fn sign(secret: &str, parts: &[&str]) -> String {
    hex::encode(mac(secret, parts).finalize().into_bytes())
}

/// Whether `signature` is the hex HMAC-SHA256 of `parts` concatenated, compared in constant time.
pub(crate) fn verify(secret: &str, parts: &[&str], signature: &str) -> bool {
    hex::decode(signature.trim()).is_ok_and(|expected| mac(secret, parts).verify_slice(&expected).is_ok())
}

/// The `Authorization` header for a request to `path` with `body`:
/// `IYZWSv2 base64("apiKey:{key}&randomKey:{random}&signature:{hmac(random + path + body)}")`.
pub(crate) fn authorization(api_key: &str, secret: &str, random: &str, path: &str, body: &str) -> String {
    let signature = sign(secret, &[random, path, body]);
    let credentials = format!("apiKey:{api_key}&randomKey:{random}&signature:{signature}");

    format!("IYZWSv2 {}", STANDARD.encode(credentials))
}

/// Verifies a response or callback signature: the HMAC of its fields joined with `:`.
pub(crate) fn verify_joined(secret: &str, fields: &[&str], signature: &str) -> bool {
    verify(secret, &[&fields.join(":")], signature)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verification_needs_the_exact_signature() {
        let signature = sign("secret", &["a:b"]);

        assert!(verify_joined("secret", &["a", "b"], &signature));
        assert!(!verify_joined("secret", &["a", "c"], &signature));
        assert!(!verify_joined("other", &["a", "b"], &signature));
        assert!(!verify_joined("secret", &["a", "b"], &signature[..62]));
        assert!(!verify_joined("secret", &["a", "b"], "not hex"));
        assert!(!verify_joined("secret", &["a", "b"], ""));
    }
}
