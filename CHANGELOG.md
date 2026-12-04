# Changelog

All notable changes to `laravel-iyzico` are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the crate follows [Semantic Versioning](https://semver.org).

## [Unreleased]

## [0.1.0] - 2026-12-04

### Added

- `IyzicoServiceProvider`, the `IyzicoConfig` section (`IYZICO_API_KEY`, `IYZICO_SECRET_KEY`, `IYZICO_BASE_URL`,
  `IYZICO_LOCALE`), and an `Iyzico` singleton that signs every request with `IYZWSv2` and verifies signed responses.
- Card payments without 3D Secure (`pay`), with new, registered, or stored cards.
- 3D Secure: `initialize_threeds`, `complete_threeds`, and the signature-verifying `ThreedsCallback` extractor.
- The hosted checkout form: `initialize_checkout_form`, `retrieve_checkout_form`, and `CheckoutFormCallback`.
- `retrieve_payment`, `cancel`, and `refund`.
- Stored cards: `create_card`, `cards`, and `delete_card`.
- `installments` and `bin` lookups.
- The `Webhook` extractor, which verifies `X-IYZ-SIGNATURE-V3`.

[Unreleased]: https://github.com/mehmetcansahin/laravel-iyzico-rust/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/mehmetcansahin/laravel-iyzico-rust/releases/tag/v0.1.0
