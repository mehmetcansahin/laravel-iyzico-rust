use laravel::http::client;
use laravel::numeric::Decimal;
use serde::Serialize;
use serde::de::{DeserializeOwned, IgnoredAny};
use serde_json::Value;

use crate::callback::ThreedsCallback;
use crate::model::{
    Address, BasketItem, Buyer, CancelRequest, CheckoutFormOptions, CreateCardRequest, Currency, Locale, PaymentCard,
    PaymentChannel, PaymentGroup, PaymentRequest, RefundRequest,
};
use crate::response::{
    BinInfo, Cancellation, CardList, CheckoutFormInitialize, CheckoutFormResult, InstallmentDetail, Payment, Refund,
    Signed, StoredCard, ThreedsInitialize,
};
use crate::webhook::Webhook;
use crate::{Error, IyzicoConfig, price, signature};

const CLIENT_VERSION: &str = concat!("laravel-iyzico-", env!("CARGO_PKG_VERSION"));

/// The iyzico API client, registered as a singleton by
/// [`IyzicoServiceProvider`](crate::IyzicoServiceProvider).
///
/// Requests go through Laravel's HTTP client, so `client::fake()` intercepts them in tests.
#[derive(Debug, Clone)]
pub struct Iyzico {
    config: IyzicoConfig,
}

#[derive(Clone, Copy)]
enum Method {
    Post,
    Delete,
}

impl Iyzico {
    /// A client for the given credentials and endpoint.
    #[must_use]
    pub fn new(config: IyzicoConfig) -> Self {
        Self { config }
    }

    /// The configuration the client signs and sends with.
    #[must_use]
    pub fn config(&self) -> &IyzicoConfig {
        &self.config
    }

    /// Charges a card without 3D Secure.
    ///
    /// # Errors
    ///
    /// [`Error::Api`] when iyzico declines, and the transport and verification errors of
    /// every call.
    pub async fn pay(&self, request: &PaymentRequest, card: &PaymentCard) -> Result<Payment, Error> {
        let body = PaymentBody::direct(request, card, None);

        self.signed(Method::Post, "/payment/auth", &body).await
    }

    /// Starts a 3D Secure payment. Return [`ThreedsInitialize::html_content`] to the buyer;
    /// their bank then posts a [`ThreedsCallback`] to `callback_url`.
    ///
    /// # Errors
    ///
    /// [`Error::Api`] when iyzico rejects the card or the request.
    pub async fn initialize_threeds(
        &self,
        request: &PaymentRequest,
        card: &PaymentCard,
        callback_url: &str,
    ) -> Result<ThreedsInitialize, Error> {
        let body = PaymentBody::direct(request, card, Some(callback_url));

        self.signed(Method::Post, "/payment/3dsecure/initialize", &body).await
    }

