use laravel::Application;
use laravel::config::Env;
use laravel::http::client;
use laravel_rust_ga4::{Ga4, Ga4Config, Ga4Error};
use serde_json::{Value, json};

fn ga4() -> Ga4 {
    Ga4::new(Ga4Config {
        access_token: "tok".into(),
        measurement_id: Some("G-ABC".into()),
        api_secret: Some("shh".into()),
        ..Ga4Config::default()
    })
}

#[tokio::test]
async fn calls_the_apis() {
    Application::configure()
        .replace_env(Env::default())
        .create()
        .scope(async || {
            let http = client::fake()
                .with(
                    "analyticsadmin.googleapis.com/*",
                    json!({ "conversionEvents": [{ "eventName": "purchase" }] }),
                )
                .with("*", json!({}));
            let ga4 = ga4();
            ga4.run_report("properties/123", &["country"], &["activeUsers"], None, None)
                .await
                .unwrap();
            let events = ga4.list_conversion_events("123").await.unwrap();
            assert_eq!(events[0]["eventName"], "purchase");
            ga4.send_event("c1", "signup", json!({ "plan": "pro" }))
                .await
                .unwrap();

            let sent = http.sent();
            assert_eq!(
                sent[0].url(),
                "https://analyticsdata.googleapis.com/v1beta/properties/123:runReport"
            );
            assert_eq!(sent[0].header("authorization"), Some("Bearer tok"));
            let body: Value = sent[0].json().unwrap();
            assert_eq!(body["dimensions"], json!([{ "name": "country" }]));
            assert_eq!(body["dateRanges"][0]["startDate"], "30daysAgo");

            assert_eq!(
                sent[2].url(),
                "https://www.google-analytics.com/mp/collect?measurement_id=G-ABC&api_secret=shh"
            );
            assert_eq!(sent[2].header("authorization"), None, "no token to GA");
            let body: Value = sent[2].json().unwrap();
            assert_eq!(body["events"][0]["params"]["plan"], "pro");
        })
        .await;
}

#[tokio::test]
async fn errors() {
    Application::configure()
        .replace_env(Env::default())
        .create()
        .scope(async || {
            let _http = client::fake().with(
                "*",
                client::response()
                    .status(403)
                    .json(json!({ "error": { "message": "PERMISSION_DENIED" } })),
            );
            let Err(Ga4Error::Api { status, message }) = ga4()
                .run_realtime_report("123", &[], &["activeUsers"])
                .await
            else {
                panic!("expected an API error");
            };
            assert_eq!((status, message.as_str()), (403, "PERMISSION_DENIED"));
            assert!(matches!(
                ga4().run_report("abc", &[], &[], None, None).await,
                Err(Ga4Error::InvalidProperty(_))
            ));
            assert!(matches!(
                Ga4::default().send_event("c1", "x", json!({})).await,
                Err(Ga4Error::MissingMeasurement)
            ));
        })
        .await;
}
