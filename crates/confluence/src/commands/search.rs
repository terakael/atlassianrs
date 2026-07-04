use anyhow::Result;
use atlassian_api::{json_response, print_json, AtlassianClient};
use clap::Args;
use serde_json::{json, Value};

#[derive(Args)]
pub struct Search {
    /// CQL query or plain text (plain text is wrapped as: text ~ "query")
    pub query: String,
    /// Max results (default: 25)
    #[arg(long, default_value_t = 25)]
    pub limit: u32,
    /// Start offset for pagination
    #[arg(long, default_value_t = 0)]
    pub start: u32,
    /// Comma-separated space keys to restrict search
    #[arg(long)]
    pub spaces: Option<String>,
}

pub fn search(client: &AtlassianClient, cmd: Search) -> Result<()> {
    // Wrap plain text as CQL if it doesn't look like a CQL expression
    let cql = if cmd.query.contains('=')
        || cmd.query.contains('~')
        || cmd.query.to_lowercase().contains(" and ")
    {
        cmd.query.clone()
    } else {
        format!(r#"text ~ "{}""#, cmd.query.replace('"', r#"\""#))
    };

    // Append space filter if provided
    let cql = if let Some(spaces) = cmd.spaces {
        let space_filter: Vec<String> = spaces
            .split(',')
            .map(|s| format!(r#"space = "{}""#, s.trim()))
            .collect();
        format!("({cql}) AND ({})", space_filter.join(" OR "))
    } else {
        cql
    };

    let path = format!(
        "/rest/api/content/search?cql={}&limit={}&start={}&expand=space,version",
        urlencoded(&cql),
        cmd.limit,
        cmd.start
    );
    let resp = client.get(&path).send()?;
    let v: Value = json_response(resp)?;

    let empty = vec![];
    let results = v["results"].as_array().unwrap_or(&empty);
    let flat: Vec<Value> = results.iter().map(flatten_page).collect();
    print_json(&json!({
        "total": v["totalSize"],
        "start": v["start"],
        "results": flat,
    }));
    Ok(())
}

fn flatten_page(p: &Value) -> Value {
    json!({
        "id": p["id"],
        "title": p["title"],
        "space": p["space"]["key"],
        "author": p["version"]["by"]["displayName"],
        "updated": p["version"]["when"],
    })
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
