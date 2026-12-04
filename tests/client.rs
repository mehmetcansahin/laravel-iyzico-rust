//! The API client against Laravel's HTTP fake.

mod common;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use hmac::{Hmac, KeyInit, Mac};
use laravel::http::{Method, client};
use laravel::testing::prelude::*;
use laravel_iyzico::{
    Address, CancelRequest, CardInformation, CheckoutFormOptions, CreateCardRequest, Currency, Error, Iyzico,
    PaymentCard, PaymentChannel, PaymentGroup, RefundReason, RefundRequest,
};
use sha2::Sha256;

use common::{API_KEY, SECRET, card, order, sign};

fn payment_response(secret: &str) -> serde_json::Value {
    json!({
        "status": "success",
        "locale": "tr",
        "systemTime": 1_733_230_000_000_i64,
        "conversationId": "order-42",
        "price": 10.5,
        "paidPrice": 10.5,
        "installment": 1,
        "paymentId": "22484292",
        "fraudStatus": 1,
        "cardType": "CREDIT_CARD",
        "cardAssociation": "MASTER_CARD",
        "binNumber": "552879",
        "lastFourDigits": "0008",
        "basketId": "B42",
        "currency": "TRY",
        "itemTransactions": [{
            "itemId": "BI1",
            "paymentTransactionId": "24343421",
            "transactionStatus": 2,
            "price": 10.5,
            "paidPrice": 10.5,
        }],
        "phase": "AUTH",
        "signature": sign(secret, &["22484292", "TRY", "B42", "order-42", "10.5", "10.5"]),
    })
}

#[laravel::test(app = common::create)]
async fn pay_signs_exactly_the_body_it_sends_and_verifies_the_response(app: Application) {
    let http = client::fake()
        .with("sandbox-api.iyzipay.com/payment/auth", payment_response(SECRET))
        .prevent_stray_requests();

    let payment = app.resolve::<Iyzico>().await.pay(&order(), &card()).await.unwrap();

    assert_eq!(payment.payment_id, "22484292");
    assert_eq!(payment.paid_price, "10.5".parse().unwrap());
    assert_eq!(payment.currency, Currency::Try);
    assert_eq!(payment.item_transactions[0].payment_transaction_id, "24343421");

    let [request] = http.sent().try_into().unwrap();
    assert_eq!(request.url(), "https://sandbox-api.iyzipay.com/payment/auth");

    let credentials = request
        .header("authorization")
        .unwrap()
        .strip_prefix("IYZWSv2 ")
        .unwrap();
    let credentials = String::from_utf8(STANDARD.decode(credentials).unwrap()).unwrap();
    let (key, rest) = credentials.split_once("&randomKey:").unwrap();
    let (random, signature) = rest.split_once("&signature:").unwrap();
    assert_eq!(key, format!("apiKey:{API_KEY}"));

    let mut mac = Hmac::<Sha256>::new_from_slice(SECRET.as_bytes()).unwrap();
    mac.update(random.as_bytes());
    mac.update(b"/payment/auth");
    mac.update(request.body());
    assert_eq!(signature, hex::encode(mac.finalize().into_bytes()));

    let body = request.data();
    assert_eq!(body["locale"], "tr");
    assert_eq!(body["conversationId"], "order-42");
    assert_eq!(body["price"], "10.5");
    assert_eq!(body["paidPrice"], "10.5");
    assert_eq!(body["installment"], 1);
    assert_eq!(body["paymentChannel"], "WEB");
    assert_eq!(body["paymentGroup"], "PRODUCT");
    assert_eq!(body["currency"], "TRY");
    assert_eq!(body["basketItems"][0]["price"], "10.5");
    assert_eq!(body["basketItems"][0]["itemType"], "VIRTUAL");
    assert_eq!(body["paymentCard"]["cardNumber"], "5528790000000008");
    assert_eq!(body["paymentCard"]["registerCard"], 0);
    assert!(body.get("shippingAddress").is_none());
}

