//! The HTTP statuses the package's errors render with when a handler returns them.

mod common;

use laravel::http::client;
use laravel::testing::prelude::*;

#[laravel::test(app = common::create)]
async fn a_decline_is_payment_required_with_iyzicos_message(app: Application) {
    let _http = client::fake().with(
        "*",
        json!({ "status": "failure", "errorCode": "10051", "errorMessage": "Kart limiti yetersiz" }),
    );

    app.get("/api/iyzico/bin")
        .header("accept", "application/json")
        .await
        .assert_status(402)
        .assert_see("Kart limiti yetersiz");
}

#[laravel::test(app = common::create)]
async fn an_unreachable_iyzico_is_a_bad_gateway(app: Application) {
    let _http = client::fake().with("*", client::failed_connection());

    app.get("/api/iyzico/bin").await.assert_status(502);
}

#[laravel::test(app = common::create)]
async fn a_response_with_a_wrong_signature_is_a_bad_gateway(app: Application) {
    let _http = client::fake().with(
        "*",
        json!({
            "status": "success",
            "paymentId": "1",
            "price": 1,
            "paidPrice": 1,
            "currency": "TRY",
            "signature": "00",
        }),
    );

    let form = [
        ("status", "success".to_owned()),
        ("paymentId", "1".to_owned()),
        ("mdStatus", "1".to_owned()),
        (
            "signature",
            common::sign(common::SECRET, &["", "", "1", "1", "success"]),
        ),
    ];
    app.post("/api/iyzico/3ds/complete").form(form).await.assert_status(502);
}

fn without_secret() -> Application {
    common::configure().with_env("IYZICO_SECRET_KEY", "").create()
}

#[laravel::test(app = without_secret)]
async fn missing_credentials_are_a_server_error(app: Application) {
    let http = client::fake();

    app.get("/api/iyzico/bin").await.assert_internal_server_error();
    app.post("/api/iyzico/webhook")
        .header("x-iyz-signature-v3", "00")
        .json(json!({ "iyziEventType": "API_AUTH", "status": "SUCCESS" }))
        .await
        .assert_internal_server_error();
    http.assert_nothing_sent();
}

#[laravel::test(app = common::create)]
async fn a_checkout_callback_without_a_token_is_a_bad_request(app: Application) {
    app.post("/api/iyzico/checkout")
        .form([("status", "success")])
        .await
        .assert_bad_request();
}

#[laravel::test(app = common::create)]
async fn a_failed_threeds_callback_is_payment_required(app: Application) {
    let http = client::fake();
    let form = [
        ("status", "failure".to_owned()),
        ("paymentId", "22484292".to_owned()),
        ("conversationId", "order-42".to_owned()),
        ("mdStatus", "0".to_owned()),
        (
            "signature",
            common::sign(common::SECRET, &["", "order-42", "0", "22484292", "failure"]),
        ),
    ];

    app.post("/api/iyzico/3ds/complete").form(form).await.assert_status(402);
    http.assert_nothing_sent();
}
