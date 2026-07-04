use anyhow::Result;
use atlassian_api::{json_response, print_json, AtlassianClient};
use clap::Args;
use quick_xml::{events::Event, Reader, Writer};
use serde_json::{json, Value};
use std::io::Cursor;
use std::path::PathBuf;

// ── GetPage ──────────────────────────────────────────────────────────────────

#[derive(Args)]
pub struct GetPage {
    /// Page ID
    pub page_id: String,
}

pub fn get_page(client: &AtlassianClient, cmd: GetPage) -> Result<()> {
    let path = format!(
        "/rest/api/content/{}?expand=body.storage,version,space",
        cmd.page_id
    );
    let resp = client.get(&path).send()?;
    let raw: Value = json_response(resp)?;

    let page_id = raw["id"].as_str().unwrap_or("unknown");
    let title = raw["title"].as_str().unwrap_or("untitled");
    let storage_xml = raw["body"]["storage"]["value"].as_str().unwrap_or("");

    let dir = PathBuf::from(format!("/tmp/confluence/{page_id}"));
    std::fs::create_dir_all(&dir)?;

    let pretty = pretty_xml(storage_xml);
    let xml_path = dir.join("page.xml");
    std::fs::write(&xml_path, &pretty)?;

    let outline = extract_outline(&pretty);

    print_json(&json!({
        "page_id": page_id,
        "title": title,
        "dir": dir,
        "xml": xml_path,
        "outline": outline,
    }));
    Ok(())
}

// ── GetSection ────────────────────────────────────────────────────────────────

/// Extracts the section matching the heading (inclusive) through the end of that section
/// (i.e. until the next heading of equal or higher level) into section.xml.
/// Use the outline from get-page to find heading text and line numbers before calling this.
#[derive(Args)]
pub struct GetSection {
    /// Page ID (page.xml must already exist from get-page)
    pub page_id: String,
    /// Heading text to search for (case-insensitive substring match)
    #[arg(long)]
    pub heading: String,
}

pub fn get_section(_client: &AtlassianClient, cmd: GetSection) -> Result<()> {
    let dir = PathBuf::from(format!("/tmp/confluence/{}", cmd.page_id));
    let xml_path = dir.join("page.xml");
    let xml = std::fs::read_to_string(&xml_path).map_err(|_| {
        anyhow::anyhow!(
            "page.xml not found — run get-page --id {} first",
            cmd.page_id
        )
    })?;

    let (start, end) = find_section_bytes(&xml, &cmd.heading)
        .ok_or_else(|| anyhow::anyhow!("heading not found: '{}'", cmd.heading))?;

    let section_path = dir.join("section.xml");
    std::fs::write(&section_path, &xml[start..end])?;

    let start_line = xml[..start].bytes().filter(|&b| b == b'\n').count() + 1;
    let end_line = xml[..end].bytes().filter(|&b| b == b'\n').count() + 1;
    print_json(&json!({
        "section_file": section_path,
        "start_line": start_line,
        "end_line": end_line,
    }));
    Ok(())
}

// ── MergeSection ─────────────────────────────────────────────────────────────

/// Splices section.xml back into page.xml at the matched heading position.
/// Reads /tmp/confluence/<page_id>/section.xml — the file get-section always writes to.
#[derive(Args)]
pub struct MergeSection {
    /// Page ID (page.xml must already exist from get-page)
    pub page_id: String,
    /// Heading text to search for (case-insensitive substring match)
    #[arg(long)]
    pub heading: String,
}

pub fn merge_section(_client: &AtlassianClient, cmd: MergeSection) -> Result<()> {
    let dir = PathBuf::from(format!("/tmp/confluence/{}", cmd.page_id));
    let xml_path = dir.join("page.xml");
    let xml = std::fs::read_to_string(&xml_path).map_err(|_| {
        anyhow::anyhow!(
            "page.xml not found — run get-page --id {} first",
            cmd.page_id
        )
    })?;

    let (start, end) = find_section_bytes(&xml, &cmd.heading)
        .ok_or_else(|| anyhow::anyhow!("heading not found: '{}'", cmd.heading))?;

    let section_path = dir.join("section.xml");
    let new_section = std::fs::read_to_string(&section_path)
        .map_err(|e| anyhow::anyhow!("failed to read {}: {e}", section_path.display()))?;

    let updated_xml = format!("{}{}{}", &xml[..start], new_section.trim_end(), &xml[end..]);
    std::fs::write(&xml_path, &updated_xml)?;

    print_json(&json!({
        "page_id": cmd.page_id,
        "xml": xml_path,
        "note": "page.xml updated locally — run update-page to publish",
    }));
    Ok(())
}

// ── Shared upload helper ──────────────────────────────────────────────────────

fn upload_body(
    client: &AtlassianClient,
    page_id: &str,
    title: Option<String>,
    body: Option<String>,
    comment: Option<String>,
) -> Result<Value> {
    let path = format!("/rest/api/content/{page_id}?expand=version,body.storage,space");
    let resp = client.get(&path).send()?;
    let current: Value = json_response(resp)?;

    let current_version = current["version"]["number"]
        .as_u64()
        .ok_or_else(|| anyhow::anyhow!("could not read current page version"))?;
    let current_title = current["title"].as_str().unwrap_or("").to_string();
    let current_body = current["body"]["storage"]["value"]
        .as_str()
        .unwrap_or("")
        .to_string();

    let mut version = json!({ "number": current_version + 1 });
    if let Some(msg) = comment {
        version["message"] = json!(msg);
    }

    let payload = json!({
        "version": version,
        "title": title.unwrap_or(current_title),
        "type": "page",
        "body": {
            "storage": {
                "value": body.unwrap_or(current_body),
                "representation": "storage"
            }
        }
    });

    let path = format!("/rest/api/content/{page_id}");
    let resp = client.put(&path).json(&payload).send()?;
    json_response(resp)
}

