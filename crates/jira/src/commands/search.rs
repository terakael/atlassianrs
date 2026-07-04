use anyhow::Result;
use atlassian_api::{json_response, print_json, AtlassianClient};
use clap::Args;
use serde_json::{json, Value};

#[derive(Args)]
pub struct Search {
    /// JQL query string
    pub jql: String,
    /// Maximum results to return (default: 50)
    #[arg(long, default_value_t = 50)]
    pub limit: u32,
    /// Start offset for pagination (default: 0)
    #[arg(long, default_value_t = 0)]
    pub start: u32,
}

pub fn search(client: &AtlassianClient, cmd: Search) -> Result<()> {
    let body = json!({
        "jql": cmd.jql,
        "maxResults": cmd.limit,
        "startAt": cmd.start,
        "fields": ["summary", "status", "issuetype", "priority", "assignee"],
    });

    let resp = client.post("/rest/api/2/search").json(&body).send()?;
    let v: Value = json_response(resp)?;

    let empty = vec![];
    let issues = v["issues"].as_array().unwrap_or(&empty);
    let flat: Vec<Value> = issues.iter().map(flatten_issue).collect();
    print_json(&json!({
        "total": v["total"],
        "start": v["startAt"],
        "issues": flat,
    }));
    Ok(())
}

pub fn flatten_issue(issue: &Value) -> Value {
    let f = &issue["fields"];
    json!({
        "key": issue["key"],
        "summary": f["summary"],
        "status": f["status"]["name"],
        "type": f["issuetype"]["name"],
        "priority": f["priority"]["name"],
        "assignee": f["assignee"]["displayName"],
    })
}
