# Changelog

All notable changes to this package are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/).

## Unreleased

## 0.4.0 — 2026-12-17

- Requires laravel-rust 0.4 (`laravel-rust = "0.4"`; array choices in validation rules, `load_where` on models, a lowercase `Ulid` type). The crate uses none of the changed APIs, so there are no code changes; see laravel-rust's upgrade guide for the application side. Support laravel-rust 0.4, thanks @MElkmeshi, #1.
- The tests use laravel-webhook-client 0.4.

## 0.3.0 — 2026-12-09

- Requires laravel-rust 0.3 (`laravel-rust = "0.3"`; unified database API without sqlx, CSRF mismatches answered with 403). The crate uses none of the changed APIs, so nothing else changes for it; see laravel-rust's upgrade guide for the application side.
- The tests use laravel-webhook-client 0.3.

## 0.2.0 — 2026-12-04

- Requires laravel-rust 0.2. Its `laravel::db::migrations!` macro is now declared at module level (`laravel::db::migrations!(fn migrations = "...");`), so applications on laravel-rust 0.1 stay on the previous release.
- The tests use laravel-webhook-client 0.2.

## 0.1.1 — 2026-12-02

- A failing `WebhookCallSucceededEvent` or `WebhookCallFailedEvent` listener no longer makes the call run again at once and forever: the call is retried with the backoff and fails after its last try, as the job's `tries` bound it in PHP.

## 0.1.0 — 2026-12-02

First release, following spatie/laravel-webhook-server 4.0.0: `WebhookCall` with the same signature (HMAC-SHA256 of the JSON body) and headers, `CallWebhookJob` with tries, `ExponentialBackoffStrategy`, response-aware retries, `dispatch_sync` and the conditional dispatches, and the four events.