// ── XML utilities ─────────────────────────────────────────────────────────────

fn pretty_xml(input: &str) -> String {
    let wrapped = format!("<root>{input}</root>");
    let mut reader = Reader::from_str(&wrapped);
    reader.config_mut().trim_text(false);
    let mut writer = Writer::new_with_indent(Cursor::new(Vec::new()), b' ', 2);
    loop {
        match reader.read_event() {
            Ok(Event::Eof) => break,
            Ok(Event::Text(e)) => {
                // Skip whitespace-only text nodes (indentation/newlines between block elements)
                // but preserve text nodes that carry real content, including their surrounding spaces.
                let is_blank = e.unescape().map(|t| t.chars().all(|c| c.is_whitespace())).unwrap_or(false);
                if !is_blank {
                    let _ = writer.write_event(Event::Text(e));
                }
            }
            Ok(event) => {
                let _ = writer.write_event(event);
            }
            Err(_) => return input.to_string(),
        }
    }
    let output =
        String::from_utf8(writer.into_inner().into_inner()).unwrap_or_else(|_| input.to_string());
    let inner = output
        .strip_prefix("<root>")
        .and_then(|s| s.strip_suffix("</root>"))
        .unwrap_or(&output);
    inner.trim().to_string()
}

fn minify_xml(input: &str) -> String {
    let wrapped = format!("<root>{input}</root>");
    let mut reader = Reader::from_str(&wrapped);
    reader.config_mut().trim_text(false);
    let mut writer = Writer::new(Cursor::new(Vec::new()));
    loop {
        match reader.read_event() {
            Ok(Event::Eof) => break,
            Ok(Event::Text(e)) => {
                // Skip whitespace-only text nodes (indentation/newlines between block elements)
                // but preserve text nodes that carry real content, including their surrounding spaces.
                let is_blank = e.unescape().map(|t| t.chars().all(|c| c.is_whitespace())).unwrap_or(false);
                if !is_blank {
                    let _ = writer.write_event(Event::Text(e));
                }
            }
            Ok(event) => {
                let _ = writer.write_event(event);
            }
            Err(_) => return input.to_string(),
        }
    }
    let output =
        String::from_utf8(writer.into_inner().into_inner()).unwrap_or_else(|_| input.to_string());

    let inner = output
        .strip_prefix("<root>")
        .and_then(|s| s.strip_suffix("</root>"))
        .unwrap_or(&output);

    inner.trim().to_string()
}

fn parse_heading_level(name: &[u8]) -> Option<u8> {
    if name.len() == 2 && name[0] == b'h' {
        let d = name[1];
        if (b'1'..b'6').contains(&d) {
            return Some(d - b'0');
        }
    }
    None
}

fn extract_outline(xml: &str) -> Vec<Value> {
    let wrapped = format!("<root>{xml}</root>");
    let mut reader = Reader::from_str(&wrapped);
    reader.config_mut().trim_text(false);

    let mut headings = Vec::new();
    let mut in_heading: Option<u8> = None;
    let mut text_buf = String::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                if let Some(level) = parse_heading_level(e.name().as_ref()) {
                    in_heading = Some(level);
                    text_buf.clear();
                    // buffer_position() is now past the `>` of this start tag
                    let after_tag = reader.buffer_position() as usize;
                    let tag_start = wrapped[..after_tag].rfind('<').unwrap_or(after_tag);
                    let line = wrapped[..tag_start].bytes().filter(|&b| b == b'\n').count() + 1;
                    headings.push(json!({ "level": level, "text": "", "line": line }));
                }
            }
            Ok(Event::Text(e)) if in_heading.is_some() => {
                if let Ok(t) = e.unescape() {
                    text_buf.push_str(&t);
                }
            }
            Ok(Event::End(e)) => {
                if let Some(level) = parse_heading_level(e.name().as_ref()) {
                    if in_heading == Some(level) {
                        if let Some(last) = headings.last_mut() {
                            last["text"] = json!(text_buf.trim().to_string());
                        }
                        in_heading = None;
                    }
                }
            }
            Ok(Event::Eof) => break,
            _ => {}
        }
    }
    headings.retain(|h| !h["text"].as_str().unwrap_or("").is_empty());
    headings
}

