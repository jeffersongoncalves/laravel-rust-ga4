//! Google Analytics 4 client for Laravel for Rust: Data API reports (standard and realtime),
//! Admin API conversion events and Measurement Protocol events.

use std::fmt;
use std::time::Duration;

use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use laravel::http::client::{self, PendingRequest};
use serde_json::{Map, Value, json};

const DATA_API: &str = "https://analyticsdata.googleapis.com/v1beta";
const ADMIN_API: &str = "https://analyticsadmin.googleapis.com/v1beta";
const MEASUREMENT_PROTOCOL: &str = "https://www.google-analytics.com/mp/collect";

/// Package config, read from `GA4_*` env vars.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ga4Config {
    /// OAuth token for the Data and Admin APIs. `GA4_ACCESS_TOKEN`.
    pub access_token: String,
    /// Measurement Protocol stream. `GA4_MEASUREMENT_ID`.
    pub measurement_id: Option<String>,
    /// Measurement Protocol secret. `GA4_API_SECRET`.
    pub api_secret: Option<String>,
    /// `GA4_TIMEOUT` in seconds, default 8.
    pub timeout: Duration,
}

impl Default for Ga4Config {
    fn default() -> Self {
        Self {
            access_token: String::new(),
            measurement_id: None,
            api_secret: None,
            timeout: Duration::from_secs(8),
        }
    }
}

/// A failed call.
#[derive(Debug)]
pub enum Ga4Error {
    /// Not a numeric property id (optionally prefixed with `properties/`).
    InvalidProperty(String),
    /// `send_event` without a measurement id or API secret.
    MissingMeasurement,
    /// Google refused the call (`error.message`).
    Api {
        status: u16,
        message: String,
    },
    Http(client::Error),
}

impl fmt::Display for Ga4Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidProperty(id) => write!(
                f,
                "Invalid GA4 property id: [{id}]. Expected a numeric id, optionally prefixed with 'properties/'."
            ),
            Self::MissingMeasurement => f.write_str("GA4 measurement_id and api_secret required"),
            Self::Api { status, message } => write!(f, "GA4 API error ({status}): {message}"),
            Self::Http(error) => write!(f, "GA4 request failed: {error}"),
        }
    }
}

impl std::error::Error for Ga4Error {}

pub type Result<T> = std::result::Result<T, Ga4Error>;

/// Google Analytics 4 client.
#[derive(Debug, Clone, Default)]
pub struct Ga4 {
    config: Ga4Config,
}

fn property(id: &str) -> Result<&str> {
    let id = id.strip_prefix("properties/").unwrap_or(id);
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Ga4Error::InvalidProperty(id.to_owned()));
    }
    Ok(id)
}

fn named(names: &[&str]) -> Value {
    names.iter().map(|name| json!({ "name": name })).collect()
}

/// Report body: `dimensions`/`metrics` only when not empty.
fn report_body(dimensions: &[&str], metrics: &[&str]) -> Map<String, Value> {
    let mut body = Map::new();
    if !dimensions.is_empty() {
        body.insert("dimensions".into(), named(dimensions));
    }
    if !metrics.is_empty() {
        body.insert("metrics".into(), named(metrics));
    }
    body
}

#[allow(clippy::missing_errors_doc)]
impl Ga4 {
    #[must_use]
    pub fn new(config: Ga4Config) -> Self {
        Self { config }
    }

    fn http(&self) -> PendingRequest {
        PendingRequest::new()
            .timeout(self.config.timeout)
            .accept_json()
    }

    fn api(&self) -> PendingRequest {
        let request = self.http();
        if self.config.access_token.is_empty() {
            request
        } else {
            request.token(&self.config.access_token)
        }
    }

    async fn send(request: PendingRequest) -> Result<Value> {
        let response = request.send().await.map_err(Ga4Error::Http)?;
        let body: Value = response.json().unwrap_or(Value::Null);
        if response.failed() {
            return Err(Ga4Error::Api {
                status: response.status().as_u16(),
                message: body["error"]["message"]
                    .as_str()
                    .map_or_else(|| response.text().into_owned(), str::to_owned),
            });
        }
        Ok(body)
    }

    /// Data API report. Dates are `YYYY-MM-DD` or relative (`30daysAgo`, `yesterday`, `today`);
    /// they default to the last 30 days.
    pub async fn run_report(
        &self,
        property_id: &str,
        dimensions: &[&str],
        metrics: &[&str],
        start_date: Option<&str>,
        end_date: Option<&str>,
    ) -> Result<Value> {
        let id = property(property_id)?;
        let mut body = report_body(dimensions, metrics);
        body.insert(
            "dateRanges".into(),
            json!([{
                "startDate": start_date.unwrap_or("30daysAgo"),
                "endDate": end_date.unwrap_or("today"),
            }]),
        );
        let url = format!("{DATA_API}/properties/{id}:runReport");
        Self::send(self.api().post(url).json(Value::Object(body))).await
    }

    pub async fn run_realtime_report(
        &self,
        property_id: &str,
        dimensions: &[&str],
        metrics: &[&str],
    ) -> Result<Value> {
        let id = property(property_id)?;
        let url = format!("{DATA_API}/properties/{id}:runRealtimeReport");
        let body = Value::Object(report_body(dimensions, metrics));
        Self::send(self.api().post(url).json(body)).await
    }

    /// The property's conversion events (`conversionEvents`, empty when none).
    pub async fn list_conversion_events(&self, property_id: &str) -> Result<Vec<Value>> {
        let id = property(property_id)?;
        let url = format!("{ADMIN_API}/properties/{id}/conversionEvents");
        let mut body = Self::send(self.api().get(url)).await?;
        Ok(match body["conversionEvents"].take() {
            Value::Array(events) => events,
            _ => Vec::new(),
        })
    }

    pub async fn create_conversion_event(
        &self,
        property_id: &str,
        event_name: &str,
    ) -> Result<Value> {
        let id = property(property_id)?;
        let url = format!("{ADMIN_API}/properties/{id}/conversionEvents");
        Self::send(
            self.api()
                .post(url)
                .json(json!({ "eventName": event_name })),
        )
        .await
    }

    /// Send one event through the Measurement Protocol, with the configured stream and secret.
    pub async fn send_event(&self, client_id: &str, event_name: &str, params: Value) -> Result<()> {
        let (Some(measurement_id), Some(api_secret)) =
            (&self.config.measurement_id, &self.config.api_secret)
        else {
            return Err(Ga4Error::MissingMeasurement);
        };
        let request = self
            .http()
            .post(MEASUREMENT_PROTOCOL)
            .query([
                ("measurement_id", measurement_id),
                ("api_secret", api_secret),
            ])
            .json(json!({
                "client_id": client_id,
                "events": [{ "name": event_name, "params": params }],
            }));
        Self::send(request).await.map(drop)
    }
}

/// Reads `GA4_*` env vars and registers a shared [`Ga4`].
pub struct Ga4ServiceProvider;

impl ServiceProvider for Ga4ServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        let filled = |key: &str| env.get::<String>(key).filter(|v| !v.is_empty());
        config.set(Ga4Config {
            access_token: filled("GA4_ACCESS_TOKEN").unwrap_or_default(),
            measurement_id: filled("GA4_MEASUREMENT_ID"),
            api_secret: filled("GA4_API_SECRET"),
            timeout: env
                .get::<u64>("GA4_TIMEOUT")
                .map_or(Ga4Config::default().timeout, Duration::from_secs),
        });
    }

    fn register(&self, app: &mut Registrar) {
        let config = app.config().section::<Ga4Config>().clone();
        app.instance(Ga4::new(config));
    }
}
