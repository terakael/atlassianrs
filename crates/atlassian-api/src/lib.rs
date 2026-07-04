pub mod config;

use anyhow::{Context, Result};
use reqwest::blocking::{Client, RequestBuilder, Response};
use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION, CONTENT_TYPE};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::time::Duration;

pub struct AtlassianClient {
    client: Client,
    base_url: String,
    auth_header: String,
}

impl AtlassianClient {
    pub fn new(base_url: impl Into<String>, pat: impl AsRef<str>) -> Result<Self> {
        // Jira/Confluence Server PAT auth uses Bearer token
        let auth_header = format!("Bearer {}", pat.as_ref());

        let client = Client::builder()
            .danger_accept_invalid_certs(true)
            .timeout(Duration::from_secs(30))
            .build()
            .context("failed to build HTTP client")?;

        Ok(Self {
            client,
            base_url: base_url.into().trim_end_matches('/').to_string(),
            auth_header,
        })
    }

    fn default_headers(&self) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(
            AUTHORIZATION,
            HeaderValue::from_str(&self.auth_header).unwrap(),
        );
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        headers
    }

    pub fn get(&self, path: &str) -> RequestBuilder {
        self.client
            .get(format!("{}{}", self.base_url, path))
            .headers(self.default_headers())
    }

    pub fn post(&self, path: &str) -> RequestBuilder {
        self.client
            .post(format!("{}{}", self.base_url, path))
            .headers(self.default_headers())
    }

    pub fn put(&self, path: &str) -> RequestBuilder {
        self.client
            .put(format!("{}{}", self.base_url, path))
            .headers(self.default_headers())
    }

    pub fn delete(&self, path: &str) -> RequestBuilder {
        self.client
            .delete(format!("{}{}", self.base_url, path))
            .headers(self.default_headers())
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    pub fn get_bytes(&self, url: &str) -> Result<Vec<u8>> {
        // Build a separate client with Authorization baked into default_headers —
        // this ensures the header is preserved through redirects, which Confluence
        // uses for attachment downloads.
        let mut default_headers = HeaderMap::new();
        default_headers.insert(
            AUTHORIZATION,
            HeaderValue::from_str(&self.auth_header).unwrap(),
        );
        let client = Client::builder()
            .danger_accept_invalid_certs(true)
            .timeout(Duration::from_secs(60))
            .default_headers(default_headers)
            .build()
            .context("failed to build download client")?;

        let resp = client.get(url).send().context("request failed")?;
        let status = resp.status();
        if !status.is_success() {
            anyhow::bail!("HTTP {status} fetching {url}");
        }
        Ok(resp
            .bytes()
            .context("failed to read response bytes")?
            .to_vec())
    }

    pub fn multipart_post(&self, path: &str) -> RequestBuilder {
        let mut headers = self.default_headers();
        // Remove Content-Type so reqwest sets it with the multipart boundary
        headers.remove(CONTENT_TYPE);
        // Required by Atlassian to bypass CSRF check on attachment uploads
        headers.insert("X-Atlassian-Token", HeaderValue::from_static("no-check"));
        self.client
            .post(format!("{}{}", self.base_url, path))
            .headers(headers)
    }
}

pub fn json_response<T: DeserializeOwned>(resp: Response) -> Result<T> {
    let status = resp.status();
    let body = resp.text().context("failed to read response body")?;
    if !status.is_success() {
        anyhow::bail!("HTTP {status}: {body}");
    }
    serde_json::from_str(&body).with_context(|| format!("failed to parse response: {body}"))
}

pub fn check_status(resp: Response) -> Result<()> {
    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().unwrap_or_default();
        anyhow::bail!("HTTP {status}: {body}");
    }
    Ok(())
}

pub fn print_json(value: &Value) {
    println!("{}", serde_json::to_string_pretty(value).unwrap());
}

pub fn error_json(msg: impl std::fmt::Display) -> ! {
    eprintln!("{}", serde_json::json!({"error": msg.to_string()}));
    std::process::exit(1);
}