/// Returns byte offsets `[start, end)` in `xml` (not the wrapped string) for the
/// section beginning at the matched heading and ending just before the next
/// heading of equal or higher level (or end of input).
fn find_section_bytes(xml: &str, heading_search: &str) -> Option<(usize, usize)> {
    let search = heading_search.to_lowercase();
    let wrapped = format!("<root>{xml}</root>");
    let root_prefix = "<root>".len();
    let mut reader = Reader::from_str(&wrapped);
    reader.config_mut().trim_text(false);

    // Pass 1: collect (byte_start, level, text) for every heading
    struct Entry {
        byte_start: usize,
        level: u8,
        text: String,
    }
    let mut entries: Vec<Entry> = Vec::new();
    let mut in_heading: Option<u8> = None;
    let mut text_buf = String::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                if let Some(level) = parse_heading_level(e.name().as_ref()) {
                    in_heading = Some(level);
                    text_buf.clear();
                    // buffer_position() is now past the `>` of this start tag; rfind `<` gives tag start
                    let after_tag = reader.buffer_position() as usize;
                    let tag_start = wrapped[..after_tag].rfind('<').unwrap_or(after_tag);
                    entries.push(Entry {
                        byte_start: tag_start,
                        level,
                        text: String::new(),
                    });
                }
            }
            Ok(Event::Text(e)) => {
                if in_heading.is_some() {
                    if let Ok(t) = e.unescape() {
                        text_buf.push_str(&t);
                    }
                }
            }
            Ok(Event::End(e)) => {
                if let Some(level) = parse_heading_level(e.name().as_ref()) {
                    if in_heading == Some(level) {
                        if let Some(last) = entries.last_mut() {
                            last.text = text_buf.trim().to_lowercase();
                        }
                        in_heading = None;
                    }
                }
            }
            Ok(Event::Eof) => break,
            _ => {}
        }
    }

    // Pass 2: find the matching heading then its section end
    let xml_len = xml.len();
    for (i, entry) in entries.iter().enumerate() {
        if entry.text.contains(&search) {
            let section_start = entry.byte_start.saturating_sub(root_prefix);
            let section_end = entries[i + 1..]
                .iter()
                .find(|e| e.level <= entry.level)
                .map(|e| e.byte_start.saturating_sub(root_prefix))
                .unwrap_or(xml_len);
            return Some((section_start, section_end));
        }
    }
    None
}

// ── DownloadAttachment ────────────────────────────────────────────────────────

/// Downloads one or more attachments by filename into /tmp/confluence/<page_id>/.
/// Filenames come from ri:filename attributes in the page XML (e.g. <ri:attachment ri:filename="foo.png" />).
#[derive(Args)]
pub struct DownloadAttachment {
    /// Page ID
    pub page_id: String,
    /// Filename(s) to download — matches ri:filename in the page XML
    #[arg(long, required = true, num_args = 1..)]
    pub filename: Vec<String>,
}

pub fn download_attachment(client: &AtlassianClient, cmd: DownloadAttachment) -> Result<()> {
    let dir = PathBuf::from(format!("/tmp/confluence/{}", cmd.page_id));
    std::fs::create_dir_all(&dir)?;

    let base = client.base_url().to_string();
    let mut downloaded: Vec<String> = Vec::new();
    let mut not_found: Vec<String> = Vec::new();

    for filename in &cmd.filename {
        let path = format!(
            "/rest/api/content/{}/child/attachment?filename={}&limit=1",
            cmd.page_id,
            urlencoded(filename),
        );
        let resp = client.get(&path).send()?;
        let v: Value = json_response(resp)?;

        let download_path = v["results"]
            .as_array()
            .and_then(|r| r.first())
            .and_then(|item| item["_links"]["download"].as_str())
            .map(|s| s.to_string());

        match download_path {
            None => not_found.push(filename.clone()),
            Some(p) => {
                let url = format!("{}{}", base, p);
                match client.get_bytes(&url) {
                    Ok(bytes) => {
                        std::fs::write(dir.join(filename), bytes)?;
                        downloaded.push(filename.clone());
                    }
                    Err(e) => eprintln!("warning: failed to download {filename}: {e}"),
                }
            }
        }
    }

    print_json(&json!({
        "page_id": cmd.page_id,
        "dir": dir,
        "downloaded": downloaded,
        "not_found": not_found,
    }));
    Ok(())
}

// ── GetPageChildren ───────────────────────────────────────────────────────────

#[derive(Args)]
pub struct GetPageChildren {
    /// Parent page ID
    pub page_id: String,
    #[arg(long, default_value_t = 25)]
    pub limit: u32,
    #[arg(long, default_value_t = 0)]
    pub start: u32,
}

pub fn get_page_children(client: &AtlassianClient, cmd: GetPageChildren) -> Result<()> {
    let path = format!(
        "/rest/api/content/{}/child/page?limit={}&start={}&expand=version",
        cmd.page_id, cmd.limit, cmd.start
    );
    let resp = client.get(&path).send()?;
    let v: Value = json_response(resp)?;
    let pages: Vec<Value> = v["results"]
        .as_array()
        .unwrap_or(&vec![])
        .iter()
        .map(|p| json!({
            "page_id": p["id"],
            "title": p["title"],
            "version": p["version"]["number"],
        }))
        .collect();
    print_json(&json!({
        "parent_id": cmd.page_id,
        "total": pages.len(),
        "pages": pages,
    }));
    Ok(())
}

// ── GetComments ───────────────────────────────────────────────────────────────

#[derive(Args)]
pub struct GetComments {
    /// Page ID
    pub page_id: String,
    /// Filter by location: inline or footer (omit for all)
    #[arg(long)]
    pub location: Option<String>,
}