    /// Completes a 3D Secure payment from its verified callback.
    ///
    /// # Errors
    ///
    /// [`Error::ThreedsNotAuthenticated`] when the buyer didn't pass 3D Secure, without
    /// calling iyzico, and [`Error::Api`] when iyzico declines.
    pub async fn complete_threeds(&self, callback: &ThreedsCallback) -> Result<Payment, Error> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Body<'a> {
            #[serde(skip_serializing_if = "Option::is_none")]
            conversation_id: Option<&'a str>,
            payment_id: &'a str,
            #[serde(skip_serializing_if = "Option::is_none")]
            conversation_data: Option<&'a str>,
        }

        if !callback.is_authenticated() {
            return Err(Error::ThreedsNotAuthenticated {
                status: callback.status.clone(),
                md_status: callback.md_status.clone().unwrap_or_default(),
            });
        }

        let body = Body {
            conversation_id: callback.conversation_id.as_deref(),
            payment_id: &callback.payment_id,
            conversation_data: callback.conversation_data.as_deref(),
        };

        self.signed(Method::Post, "/payment/3dsecure/auth", &body).await
    }

    /// Looks up a payment.
    ///
    /// # Errors
    ///
    /// [`Error::Api`] when iyzico doesn't know the payment.
    pub async fn retrieve_payment(&self, payment_id: &str) -> Result<Payment, Error> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Body<'a> {
            payment_id: &'a str,
        }

        self.signed(Method::Post, "/payment/detail", &Body { payment_id }).await
    }

    /// Creates a hosted checkout form. Embed
    /// [`CheckoutFormInitialize::checkout_form_content`] or redirect to its
    /// `payment_page_url`; iyzico then posts a
    /// [`CheckoutFormCallback`](crate::CheckoutFormCallback) to the callback URL.
    ///
    /// # Errors
    ///
    /// [`Error::Api`] when iyzico rejects the request.
    pub async fn initialize_checkout_form(
        &self,
        request: &PaymentRequest,
        options: &CheckoutFormOptions,
    ) -> Result<CheckoutFormInitialize, Error> {
        let body = PaymentBody::checkout_form(request, options);

        self.signed(
            Method::Post,
            "/payment/iyzipos/checkoutform/initialize/auth/ecom",
            &body,
        )
        .await
    }

    /// Retrieves the outcome of a checkout form by its token. Check
    /// [`CheckoutFormResult::is_paid`] before fulfilling the order.
    ///
    /// # Errors
    ///
    /// [`Error::Api`] when iyzico doesn't know the token.
    pub async fn retrieve_checkout_form(&self, token: &str) -> Result<CheckoutFormResult, Error> {
        #[derive(Serialize)]
        struct Body<'a> {
            token: &'a str,
        }

        self.signed(
            Method::Post,
            "/payment/iyzipos/checkoutform/auth/ecom/detail/",
            &Body { token },
        )
        .await
    }

    /// Cancels a payment made today.
    ///
    /// # Errors
    ///
    /// [`Error::Api`] when the payment can't be cancelled, such as after end of day.
    pub async fn cancel(&self, request: &CancelRequest) -> Result<Cancellation, Error> {
        self.send(Method::Post, "/payment/cancel", request).await
    }

    /// Refunds all or part of one basket item's charge.
    ///
    /// # Errors
    ///
    /// [`Error::Api`] when the charge can't be refunded.
    pub async fn refund(&self, request: &RefundRequest) -> Result<Refund, Error> {
        self.send(Method::Post, "/payment/refund", request).await
    }

    /// Saves a card without charging it.
    ///
    /// # Errors
    ///
    /// [`Error::Api`] when iyzico rejects the card.
    pub async fn create_card(&self, request: &CreateCardRequest) -> Result<StoredCard, Error> {
        self.send(Method::Post, "/cardstorage/card", request).await
    }

    /// Lists the cards saved under a card user.
    ///
    /// # Errors
    ///
    /// [`Error::Api`] when iyzico doesn't know the card user.
    pub async fn cards(&self, card_user_key: &str) -> Result<CardList, Error> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Body<'a> {
            card_user_key: &'a str,
        }

        self.send(Method::Post, "/cardstorage/cards", &Body { card_user_key })
            .await
    }

    /// Deletes a saved card.
    ///
    /// # Errors
    ///
    /// [`Error::Api`] when iyzico doesn't know the card.
    pub async fn delete_card(&self, card_user_key: &str, card_token: &str) -> Result<(), Error> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Body<'a> {
            card_user_key: &'a str,
            card_token: &'a str,
        }

        let body = Body {
            card_user_key,
            card_token,
        };
        self.send::<IgnoredAny>(Method::Delete, "/cardstorage/card", &body)
            .await
            .map(drop)
    }

    /// The installment options for an amount on cards starting with `bin_number`, or
    /// on every card program when `bin_number` is `None`.
    ///
    /// # Errors
    ///
    /// [`Error::Api`] when iyzico rejects the lookup.
    pub async fn installments(
        &self,
        bin_number: Option<&str>,
        price: &Decimal,
    ) -> Result<Vec<InstallmentDetail>, Error> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Body<'a> {
            #[serde(skip_serializing_if = "Option::is_none")]
            bin_number: Option<&'a str>,
            price: price::Text<'a>,
        }

        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Installments {
            #[serde(default)]
            installment_details: Vec<InstallmentDetail>,
        }

        let body = Body {
            bin_number,
            price: price::Text(price),
        };
        let installments: Installments = self.send(Method::Post, "/payment/iyzipos/installment", &body).await?;

        Ok(installments.installment_details)
    }

    /// What a card's first six digits tell about it.
    ///
    /// # Errors
    ///
    /// [`Error::Api`] when iyzico doesn't know the BIN.
    pub async fn bin(&self, bin_number: &str) -> Result<BinInfo, Error> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Body<'a> {
            bin_number: &'a str,
        }

        self.send(Method::Post, "/payment/bin/check", &Body { bin_number })
            .await
    }

    /// Parses a 3D Secure callback form and checks its signature.
    ///
    /// The [`ThreedsCallback`] extractor calls this; use it directly when you read the
    /// body yourself.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidSignature`] when the signature is missing or wrong, and
    /// [`Error::InvalidPayload`] when the body isn't a form.
    pub fn verify_threeds_callback(&self, body: &[u8]) -> Result<ThreedsCallback, Error> {
        ThreedsCallback::verify(body, self.secret()?)
    }

    /// Parses a webhook's JSON body and checks its `X-IYZ-SIGNATURE-V3` header.
    ///
    /// The [`Webhook`] extractor calls this; use it directly when you read the body
    /// yourself.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidSignature`] when the signature is missing or wrong, and
    /// [`Error::InvalidPayload`] when the body isn't a webhook.
    pub fn verify_webhook(&self, body: &[u8], signature: Option<&str>) -> Result<Webhook, Error> {
        Webhook::verify(body, signature, self.secret()?)
    }

    fn secret(&self) -> Result<&str, Error> {
        self.config.secret_key().ok_or(Error::NotConfigured)
    }

    /// Sends a request and verifies the signature of iyzico's response.
    async fn signed<T: DeserializeOwned + Signed>(
        &self,
        method: Method,
        path: &str,
        body: &impl Serialize,
    ) -> Result<T, Error> {
        let response: T = self.send(method, path, body).await?;
        let fields = response.signed_fields();
        let fields: Vec<&str> = fields.iter().map(String::as_str).collect();

        match response.signature() {
            Some(signature) if signature::verify_joined(self.secret()?, &fields, signature) => Ok(response),
            _ => Err(Error::InvalidResponseSignature),
        }
    }

    /// Signs a request with `IYZWSv2`, sends it, and decodes a successful response.
    async fn send<T: DeserializeOwned>(&self, method: Method, path: &str, body: &impl Serialize) -> Result<T, Error> {
        let (Some(api_key), Some(secret)) = (self.config.api_key(), self.config.secret_key()) else {
            return Err(Error::NotConfigured);
        };
        let base_url = self.config.validated_base_url().map_err(|_| Error::NotConfigured)?;

        let body = serde_json::to_string(&Envelope {
            locale: self.config.locale,
            body,
        })
        .expect("iyzico request bodies are structs with string keys");
        let random = laravel::str::random(16);
        let authorization = signature::authorization(api_key, secret, &random, path, &body);

        let url = format!("{base_url}{path}");
        let request = match method {
            Method::Post => client::post(url),
            Method::Delete => client::delete(url),
        };
        let response = request
            .header("authorization", authorization)
            .header("x-iyzi-client-version", CLIENT_VERSION)
            .accept_json()
            .body(body, "application/json")
            .await?;

        let value: Value = response.json()?;
        if value.get("status").and_then(Value::as_str) != Some("success") {
            return Err(api_error(&value));
        }

        Ok(serde_json::from_value(value)?)
    }
}

