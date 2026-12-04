//! What you send to iyzico: buyers, addresses, baskets, cards, and request options.

use std::fmt;
use std::str::FromStr;

use laravel::numeric::Decimal;
use serde::ser::SerializeMap;
use serde::{Deserialize, Serialize, Serializer};

use crate::price;

/// A payment currency.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
#[allow(missing_docs)]
pub enum Currency {
    #[default]
    Try,
    Eur,
    Usd,
    Gbp,
    Irr,
    Nok,
    Rub,
    Chf,
}

impl Currency {
    /// The ISO code iyzico uses, such as `TRY`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Try => "TRY",
            Self::Eur => "EUR",
            Self::Usd => "USD",
            Self::Gbp => "GBP",
            Self::Irr => "IRR",
            Self::Nok => "NOK",
            Self::Rub => "RUB",
            Self::Chf => "CHF",
        }
    }
}

impl fmt::Display for Currency {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// The language of iyzico's messages and hosted pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Locale {
    /// Turkish.
    #[default]
    Tr,
    /// English.
    En,
}

impl fmt::Display for Locale {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Tr => "tr",
            Self::En => "en",
        })
    }
}

/// A locale other than `tr` or `en`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("expected `tr` or `en`")]
pub struct ParseLocaleError;

impl FromStr for Locale {
    type Err = ParseLocaleError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text.trim().to_ascii_lowercase().as_str() {
            "tr" => Ok(Self::Tr),
            "en" => Ok(Self::En),
            _ => Err(ParseLocaleError),
        }
    }
}

/// Where the buyer pays from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[allow(missing_docs)]
pub enum PaymentChannel {
    #[default]
    Web,
    Mobile,
    MobileWeb,
    MobileIos,
    MobileAndroid,
    MobileWindows,
    MobileTablet,
    MobilePhone,
}

/// What the payment is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize)]
#[serde(rename_all = "UPPERCASE")]
#[allow(missing_docs)]
pub enum PaymentGroup {
    #[default]
    Product,
    Listing,
    Subscription,
}

/// Whether a basket item ships.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize)]
#[serde(rename_all = "UPPERCASE")]
#[allow(missing_docs)]
pub enum BasketItemType {
    #[default]
    Physical,
    Virtual,
}

/// Why a payment is cancelled or refunded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum RefundReason {
    DoublePayment,
    BuyerRequest,
    Fraud,
    Other,
}

/// The person paying. iyzico requires every field that isn't an `Option`.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Buyer {
    /// Your identifier for the buyer.
    pub id: String,
    /// First name.
    pub name: String,
    /// Last name.
    pub surname: String,
    /// T.C. kimlik number, or any 11 digits for buyers without one.
    pub identity_number: String,
    /// Email address.
    pub email: String,
    /// Phone number with country code, such as `+905350000000`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gsm_number: Option<String>,
    /// When the buyer signed up, as `YYYY-MM-DD HH:MM:SS`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub registration_date: Option<String>,
    /// When the buyer last logged in, as `YYYY-MM-DD HH:MM:SS`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_login_date: Option<String>,
    /// Street address.
    pub registration_address: String,
    /// City.
    pub city: String,
    /// Country.
    pub country: String,
    /// Postal code.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zip_code: Option<String>,
    /// The buyer's public IP address.
    pub ip: String,
}

/// A billing or shipping address.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Address {
    /// Who the address belongs to.
    pub contact_name: String,
    /// City.
    pub city: String,
    /// Country.
    pub country: String,
    /// Street address.
    pub address: String,
    /// Postal code.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zip_code: Option<String>,
}

/// One line of the basket. The basket's prices must add up to [`PaymentRequest::price`].
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BasketItem {
    /// Your identifier for the item.
    pub id: String,
    /// Name.
    pub name: String,
    /// Category.
    pub category1: String,
    /// Subcategory.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category2: Option<String>,
    /// Physical or virtual.
    pub item_type: BasketItemType,
    /// The item's total price.
    #[serde(serialize_with = "price::serialize")]
    pub price: Decimal,
    /// The marketplace sub-merchant selling the item.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sub_merchant_key: Option<String>,
    /// The sub-merchant's share of the price.
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "price::serialize_option")]
    pub sub_merchant_price: Option<Decimal>,
}