pub fn get_comments(client: &AtlassianClient, cmd: GetComments) -> Result<()> {
    let location_filter = cmd
        .location
        .as_deref()
        .map(|l| format!("&location={l}"))
        .unwrap_or_default();
    let path = format!(
        "/rest/api/content/{}/child/comment?expand=body.storage,extensions.inlineProperties,version,ancestors&depth=all{location_filter}",
        cmd.page_id
    );
    let resp = client.get(&path).send()?;
    let raw: Value = json_response(resp)?;

    let comments: Vec<Value> = raw["results"]
        .as_array()
        .unwrap_or(&vec![])
        .iter()
        .map(|r| {
            let ext = &r["extensions"];
            let ip = &ext["inlineProperties"];
            let parent = r["ancestors"]
                .as_array()
                .and_then(|a| a.last())
                .and_then(|a| a["id"].as_str())
                .map(|s| Value::String(s.to_string()))
                .unwrap_or(Value::Null);
            json!({
                "comment_id": r["id"],
                "parent_comment_id": parent,
                "location": ext["location"],
                "page_id": cmd.page_id,
                "body_html": r["body"]["storage"]["value"],
                "original_selection": ip["originalSelection"],
                "marker_ref": ip["markerRef"],
            })
        })
        .collect();

    print_json(&json!({
        "page_id": cmd.page_id,
        "total": comments.len(),
        "comments": comments,
    }));
    Ok(())
}

// ── GetLabels ─────────────────────────────────────────────────────────────────

#[derive(Args)]
pub struct GetLabels {
    /// Page ID
    pub page_id: String,
}

pub fn get_labels(client: &AtlassianClient, cmd: GetLabels) -> Result<()> {
    let path = format!("/rest/api/content/{}/label", cmd.page_id);
    let resp = client.get(&path).send()?;
    let v: Value = json_response(resp)?;
    let labels: Vec<String> = v["results"]
        .as_array()
        .map(|a| a.iter().filter_map(|l| l["name"].as_str().map(String::from)).collect())
        .unwrap_or_default();
    print_json(&json!({
        "page_id": cmd.page_id,
        "labels": labels,
    }));
    Ok(())
}

// ── AddLabel ──────────────────────────────────────────────────────────────────

#[derive(Args)]
pub struct AddLabel {
    /// Page ID
    pub page_id: String,
    /// Label name to add
    #[arg(long)]
    pub name: String,
}

pub fn add_label(client: &AtlassianClient, cmd: AddLabel) -> Result<()> {
    let path = format!("/rest/api/content/{}/label", cmd.page_id);
    let body = json!([{ "prefix": "global", "name": cmd.name }]);
    let resp = client.post(&path).json(&body).send()?;
    let v: Value = json_response(resp)?;
    let labels: Vec<String> = v["results"]
        .as_array()
        .map(|a| a.iter().filter_map(|l| l["name"].as_str().map(String::from)).collect())
        .unwrap_or_default();
    print_json(&json!({
        "page_id": cmd.page_id,
        "labels": labels,
    }));
    Ok(())
}

// ── CreatePage ────────────────────────────────────────────────────────────────

#[derive(Args)]
pub struct CreatePage {
    /// Space key (e.g. MYSPACE)
    #[arg(long)]
    pub space: String,
    /// Page title
    #[arg(long)]
    pub title: String,
    /// Page body in Confluence storage format (XML)
    #[arg(long)]
    pub body: String,
    /// Parent page ID (optional)
    #[arg(long)]
    pub parent_id: Option<String>,
}

pub fn create_page(client: &AtlassianClient, cmd: CreatePage) -> Result<()> {
    let mut payload = json!({
        "type": "page",
        "title": cmd.title,
        "space": { "key": cmd.space },
        "body": {
            "storage": {
                "value": cmd.body,
                "representation": "storage"
            }
        }
    });

    if let Some(parent_id) = cmd.parent_id {
        payload["ancestors"] = json!([{ "id": parent_id }]);
    }

    let resp = client.post("/rest/api/content").json(&payload).send()?;
    let v: Value = json_response(resp)?;
    print_json(&json!({
        "page_id": v["id"],
        "title": v["title"],
        "space": v["space"]["key"],
        "version": v["version"]["number"],
    }));
    Ok(())
}

// ── UpdateTitle ──────────────────────────────────────────────────────────────

#[derive(Args)]
pub struct UpdateTitle {
    /// Page ID
    pub page_id: String,
    /// New page title
    #[arg(long)]
    pub title: String,
    /// Version comment
    #[arg(long)]
    pub comment: Option<String>,
}

pub fn update_title(client: &AtlassianClient, cmd: UpdateTitle) -> Result<()> {
    let v = upload_body(client, &cmd.page_id, Some(cmd.title), None, cmd.comment)?;
    print_json(&json!({
        "page_id": v["id"],
        "title": v["title"],
        "version": v["version"]["number"],
    }));
    Ok(())
}

// ── UpdatePage ────────────────────────────────────────────────────────────────

#[derive(Args)]
pub struct UpdatePage {
    /// Page ID to update
    pub page_id: String,
    /// Upload a specific file instead of /tmp/confluence/<PAGE_ID>/page.xml
    #[arg(long)]
    pub body_file: Option<PathBuf>,
    /// Version comment
    #[arg(long)]
    pub comment: Option<String>,
}

