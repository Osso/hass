use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde_json::Value;

use crate::config::Config;

pub struct Client {
    http: reqwest::Client,
    base: String,
    token: String,
}

const RETRIES: u32 = 3;

impl Client {
    pub fn new(config: &Config) -> Result<Self> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .context("building HTTP client")?;
        Ok(Self {
            http,
            base: config.url.clone(),
            token: config.token.clone(),
        })
    }

    pub async fn get(&self, path: &str) -> Result<Value> {
        self.request(reqwest::Method::GET, path, None).await
    }

    pub async fn post(&self, path: &str, body: Value) -> Result<Value> {
        self.request(reqwest::Method::POST, path, Some(body)).await
    }

    async fn request(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<Value> {
        let url = format!("{}/api/{}", self.base, path.trim_start_matches('/'));
        let mut last_err = None;
        for attempt in 1..=RETRIES {
            let mut req = self
                .http
                .request(method.clone(), &url)
                .bearer_auth(&self.token);
            if let Some(body) = &body {
                req = req.json(body);
            }
            match send(req).await {
                Ok(value) => return Ok(value),
                Err(err) if attempt < RETRIES && is_transient(&err) => {
                    eprintln!("warning: attempt {attempt} failed ({err}), retrying...");
                    tokio::time::sleep(Duration::from_millis(500 * u64::from(attempt))).await;
                    last_err = Some(err);
                }
                Err(err) => return Err(err),
            }
        }
        Err(last_err.expect("loop ran at least once"))
    }
}

async fn send(req: reqwest::RequestBuilder) -> Result<Value> {
    let resp = req.send().await.context("sending request")?;
    let status = resp.status();
    let text = resp.text().await.context("reading response body")?;
    if !status.is_success() {
        bail!("HTTP {status}: {text}");
    }
    if text.is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(&text).with_context(|| format!("parsing response: {text}"))
}

fn is_transient(err: &anyhow::Error) -> bool {
    let text = err.to_string();
    text.contains("sending request")
        || text.contains("HTTP 502")
        || text.contains("HTTP 503")
        || text.contains("HTTP 504")
}
