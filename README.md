![Laravel Rust GA4](banners/laravel-rust-ga4.png)

# Laravel Rust GA4

[![Release](https://img.shields.io/github/v/release/jeffersongoncalves/laravel-rust-ga4?style=flat-square)](https://github.com/jeffersongoncalves/laravel-rust-ga4/releases)
[![Tests](https://img.shields.io/github/actions/workflow/status/jeffersongoncalves/laravel-rust-ga4/tests.yml?branch=main&label=tests&style=flat-square)](https://github.com/jeffersongoncalves/laravel-rust-ga4/actions/workflows/tests.yml)
[![License](https://img.shields.io/github/license/jeffersongoncalves/laravel-rust-ga4?style=flat-square)](LICENSE.md)

Google Analytics 4 client for [Laravel for Rust](https://laravel.com/rust). It covers:

- Data API reports, standard and realtime;
- Admin API conversion events: list and create;
- Measurement Protocol events sent from the server.

Built on the framework's HTTP client — `laravel::http::client::fake()` works in your tests.

Rust port of [jeffersongoncalves/laravel-ga4](https://github.com/jeffersongoncalves/laravel-ga4).

> Laravel for Rust is in beta (0.x). This crate follows it and may break with it until 1.0.

## Installation

```toml
[dependencies]
laravel-rust-ga4 = { git = "https://github.com/jeffersongoncalves/laravel-rust-ga4" }
```

```rust
Application::configure()
    .with_providers(|providers| {
        providers.add(laravel_rust_ga4::Ga4ServiceProvider);
    })
```

## Configuration

| Env | Default | Meaning |
|---|---|---|
| `GA4_ACCESS_TOKEN` | — | OAuth token for the Data and Admin APIs |
| `GA4_MEASUREMENT_ID` | — | Measurement Protocol stream (`G-XXXX`) |
| `GA4_API_SECRET` | — | Measurement Protocol API secret |
| `GA4_TIMEOUT` | `8` | Request timeout in seconds |

## Usage

```rust
use laravel::container::Inject;
use laravel_rust_ga4::{Ga4, Ga4Error};

async fn example(ga4: Inject<Ga4>) -> Result<(), Ga4Error> {
    // Last 30 days unless you pass dates (YYYY-MM-DD, "7daysAgo", "yesterday", "today").
    ga4.run_report("properties/123456", &["country"], &["activeUsers"], None, None).await?;
    ga4.run_realtime_report("123456", &[], &["activeUsers"]).await?;

    ga4.list_conversion_events("123456").await?; // Vec<Value>
    ga4.create_conversion_event("123456", "purchase").await?;

    ga4.send_event("555.777", "signup", serde_json::json!({ "plan": "pro" })).await?;
    Ok(())
}
```

Property ids are numeric, with or without the `properties/` prefix. Reports return Google's JSON as `serde_json::Value`. Measurement Protocol calls never send the access token.

Errors:

- `InvalidProperty`: the property id is not numeric. Nothing is sent.
- `MissingMeasurement`: `send_event` without `GA4_MEASUREMENT_ID` and `GA4_API_SECRET`.
- `Api { status, message }`: Google refused the call (`message` comes from `error.message`).
- `Http`: the request itself failed.

The PHP package returned `null` (or `false`, or `[]`) and logged a warning on failure; this crate returns the error instead.

## Testing

```bash
cargo test
```

## License

The MIT License (MIT). See [LICENSE](LICENSE.md).