/// Every request carries the configured locale beside its own fields.
#[derive(Serialize)]
struct Envelope<'a, T: Serialize> {
    locale: Locale,
    #[serde(flatten)]
    body: &'a T,
}

/// The order fields shared by direct, 3D Secure, and checkout form payments.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PaymentBody<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    conversation_id: Option<&'a str>,
    price: price::Text<'a>,
    paid_price: price::Text<'a>,
    currency: Currency,
    #[serde(skip_serializing_if = "Option::is_none")]
    installment: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    payment_channel: Option<PaymentChannel>,
    payment_group: PaymentGroup,
    #[serde(skip_serializing_if = "Option::is_none")]
    basket_id: Option<&'a str>,
    buyer: &'a Buyer,
    #[serde(skip_serializing_if = "Option::is_none")]
    shipping_address: Option<&'a Address>,
    billing_address: &'a Address,
    basket_items: &'a [BasketItem],
    #[serde(skip_serializing_if = "Option::is_none")]
    payment_card: Option<&'a PaymentCard>,
    #[serde(skip_serializing_if = "Option::is_none")]
    callback_url: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    enabled_installments: Option<&'a [u8]>,
    #[serde(rename = "forceThreeDS", skip_serializing_if = "Option::is_none")]
    force_three_ds: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    card_user_key: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    debit_card_allowed: Option<bool>,
}

impl<'a> PaymentBody<'a> {
    fn order(request: &'a PaymentRequest) -> Self {
        Self {
            conversation_id: request.conversation_id.as_deref(),
            price: price::Text(&request.price),
            paid_price: price::Text(request.paid_price.as_ref().unwrap_or(&request.price)),
            currency: request.currency,
            installment: None,
            payment_channel: None,
            payment_group: request.payment_group,
            basket_id: request.basket_id.as_deref(),
            buyer: &request.buyer,
            shipping_address: request.shipping_address.as_ref(),
            billing_address: &request.billing_address,
            basket_items: &request.basket_items,
            payment_card: None,
            callback_url: None,
            enabled_installments: None,
            force_three_ds: None,
            card_user_key: None,
            debit_card_allowed: None,
        }
    }

    fn direct(request: &'a PaymentRequest, card: &'a PaymentCard, callback_url: Option<&'a str>) -> Self {
        Self {
            installment: Some(request.installment.unwrap_or(1)),
            payment_channel: Some(request.payment_channel),
            payment_card: Some(card),
            callback_url,
            ..Self::order(request)
        }
    }

    fn checkout_form(request: &'a PaymentRequest, options: &'a CheckoutFormOptions) -> Self {
        Self {
            callback_url: Some(&options.callback_url),
            enabled_installments: (!options.enabled_installments.is_empty())
                .then_some(options.enabled_installments.as_slice()),
            force_three_ds: options.force_three_ds.then_some(1),
            card_user_key: options.card_user_key.as_deref(),
            debit_card_allowed: options.debit_card_allowed,
            ..Self::order(request)
        }
    }
}

fn api_error(value: &Value) -> Error {
    let text = |key: &str| match value.get(key) {
        Some(Value::String(text)) => Some(text.clone()),
        Some(Value::Number(number)) => Some(number.to_string()),
        _ => None,
    };

    Error::Api {
        code: text("errorCode").unwrap_or_default(),
        message: text("errorMessage").unwrap_or_else(|| "iyzico didn't say why".to_owned()),
        group: text("errorGroup"),
    }
}
