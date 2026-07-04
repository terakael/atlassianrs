use anyhow::{Context, Result};
use serde::Deserialize;
use std::path::PathBuf;
use std::process::Command;

#[derive(Deserialize, Default)]
pub struct Config {
    pub jira: Option<ServiceConfig>,
    pub confluence: Option<ServiceConfig>,
}

#[derive(Deserialize)]
pub struct ServiceConfig {
    pub url: Option<String>,
    pub token_cmd: Option<String>,
}

impl Config {
    pub fn load() -> Result<Self> {
        let path = config_path();
        if !path.exists() {
            return Ok(Config::default());
        }
        let contents = std::fs::read_to_string(&path)
            .with_context(|| format!("failed to read {}", path.display()))?;
        toml::from_str(&contents).with_context(|| format!("failed to parse {}", path.display()))
    }
}

pub fn config_path() -> PathBuf {
    dirs_next().join("atlassian/config.toml")
}

fn dirs_next() -> PathBuf {
    // XDG_CONFIG_HOME > ~/.config
    std::env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
            PathBuf::from(home).join(".config")
        })
}

pub fn resolve_token(env_var: &str, service_config: Option<&ServiceConfig>) -> Result<String> {
    // 1. env var wins (CI / manual override)
    if let Ok(token) = std::env::var(env_var) {
        if !token.is_empty() {
            return Ok(token);
        }
    }

    // 2. token_cmd from config file
    if let Some(cfg) = service_config {
        if let Some(cmd) = &cfg.token_cmd {
            return run_token_cmd(cmd).with_context(|| format!("token_cmd failed: {cmd}"));
        }
    }

    anyhow::bail!(
        "no token found: set {env_var} env var or add token_cmd to {}",
        config_path().display()
    )
}

pub fn resolve_url(env_var: &str, service_config: Option<&ServiceConfig>) -> Result<String> {
    if let Ok(url) = std::env::var(env_var) {
        if !url.is_empty() {
            return Ok(url);
        }
    }
    if let Some(cfg) = service_config {
        if let Some(url) = &cfg.url {
            return Ok(url.clone());
        }
    }
    anyhow::bail!(
        "no URL found: set {env_var} env var or add url to {}",
        config_path().display()
    )
}

fn run_token_cmd(cmd: &str) -> Result<String> {
    let output = Command::new("sh")
        .arg("-c")
        .arg(cmd)
        .output()
        .context("failed to spawn token_cmd")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("exited with {}: {}", output.status, stderr.trim());
    }

    let token = String::from_utf8(output.stdout)
        .context("token_cmd output is not valid UTF-8")?
        .trim()
        .to_string();

    if token.is_empty() {
        anyhow::bail!("token_cmd produced empty output");
    }

    Ok(token)
}
