//! What iyzico sends back.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use laravel::numeric::Decimal;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use crate::model::Currency;
use crate::price;

/// A response whose fields iyzico signs.
pub(crate) trait Signed {
    /// The signature iyzico sent, if any.
    fn signature(&self) -> Option<&str>;

    /// The signed fields, in iyzico's order; missing fields sign as empty strings.
    fn signed_fields(&self) -> Vec<String>;
}

/// A completed or retrieved payment.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Payment {
    /// iyzico's identifier for the payment.
    #[serde(deserialize_with = "string_or_number")]
    pub payment_id: String,
    /// Your identifier from the request.
    pub conversation_id: Option<String>,
    /// Your basket identifier from the request.
    pub basket_id: Option<String>,
    /// The basket total.
    pub price: Decimal,
    /// What the buyer paid, including installment interest.
    pub paid_price: Decimal,
    /// The currency of both prices.
    pub currency: Currency,
    /// The number of installments.
    pub installment: Option<u32>,
    /// iyzico's payment status, such as `SUCCESS`. Only [`Iyzico::retrieve_payment`](crate::Iyzico::retrieve_payment) returns it.
    pub payment_status: Option<String>,
    /// `1` when iyzico's fraud check approved the payment, `0` while it's under review.
    pub fraud_status: Option<i32>,
    /// iyzico's commission rate on the payment.
    pub merchant_commission_rate: Option<Decimal>,
    /// iyzico's commission on the payment.
    pub merchant_commission_rate_amount: Option<Decimal>,
    /// iyzico's commission on installment interest.
    pub iyzi_commission_rate_amount: Option<Decimal>,
    /// iyzico's fixed fee.
    pub iyzi_commission_fee: Option<Decimal>,
    /// `CREDIT_CARD`, `DEBIT_CARD`, or `PREPAID_CARD`.
    pub card_type: Option<String>,
    /// `VISA`, `MASTER_CARD`, `AMERICAN_EXPRESS`, or `TROY`.
    pub card_association: Option<String>,
    /// The card program, such as `Bonus` or `World`.
    pub card_family: Option<String>,
    /// The card user, when the card was saved or charged from storage.
    pub card_user_key: Option<String>,
    /// The saved card, when the card was saved or charged from storage.
    pub card_token: Option<String>,
    /// The card's first six digits.
    pub bin_number: Option<String>,
    /// The card's last four digits.
    pub last_four_digits: Option<String>,
    /// The bank's authorization code.
    pub auth_code: Option<String>,
    /// `AUTH`, `PRE_AUTH`, or `POST_AUTH`.
    pub phase: Option<String>,
    /// The 3D Secure result, `1` when authenticated.
    pub md_status: Option<i32>,
    /// One charge per basket item, which refunds refer to.
    #[serde(default)]
    pub item_transactions: Vec<ItemTransaction>,
    signature: Option<String>,
}

impl Signed for Payment {
    fn signature(&self) -> Option<&str> {
        self.signature.as_deref()
    }

    fn signed_fields(&self) -> Vec<String> {
        vec![
            self.payment_id.clone(),
            self.currency.as_str().to_owned(),
            self.basket_id.clone().unwrap_or_default(),
            self.conversation_id.clone().unwrap_or_default(),
            price::signature_text(&self.paid_price),
            price::signature_text(&self.price),
        ]
    }
}

/// The charge for one basket item.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct ItemTransaction {
    /// Your basket item identifier.
    pub item_id: String,
    /// iyzico's identifier for the charge, which [`RefundRequest`](crate::RefundRequest) takes.
    #[serde(deserialize_with = "string_or_number")]
    pub payment_transaction_id: String,
    /// `2` once the charge is approved.
    pub transaction_status: Option<i32>,
    /// The item's price.
    pub price: Decimal,
    /// What the buyer paid for the item.
    pub paid_price: Decimal,
    /// What you receive for the item after commissions.
    pub merchant_payout_amount: Option<Decimal>,
    /// The marketplace sub-merchant that sold the item.
    pub sub_merchant_key: Option<String>,
    /// The sub-merchant's share.
    pub sub_merchant_price: Option<Decimal>,
}

/// The start of a 3D Secure payment.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct ThreedsInitialize {
    /// The page that sends the buyer to their bank. Return it as the response body.
    pub html_content: String,
    /// iyzico's identifier for the pending payment.
    pub payment_id: Option<String>,
    /// Your identifier from the request.
    pub conversation_id: Option<String>,
    signature: Option<String>,
}

impl<'de> Deserialize<'de> for ThreedsInitialize {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Body {
            #[serde(rename = "threeDSHtmlContent")]
            html_content: String,
            #[serde(default, deserialize_with = "optional_string_or_number")]
            payment_id: Option<String>,
            conversation_id: Option<String>,
            signature: Option<String>,
        }

        let body = Body::deserialize(deserializer)?;
        let html = STANDARD
            .decode(body.html_content.trim())
            .map_err(serde::de::Error::custom)?;

