//! Endpoint diagnostik sementara untuk memastikan apakah jaringan Vercel bisa
//! mencapai sumber data. File ini hanya dipakai saat mengecek, lalu dihapus.

use std::time::Duration;

use axum::{http::StatusCode, response::Json, routing::get, Router};
use kaze_anime_api::init_tracing;
use serde_json::{json, Value};
use tower::ServiceBuilder;
use vercel_runtime::{axum::VercelLayer, Error};

#[tokio::main]
async fn main() -> Result<(), Error> {
    init_tracing();

    let app = Router::new()
        .route("/diag", get(diag))
        .route("/api/diag", get(diag))
        .fallback(diag);

    let app = ServiceBuilder::new().layer(VercelLayer::new()).service(app);

    vercel_runtime::run(app).await
}

async fn diag() -> (StatusCode, Json<Value>) {
    let client = match reqwest::Client::builder()
        .user_agent(
            "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 \
             (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 KazeAnimeAPI/0.1",
        )
        .timeout(Duration::from_secs(15))
        .build()
    {
        Ok(client) => client,
        Err(error) => {
            return (
                StatusCode::OK,
                Json(json!({ "clientError": error.to_string() })),
            )
        }
    };

    match client.get("https://otakudesu.blog/").send().await {
        Ok(response) => {
            let status = response.status().as_u16();
            let cf_ray = response
                .headers()
                .get("cf-ray")
                .and_then(|value| value.to_str().ok())
                .unwrap_or_default()
                .to_string();
            let mitigated = response
                .headers()
                .get("cf-mitigated")
                .and_then(|value| value.to_str().ok())
                .unwrap_or_default()
                .to_string();
            let body = response.text().await.unwrap_or_default();
            let title = body
                .split("<title>")
                .nth(1)
                .and_then(|rest| rest.split("</title>").next())
                .unwrap_or_default()
                .trim()
                .to_string();

            (
                StatusCode::OK,
                Json(json!({
                    "upstreamStatus": status,
                    "cfRay": cf_ray,
                    "cfMitigated": mitigated,
                    "title": title,
                })),
            )
        }
        Err(error) => (
            StatusCode::OK,
            Json(json!({ "requestError": error.to_string() })),
        ),
    }
}