#[laravel::test(app = common::create)]
async fn a_declined_payment_is_an_api_error(app: Application) {
    let _http = client::fake().with(
        "sandbox-api.iyzipay.com/payment/auth",
        json!({
            "status": "failure",
            "errorCode": "10051",
            "errorMessage": "Kart limiti yetersiz, yetersiz bakiye",
            "errorGroup": "NOT_SUFFICIENT_FUNDS",
            "locale": "tr",
        }),
    );

    let error = app.resolve::<Iyzico>().await.pay(&order(), &card()).await.unwrap_err();

    assert!(
        matches!(&error, Error::Api { code, group: Some(group), .. } if code == "10051" && group == "NOT_SUFFICIENT_FUNDS"),
        "{error:?}"
    );
}

#[laravel::test(app = common::create)]
async fn a_response_signed_with_another_secret_or_unsigned_is_rejected(app: Application) {
    let mut unsigned = payment_response(SECRET);
    unsigned.as_object_mut().unwrap().remove("signature");
    let _http = client::fake().with(
        "sandbox-api.iyzipay.com/payment/auth",
        client::sequence().push(payment_response("someone-else")).push(unsigned),
    );
    let iyzico = app.resolve::<Iyzico>().await;

    for _ in 0..2 {
        let error = iyzico.pay(&order(), &card()).await.unwrap_err();
        assert!(matches!(error, Error::InvalidResponseSignature), "{error:?}");
    }
}

fn without_api_key() -> Application {
    common::configure().with_env("IYZICO_API_KEY", "").create()
}

#[laravel::test(app = without_api_key)]
async fn calls_without_credentials_fail_before_reaching_iyzico(app: Application) {
    let http = client::fake();

    let error = app.resolve::<Iyzico>().await.bin("552879").await.unwrap_err();

    assert!(matches!(error, Error::NotConfigured), "{error:?}");
    http.assert_nothing_sent();
}

#[laravel::test(app = common::create)]
async fn a_failed_threeds_callback_is_refused_without_calling_iyzico(app: Application) {
    let http = client::fake();
    let iyzico = app.resolve::<Iyzico>().await;
    let form = format!(
        "status=failure&paymentId=22484292&conversationId=order-42&mdStatus=0&signature={}",
        sign(SECRET, &["", "order-42", "0", "22484292", "failure"])
    );

    let callback = iyzico.verify_threeds_callback(form.as_bytes()).unwrap();
    let error = iyzico.complete_threeds(&callback).await.unwrap_err();

    assert!(
        matches!(&error, Error::ThreedsNotAuthenticated { md_status, .. } if md_status == "0"),
        "{error:?}"
    );
    http.assert_nothing_sent();
}

#[laravel::test(app = common::create)]
async fn initialize_threeds_returns_the_decoded_bank_page(app: Application) {
    let page = "<html><body>Bankaya yönlendiriliyorsunuz</body></html>";
    let http = client::fake().with(
        "sandbox-api.iyzipay.com/payment/3dsecure/initialize",
        json!({
            "status": "success",
            "conversationId": "order-42",
            "paymentId": "22484292",
            "threeDSHtmlContent": STANDARD.encode(page),
            "signature": sign(SECRET, &["22484292", "order-42"]),
        }),
    );

    let initialize = app
        .resolve::<Iyzico>()
        .await
        .initialize_threeds(&order(), &card(), "https://shop.test/api/iyzico/3ds")
        .await
        .unwrap();

    assert_eq!(initialize.html_content, page);
    assert_eq!(initialize.payment_id.as_deref(), Some("22484292"));
    http.assert_sent(|request| request.data()["callbackUrl"] == "https://shop.test/api/iyzico/3ds");
}