        Ok(Self {
            html_content: String::from_utf8(html).map_err(serde::de::Error::custom)?,
            payment_id: body.payment_id,
            conversation_id: body.conversation_id,
            signature: body.signature,
        })
    }
}

impl Signed for ThreedsInitialize {
    fn signature(&self) -> Option<&str> {
        self.signature.as_deref()
    }

    fn signed_fields(&self) -> Vec<String> {
        vec![
            self.payment_id.clone().unwrap_or_default(),
            self.conversation_id.clone().unwrap_or_default(),
        ]
    }
}

/// A hosted checkout form, ready to show.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct CheckoutFormInitialize {
    /// Identifies the form; iyzico posts it to your callback URL.
    pub token: String,
    /// A `<script>` that renders the form inside `<div id="iyzipay-checkout-form">`.
    pub checkout_form_content: String,
    /// A page hosting the form, for redirecting instead of embedding.
    pub payment_page_url: Option<String>,
    /// How many seconds the token stays valid.
    pub token_expire_time: Option<u64>,
    /// Your identifier from the request.
    pub conversation_id: Option<String>,
    signature: Option<String>,
}

impl Signed for CheckoutFormInitialize {
    fn signature(&self) -> Option<&str> {
        self.signature.as_deref()
    }

    fn signed_fields(&self) -> Vec<String> {
        vec![self.conversation_id.clone().unwrap_or_default(), self.token.clone()]
    }
}

/// The outcome of a hosted checkout form.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct CheckoutFormResult {
    /// The form's token.
    pub token: String,
    /// `SUCCESS` once paid; see [`is_paid`](Self::is_paid).
    pub payment_status: Option<String>,
    /// iyzico's identifier for the payment.
    #[serde(default, deserialize_with = "optional_string_or_number")]
    pub payment_id: Option<String>,
    /// Empty in iyzico's sandbox, which doesn't echo the conversation id given to
    /// [`Iyzico::initialize_checkout_form`](crate::Iyzico::initialize_checkout_form).
    /// Identify the order by [`basket_id`](Self::basket_id) or the token instead.
    pub conversation_id: Option<String>,
    /// Your basket identifier from the request.
    pub basket_id: Option<String>,
    /// The basket total.
    pub price: Option<Decimal>,
    /// What the buyer paid, including installment interest.
    pub paid_price: Option<Decimal>,
    /// The currency of both prices.
    pub currency: Option<Currency>,
    /// The number of installments the buyer chose.
    pub installment: Option<u32>,
    /// `1` when iyzico's fraud check approved the payment, `0` while it's under review.
    pub fraud_status: Option<i32>,
    /// The card user. Empty in iyzico's sandbox, even when the buyer paid with a card saved
    /// under [`CheckoutFormOptions::card_user_key`](crate::CheckoutFormOptions::card_user_key).
    pub card_user_key: Option<String>,
    /// The saved card, under the same conditions as `card_user_key`.
    pub card_token: Option<String>,
    /// `CREDIT_CARD`, `DEBIT_CARD`, or `PREPAID_CARD`.
    pub card_type: Option<String>,
    /// `VISA`, `MASTER_CARD`, `AMERICAN_EXPRESS`, or `TROY`.
    pub card_association: Option<String>,
    /// The card's first six digits.
    pub bin_number: Option<String>,
    /// The card's last four digits.
    pub last_four_digits: Option<String>,
    /// The 3D Secure result, `1` when the bank authenticated the buyer. A buyer who cancels
    /// 3D Secure leaves a `FAILURE` result with `mdStatus` `0`.
    pub md_status: Option<i32>,
    /// One charge per basket item, which refunds refer to.
    #[serde(default)]
    pub item_transactions: Vec<ItemTransaction>,
    signature: Option<String>,
}

impl CheckoutFormResult {
    /// Whether the buyer paid.
    #[must_use]
    pub fn is_paid(&self) -> bool {
        self.payment_status.as_deref() == Some("SUCCESS")
    }
}

impl Signed for CheckoutFormResult {
    fn signature(&self) -> Option<&str> {
        self.signature.as_deref()
    }

    fn signed_fields(&self) -> Vec<String> {
        vec![
            self.payment_status.clone().unwrap_or_default(),
            self.payment_id.clone().unwrap_or_default(),
            self.currency.map_or("", Currency::as_str).to_owned(),
            self.basket_id.clone().unwrap_or_default(),
            self.conversation_id.clone().unwrap_or_default(),
            price::optional_signature_text(self.paid_price.as_ref()),
            price::optional_signature_text(self.price.as_ref()),
            self.token.clone(),
        ]
    }
}

/// A cancelled payment.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Cancellation {
    /// The cancelled payment.
    #[serde(deserialize_with = "string_or_number")]
    pub payment_id: String,
    /// The amount released.
    pub price: Decimal,
    /// Its currency.
    pub currency: Currency,
    /// The bank's authorization code.
    pub auth_code: Option<String>,
    /// Your identifier from the request.
    pub conversation_id: Option<String>,
}