/// An order to charge: amounts, buyer, addresses, and basket.
#[derive(Debug, Clone, Default)]
pub struct PaymentRequest {
    /// Your identifier, echoed back in responses, callbacks, and webhooks.
    pub conversation_id: Option<String>,
    /// The basket total.
    pub price: Decimal,
    /// What the buyer pays, including installment interest. Defaults to `price`.
    pub paid_price: Option<Decimal>,
    /// The currency of both prices.
    pub currency: Currency,
    /// The number of installments. Defaults to `1`.
    pub installment: Option<u8>,
    /// Your identifier for the basket.
    pub basket_id: Option<String>,
    /// Where the buyer pays from.
    pub payment_channel: PaymentChannel,
    /// What the payment is for.
    pub payment_group: PaymentGroup,
    /// The person paying.
    pub buyer: Buyer,
    /// Where the order ships. Required when the basket has physical items.
    pub shipping_address: Option<Address>,
    /// The invoice address.
    pub billing_address: Address,
    /// The basket, whose prices add up to `price`.
    pub basket_items: Vec<BasketItem>,
}

/// The card to charge: a new card, optionally saved, or a card saved before.
///
/// `Debug` output shows only the last four digits and never the CVC.
#[derive(Clone)]
pub struct PaymentCard(Card);

#[derive(Clone)]
enum Card {
    New {
        holder_name: String,
        number: String,
        expire_month: String,
        expire_year: String,
        cvc: String,
        alias: Option<String>,
        register: Register,
    },
    Stored {
        card_user_key: String,
        card_token: String,
    },
}

#[derive(Clone)]
enum Register {
    No,
    NewUser,
    ExistingUser(String),
}

impl PaymentCard {
    /// A card the buyer typed in. `expire_year` may have two or four digits.
    #[must_use]
    pub fn new(
        holder_name: impl Into<String>,
        number: impl Into<String>,
        expire_month: impl Into<String>,
        expire_year: impl Into<String>,
        cvc: impl Into<String>,
    ) -> Self {
        Self(Card::New {
            holder_name: holder_name.into(),
            number: number.into(),
            expire_month: expire_month.into(),
            expire_year: expire_year.into(),
            cvc: cvc.into(),
            alias: None,
            register: Register::No,
        })
    }

    /// A card saved earlier, identified by the keys iyzico returned when saving it.
    #[must_use]
    pub fn stored(card_user_key: impl Into<String>, card_token: impl Into<String>) -> Self {
        Self(Card::Stored {
            card_user_key: card_user_key.into(),
            card_token: card_token.into(),
        })
    }

    /// Save a new card for a new card user once the payment succeeds. The payment's
    /// `card_user_key` and `card_token` then identify it.
    #[must_use]
    pub fn register(self) -> Self {
        self.with_register(Register::NewUser)
    }

    /// Save a new card under an existing card user once the payment succeeds.
    #[must_use]
    pub fn register_for(self, card_user_key: impl Into<String>) -> Self {
        self.with_register(Register::ExistingUser(card_user_key.into()))
    }

    /// The name a saved card is listed under.
    #[must_use]
    pub fn alias(mut self, alias: impl Into<String>) -> Self {
        if let Card::New { alias: current, .. } = &mut self.0 {
            *current = Some(alias.into());
        }
        self
    }

    fn with_register(mut self, value: Register) -> Self {
        if let Card::New { register, .. } = &mut self.0 {
            *register = value;
        }
        self
    }
}

impl Serialize for PaymentCard {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match &self.0 {
            Card::New {
                holder_name,
                number,
                expire_month,
                expire_year,
                cvc,
                alias,
                register,
            } => {
                let mut map = serializer.serialize_map(None)?;
                map.serialize_entry("cardHolderName", holder_name)?;
                map.serialize_entry("cardNumber", number)?;
                map.serialize_entry("expireMonth", expire_month)?;
                map.serialize_entry("expireYear", expire_year)?;
                map.serialize_entry("cvc", cvc)?;
                map.serialize_entry("registerCard", &u8::from(!matches!(register, Register::No)))?;
                if let Some(alias) = alias {
                    map.serialize_entry("cardAlias", alias)?;
                }
                if let Register::ExistingUser(card_user_key) = register {
                    map.serialize_entry("cardUserKey", card_user_key)?;
                }
                map.end()
            }
            Card::Stored {
                card_user_key,
                card_token,
            } => {
                let mut map = serializer.serialize_map(Some(2))?;
                map.serialize_entry("cardUserKey", card_user_key)?;
                map.serialize_entry("cardToken", card_token)?;
                map.end()
            }
        }
    }
}

impl fmt::Debug for PaymentCard {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            Card::New {
                holder_name, number, ..
            } => formatter
                .debug_struct("PaymentCard")
                .field("holder_name", holder_name)
                .field("number", &masked(number))
                .finish_non_exhaustive(),
            Card::Stored { card_user_key, .. } => formatter
                .debug_struct("PaymentCard")
                .field("card_user_key", card_user_key)
                .finish_non_exhaustive(),
        }
    }
}

