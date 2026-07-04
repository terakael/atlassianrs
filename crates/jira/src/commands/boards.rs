use anyhow::Result;
use atlassian_api::{json_response, print_json, AtlassianClient};
use clap::Args;
use serde_json::Value;

#[derive(Args)]
pub struct GetBoards {
    /// Filter by board name (partial match)
    #[arg(long)]
    pub name: Option<String>,
    /// Filter by project key
    #[arg(long)]
    pub project: Option<String>,
    /// Board type: scrum or kanban
    #[arg(long)]
    pub board_type: Option<String>,
    #[arg(long, default_value_t = 50)]
    pub limit: u32,
    #[arg(long, default_value_t = 0)]
    pub start: u32,
}

pub fn get_boards(client: &AtlassianClient, cmd: GetBoards) -> Result<()> {
    let mut params = format!("?maxResults={}&startAt={}", cmd.limit, cmd.start);
    if let Some(name) = cmd.name {
        params.push_str(&format!("&name={}", urlencoded(&name)));
    }
    if let Some(project) = cmd.project {
        params.push_str(&format!("&projectKeyOrId={}", project));
    }
    if let Some(board_type) = cmd.board_type {
        params.push_str(&format!("&type={}", board_type));
    }

    let path = format!("/rest/agile/1.0/board{params}");
    let resp = client.get(&path).send()?;
    let v: Value = json_response(resp)?;
    print_json(&v);
    Ok(())
}

#[derive(Args)]
pub struct GetSprints {
    /// Board ID
    pub board_id: u64,
    /// Sprint state: active, future, or closed
    #[arg(long)]
    pub state: Option<String>,
    #[arg(long, default_value_t = 50)]
    pub limit: u32,
    #[arg(long, default_value_t = 0)]
    pub start: u32,
}

pub fn get_sprints(client: &AtlassianClient, cmd: GetSprints) -> Result<()> {
    let mut params = format!("?maxResults={}&startAt={}", cmd.limit, cmd.start);
    if let Some(state) = cmd.state {
        params.push_str(&format!("&state={}", state));
    }
    let path = format!("/rest/agile/1.0/board/{}/sprint{params}", cmd.board_id);
    let resp = client.get(&path).send()?;
    let v: Value = json_response(resp)?;
    print_json(&v);
    Ok(())
}

#[derive(Args)]
pub struct GetSprintIssues {
    /// Sprint ID
    pub sprint_id: u64,
    /// Optional JQL to filter within the sprint
    #[arg(long)]
    pub jql: Option<String>,
    #[arg(long, default_value_t = 50)]
    pub limit: u32,
    #[arg(long, default_value_t = 0)]
    pub start: u32,
}

pub fn get_sprint_issues(client: &AtlassianClient, cmd: GetSprintIssues) -> Result<()> {
    let mut params = format!("?maxResults={}&startAt={}", cmd.limit, cmd.start);
    if let Some(jql) = cmd.jql {
        params.push_str(&format!("&jql={}", urlencoded(&jql)));
    }
    let path = format!("/rest/agile/1.0/sprint/{}/issue{params}", cmd.sprint_id);
    let resp = client.get(&path).send()?;
    let v: Value = json_response(resp)?;
    print_json(&v);
    Ok(())
}

fn urlencoded(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'A'..='Z' | 'a'..='z' | '0'..='9' | '-' | '_' | '.' | '~' => c.to_string(),
            ' ' => '+'.to_string(),
            c => format!("%{:02X}", c as u32),
        })
        .collect()
}