pub fn update_page(client: &AtlassianClient, cmd: UpdatePage) -> Result<()> {
    let raw_body = if let Some(path) = cmd.body_file {
        std::fs::read_to_string(&path)
            .map_err(|e| anyhow::anyhow!("failed to read {}: {e}", path.display()))?
    } else {
        // Default: upload the locally cached page.xml from get-page
        let xml_path = PathBuf::from(format!("/tmp/confluence/{}/page.xml", cmd.page_id));
        std::fs::read_to_string(&xml_path).map_err(|_| anyhow::anyhow!(
            "no body specified and {} not found — run get-page {} first",
            xml_path.display(), cmd.page_id
        ))?
    };

    let v = upload_body(
        client,
        &cmd.page_id,
        None,
        Some(minify_xml(&raw_body)),
        cmd.comment,
    )?;
    print_json(&json!({
        "page_id": v["id"],
        "title": v["title"],
        "version": v["version"]["number"],
    }));
    Ok(())
}

// ── UploadAttachment ──────────────────────────────────────────────────────────

#[derive(Args)]
pub struct UploadAttachment {
    /// Page ID to attach the files to
    pub page_id: String,
    /// One or more files to upload (e.g. --file a.png b.png c.png)
    #[arg(long, required = true, num_args = 1..)]
    pub file: Vec<PathBuf>,
}

pub fn upload_attachment(client: &AtlassianClient, cmd: UploadAttachment) -> Result<()> {
    let mut form = reqwest::blocking::multipart::Form::new();
    for path in &cmd.file {
        let filename = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| anyhow::anyhow!("invalid file path: {}", path.display()))?
            .to_string();
        let bytes = std::fs::read(path)
            .map_err(|e| anyhow::anyhow!("failed to read {}: {e}", path.display()))?;
        let part = reqwest::blocking::multipart::Part::bytes(bytes)
            .file_name(filename.clone())
            .mime_str(mime_guess(&filename))?;
        form = form.part("file", part);
    }

    let path = format!("/rest/api/content/{}/child/attachment", cmd.page_id);
    let resp = client.multipart_post(&path).multipart(form).send()?;
    let v: Value = json_response(resp)?;
    let uploaded: Vec<Value> = v["results"]
        .as_array()
        .unwrap_or(&vec![])
        .iter()
        .map(|a| json!({
            "attachment_id": a["id"],
            "filename": a["title"],
        }))
        .collect();
    print_json(&json!({
        "page_id": cmd.page_id,
        "uploaded": uploaded,
    }));
    Ok(())
}

fn mime_guess(filename: &str) -> &'static str {
    match filename
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_lowercase()
        .as_str()
    {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "pdf" => "application/pdf",
        _ => "application/octet-stream",
    }
}

// ── AddComment ────────────────────────────────────────────────────────────────

#[derive(Args)]
pub struct AddComment {
    /// Page ID
    pub page_id: String,
    /// Comment body in Confluence storage format
    #[arg(long)]
    pub body: String,
}

pub fn add_comment(client: &AtlassianClient, cmd: AddComment) -> Result<()> {
    let payload = json!({
        "type": "comment",
        "container": { "id": cmd.page_id, "type": "page" },
        "body": {
            "storage": {
                "value": cmd.body,
                "representation": "storage"
            }
        }
    });
    let resp = client.post("/rest/api/content").json(&payload).send()?;
    let v: Value = json_response(resp)?;
    print_json(&json!({
        "comment_id": v["id"],
        "page_id": cmd.page_id,
        "location": "footer",
    }));
    Ok(())
}

// ── AddInlineComment ──────────────────────────────────────────────────────────

#[derive(Args)]
pub struct AddInlineComment {
    /// Page ID
    pub page_id: String,
    /// Exact text in the page to anchor the comment to
    #[arg(long)]
    pub selection: String,
    /// Comment body in Confluence storage format (e.g. "<p>text</p>")
    #[arg(long)]
    pub body: String,
    /// Which occurrence to anchor to when the selection text appears more than once (0-indexed)
    #[arg(long)]
    pub match_index: Option<usize>,
}

