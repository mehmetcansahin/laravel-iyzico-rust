#![allow(dead_code, reason = "each test crate uses a different part of the fixtures")]

use hmac::{Hmac, KeyInit, Mac};
use laravel::foundation::ApplicationBuilder;
use laravel::http::Json;
use laravel::testing::prelude::*;
use laravel_iyzico::{
    Address, BasketItem, BasketItemType, Buyer, CheckoutFormCallback, Iyzico, IyzicoServiceProvider, PaymentCard,
    PaymentRequest, ThreedsCallback, Webhook,
};
use serde_json::Value;
use sha2::Sha256;

pub const API_KEY: &str = "sandbox-test-api-key";
pub const SECRET: &str = "sandbox-test-secret-key";

/// A test application with the provider, credentials, and routes taking the extractors.
pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([("IYZICO_API_KEY", API_KEY), ("IYZICO_SECRET_KEY", SECRET)])
        .with_providers(|providers| {
            providers.add(IyzicoServiceProvider);
        })
        .with_routing(|routing, _| {
            routing.api(|route| {
                route.post("/iyzico/3ds", async |callback: ThreedsCallback| {
                    Json(json!({
                        "paymentId": callback.payment_id,
                        "authenticated": callback.is_authenticated(),
                    }))
                });
                route.post("/iyzico/checkout", async |callback: CheckoutFormCallback| {
                    callback.token
                });
                route.post("/iyzico/webhook", async |webhook: Webhook| {
                    Json(json!({ "event": webhook.event_type, "success": webhook.is_success() }))
                });
                route.post("/iyzico/3ds/complete", complete_threeds);
                route.get("/iyzico/bin", bin);
            });
        })
}

/// Completes a 3D Secure payment the way an application's callback route does.
async fn complete_threeds(iyzico: Inject<Iyzico>, callback: ThreedsCallback) -> laravel::Result<Json<Value>> {
    let payment = iyzico.complete_threeds(&callback).await?;

    Ok(Json(json!({
        "paymentId": payment.payment_id,
        "conversationId": payment.conversation_id,
        "paidPrice": payment.paid_price.to_string(),
        "mdStatus": payment.md_status,
    })))
}

/// Any API call from a handler, for the statuses its errors render with.
async fn bin(iyzico: Inject<Iyzico>) -> laravel::Result<Json<Value>> {
    let bin = iyzico.bin("552879").await?;

    Ok(Json(json!({ "bank": bin.bank_name })))
}

pub fn create() -> Application {
    configure().create()
}

/// iyzico's response signature: the hex HMAC-SHA256 of the fields joined with `:`.
pub fn sign(secret: &str, fields: &[&str]) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();
    mac.update(fields.join(":").as_bytes());
    hex::encode(mac.finalize().into_bytes())
}

pub fn order() -> PaymentRequest {
    PaymentRequest {
        conversation_id: Some("order-42".into()),
        price: "10.50".parse().unwrap(),
        basket_id: Some("B42".into()),
        buyer: Buyer {
            id: "BY42".into(),
            name: "John".into(),
            surname: "Doe".into(),
            identity_number: "74300864791".into(),
            email: "john@example.com".into(),
            registration_address: "Nidakule Göztepe, Merdivenköy Mah. Bora Sok. No:1".into(),
            city: "Istanbul".into(),
            country: "Turkey".into(),
            ip: "85.34.78.112".into(),
            ..Buyer::default()
        },
        billing_address: Address {
            contact_name: "John Doe".into(),
            city: "Istanbul".into(),
            country: "Turkey".into(),
            address: "Nidakule Göztepe, Merdivenköy Mah. Bora Sok. No:1".into(),
            ..Address::default()
        },
        basket_items: vec![BasketItem {
            id: "BI1".into(),
            name: "Pro plan".into(),
            category1: "Subscription".into(),
            item_type: BasketItemType::Virtual,
            price: "10.50".parse().unwrap(),
            ..BasketItem::default()
        }],
        ..PaymentRequest::default()
    }
}

/// iyzico's sandbox card that always succeeds.
pub fn card() -> PaymentCard {
    PaymentCard::new("John Doe", "5528790000000008", "12", "2030", "123")
}
