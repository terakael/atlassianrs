use anyhow::Result;
use atlassian_api::{json_response, print_json, AtlassianClient};
use clap::Args;
use serde_json::{json, Value};

#[derive(Args)]
pub struct GetWorklog {
    /// Issue key (e.g. PROJ-123)
    pub key: String,
}

pub fn get_worklog(client: &AtlassianClient, cmd: GetWorklog) -> Result<()> {
    let path = format!("/rest/api/2/issue/{}/worklog", cmd.key);
    let resp = client.get(&path).send()?;
    let v: Value = json_response(resp)?;
    print_json(&v);
    Ok(())
}

#[derive(Args)]
pub struct AddWorklog {
    /// Issue key (e.g. PROJ-123)
    pub key: String,
    /// Time spent (e.g. "1h 30m", "2h", "30m")
    #[arg(long)]
    pub time_spent: String,
    /// Optional comment
    #[arg(long)]
    pub comment: Option<String>,
    /// Start time in ISO 8601 format (defaults to now)
    #[arg(long)]
    pub started: Option<String>,
}

pub fn add_worklog(client: &AtlassianClient, cmd: AddWorklog) -> Result<()> {
    let mut body = json!({ "timeSpent": cmd.time_spent });
    if let Some(comment) = cmd.comment {
        body["comment"] = json!(comment);
    }
    if let Some(started) = cmd.started {
        body["started"] = json!(started);
    }

    let path = format!("/rest/api/2/issue/{}/worklog", cmd.key);
    let resp = client.post(&path).json(&body).send()?;
    let v: Value = json_response(resp)?;
    print_json(&v);
    Ok(())
}