#[laravel::test(app = common::create)]
async fn the_checkout_form_sends_its_options_and_reports_payment(app: Application) {
    let http = client::fake()
        .with(
            "sandbox-api.iyzipay.com/payment/iyzipos/checkoutform/initialize/auth/ecom",
            json!({
                "status": "success",
                "conversationId": "order-42",
                "token": "token-1",
                "checkoutFormContent": "<script>iyzi</script>",
                "tokenExpireTime": 1800,
                "paymentPageUrl": "https://sandbox-cpp.iyzipay.com?token=token-1",
                "signature": sign(SECRET, &["order-42", "token-1"]),
            }),
        )
        .with(
            "sandbox-api.iyzipay.com/payment/iyzipos/checkoutform/auth/ecom/detail/",
            json!({
                "status": "success",
                "conversationId": "order-42",
                "token": "token-1",
                "paymentStatus": "SUCCESS",
                "paymentId": "22484292",
                "price": 10.5,
                "paidPrice": 11,
                "installment": 3,
                "currency": "TRY",
                "basketId": "B42",
                "signature": sign(SECRET, &["SUCCESS", "22484292", "TRY", "B42", "order-42", "11", "10.5", "token-1"]),
            }),
        )
        .prevent_stray_requests();
    let iyzico = app.resolve::<Iyzico>().await;
    let options = CheckoutFormOptions {
        enabled_installments: vec![1, 3, 6],
        force_three_ds: true,
        ..CheckoutFormOptions::new("https://shop.test/api/iyzico/checkout")
    };

    let form = iyzico.initialize_checkout_form(&order(), &options).await.unwrap();
    let result = iyzico.retrieve_checkout_form(&form.token).await.unwrap();

    assert_eq!(form.checkout_form_content, "<script>iyzi</script>");
    assert!(result.is_paid());
    assert_eq!(result.paid_price, Some("11".parse().unwrap()));
    http.assert_sent(|request| {
        let body = request.data();
        request.url().ends_with("/initialize/auth/ecom")
            && body["enabledInstallments"] == json!([1, 3, 6])
            && body["forceThreeDS"] == 1
            && body["callbackUrl"] == "https://shop.test/api/iyzico/checkout"
            && body.get("paymentCard").is_none()
            && body.get("installment").is_none()
    });
}

#[laravel::test(app = common::create)]
async fn a_checkout_form_whose_threeds_was_cancelled_is_not_paid(app: Application) {
    // The shape iyzico's sandbox returns after the buyer cancels 3D Secure on the hosted page.
    let _http = client::fake().with(
        "sandbox-api.iyzipay.com/payment/iyzipos/checkoutform/auth/ecom/detail/",
        json!({
            "status": "success",
            "token": "token-2",
            "paymentStatus": "FAILURE",
            "paymentId": "39255144",
            "price": 1,
            "paidPrice": 1,
            "installment": 1,
            "currency": "TRY",
            "basketId": "demo-basket",
            "mdStatus": 0,
            "itemTransactions": [],
            "signature": sign(SECRET, &["FAILURE", "39255144", "TRY", "demo-basket", "", "1", "1", "token-2"]),
        }),
    );

    let result = app
        .resolve::<Iyzico>()
        .await
        .retrieve_checkout_form("token-2")
        .await
        .unwrap();

    assert!(!result.is_paid());
    assert_eq!(result.md_status, Some(0));
    assert!(result.item_transactions.is_empty());
}

#[laravel::test(app = common::create)]
async fn installments_read_iyzicos_numeric_flags(app: Application) {
    let _http = client::fake().with(
        "sandbox-api.iyzipay.com/payment/iyzipos/installment",
        json!({
            "status": "success",
            "installmentDetails": [{
                "binNumber": "552879",
                "price": 100,
                "cardType": "CREDIT_CARD",
                "cardAssociation": "MASTER_CARD",
                "cardFamilyName": "Paraf",
                "force3ds": 0,
                "bankCode": 12,
                "bankName": "Halkbank",
                "forceCvc": 1,
                "commercial": 0,
                "installmentPrices": [
                    { "installmentNumber": 1, "installmentPrice": 100, "totalPrice": 100 },
                    { "installmentNumber": 3, "installmentPrice": 34.53, "totalPrice": 103.59 },
                ],
            }],
        }),
    );

    let details = app
        .resolve::<Iyzico>()
        .await
        .installments(Some("552879"), &"100".parse().unwrap())
        .await
        .unwrap();

    assert!(!details[0].force_3ds);
    assert!(details[0].force_cvc);
    assert_eq!(details[0].bank_code.as_deref(), Some("12"));
    assert_eq!(details[0].installment_prices[1].total_price, "103.59".parse().unwrap());
}

fn bin_response() -> serde_json::Value {
    json!({
        "status": "success",
        "binNumber": "552879",
        "cardType": "CREDIT_CARD",
        "cardAssociation": "MASTER_CARD",
        "cardFamily": "Paraf",
        "bankName": "Halkbank",
        "bankCode": 12,
        "commercial": 0,
    })
}

