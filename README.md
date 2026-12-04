# laravel-iyzico

[iyzico](https://www.iyzico.com) payments for [Laravel Rust](https://laravel.com/rust): direct and 3D Secure card
payments, the hosted checkout form, cancellations, refunds, stored cards, installment and BIN lookups, and verified
3D Secure callbacks and webhooks.

A community package, not affiliated with iyzico or Laravel. Built from iyzico's official PHP SDK
([`iyzico/iyzipay-php`](https://github.com/iyzico/iyzipay-php) 2.0.64) and checked against the iyzico sandbox.

- Every request is signed with iyzico's `IYZWSv2` scheme.
- Every signed response (payments, 3D Secure, checkout form) is verified before you see it.
- The `ThreedsCallback` and `Webhook` extractors reject forged requests with `403` before your handler runs.
- Requests go through Laravel's HTTP client, so `client::fake()` intercepts them in your tests.
- Card numbers, CVCs, and keys never appear in `Debug` output.

> [!WARNING]
> **Beta.** This is the first release, built on Laravel Rust 0.1, which is itself in beta: expect breaking changes
> before 1.0. It's tested against iyzico's sandbox, but it hasn't processed live payments yet. Before relying on it,
> make a small live payment and refund it, and check that your webhook endpoint receives and verifies iyzico's
> notifications.

## Installation

```shell
cargo add laravel-iyzico
```

Register the provider in `src/app.rs`:

```rust
Application::configure().with_providers(|providers| {
    providers.add(laravel_iyzico::IyzicoServiceProvider);
})
```

Then add your keys from the iyzico merchant panel (Ayarlar → Firma Ayarları) to `.env`:

| Variable | Default | Meaning |
| --- | --- | --- |
| `IYZICO_API_KEY` | none | API key. |
| `IYZICO_SECRET_KEY` | none | Secret key. Signs requests and verifies signatures. |
| `IYZICO_BASE_URL` | `https://sandbox-api.iyzipay.com` | Set `https://api.iyzipay.com` in production. Plain `http` is refused except on localhost. |
| `IYZICO_LOCALE` | `tr` | Language of iyzico's messages and hosted pages, `tr` or `en`. |

Missing keys don't stop the application from starting; every call then fails with `Error::NotConfigured`. An invalid
base URL or locale does.

## Charging a card

Inject `Iyzico` into a handler, job, or command:

```rust
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel_iyzico::{Address, BasketItem, BasketItemType, Buyer, Iyzico, PaymentCard, PaymentRequest};

pub async fn store(iyzico: Inject<Iyzico>) -> laravel::Result<Json<serde_json::Value>> {
    let price: Decimal = "149.90".parse()?;
    let address = Address {
        contact_name: "Ada Yılmaz".into(),
        city: "İstanbul".into(),
        country: "Turkey".into(),
        address: "Atatürk Cd. 1".into(),
        ..Address::default()
    };
    let request = PaymentRequest {
        conversation_id: Some("order-42".into()),
        price: price.clone(),
        basket_id: Some("B42".into()),
        buyer: Buyer {
            id: "user-7".into(),
            name: "Ada".into(),
            surname: "Yılmaz".into(),
            identity_number: "11111111111".into(),
            email: "ada@example.com".into(),
            registration_address: "Atatürk Cd. 1".into(),
            city: "İstanbul".into(),
            country: "Turkey".into(),
            ip: "85.34.78.112".into(),
            ..Buyer::default()
        },
        billing_address: address,
        basket_items: vec![BasketItem {
            id: "plan-pro".into(),
            name: "Pro plan".into(),
            category1: "Subscription".into(),
            item_type: BasketItemType::Virtual,
            price,
            ..BasketItem::default()
        }],
        ..PaymentRequest::default()
    };
    let card = PaymentCard::new("Ada Yılmaz", "5528790000000008", "12", "2030", "123").register();

    let payment = iyzico.pay(&request, &card).await?;

    // Keep payment.card_user_key and payment.card_token to charge the card again later
    // with PaymentCard::stored(card_user_key, card_token).
    Ok(Json(json!({ "paymentId": payment.payment_id })))
}
```

Amounts are `laravel::numeric::Decimal`, never floats. The basket's prices must add up to `price`; `paid_price`
defaults to `price`, `installment` to `1`, `currency` to TRY, and `payment_group` to `PRODUCT`. Shipping addresses are
required when the basket has physical items.

## 3D Secure

Start the payment and return the bank's page to the buyer:

```rust
use laravel::view::Html;

pub async fn store(iyzico: Inject<Iyzico>) -> laravel::Result<Html> {
    let initialize = iyzico
        .initialize_threeds(&request, &card, &route!(threeds_callback)?)
        .await?;

    Ok(Html::raw(initialize.html_content))
}
```

The bank posts the result back to `callback_url`. `ThreedsCallback` verifies its signature, and `complete_threeds`
charges the card (or returns `Error::ThreedsNotAuthenticated` without calling iyzico):

```rust
use laravel_iyzico::{Iyzico, ThreedsCallback};

pub async fn threeds_callback(iyzico: Inject<Iyzico>, callback: ThreedsCallback) -> laravel::Result<Redirect> {
    let payment = iyzico.complete_threeds(&callback).await?;
    // Mark the order `payment.conversation_id` paid...

    Ok(Redirect::to("/orders"))
}
```

The bank posts from another site: register the route outside CSRF protection (in the `api` group, or with
`.without_middleware::<PreventRequestForgery>()`), and don't rely on the buyer's session in it. Identify the order by
`conversation_id` instead.

## Checkout form

Let iyzico host the card form:

```rust
use laravel_iyzico::{CheckoutFormOptions, Iyzico};

let options = CheckoutFormOptions {
    enabled_installments: vec![1, 2, 3, 6],
    ..CheckoutFormOptions::new(route!(checkout_callback)?)
};
let form = iyzico.initialize_checkout_form(&request, &options).await?;
// Render form.checkout_form_content next to <div id="iyzipay-checkout-form" class="responsive"></div>,
// or redirect to form.payment_page_url.
```

iyzico posts the form's token back. The token isn't signed, so always retrieve the result, whose response is:

```rust
use laravel_iyzico::{CheckoutFormCallback, Iyzico};

pub async fn checkout_callback(iyzico: Inject<Iyzico>, callback: CheckoutFormCallback) -> laravel::Result<Redirect> {
    let result = iyzico.retrieve_checkout_form(&callback.token).await?;

    if result.is_paid() {
        // Mark the order `result.basket_id` paid. iyzico doesn't echo the form's
        // conversation id here, so identify the order by basket id or by the token.
    }

    Ok(Redirect::to("/orders"))
}
```

What the buyer can do on the hosted page, as observed on iyzico's sandbox:

- **Declined card**, or a debit card when `debit_card_allowed: Some(false)`: iyzico shows the reason on its page and
  the buyer can try another card. No callback arrives until an attempt finishes.
- **Installments**: the buyer picks among `enabled_installments` (all of the card's when empty). `paid_price` then
  includes the interest, and `installment` holds the count.
- **3D Secure**: forced by `force_three_ds`; the sandbox also required it for the debit card we tried. A buyer who
  cancels it reaches your callback with `is_paid()` false and `md_status` `Some(0)`, so check `is_paid()` before
  fulfilling.
- **Saved cards**: with `card_user_key`, the page lists that user's cards. Its "iyzico ile kartımı kaydet" checkbox
  saves the card to the buyer's own iyzico account instead, not under your card user; save cards for yourself with
  `PaymentCard::register` or `create_card`.

## Webhooks

Set your webhook URL in the merchant panel and take a `Webhook`, which verifies the `X-IYZ-SIGNATURE-V3` header:

```rust
use laravel_iyzico::Webhook;

routing.api(|route| {
    route.post("/iyzico/webhook", async |webhook: Webhook| {
        if webhook.is_success() {
            // webhook.event_type, webhook.payment_conversation_id, webhook.iyzi_payment_id...
        }
        StatusCode::OK
    });
});
```

iyzico retries until it gets a `2xx`, so make handling idempotent.

## Cancellations, refunds, cards, installments

```rust
use laravel_iyzico::{CancelRequest, CardInformation, CreateCardRequest, RefundRequest};

// Same day: release the whole payment.
iyzico.cancel(&CancelRequest { payment_id, ip, ..CancelRequest::default() }).await?;

// Refund part of one basket item's charge.
iyzico.refund(&RefundRequest {
    payment_transaction_id: payment.item_transactions[0].payment_transaction_id.clone(),
    price: "50".parse()?,
    ip,
    ..RefundRequest::default()
}).await?;

// Stored cards.
let card = iyzico.create_card(&CreateCardRequest {
    email: Some("ada@example.com".into()),
    card: CardInformation { card_holder_name, card_number, expire_month, expire_year, card_alias: None },
    ..CreateCardRequest::default()
}).await?;
let cards = iyzico.cards(card.card_user_key.as_deref().unwrap()).await?;
iyzico.delete_card(&card_user_key, &card.card_token).await?;

// Lookups.
let options = iyzico.installments(Some("552879"), &"1000".parse()?).await?;
let bin = iyzico.bin("552879").await?;
```

Like every Laravel HTTP call, these run inside the application: in a handler, job, command, or `Application::scope`.

## Errors

| `Error` variant | Status | When |
| --- | --- | --- |
| `Api { code, message, group }` | 402 | iyzico answered `"status": "failure"`, such as a declined card. |
| `ThreedsNotAuthenticated { status, md_status }` | 402 | The buyer didn't pass 3D Secure. |
| `InvalidSignature` | 403 | A callback or webhook is unsigned or forged. |
| `InvalidPayload` | 400 | A callback or webhook body couldn't be read. |
| `InvalidResponseSignature` | 502 | iyzico's response signature is missing or wrong. |
| `Http`, `UnexpectedResponse` | 502 | iyzico couldn't be reached or sent unexpected JSON. |
| `NotConfigured` | 500 | `IYZICO_API_KEY` or `IYZICO_SECRET_KEY` isn't set. |

Map statuses differently in `with_errors` if you prefer.

## Testing your application

Fake iyzico with Laravel's HTTP client fake. Signed responses must carry a valid `signature`: the hex HMAC-SHA256,
keyed with your test secret, of the signed fields joined with `:` (for payments: `paymentId`, `currency`, `basketId`,
`conversationId`, `paidPrice`, `price`).

```rust
let http = client::fake().with(
    "sandbox-api.iyzipay.com/payment/auth",
    json!({ "status": "failure", "errorCode": "10051", "errorMessage": "Kart limiti yetersiz" }),
);
```

## Testing this package

```shell
cargo test                                   # offline: unit, HTTP-fake, and route tests
cargo test --test sandbox -- --ignored       # live: iyzico's sandbox
```

The sandbox tests read `IYZICO_SANDBOX_API_KEY` and `IYZICO_SANDBOX_SECRET_KEY` from the environment, or from a
git-ignored `.env.sandbox` next to `Cargo.toml`.

- The offline tests check the callback and webhook extractors against the signature samples published in iyzico's
  SDK, every endpoint's path, method, and body against Laravel's HTTP fake, and the status each error renders with.
- The sandbox tests charge, retrieve, refund, and cancel payments; store, list, and delete cards; look up BINs and
  installments; decline iyzico's error cards with their documented codes; and complete 3D Secure end to end by
  playing the buyer on iyzico's mock bank, including cancelled, unauthenticated, and forged callbacks.

## Not in this version

The subscription API (`/v2/subscription`), marketplace sub-merchant onboarding, pre-authorization and post-auth, BKM
Express, Pay with iyzico, amount-based refunds (`/v2/payment/refund`), and reporting.

## License

MIT. See [LICENSE.md](LICENSE.md).
