//! [iyzico](https://www.iyzico.com) payments for [Laravel Rust](https://laravel.com/rust).
//!
//! Register [`IyzicoServiceProvider`] in `src/app.rs`, set `IYZICO_API_KEY` and
//! `IYZICO_SECRET_KEY`, then inject [`Iyzico`] into handlers, jobs, and commands:
//!
//! - Charge a card directly with [`Iyzico::pay`], or with 3D Secure through
//!   [`Iyzico::initialize_threeds`] and [`Iyzico::complete_threeds`].
//! - Let iyzico host the card form with [`Iyzico::initialize_checkout_form`] and
//!   [`Iyzico::retrieve_checkout_form`].
//! - Cancel, refund, store cards, and look up installments and BIN numbers.
//!
//! Every request is signed with iyzico's `IYZWSv2` scheme, and every signed response,
//! 3D Secure callback ([`ThreedsCallback`]), and webhook ([`Webhook`]) is verified in
//! constant time before your code sees it.

mod callback;
mod client;
mod config;
mod error;
mod model;
mod price;
mod provider;
mod response;
mod signature;
mod webhook;

pub use callback::{CheckoutFormCallback, ThreedsCallback};
pub use client::Iyzico;
pub use config::{IyzicoConfig, PRODUCTION_URL, SANDBOX_URL};
pub use error::Error;
pub use model::{
    Address, BasketItem, BasketItemType, Buyer, CancelRequest, CardInformation, CheckoutFormOptions, CreateCardRequest,
    Currency, Locale, ParseLocaleError, PaymentCard, PaymentChannel, PaymentGroup, PaymentRequest, RefundReason,
    RefundRequest,
};
pub use provider::IyzicoServiceProvider;
pub use response::{
    BinInfo, Cancellation, CardList, CheckoutFormInitialize, CheckoutFormResult, InstallmentDetail, InstallmentPrice,
    ItemTransaction, Payment, Refund, StoredCard, ThreedsInitialize,
};
pub use webhook::Webhook;