/// The `randomKey` of an `IYZWSv2` authorization header.
fn random_key(authorization: &str) -> String {
    let credentials = STANDARD
        .decode(authorization.strip_prefix("IYZWSv2 ").unwrap())
        .unwrap();
    let credentials = String::from_utf8(credentials).unwrap();
    let (_, rest) = credentials.split_once("&randomKey:").unwrap();

    rest.split_once("&signature:").unwrap().0.to_owned()
}

#[laravel::test(app = common::create)]
async fn every_request_sends_json_headers_and_a_fresh_random_key(app: Application) {
    let http = client::fake().with("sandbox-api.iyzipay.com/payment/bin/check", bin_response());
    let iyzico = app.resolve::<Iyzico>().await;

    let bin = iyzico.bin("552879").await.unwrap();
    iyzico.bin("552879").await.unwrap();

    assert_eq!(bin.bank_name.as_deref(), Some("Halkbank"));
    assert_eq!(bin.bank_code.as_deref(), Some("12"));
    assert!(!bin.commercial);
    let [first, second] = http.sent().try_into().unwrap();
    for request in [&first, &second] {
        assert_eq!(request.method(), Method::POST);
        assert_eq!(request.header("content-type"), Some("application/json"));
        assert_eq!(request.header("accept"), Some("application/json"));
        assert!(
            request
                .header("x-iyzi-client-version")
                .unwrap()
                .starts_with("laravel-iyzico-")
        );
        assert_eq!(request.data(), json!({ "locale": "tr", "binNumber": "552879" }));
    }
    assert_ne!(
        random_key(first.header("authorization").unwrap()),
        random_key(second.header("authorization").unwrap())
    );
}

fn english_with_trailing_slash() -> Application {
    common::configure()
        .with_envs([
            ("IYZICO_LOCALE", "en"),
            ("IYZICO_BASE_URL", "https://sandbox-api.iyzipay.com/"),
        ])
        .create()
}

#[laravel::test(app = english_with_trailing_slash)]
async fn the_configured_locale_and_endpoint_are_used(app: Application) {
    let http = client::fake().with("*", bin_response());

    app.resolve::<Iyzico>().await.bin("552879").await.unwrap();

    let [request] = http.sent().try_into().unwrap();
    assert_eq!(request.url(), "https://sandbox-api.iyzipay.com/payment/bin/check");
    assert_eq!(request.data()["locale"], "en");
}

#[laravel::test(app = common::create)]
async fn optional_order_fields_and_stored_cards_are_sent_when_set(app: Application) {
    let http = client::fake().with("sandbox-api.iyzipay.com/payment/auth", payment_response(SECRET));
    let mut request = order();
    request.paid_price = Some("11.25".parse().unwrap());
    request.installment = Some(3);
    request.currency = Currency::Eur;
    request.payment_channel = PaymentChannel::MobileIos;
    request.payment_group = PaymentGroup::Subscription;
    request.shipping_address = Some(Address {
        contact_name: "Jane Doe".into(),
        city: "Ankara".into(),
        country: "Turkey".into(),
        address: "Kızılay".into(),
        zip_code: Some("06420".into()),
    });

    // The response is still TRY: the request's fields are what this test checks.
    let _ = app
        .resolve::<Iyzico>()
        .await
        .pay(&request, &PaymentCard::stored("user-key", "card-token"))
        .await;

    let [sent] = http.sent().try_into().unwrap();
    let body = sent.data();
    assert_eq!(body["paidPrice"], "11.25");
    assert_eq!(body["installment"], 3);
    assert_eq!(body["currency"], "EUR");
    assert_eq!(body["paymentChannel"], "MOBILE_IOS");
    assert_eq!(body["paymentGroup"], "SUBSCRIPTION");
    assert_eq!(body["shippingAddress"]["zipCode"], "06420");
    assert_eq!(
        body["paymentCard"],
        json!({ "cardUserKey": "user-key", "cardToken": "card-token" })
    );
}