pub fn add_inline_comment(client: &AtlassianClient, cmd: AddInlineComment) -> Result<()> {
    // Fetch current page version and body
    let page_path = format!(
        "/rest/api/content/{}?expand=body.storage,version",
        cmd.page_id
    );
    let page: Value = json_response(client.get(&page_path).send()?)?;
    let version = page["version"]["number"]
        .as_u64()
        .ok_or_else(|| anyhow::anyhow!("could not read page version"))?;
    let body_xml = page["body"]["storage"]["value"]
        .as_str()
        .unwrap_or("");

    // Count occurrences in plain text (tags stripped)
    let plain = strip_tags(body_xml);
    let num_matches = plain.matches(cmd.selection.as_str()).count();

    if num_matches == 0 {
        anyhow::bail!(
            "selection {:?} not found in page body",
            cmd.selection
        );
    }

    let match_index = match cmd.match_index {
        Some(i) => i,
        None if num_matches == 1 => 0,
        None => {
            // Return structured context for each occurrence so the agent can
            // identify the right one and re-run with --match-index
            let context_radius = 60;
            let sel = cmd.selection.as_str();
            let matches: Vec<Value> = plain
                .match_indices(sel)
                .enumerate()
                .map(|(i, (byte_pos, _))| {
                    let start = plain[..byte_pos]
                        .char_indices()
                        .rev()
                        .nth(context_radius)
                        .map(|(b, _)| b)
                        .unwrap_or(0);
                    let end = plain[byte_pos + sel.len()..]
                        .char_indices()
                        .nth(context_radius)
                        .map(|(b, _)| byte_pos + sel.len() + b)
                        .unwrap_or(plain.len());
                    let snippet = plain[start..end]
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ");
                    json!({ "match_index": i, "context": snippet })
                })
                .collect();
            print_json(&json!({
                "error": "ambiguous_selection",
                "selection": cmd.selection,
                "num_matches": num_matches,
                "matches": matches,
                "hint": "re-run with --match-index to specify which occurrence",
            }));
            std::process::exit(1);
        }
    };

    if match_index >= num_matches {
        anyhow::bail!(
            "--match-index {match_index} is out of range (found {num_matches} occurrence(s))"
        );
    }

    let last_fetch_time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .to_string();

    // serializedHighlights: [[text, dummyNodePath, 0, utf16_len]]
    // The node path is not validated by Confluence for anchoring purposes —
    // it uses originalSelection + matchIndex. Tested against Confluence Server 9.2.13.
    // If a future version tightens validation, update this helper only.
    let utf16_len = cmd.selection.encode_utf16().count();
    let highlights = format!(
        "[[{sel_json},{dummy_path_json},0,{utf16_len}]]",
        sel_json = serde_json::to_string(&cmd.selection).unwrap(),
        dummy_path_json = "\"1:5:1:1:5:1\"",
    );

    let payload = json!({
        "originalSelection": cmd.selection,
        "body": cmd.body,
        "matchIndex": match_index,
        "numMatches": num_matches,
        "serializedHighlights": highlights,
        "containerId": cmd.page_id,
        "containerVersion": version.to_string(),
        "parentCommentId": "0",
        "lastFetchTime": last_fetch_time,
        "hasDeletePermission": true,
        "hasEditPermission": true,
        "hasResolvePermission": true,
        "resolveProperties": { "resolved": false, "resolvedTime": 0 },
        "deleted": false,
    });

    let resp = client
        .post("/rest/inlinecomments/1.0/comments")
        .json(&payload)
        .send()?;
    let v: Value = json_response(resp)?;

    print_json(&json!({
        "comment_id": v["id"].to_string(),
        "page_id": cmd.page_id,
        "parent_comment_id": null,
        "location": "inline",
        "original_selection": cmd.selection,
        "match_index": match_index,
        "marker_ref": v["markerRef"],
    }));
    Ok(())
}

// ── ReplyComment ──────────────────────────────────────────────────────────────

#[derive(Args)]
pub struct ReplyComment {
    /// ID of the comment to reply to (inline or footer)
    pub comment_id: String,
    /// Reply body in Confluence storage format (e.g. "<p>text</p>")
    #[arg(long)]
    pub body: String,
}

pub fn reply_comment(client: &AtlassianClient, cmd: ReplyComment) -> Result<()> {
    // Fetch parent comment to derive page ID and location
    let parent_path = format!(
        "/rest/api/content/{}?expand=container,extensions.inlineProperties,ancestors",
        cmd.comment_id
    );
    let parent: Value = json_response(client.get(&parent_path).send()?)?;

    let page_id = parent["container"]["id"]
        .as_str()
        .or_else(|| parent["container"]["id"].as_u64().map(|_| "").and(None))
        .map(|s| s.to_string())
        .or_else(|| {
            parent["container"]["id"]
                .as_u64()
                .map(|n| n.to_string())
        })
        .ok_or_else(|| anyhow::anyhow!("could not derive page ID from parent comment"))?;

    let location = parent["extensions"]["location"]
        .as_str()
        .unwrap_or("footer")
        .to_string();

    // Both inline and footer replies use /rest/api/content with ancestors
    let payload = json!({
        "type": "comment",
        "container": { "id": page_id, "type": "page" },
        "ancestors": [{ "id": cmd.comment_id }],
        "body": {
            "storage": {
                "value": cmd.body,
                "representation": "storage"
            }
        }
    });
    let resp = client.post("/rest/api/content").json(&payload).send()?;
    let v: Value = json_response(resp)?;

    print_json(&json!({
        "comment_id": v["id"],
        "page_id": page_id,
        "parent_comment_id": cmd.comment_id,
        "location": location,
    }));

    Ok(())
}

// ── strip_tags helper ─────────────────────────────────────────────────────────