/// `**** 0008` for a card number.
fn masked(number: &str) -> String {
    let digits: Vec<char> = number.chars().filter(char::is_ascii_digit).collect();
    let last_four: String = digits[digits.len().saturating_sub(4)..].iter().collect();

    format!("**** {last_four}")
}

/// Options for iyzico's hosted checkout form.
#[derive(Debug, Clone, Default)]
pub struct CheckoutFormOptions {
    /// Where iyzico posts the form's `token` once the buyer finishes.
    pub callback_url: String,
    /// The installment counts to offer, such as `[2, 3, 6, 9]`. Empty offers iyzico's default.
    pub enabled_installments: Vec<u8>,
    /// Require 3D Secure for every card.
    pub force_three_ds: bool,
    /// Show the cards saved under this card user.
    pub card_user_key: Option<String>,
    /// Whether debit cards are accepted.
    pub debit_card_allowed: Option<bool>,
}

impl CheckoutFormOptions {
    /// Options with the callback URL and iyzico's defaults for everything else.
    #[must_use]
    pub fn new(callback_url: impl Into<String>) -> Self {
        Self {
            callback_url: callback_url.into(),
            ..Self::default()
        }
    }
}

/// Cancels a payment on the day it was made, releasing the full amount.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CancelRequest {
    /// Your identifier, echoed back in the response.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conversation_id: Option<String>,
    /// The payment to cancel.
    pub payment_id: String,
    /// The IP address of whoever asked for the cancellation.
    pub ip: String,
    /// Why.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<RefundReason>,
    /// More detail.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// Refunds all or part of one basket item's charge.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefundRequest {
    /// Your identifier, echoed back in the response.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conversation_id: Option<String>,
    /// The item's `payment_transaction_id` from [`Payment::item_transactions`](crate::Payment::item_transactions).
    pub payment_transaction_id: String,
    /// How much to refund.
    #[serde(serialize_with = "price::serialize")]
    pub price: Decimal,
    /// The payment's currency.
    pub currency: Currency,
    /// The IP address of whoever asked for the refund.
    pub ip: String,
    /// Why.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<RefundReason>,
    /// More detail.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// Saves a card without charging it.
///
/// Send `email` (and optionally `external_id`) to create a new card user, or
/// `card_user_key` to add the card to an existing one.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateCardRequest {
    /// Your identifier, echoed back in the response.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conversation_id: Option<String>,
    /// Your identifier for the new card user.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub external_id: Option<String>,
    /// The new card user's email address.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    /// The existing card user to add the card to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card_user_key: Option<String>,
    /// The card.
    pub card: CardInformation,
}

/// A card to save. `Debug` output shows only the last four digits.
#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CardInformation {
    /// The name the card is listed under.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card_alias: Option<String>,
    /// The name on the card.
    pub card_holder_name: String,
    /// The card number.
    pub card_number: String,
    /// Expiry month, `01` to `12`.
    pub expire_month: String,
    /// Expiry year, two or four digits.
    pub expire_year: String,
}

impl fmt::Debug for CardInformation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CardInformation")
            .field("card_alias", &self.card_alias)
            .field("card_holder_name", &self.card_holder_name)
            .field("card_number", &masked(&self.card_number))
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_new_card_is_sent_with_its_registration_choice() {
        let card = PaymentCard::new("John Doe", "5528790000000008", "12", "2030", "123");
        assert_eq!(
            serde_json::to_value(&card).unwrap(),
            json!({
                "cardHolderName": "John Doe",
                "cardNumber": "5528790000000008",
                "expireMonth": "12",
                "expireYear": "2030",
                "cvc": "123",
                "registerCard": 0,
            })
        );

        let saved = card.register_for("user-key").alias("Work");
        let value = serde_json::to_value(&saved).unwrap();
        assert_eq!(value["registerCard"], 1);
        assert_eq!(value["cardUserKey"], "user-key");
        assert_eq!(value["cardAlias"], "Work");
    }

    #[test]
    fn a_stored_card_is_sent_by_its_keys_only() {
        let card = PaymentCard::stored("user-key", "card-token")
            .register()
            .alias("ignored");

        assert_eq!(
            serde_json::to_value(&card).unwrap(),
            json!({ "cardUserKey": "user-key", "cardToken": "card-token" })
        );
    }

    #[test]
    fn debug_output_hides_the_card_number_and_cvc() {
        let card = PaymentCard::new("John Doe", "5528790000000008", "12", "2030", "987");
        let debug = format!("{card:?}");

        assert!(debug.contains("**** 0008"), "{debug}");
        assert!(!debug.contains("552879"), "{debug}");
        assert!(!debug.contains("987"), "{debug}");
    }
}
