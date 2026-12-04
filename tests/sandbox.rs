//! Live calls to iyzico's sandbox, ignored by default.
//!
//! Put sandbox credentials in the environment or in a git-ignored `.env.sandbox` next to
//! `Cargo.toml`, then run:
//!
//! ```shell
//! # .env.sandbox
//! IYZICO_SANDBOX_API_KEY=sandbox-...
//! IYZICO_SANDBOX_SECRET_KEY=sandbox-...
//!
//! cargo test --test sandbox -- --ignored
//! ```

mod common;

use laravel::http::client;
use laravel::testing::prelude::*;
use laravel_iyzico::{
    CancelRequest, CardInformation, CheckoutFormOptions, CreateCardRequest, Error, Iyzico, PaymentCard, PaymentRequest,
    RefundRequest,
};

use common::{card, order};

/// A sandbox credential from the environment, or else from `.env.sandbox`.
fn credential(name: &str) -> String {
    if let Ok(value) = std::env::var(name) {
        return value;
    }

    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/.env.sandbox");
    std::fs::read_to_string(path)
        .ok()
        .and_then(|file| {
            file.lines()
                .filter_map(|line| line.split_once('='))
                .find(|(key, _)| key.trim() == name)
                .map(|(_, value)| value.trim().trim_matches('"').to_owned())
        })
        .unwrap_or_else(|| panic!("set {name} in the environment or in .env.sandbox to run the sandbox tests"))
}

fn sandbox() -> Application {
    common::configure()
        .with_envs([
            ("IYZICO_API_KEY", credential("IYZICO_SANDBOX_API_KEY")),
            ("IYZICO_SECRET_KEY", credential("IYZICO_SANDBOX_SECRET_KEY")),
            ("IYZICO_BASE_URL", laravel_iyzico::SANDBOX_URL.to_owned()),
        ])
        .create()
}

/// The order with a conversation id no other run uses.
fn fresh_order() -> PaymentRequest {
    PaymentRequest {
        conversation_id: Some(laravel::str::uuid7().to_string()),
        ..order()
    }
}

/// A sandbox card iyzico publishes, with a valid expiry and CVC.
fn test_card(number: &str) -> PaymentCard {
    PaymentCard::new("John Doe", number, "12", "2030", "123")
}

/// The first form on a page: its action and its named fields.
fn first_form(html: &str) -> (String, Vec<(String, String)>) {
    let form = &html[html.find("<form").unwrap_or_else(|| panic!("no form in {html}"))..];
    let action = attribute(form, "action").expect("the form has an action");
    let fields = form
        .split("<input")
        .skip(1)
        .filter_map(|input| {
            let tag = &input[..input.find('>')?];
            Some((attribute(tag, "name")?, attribute(tag, "value").unwrap_or_default()))
        })
        .collect();

    (action, fields)
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let needle = format!(" {name}=\"");
    let start = tag.find(&needle)? + needle.len();
    let end = start + tag[start..].find('"')?;

    Some(tag[start..end].to_owned())
}

async fn submit(action: String, fields: &[(String, String)]) -> String {
    client::post(action)
        .form(fields)
        .ensure_successful()
        .await
        .unwrap()
        .text()
        .into_owned()
}

/// Plays the buyer on iyzico's mock 3D Secure bank: posts the page from
/// [`Iyzico::initialize_threeds`], enters the SMS code it shows (or presses Cancel), and
/// returns the fields of the callback the bank would post to the merchant.
async fn pass_mock_bank(bank_page: &str, cancel: bool) -> Vec<(String, String)> {
    let (action, fields) = first_form(bank_page);
    let sms_page = submit(action, &fields).await;

    let code = sms_page
        .split("sms code (")
        .nth(1)
        .and_then(|rest| rest.split(')').next())
        .unwrap_or_else(|| panic!("no SMS code on {sms_page}"))
        .to_owned();
    let (action, mut fields) = first_form(&sms_page);
    for (name, value) in &mut fields {
        match name.as_str() {
            "smsCode" => value.clone_from(&code),
            "isCancel" => *value = u8::from(cancel).to_string(),
            _ => {}
        }
    }
    let redirect_page = submit(action, &fields).await;

    let (action, fields) = first_form(&redirect_page);
    let callback_page = submit(action, &fields).await;

    first_form(&callback_page).1
}

async fn start_threeds(iyzico: &Iyzico, card_number: &str, cancel: bool) -> Vec<(String, String)> {
    let bank = iyzico
        .initialize_threeds(
            &fresh_order(),
            &test_card(card_number),
            "https://shop.example/api/iyzico/3ds",
        )
        .await
        .unwrap();

    pass_mock_bank(&bank.html_content, cancel).await
}