#[laravel::test(app = common::create)]
async fn complete_threeds_sends_the_callbacks_payment_and_conversation(app: Application) {
    let http = client::fake()
        .with(
            "sandbox-api.iyzipay.com/payment/3dsecure/auth",
            payment_response(SECRET),
        )
        .prevent_stray_requests();
    let iyzico = app.resolve::<Iyzico>().await;
    let form = format!(
        "status=success&paymentId=22484292&conversationData=opaque&conversationId=order-42&mdStatus=1&signature={}",
        sign(SECRET, &["opaque", "order-42", "1", "22484292", "success"])
    );

    let callback = iyzico.verify_threeds_callback(form.as_bytes()).unwrap();
    let payment = iyzico.complete_threeds(&callback).await.unwrap();

    assert_eq!(payment.payment_id, "22484292");
    let [request] = http.sent().try_into().unwrap();
    assert_eq!(
        request.data(),
        json!({
            "locale": "tr",
            "conversationId": "order-42",
            "paymentId": "22484292",
            "conversationData": "opaque",
        })
    );
}

#[laravel::test(app = common::create)]
async fn retrieve_payment_asks_for_the_payment_by_id(app: Application) {
    let mut response = payment_response(SECRET);
    response["paymentStatus"] = json!("SUCCESS");
    let http = client::fake()
        .with("sandbox-api.iyzipay.com/payment/detail", response)
        .prevent_stray_requests();

    let payment = app
        .resolve::<Iyzico>()
        .await
        .retrieve_payment("22484292")
        .await
        .unwrap();

    assert_eq!(payment.payment_status.as_deref(), Some("SUCCESS"));
    http.assert_sent(|request| request.data() == json!({ "locale": "tr", "paymentId": "22484292" }));
}

#[laravel::test(app = common::create)]
async fn cancel_and_refund_send_their_reasons_and_amounts(app: Application) {
    let http = client::fake()
        .with(
            "sandbox-api.iyzipay.com/payment/cancel",
            json!({ "status": "success", "paymentId": 22_484_292, "price": 10.5, "currency": "TRY", "authCode": "123456" }),
        )
        .with(
            "sandbox-api.iyzipay.com/payment/refund",
            json!({
                "status": "success",
                "paymentId": "22484292",
                "paymentTransactionId": 24_343_421,
                "price": 1.5,
                "currency": "TRY",
            }),
        )
        .prevent_stray_requests();
    let iyzico = app.resolve::<Iyzico>().await;

    let cancellation = iyzico
        .cancel(&CancelRequest {
            payment_id: "22484292".into(),
            ip: "85.34.78.112".into(),
            reason: Some(RefundReason::BuyerRequest),
            description: Some("changed mind".into()),
            ..CancelRequest::default()
        })
        .await
        .unwrap();
    let refund = iyzico
        .refund(&RefundRequest {
            conversation_id: Some("refund-1".into()),
            payment_transaction_id: "24343421".into(),
            price: "1.50".parse().unwrap(),
            ip: "85.34.78.112".into(),
            reason: Some(RefundReason::DoublePayment),
            ..RefundRequest::default()
        })
        .await
        .unwrap();

    assert_eq!(cancellation.payment_id, "22484292");
    assert_eq!(cancellation.price, "10.5".parse().unwrap());
    assert_eq!(refund.payment_transaction_id, "24343421");
    http.assert_sent(|request| {
        request.data()
            == json!({
                "locale": "tr",
                "paymentId": "22484292",
                "ip": "85.34.78.112",
                "reason": "buyer_request",
                "description": "changed mind",
            })
    });
    http.assert_sent(|request| {
        request.data()
            == json!({
                "locale": "tr",
                "conversationId": "refund-1",
                "paymentTransactionId": "24343421",
                "price": "1.5",
                "currency": "TRY",
                "ip": "85.34.78.112",
                "reason": "double_payment",
            })
    });
}

