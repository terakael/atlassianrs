use anyhow::Result;
use atlassian_api::{json_response, print_json, AtlassianClient};
use clap::Args;
use serde_json::Value;

#[derive(Args)]
pub struct GetAllProjects {
    /// Include archived projects
    #[arg(long)]
    pub include_archived: bool,
}

pub fn get_all_projects(client: &AtlassianClient, cmd: GetAllProjects) -> Result<()> {
    let path = if cmd.include_archived {
        "/rest/api/2/project?includeArchived=true".to_string()
    } else {
        "/rest/api/2/project".to_string()
    };
    let resp = client.get(&path).send()?;
    let v: Value = json_response(resp)?;
    print_json(&v);
    Ok(())
}

#[derive(Args)]
pub struct GetProjectVersions {
    /// Project key (e.g. PROJ)
    pub project: String,
}

pub fn get_project_versions(client: &AtlassianClient, cmd: GetProjectVersions) -> Result<()> {
    let path = format!("/rest/api/2/project/{}/versions", cmd.project);
    let resp = client.get(&path).send()?;
    let v: Value = json_response(resp)?;
    print_json(&v);
    Ok(())
}