#[laravel::test(app = sandbox)]
#[ignore = "calls iyzico's sandbox"]
async fn sandbox_completes_threeds_through_the_mock_bank(app: Application) {
    let iyzico = app.resolve::<Iyzico>().await;

    let callback = start_threeds(&iyzico, "5528790000000008", false).await;
    let response = app.post("/api/iyzico/3ds/complete").form(callback).await;

    response
        .assert_status(200)
        .assert_json(json!({ "paidPrice": "10.5", "mdStatus": 1 }));
}

#[laravel::test(app = sandbox)]
#[ignore = "calls iyzico's sandbox"]
async fn sandbox_refuses_threeds_the_bank_did_not_authenticate(app: Application) {
    let iyzico = app.resolve::<Iyzico>().await;

    // The buyer cancels on the bank page, or the card's bank only attempts authentication.
    // (iyzico's "mdStatus is 0" card, 4131111111111111, fails the Luhn check.)
    for (card_number, cancel, md_status) in [("5528790000000008", true, "0"), ("4141111111111115", false, "4")] {
        let callback = start_threeds(&iyzico, card_number, cancel).await;
        assert!(
            callback
                .iter()
                .any(|(name, value)| name == "mdStatus" && value == md_status),
            "{card_number}: {callback:?}"
        );

        app.post("/api/iyzico/3ds/complete")
            .form(callback)
            .await
            .assert_status(402)
            .assert_see(&format!("mdStatus {md_status}"));
    }
}

#[laravel::test(app = sandbox)]
#[ignore = "calls iyzico's sandbox"]
async fn sandbox_rejects_a_forged_threeds_callback(app: Application) {
    let iyzico = app.resolve::<Iyzico>().await;

    let mut callback = start_threeds(&iyzico, "5528790000000008", true).await;
    for (name, value) in &mut callback {
        if name == "mdStatus" {
            *value = "1".into();
        }
        if name == "status" {
            *value = "success".into();
        }
    }

    app.post("/api/iyzico/3ds/complete")
        .form(callback)
        .await
        .assert_forbidden();
}

#[laravel::test(app = sandbox)]
#[ignore = "calls iyzico's sandbox"]
async fn sandbox_reports_why_iyzico_declines(app: Application) {
    let iyzico = app.resolve::<Iyzico>().await;

    for (card_number, expected_code, expected_group) in [
        ("4111111111111129", "10051", Some("NOT_SUFFICIENT_FUNDS")),
        ("4129111111111111", "10005", Some("DO_NOT_HONOUR")),
        ("4124111111111116", "10084", Some("INVALID_CVC2")),
        ("4127111111111113", "6001", None),
    ] {
        let error = iyzico.pay(&fresh_order(), &test_card(card_number)).await.unwrap_err();
        assert!(
            matches!(&error, Error::Api { code, message, group }
                if code == expected_code && !message.is_empty() && group.as_deref() == expected_group),
            "{card_number}: {error:?}"
        );
    }

    let error = iyzico
        .initialize_threeds(
            &fresh_order(),
            &test_card("4151111111111112"),
            "https://shop.example/3ds",
        )
        .await
        .unwrap_err();
    assert!(matches!(error, Error::Api { .. }), "{error:?}");
}

#[laravel::test(app = sandbox)]
#[ignore = "calls iyzico's sandbox"]
async fn sandbox_rejects_impossible_cancellations_refunds_and_lookups(app: Application) {
    let iyzico = app.resolve::<Iyzico>().await;
    let ip = || "85.34.78.112".to_owned();

    let locked = iyzico
        .pay(&fresh_order(), &test_card("5406670000000009"))
        .await
        .unwrap();
    let cancel = iyzico
        .cancel(&CancelRequest {
            payment_id: locked.payment_id.clone(),
            ip: ip(),
            ..CancelRequest::default()
        })
        .await;

    let payment = iyzico.pay(&fresh_order(), &card()).await.unwrap();
    let over_refund = iyzico
        .refund(&RefundRequest {
            payment_transaction_id: payment.item_transactions[0].payment_transaction_id.clone(),
            price: "1000".parse().unwrap(),
            ip: ip(),
            ..RefundRequest::default()
        })
        .await;

    let unknown = iyzico.retrieve_payment("1").await;

    for (what, result) in [
        ("cancel", cancel.map(drop)),
        ("refund", over_refund.map(drop)),
        ("retrieve", unknown.map(drop)),
    ] {
        assert!(matches!(result, Err(Error::Api { .. })), "{what}: {result:?}");
    }
}

