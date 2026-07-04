use anyhow::Result;
use atlassian_api::{check_status, json_response, print_json, AtlassianClient};
use clap::Args;
use serde_json::{json, Value};

#[derive(Args)]
pub struct GetLinkTypes {}

pub fn get_link_types(client: &AtlassianClient, _cmd: GetLinkTypes) -> Result<()> {
    let resp = client.get("/rest/api/2/issueLinkType").send()?;
    let v: Value = json_response(resp)?;
    print_json(&v);
    Ok(())
}

#[derive(Args)]
pub struct CreateIssueLink {
    /// Link type name (e.g. "Blocks", "Relates", "Duplicate")
    #[arg(long)]
    pub link_type: String,
    /// Inward issue key (e.g. PROJ-123)
    #[arg(long)]
    pub inward: String,
    /// Outward issue key (e.g. PROJ-456)
    #[arg(long)]
    pub outward: String,
    /// Optional comment body
    #[arg(long)]
    pub comment: Option<String>,
}

pub fn create_issue_link(client: &AtlassianClient, cmd: CreateIssueLink) -> Result<()> {
    let mut body = json!({
        "type": { "name": cmd.link_type },
        "inwardIssue": { "key": cmd.inward },
        "outwardIssue": { "key": cmd.outward },
    });
    if let Some(comment) = cmd.comment {
        body["comment"] = json!({ "body": comment });
    }
    let resp = client.post("/rest/api/2/issueLink").json(&body).send()?;
    check_status(resp)?;
    print_json(&json!({"success": true}));
    Ok(())
}
