use anyhow::Result;
use atlassian_api::{check_status, json_response, print_json, AtlassianClient};
use clap::Args;
use serde_json::{json, Value};

#[derive(Args)]
pub struct GetIssue {
    /// Issue key (e.g. PROJ-123)
    pub key: String,
}

pub fn get_issue(client: &AtlassianClient, cmd: GetIssue) -> Result<()> {
    let path = format!(
        "/rest/api/2/issue/{}?fields=summary,status,issuetype,priority,assignee,reporter,description,comment,created,updated,labels,fixVersions,components,issuelinks",
        cmd.key
    );
    let resp = client.get(&path).send()?;
    let v: Value = json_response(resp)?;
    print_json(&flatten_issue_detail(&v));
    Ok(())
}

fn flatten_links(links: &Value) -> Vec<Value> {
    links
        .as_array()
        .unwrap_or(&vec![])
        .iter()
        .map(|l| {
            let (key, summary) = if l["outwardIssue"].is_object() {
                (
                    &l["outwardIssue"]["key"],
                    &l["outwardIssue"]["fields"]["summary"],
                )
            } else {
                (
                    &l["inwardIssue"]["key"],
                    &l["inwardIssue"]["fields"]["summary"],
                )
            };
            let direction = if l["outwardIssue"].is_object() {
                "outward"
            } else {
                "inward"
            };
            json!({
                "key": key,
                "summary": summary,
                "type": l["type"][direction],
            })
        })
        .collect()
}

fn flatten_issue_detail(v: &Value) -> Value {
    let f = &v["fields"];

    let comments: Vec<Value> = f["comment"]["comments"]
        .as_array()
        .unwrap_or(&vec![])
        .iter()
        .map(|c| {
            json!({
                "author": c["author"]["displayName"],
                "created": c["created"],
                "body": c["body"],
            })
        })
        .collect();

    let labels = f["labels"].as_array().cloned().unwrap_or_default();
    let fix_versions: Vec<Value> = f["fixVersions"]
        .as_array()
        .unwrap_or(&vec![])
        .iter()
        .map(|v| v["name"].clone())
        .collect();
    let components: Vec<Value> = f["components"]
        .as_array()
        .unwrap_or(&vec![])
        .iter()
        .map(|c| c["name"].clone())
        .collect();

    json!({
        "key": v["key"],
        "summary": f["summary"],
        "status": f["status"]["name"],
        "type": f["issuetype"]["name"],
        "priority": f["priority"]["name"],
        "assignee": f["assignee"]["displayName"],
        "reporter": f["reporter"]["displayName"],
        "created": f["created"],
        "updated": f["updated"],
        "labels": labels,
        "fix_versions": fix_versions,
        "components": components,
        "description": f["description"],
        "comments": comments,
        "links": flatten_links(&f["issuelinks"]),
    })
}

#[derive(Args)]
pub struct GetTransitions {
    /// Issue key (e.g. PROJ-123)
    pub key: String,
}

pub fn get_transitions(client: &AtlassianClient, cmd: GetTransitions) -> Result<()> {
    let path = format!("/rest/api/2/issue/{}/transitions", cmd.key);
    let resp = client.get(&path).send()?;
    let v: Value = json_response(resp)?;
    print_json(&v);
    Ok(())
}

#[derive(Args)]
pub struct CreateIssue {
    /// Project key (e.g. PROJ)
    #[arg(long)]
    pub project: String,
    /// Issue summary
    #[arg(long)]
    pub summary: String,
    /// Issue type (e.g. Bug, Story, Task)
    #[arg(long, default_value = "Task")]
    pub issue_type: String,
    /// Description text
    #[arg(long)]
    pub description: Option<String>,
    /// Assignee username or account ID
    #[arg(long)]
    pub assignee: Option<String>,
    /// Priority name (e.g. High, Medium, Low)
    #[arg(long)]
    pub priority: Option<String>,
    /// JSON string of additional fields
    #[arg(long)]
    pub extra_fields: Option<String>,
}