#[laravel::test(app = sandbox)]
#[ignore = "calls iyzico's sandbox"]
async fn sandbox_looks_up_bins_and_installments(app: Application) {
    let iyzico = app.resolve::<Iyzico>().await;

    let bin = iyzico.bin("552879").await.unwrap();
    let installments = iyzico
        .installments(Some("552879"), &"100".parse().unwrap())
        .await
        .unwrap();

    assert_eq!(bin.bin_number, "552879");
    assert_eq!(bin.card_association.as_deref(), Some("MASTER_CARD"));
    assert!(!installments[0].installment_prices.is_empty());
}

#[laravel::test(app = sandbox)]
#[ignore = "calls iyzico's sandbox"]
async fn sandbox_charges_retrieves_and_refunds_a_payment(app: Application) {
    let iyzico = app.resolve::<Iyzico>().await;
    let request = fresh_order();

    let payment = iyzico.pay(&request, &card()).await.unwrap();
    let retrieved = iyzico.retrieve_payment(&payment.payment_id).await.unwrap();
    let refund = iyzico
        .refund(&RefundRequest {
            payment_transaction_id: payment.item_transactions[0].payment_transaction_id.clone(),
            price: "1.5".parse().unwrap(),
            ip: "85.34.78.112".into(),
            ..RefundRequest::default()
        })
        .await
        .unwrap();

    assert_eq!(payment.conversation_id, request.conversation_id);
    assert_eq!(retrieved.payment_status.as_deref(), Some("SUCCESS"));
    assert_eq!(retrieved.paid_price, payment.paid_price);
    assert_eq!(refund.price, "1.5".parse().unwrap());
}

#[laravel::test(app = sandbox)]
#[ignore = "calls iyzico's sandbox"]
async fn sandbox_saves_charges_and_deletes_cards(app: Application) {
    let iyzico = app.resolve::<Iyzico>().await;

    let payment = iyzico
        .pay(&fresh_order(), &card().register().alias("Test"))
        .await
        .unwrap();
    let card_user_key = payment
        .card_user_key
        .clone()
        .expect("a registered card has a card user");

    let again = iyzico
        .pay(
            &fresh_order(),
            &PaymentCard::stored(&card_user_key, payment.card_token.clone().unwrap()),
        )
        .await
        .unwrap();
    let cancellation = iyzico
        .cancel(&CancelRequest {
            payment_id: again.payment_id.clone(),
            ip: "85.34.78.112".into(),
            ..CancelRequest::default()
        })
        .await
        .unwrap();

    let saved = iyzico
        .create_card(&CreateCardRequest {
            card_user_key: Some(card_user_key.clone()),
            card: CardInformation {
                card_alias: Some("Second".into()),
                card_holder_name: "John Doe".into(),
                card_number: "4766620000000001".into(),
                expire_month: "12".into(),
                expire_year: "2030".into(),
            },
            ..CreateCardRequest::default()
        })
        .await
        .unwrap();
    let listed = iyzico.cards(&card_user_key).await.unwrap();
    iyzico.delete_card(&card_user_key, &saved.card_token).await.unwrap();
    let remaining = iyzico.cards(&card_user_key).await.unwrap();

    assert_eq!(cancellation.payment_id, again.payment_id);
    assert!(
        listed
            .card_details
            .iter()
            .any(|card| card.card_token == saved.card_token)
    );
    assert!(
        remaining
            .card_details
            .iter()
            .all(|card| card.card_token != saved.card_token)
    );
}

#[laravel::test(app = sandbox)]
#[ignore = "calls iyzico's sandbox"]
async fn sandbox_starts_threeds_and_checkout_form_payments(app: Application) {
    let iyzico = app.resolve::<Iyzico>().await;
    let request = fresh_order();

    let threeds = iyzico
        .initialize_threeds(&request, &card(), "https://shop.example/api/iyzico/3ds")
        .await
        .unwrap();
    let form = iyzico
        .initialize_checkout_form(
            &request,
            &CheckoutFormOptions::new("https://shop.example/api/iyzico/checkout"),
        )
        .await
        .unwrap();
    let unpaid = iyzico.retrieve_checkout_form(&form.token).await;

    assert!(threeds.html_content.contains("<form"), "{}", threeds.html_content);
    assert!(form.checkout_form_content.contains("<script"));
    match unpaid {
        Ok(result) => assert!(!result.is_paid()),
        Err(Error::Api { .. }) => {}
        Err(error) => panic!("unexpected error for an unpaid form: {error:?}"),
    }
}