/// A refunded charge.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Refund {
    /// The payment the charge belongs to.
    #[serde(deserialize_with = "string_or_number")]
    pub payment_id: String,
    /// The refunded charge.
    #[serde(deserialize_with = "string_or_number")]
    pub payment_transaction_id: String,
    /// The amount refunded.
    pub price: Decimal,
    /// Its currency.
    pub currency: Currency,
    /// The bank's authorization code.
    pub auth_code: Option<String>,
    /// Your identifier from the request.
    pub conversation_id: Option<String>,
}

/// A saved card.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct StoredCard {
    /// The card user the card is saved under.
    pub card_user_key: Option<String>,
    /// Identifies the card; charge it with [`PaymentCard::stored`](crate::PaymentCard::stored).
    pub card_token: String,
    /// The name the card is listed under.
    pub card_alias: Option<String>,
    /// The card's first six digits.
    pub bin_number: Option<String>,
    /// The card's last four digits.
    pub last_four_digits: Option<String>,
    /// `CREDIT_CARD`, `DEBIT_CARD`, or `PREPAID_CARD`.
    pub card_type: Option<String>,
    /// `VISA`, `MASTER_CARD`, `AMERICAN_EXPRESS`, or `TROY`.
    pub card_association: Option<String>,
    /// The card program, such as `Bonus`.
    pub card_family: Option<String>,
    /// The issuing bank's code.
    #[serde(default, deserialize_with = "optional_string_or_number")]
    pub card_bank_code: Option<String>,
    /// The issuing bank's name.
    pub card_bank_name: Option<String>,
    /// The new card user's email, when the request created one.
    pub email: Option<String>,
    /// Your identifier for the new card user, when the request created one.
    pub external_id: Option<String>,
}

/// The cards saved under a card user.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct CardList {
    /// The card user.
    pub card_user_key: String,
    /// The user's cards.
    #[serde(default)]
    pub card_details: Vec<StoredCard>,
}

/// The installment options one card offers for one amount.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct InstallmentDetail {
    /// The card's first six digits.
    pub bin_number: String,
    /// The amount the options are for.
    pub price: Decimal,
    /// `CREDIT_CARD`, `DEBIT_CARD`, or `PREPAID_CARD`.
    pub card_type: Option<String>,
    /// `VISA`, `MASTER_CARD`, `AMERICAN_EXPRESS`, or `TROY`.
    pub card_association: Option<String>,
    /// The card program, such as `Bonus`.
    pub card_family_name: Option<String>,
    /// The issuing bank's name.
    pub bank_name: Option<String>,
    /// The issuing bank's code.
    #[serde(default, deserialize_with = "optional_string_or_number")]
    pub bank_code: Option<String>,
    /// Whether the card must pay with 3D Secure.
    #[serde(rename = "force3ds", default, deserialize_with = "flag")]
    pub force_3ds: bool,
    /// Whether the card must send its CVC.
    #[serde(default, deserialize_with = "flag")]
    pub force_cvc: bool,
    /// Whether it's a business card.
    #[serde(default, deserialize_with = "flag")]
    pub commercial: bool,
    /// One option per installment count.
    #[serde(default)]
    pub installment_prices: Vec<InstallmentPrice>,
}

/// One installment option.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct InstallmentPrice {
    /// How many installments.
    pub installment_number: u32,
    /// Each installment's amount.
    pub installment_price: Decimal,
    /// The total the buyer pays.
    pub total_price: Decimal,
}

/// What a card's first six digits tell about it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct BinInfo {
    /// The digits looked up.
    pub bin_number: String,
    /// `CREDIT_CARD`, `DEBIT_CARD`, or `PREPAID_CARD`.
    pub card_type: Option<String>,
    /// `VISA`, `MASTER_CARD`, `AMERICAN_EXPRESS`, or `TROY`.
    pub card_association: Option<String>,
    /// The card program, such as `Bonus`.
    pub card_family: Option<String>,
    /// The issuing bank's name.
    pub bank_name: Option<String>,
    /// The issuing bank's code.
    #[serde(default, deserialize_with = "optional_string_or_number")]
    pub bank_code: Option<String>,
    /// Whether it's a business card.
    #[serde(default, deserialize_with = "flag")]
    pub commercial: bool,
}

/// iyzico sends identifiers as strings in some responses and as numbers in others.
pub(crate) fn string_or_number<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    optional_string_or_number(deserializer)?.ok_or_else(|| serde::de::Error::custom("expected a string or number"))
}

pub(crate) fn optional_string_or_number<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<String>, D::Error> {
    match Value::deserialize(deserializer)? {
        Value::String(text) => Ok(Some(text)),
        Value::Number(number) => Ok(Some(number.to_string())),
        Value::Null => Ok(None),
        other => Err(serde::de::Error::custom(format!(
            "expected a string or number, found {other}"
        ))),
    }
}

/// iyzico sends yes/no fields as `0` and `1`.
fn flag<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    match Value::deserialize(deserializer)? {
        Value::Bool(flag) => Ok(flag),
        Value::Number(number) => Ok(number.as_i64() != Some(0)),
        Value::Null => Ok(false),
        other => Err(serde::de::Error::custom(format!("expected 0 or 1, found {other}"))),
    }
}