pub fn create_issue(client: &AtlassianClient, cmd: CreateIssue) -> Result<()> {
    let mut fields = json!({
        "project": { "key": cmd.project },
        "summary": cmd.summary,
        "issuetype": { "name": cmd.issue_type },
    });

    if let Some(desc) = cmd.description {
        fields["description"] = json!(desc);
    }
    if let Some(assignee) = cmd.assignee {
        fields["assignee"] = json!({ "name": assignee });
    }
    if let Some(priority) = cmd.priority {
        fields["priority"] = json!({ "name": priority });
    }
    if let Some(extra) = cmd.extra_fields {
        let extra: Value = serde_json::from_str(&extra)?;
        if let (Some(obj), Some(extra_obj)) = (fields.as_object_mut(), extra.as_object()) {
            for (k, v) in extra_obj {
                obj.insert(k.clone(), v.clone());
            }
        }
    }

    let body = json!({ "fields": fields });
    let resp = client.post("/rest/api/2/issue").json(&body).send()?;
    let v: Value = json_response(resp)?;
    print_json(&v);
    Ok(())
}

#[derive(Args)]
pub struct UpdateIssue {
    /// Issue key (e.g. PROJ-123)
    pub key: String,
    /// JSON object of fields to update (e.g. '{"summary":"new title"}')
    #[arg(long)]
    pub fields: String,
}

pub fn update_issue(client: &AtlassianClient, cmd: UpdateIssue) -> Result<()> {
    let fields: Value = serde_json::from_str(&cmd.fields)?;
    let body = json!({ "fields": fields });
    let path = format!("/rest/api/2/issue/{}", cmd.key);
    let resp = client.put(&path).json(&body).send()?;
    check_status(resp)?;
    print_json(&json!({"success": true, "key": cmd.key}));
    Ok(())
}

#[derive(Args)]
pub struct TransitionIssue {
    /// Issue key (e.g. PROJ-123)
    pub key: String,
    /// Transition name (e.g. "In Progress") or numeric ID
    #[arg(long)]
    pub transition: String,
    /// Optional comment to add with the transition
    #[arg(long)]
    pub comment: Option<String>,
}

pub fn transition_issue(client: &AtlassianClient, cmd: TransitionIssue) -> Result<()> {
    // Fetch available transitions to resolve name → id
    let path = format!("/rest/api/2/issue/{}/transitions", cmd.key);
    let resp = client.get(&path).send()?;
    let data: Value = json_response(resp)?;

    let transition_id = data["transitions"]
        .as_array()
        .and_then(|ts| {
            ts.iter().find(|t| {
                t["name"]
                    .as_str()
                    .map(|n| n.eq_ignore_ascii_case(&cmd.transition))
                    .unwrap_or(false)
                    || t["id"].as_str() == Some(cmd.transition.as_str())
            })
        })
        .and_then(|t| t["id"].as_str())
        .ok_or_else(|| anyhow::anyhow!("transition '{}' not found", cmd.transition))?
        .to_string();

    let mut body = json!({ "transition": { "id": transition_id } });
    if let Some(comment) = cmd.comment {
        body["update"] = json!({
            "comment": [{ "add": { "body": comment } }]
        });
    }

    let path = format!("/rest/api/2/issue/{}/transitions", cmd.key);
    let resp = client.post(&path).json(&body).send()?;
    check_status(resp)?;
    print_json(&json!({"success": true, "key": cmd.key, "transition": cmd.transition}));
    Ok(())
}

#[derive(Args)]
pub struct AddComment {
    /// Issue key (e.g. PROJ-123)
    pub key: String,
    /// Comment body text
    #[arg(long)]
    pub body: String,
}

pub fn add_comment(client: &AtlassianClient, cmd: AddComment) -> Result<()> {
    let path = format!("/rest/api/2/issue/{}/comment", cmd.key);
    let payload = json!({ "body": cmd.body });
    let resp = client.post(&path).json(&payload).send()?;
    let v: Value = json_response(resp)?;
    print_json(&v);
    Ok(())
}
