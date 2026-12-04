//! Callbacks and webhooks, checked against the signatures in iyzico's official samples.

mod common;

use laravel::testing::prelude::*;

/// The secret of iyzico's callback signature sample.
const CALLBACK_SECRET: &str = "jLc7GQHD2pyJoqXDeEcTnGHYtP7Ai5jl";

/// The secret of iyzico's webhook signature samples.
const WEBHOOK_SECRET: &str = "sandbox-UuLnD7wZa0a3DmytfIrwHQqAMfqCNJrs";

fn with_secret(secret: &str) -> Application {
    common::configure().with_env("IYZICO_SECRET_KEY", secret).create()
}

fn callback_form(status: &str, signature: Option<&str>) -> Vec<(&'static str, String)> {
    let mut form = vec![
        ("status", status.to_owned()),
        ("paymentId", "22484292".to_owned()),
        ("conversationData", String::new()),
        ("conversationId", String::new()),
        ("mdStatus", "1".to_owned()),
    ];
    if let Some(signature) = signature {
        form.push(("signature", signature.to_owned()));
    }
    form
}

#[laravel::test]
async fn a_signed_threeds_callback_reaches_the_handler() {
    let app = with_secret(CALLBACK_SECRET);
    let signature = "a4f73b80bb32a6ef8358090bbd8609a49a7b53f463048f8ef147496e236d04f0";

    app.post("/api/iyzico/3ds")
        .form(callback_form("success", Some(signature)))
        .await
        .assert_status(200)
        .assert_json(json!({ "paymentId": "22484292", "authenticated": true }));
}

#[laravel::test]
async fn a_tampered_or_unsigned_threeds_callback_is_forbidden() {
    let app = with_secret(CALLBACK_SECRET);
    let signature = "a4f73b80bb32a6ef8358090bbd8609a49a7b53f463048f8ef147496e236d04f0";

    app.post("/api/iyzico/3ds")
        .form(callback_form("failure", Some(signature)))
        .await
        .assert_forbidden();

    app.post("/api/iyzico/3ds")
        .form(callback_form("success", None))
        .await
        .assert_forbidden();
}

#[laravel::test]
async fn a_threeds_callback_signed_with_another_secret_is_forbidden() {
    let app = common::create();
    let signature = "a4f73b80bb32a6ef8358090bbd8609a49a7b53f463048f8ef147496e236d04f0";

    app.post("/api/iyzico/3ds")
        .form(callback_form("success", Some(signature)))
        .await
        .assert_forbidden();
}

#[laravel::test]
async fn a_checkout_form_webhook_with_iyzicos_sample_signature_is_accepted() {
    let app = with_secret(WEBHOOK_SECRET);

    app.post("/api/iyzico/webhook")
        .header(
            "x-iyz-signature-v3",
            "4031c575763486a2d2bf3f7ace0baebfcd6bed65393ab4df3fe80c00d5fd6878",
        )
        .json(json!({
            "paymentConversationId": "conversationId",
            "merchantId": 3_382_172,
            "token": "e828c62d-fd12-4b1a-ad5a-380f15fe6596",
            "status": "SUCCESS",
            "iyziReferenceCode": "77e1635c-6b39-475a-8b7b-ca15ad0cd4ac",
            "iyziEventType": "CHECKOUT_FORM_AUTH",
            "iyziEventTime": 1_721_825_036_103_i64,
            "iyziPaymentId": 22_483_975,
        }))
        .await
        .assert_status(200)
        .assert_json(json!({ "event": "CHECKOUT_FORM_AUTH", "success": true }));
}

#[laravel::test]
async fn a_direct_payment_webhook_with_iyzicos_sample_signature_is_accepted() {
    let app = with_secret(WEBHOOK_SECRET);

    app.post("/api/iyzico/webhook")
        .header(
            "x-iyz-signature-v3",
            "92c7a72b7741bc83eb696066605c894778c87297b2c88d6037670666230e18ae",
        )
        .json(json!({
            "paymentConversationId": "conversationId",
            "merchantId": 3_382_172,
            "paymentId": 22_484_059,
            "status": "SUCCESS",
            "iyziReferenceCode": "a9af8e6b-4401-4928-b6b8-40419aaa3d0f",
            "iyziEventType": "API_AUTH",
            "iyziEventTime": 1_721_825_828_467_i64,
            "iyziPaymentId": 22_484_059,
        }))
        .await
        .assert_status(200)
        .assert_json(json!({ "event": "API_AUTH", "success": true }));
}

#[laravel::test]
async fn a_webhook_with_a_wrong_or_missing_signature_is_forbidden() {
    let app = with_secret(WEBHOOK_SECRET);
    let payload = json!({
        "paymentConversationId": "conversationId",
        "paymentId": 22_484_059,
        "status": "FAILURE",
        "iyziEventType": "API_AUTH",
        "iyziPaymentId": 22_484_059,
    });

    app.post("/api/iyzico/webhook")
        .header(
            "x-iyz-signature-v3",
            "92c7a72b7741bc83eb696066605c894778c87297b2c88d6037670666230e18ae",
        )
        .json(payload.clone())
        .await
        .assert_forbidden();

    app.post("/api/iyzico/webhook").json(payload).await.assert_forbidden();
}

#[laravel::test]
async fn a_malformed_webhook_is_a_bad_request() {
    let app = with_secret(WEBHOOK_SECRET);

    app.post("/api/iyzico/webhook")
        .header("x-iyz-signature-v3", "00")
        .json(json!({ "unexpected": true }))
        .await
        .assert_bad_request();
}

#[laravel::test(app = common::create)]
async fn the_checkout_form_callback_carries_the_token(app: Application) {
    app.post("/api/iyzico/checkout")
        .form([("token", "e828c62d-fd12-4b1a-ad5a-380f15fe6596")])
        .await
        .assert_status(200)
        .assert_see("e828c62d-fd12-4b1a-ad5a-380f15fe6596");
}