fn strip_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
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

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> String {
        let raw = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/page_raw.xml"),
        )
        .expect("tests/fixtures/page_raw.xml not found — run: cargo run -p confluence --bin gen-fixture");
        pretty_xml(&raw)
    }

    // ── pretty_xml ────────────────────────────────────────────────────────────

    #[test]
    fn pretty_xml_indents_flat_input() {
        let input = "<p><strong>hello</strong></p>";
        let out = pretty_xml(input);
        assert!(out.contains('\n'), "expected newlines in pretty output");
        assert!(
            out.contains("  <strong>"),
            "expected indented child element"
        );
    }

    #[test]
    fn pretty_xml_roundtrips_large_fixture() {
        let xml = fixture();
        let pretty = pretty_xml(&xml);
        assert_eq!(minify_xml(&pretty), minify_xml(&xml));
    }

    #[test]
    fn pretty_xml_preserves_entities() {
        let input = "<h1>A &amp; B</h1>";
        let out = pretty_xml(input);
        assert!(
            out.contains("&amp;"),
            "entity should be preserved, not decoded"
        );
    }

    // ── minify_xml ────────────────────────────────────────────────────────────

    #[test]
    fn minify_xml_removes_whitespace_between_tags() {
        let input = "<p>\n  <strong>x</strong>\n</p>";
        let out = minify_xml(input);
        assert!(!out.contains('\n'));
        assert_eq!(out, "<p><strong>x</strong></p>");
    }

    #[test]
    fn minify_xml_preserves_spaces_around_inline_elements() {
        // Spaces adjacent to inline elements must survive minification — Confluence
        // strips them at render time if they are lost here, producing "frompi.dev".
        let input = "<p>from <strong>pi.dev</strong>. On Windows, see <code>bash.exe</code> on PATH.</p>";
        let out = minify_xml(input);
        assert_eq!(out, input, "spaces around inline elements must be preserved");
    }

    #[test]
    fn minify_xml_preserves_spaces_in_indented_inline_content() {
        // Same check but starting from indented source (as produced by pretty_xml).
        let input = "<li>A custom path configured in <code>~/.pi/agent/settings.json</code></li>";
        let out = minify_xml(input);
        assert!(!out.contains("in<code>"), "space before <code> was stripped");
        assert!(out.contains("in <code>"), "space before <code> must be preserved");
    }

    #[test]
    fn minify_xml_roundtrips_fixture() {
        let xml = fixture();
        let once = minify_xml(&xml);
        let twice = minify_xml(&once);
        assert_eq!(once, twice, "minify should be idempotent");
    }

    // ── extract_outline ───────────────────────────────────────────────────────

    #[test]
    fn outline_finds_simple_h1() {
        let xml = "<h1>Release Topics for Next Week</h1><p>body</p>";
        let outline = extract_outline(xml);
        assert_eq!(outline.len(), 1);
        assert_eq!(outline[0]["level"], 1);
        assert_eq!(outline[0]["text"], "Release Topics for Next Week");
    }

    #[test]
    fn outline_decodes_entities_in_heading_text() {
        let xml = "<h1>Trouble Sharing &amp; Shifts</h1>";
        let outline = extract_outline(xml);
        assert_eq!(outline.len(), 1);
        assert_eq!(outline[0]["text"], "Trouble Sharing & Shifts");
    }

    #[test]
    fn outline_preserves_spaces_in_headings_with_inline_elements() {
        // trim_text(true) would collapse "Install from " to "Install from" before
        // appending "pi.dev", producing "Install frompi.dev".
        let xml = "<h2>Install from <code>pi.dev</code></h2><p>body</p>";
        let outline = extract_outline(xml);
        assert_eq!(outline.len(), 1);
        assert_eq!(outline[0]["text"], "Install from pi.dev");
    }

    #[test]
    fn find_section_matches_heading_with_inline_code() {
        // Same root cause: heading text must not lose spaces around inline elements
        // during accumulation, or the substring search will never match.
        let xml = "<h2>Install from <code>pi.dev</code></h2><p>body</p><h2>Other</h2>";
        let result = find_section_bytes(xml, "install from pi.dev");
        assert!(result.is_some(), "should match heading containing inline <code>");
        let (start, end) = result.unwrap();
        let section = &xml[start..end];
        assert!(section.contains("body"));
        assert!(!section.contains("Other"));
    }

    #[test]
    fn outline_handles_multiline_heading_with_span() {
        let xml = "<h1>\n  <span>SRE&amp;DB Regarded Tasks</span>\n</h1><p>body</p>";
        let outline = extract_outline(xml);
        assert_eq!(outline.len(), 1);
        assert_eq!(outline[0]["text"], "SRE&DB Regarded Tasks");
        assert_eq!(outline[0]["level"], 1);
    }

    #[test]
    fn outline_finds_multiple_levels() {
        let xml = "<h1>Top</h1><p>x</p><h2>Sub</h2><p>y</p><h1>Next</h1>";
        let outline = extract_outline(xml);
        assert_eq!(outline.len(), 3);
        assert_eq!(outline[0]["level"], 1);
        assert_eq!(outline[1]["level"], 2);
        assert_eq!(outline[2]["level"], 1);
    }

    #[test]
    fn outline_on_fixture_contains_known_headings() {
        let xml = fixture();
        let outline = extract_outline(&xml);
        let texts: Vec<&str> = outline.iter().filter_map(|h| h["text"].as_str()).collect();
        assert!(
            texts.iter().any(|t| *t == "Release Topics for Next Week"),
            "missing simple h1"
        );
        assert!(
            texts.iter().any(|t| *t == "Git Repo Sharing"),
            "missing simple h1"
        );
        assert!(
            texts
                .iter()
                .any(|t| t.contains("Permission request or deletion")),
            "missing h2"
        );
        assert!(
            texts.iter().any(|t| *t == "Trouble Sharing & Shifts"),
            "entity in heading not decoded"
        );
        assert!(
            texts.iter().any(|t| *t == "SRE&DB Regarded Tasks"),
            "multi-line span heading missing"
        );
    }

    #[test]
    fn outline_on_fixture_levels_are_valid() {
        let xml = fixture();
        for h in extract_outline(&xml) {
            let level = h["level"].as_u64().unwrap();
            assert!(
                (1..=6).contains(&level),
                "heading level out of range: {level}"
            );
        }
    }

    // ── find_section_bytes ────────────────────────────────────────────────────

    #[test]
    fn find_section_simple_heading() {
        let xml = "<h1>Alpha</h1><p>content</p><h1>Beta</h1><p>other</p>";
        let (start, end) = find_section_bytes(xml, "Alpha").unwrap();
        let section = &xml[start..end];
        assert!(section.contains("<h1>Alpha</h1>"));
        assert!(section.contains("content"));
        assert!(
            !section.contains("Beta"),
            "section should not bleed into next h1"
        );
    }

    #[test]
    fn find_section_ends_at_equal_level() {
        let xml = "<h1>A</h1><p>a body</p><h1>B</h1><p>b body</p><h1>C</h1>";
        let (start, end) = find_section_bytes(xml, "B").unwrap();
        let section = &xml[start..end];
        assert!(section.contains("<h1>B</h1>"));
        assert!(section.contains("b body"));
        assert!(!section.contains("<h1>C</h1>"));
    }

    #[test]
    fn find_section_ends_at_higher_level() {
        let xml = "<h1>Parent</h1><h2>Child</h2><p>child body</p><h1>Sibling</h1>";
        let (start, end) = find_section_bytes(xml, "Child").unwrap();
        let section = &xml[start..end];
        assert!(section.contains("<h2>Child</h2>"));
        assert!(!section.contains("Sibling"));
    }

    #[test]
    fn find_section_includes_child_headings() {
        let xml = "<h1>Parent</h1><h2>Child</h2><p>body</p><h1>Next</h1>";
        let (start, end) = find_section_bytes(xml, "Parent").unwrap();
        let section = &xml[start..end];
        assert!(
            section.contains("<h2>Child</h2>"),
            "h2 child should be inside parent section"
        );
        assert!(!section.contains("Next"));
    }

    #[test]
    fn find_section_case_insensitive() {
        let xml = "<h1>Release Topics for Next Week</h1><p>body</p><h1>Other</h1>";
        assert!(find_section_bytes(xml, "release topics for next week").is_some());
        assert!(find_section_bytes(xml, "RELEASE TOPICS").is_some());
    }

    #[test]
    fn find_section_entity_heading_matched_by_decoded_text() {
        let xml = fixture();
        assert!(
            find_section_bytes(&xml, "Trouble Sharing & Shifts").is_some(),
            "should match heading containing &amp; when searching with &"
        );
    }

    #[test]
    fn find_section_not_found_returns_none() {
        let xml = "<h1>Alpha</h1><p>content</p>";
        assert!(find_section_bytes(xml, "nonexistent heading xyz").is_none());
    }

    #[test]
    fn find_section_last_section_reaches_end_of_doc() {
        let xml = "<h1>A</h1><p>a</p><h1>Last</h1><p>last content</p>";
        let (start, end) = find_section_bytes(xml, "Last").unwrap();
        assert_eq!(
            end,
            xml.len(),
            "last section should extend to end of document"
        );
        assert!(xml[start..end].contains("last content"));
    }

    #[test]
    fn find_section_on_fixture_known_heading() {
        let xml = fixture();
        let (start, end) = find_section_bytes(&xml, "Git Repo Sharing").unwrap();
        let section = &xml[start..end];
        assert!(section
            .trim_start()
            .starts_with("<h1>Git Repo Sharing</h1>"));
        assert!(
            !section.contains("<h1>SRE"),
            "should not bleed into next h1"
        );
    }

    #[test]
    fn find_section_on_fixture_h2_ends_at_next_h1() {
        let xml = fixture();
        let (start, end) = find_section_bytes(&xml, "Permission request or deletion").unwrap();
        let section = &xml[start..end];
        assert!(section.contains("<h2>Permission request or deletion</h2>"));
        assert!(
            !section.contains("<h1>Waiting Request for RAW table"),
            "h2 section bled past next h1"
        );
    }

    // ── merge_section round-trip ──────────────────────────────────────────────

    #[test]
    fn merge_section_replaces_content() {
        let xml = "<h1>Alpha</h1><p>original</p><h1>Beta</h1><p>other</p>";
        let (start, end) = find_section_bytes(xml, "Alpha").unwrap();
        let replacement = "<h1>Alpha</h1><p>replaced</p>";
        let updated = format!("{}{}{}", &xml[..start], replacement, &xml[end..]);
        assert!(updated.contains("<p>replaced</p>"));
        assert!(!updated.contains("original"));
        assert!(
            updated.contains("<h1>Beta</h1>"),
            "rest of doc must be intact"
        );
    }

    #[test]
    fn merge_section_empty_replacement_deletes_section() {
        let xml = "<h1>Alpha</h1><p>to delete</p><h1>Beta</h1><p>keep</p>";
        let (start, end) = find_section_bytes(xml, "Alpha").unwrap();
        let updated = format!("{}{}", &xml[..start], &xml[end..]);
        assert!(!updated.contains("Alpha"));
        assert!(!updated.contains("to delete"));
        assert!(updated.contains("<h1>Beta</h1>"));
    }

    #[test]
    fn merge_section_on_fixture_roundtrip() {
        let xml = fixture();
        let (start, end) = find_section_bytes(&xml, "Git Repo Sharing").unwrap();
        let original_section = xml[start..end].to_string();
        let updated = format!(
            "{}{}{}",
            &xml[..start],
            original_section.trim_end(),
            &xml[end..]
        );
        assert_eq!(minify_xml(&updated), minify_xml(&xml));
    }
}
