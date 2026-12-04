//! iyzico's two textual forms of an amount.
//!
//! Requests carry prices as strings with at least one fractional digit and no trailing
//! zeros (`1.0`, `1.5`, `10.25`), as iyzico's official SDKs send them. Response
//! signatures use the shortest form (`1`, `1.5`, `10.25`).

use laravel::numeric::Decimal;
use serde::{Serialize, Serializer};

/// A borrowed price that serializes in its request form.
pub(crate) struct Text<'a>(pub(crate) &'a Decimal);

impl Serialize for Text<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serialize(self.0, serializer)
    }
}

/// `10.50` as `10.5` and `100` as `100.0`.
pub(crate) fn request_text(price: &Decimal) -> String {
    let price = price.normalized();

    if price.is_integer() {
        format!("{price}.0")
    } else {
        price.to_string()
    }
}

/// `10.50` as `10.5` and `100.0` as `100`.
pub(crate) fn signature_text(price: &Decimal) -> String {
    price.normalized().to_string()
}

/// Like [`signature_text`], with a missing price signed as an empty string.
pub(crate) fn optional_signature_text(price: Option<&Decimal>) -> String {
    price.map_or_else(String::new, signature_text)
}

pub(crate) fn serialize<S: Serializer>(price: &Decimal, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&request_text(price))
}

#[allow(
    clippy::ref_option,
    reason = "serde's `serialize_with` passes a reference to the field"
)]
pub(crate) fn serialize_option<S: Serializer>(price: &Option<Decimal>, serializer: S) -> Result<S::Ok, S::Error> {
    match price {
        Some(price) => serialize(price, serializer),
        None => serializer.serialize_none(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decimal(text: &str) -> Decimal {
        text.parse().unwrap()
    }

    #[test]
    fn requests_keep_one_fractional_digit_and_drop_trailing_zeros() {
        for (price, text) in [
            ("1", "1.0"),
            ("1.0", "1.0"),
            ("1.10", "1.1"),
            ("10.25", "10.25"),
            ("100", "100.0"),
            ("100.00", "100.0"),
            ("0.5", "0.5"),
            ("1234.5600", "1234.56"),
        ] {
            assert_eq!(request_text(&decimal(price)), text, "{price}");
        }
    }

    #[test]
    fn signatures_use_the_shortest_form() {
        for (price, text) in [("1.0", "1"), ("1.10", "1.1"), ("100.00", "100"), ("10.25", "10.25")] {
            assert_eq!(signature_text(&decimal(price)), text, "{price}");
        }
    }
}