#[laravel::test(app = common::create)]
async fn stored_cards_are_created_listed_and_deleted(app: Application) {
    let card = json!({
        "cardUserKey": "user-key",
        "cardToken": "card-token",
        "cardAlias": "Work",
        "binNumber": "552879",
        "lastFourDigits": "0008",
        "cardType": "CREDIT_CARD",
        "cardAssociation": "MASTER_CARD",
        "cardFamily": "Paraf",
        "cardBankCode": 12,
        "cardBankName": "Halkbank",
    });
    let mut created = card.clone();
    created["status"] = json!("success");
    created["email"] = json!("john@example.com");
    let http = client::fake()
        .with(
            "sandbox-api.iyzipay.com/cardstorage/cards",
            json!({ "status": "success", "cardUserKey": "user-key", "cardDetails": [card] }),
        )
        .with(
            "sandbox-api.iyzipay.com/cardstorage/card",
            move |request: &client::Request| {
                if request.method() == Method::DELETE {
                    json!({ "status": "success" })
                } else {
                    created.clone()
                }
            },
        )
        .prevent_stray_requests();
    let iyzico = app.resolve::<Iyzico>().await;

    let stored = iyzico
        .create_card(&CreateCardRequest {
            external_id: Some("user-7".into()),
            email: Some("john@example.com".into()),
            card: CardInformation {
                card_alias: Some("Work".into()),
                card_holder_name: "John Doe".into(),
                card_number: "5528790000000008".into(),
                expire_month: "12".into(),
                expire_year: "2030".into(),
            },
            ..CreateCardRequest::default()
        })
        .await
        .unwrap();
    let list = iyzico.cards("user-key").await.unwrap();
    iyzico.delete_card("user-key", "card-token").await.unwrap();

    assert_eq!(stored.card_token, "card-token");
    assert_eq!(stored.card_bank_code.as_deref(), Some("12"));
    assert_eq!(list.card_details[0].last_four_digits.as_deref(), Some("0008"));
    let [create, cards, delete] = http.sent().try_into().unwrap();
    assert_eq!(
        create.data(),
        json!({
            "locale": "tr",
            "externalId": "user-7",
            "email": "john@example.com",
            "card": {
                "cardAlias": "Work",
                "cardHolderName": "John Doe",
                "cardNumber": "5528790000000008",
                "expireMonth": "12",
                "expireYear": "2030",
            },
        })
    );
    assert_eq!(cards.data(), json!({ "locale": "tr", "cardUserKey": "user-key" }));
    assert_eq!(delete.method(), Method::DELETE);
    assert_eq!(delete.url(), "https://sandbox-api.iyzipay.com/cardstorage/card");
    assert_eq!(
        delete.data(),
        json!({ "locale": "tr", "cardUserKey": "user-key", "cardToken": "card-token" })
    );
}

#[laravel::test(app = common::create)]
async fn installments_without_a_bin_ask_for_every_card_program(app: Application) {
    let http = client::fake().with(
        "sandbox-api.iyzipay.com/payment/iyzipos/installment",
        json!({ "status": "success", "installmentDetails": [] }),
    );

    let details = app
        .resolve::<Iyzico>()
        .await
        .installments(None, &"1000".parse().unwrap())
        .await
        .unwrap();

    assert!(details.is_empty());
    http.assert_sent(|request| request.data() == json!({ "locale": "tr", "price": "1000.0" }));
}

#[laravel::test(app = common::create)]
async fn failures_keep_iyzicos_code_even_when_numeric(app: Application) {
    let _http = client::fake().with(
        "*",
        client::sequence()
            .push(json!({ "status": "failure", "errorCode": 5, "errorMessage": "Geçersiz istek" }))
            .push(json!({ "status": "failure" })),
    );
    let iyzico = app.resolve::<Iyzico>().await;

    let numeric = iyzico.bin("552879").await.unwrap_err();
    let bare = iyzico.bin("552879").await.unwrap_err();

    assert!(
        matches!(&numeric, Error::Api { code, message, group: None } if code == "5" && message == "Geçersiz istek"),
        "{numeric:?}"
    );
    assert!(matches!(&bare, Error::Api { code, .. } if code.is_empty()), "{bare:?}");
}

#[laravel::test(app = common::create)]
async fn transport_failures_are_http_errors(app: Application) {
    let _http = client::fake().with(
        "*",
        client::sequence()
            .push(
                client::response()
                    .status(503)
                    .header("content-type", "text/html")
                    .body("<html>Service Unavailable</html>"),
            )
            .push(client::failed_connection()),
    );
    let iyzico = app.resolve::<Iyzico>().await;

    for _ in 0..2 {
        let error = iyzico.bin("552879").await.unwrap_err();
        assert!(matches!(error, Error::Http(_)), "{error:?}");
    }
}

#[laravel::test(app = common::create)]
async fn a_success_without_the_expected_fields_is_an_unexpected_response(app: Application) {
    let _http = client::fake().with("*", json!({ "status": "success", "bankName": "Halkbank" }));

    let error = app.resolve::<Iyzico>().await.bin("552879").await.unwrap_err();

    assert!(matches!(error, Error::UnexpectedResponse(_)), "{error:?}");
}
