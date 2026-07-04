mod commands;

use anyhow::Result;
use atlassian_api::{error_json, AtlassianClient};
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "confluence",
    about = "Confluence CLI — agent-optimized, outputs JSON."
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Print user-configured defaults and agent preferences (default space, etc.)
    Rules,
    /// Search pages by CQL or text
    Search(commands::search::Search),
    /// Fetch page → /tmp/confluence/<PAGE_ID>/page.xml
    GetPage(commands::pages::GetPage),
    /// List child pages
    GetPageChildren(commands::pages::GetPageChildren),
    /// List page comments
    GetComments(commands::pages::GetComments),
    /// List page labels
    GetLabels(commands::pages::GetLabels),
    /// Create a new page
    CreatePage(commands::pages::CreatePage),
    /// Publish page.xml → Confluence
    UpdatePage(commands::pages::UpdatePage),
    /// Update a page's title without touching the body
    UpdateTitle(commands::pages::UpdateTitle),
    /// Add a footer comment to a page
    AddComment(commands::pages::AddComment),
    /// Add an anchored inline comment to a page
    AddInlineComment(commands::pages::AddInlineComment),
    /// Reply to an existing comment (inline or footer)
    ReplyComment(commands::pages::ReplyComment),
    /// Add a label to a page
    AddLabel(commands::pages::AddLabel),
    /// Upload local files as page attachments
    UploadAttachment(commands::pages::UploadAttachment),
    /// Download named attachments → /tmp/confluence/<PAGE_ID>/
    DownloadAttachment(commands::pages::DownloadAttachment),
    /// page.xml → section.xml (matched heading through next equal/higher heading)
    GetSection(commands::pages::GetSection),
    /// section.xml → page.xml (splices at matched heading; run update-page to publish)
    MergeSection(commands::pages::MergeSection),
}

fn print_rules(name: &str) {
    let base = std::env::var("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| {
            dirs::home_dir()
                .unwrap_or_else(|| std::path::PathBuf::from("~"))
                .join(".config")
        });
    let path = base.join(name).join("rules.md");
    match std::fs::read_to_string(&path) {
        Ok(contents) => print!("{}", contents),
        Err(_) => eprintln!("No rules file found. Create one at: {}", path.display()),
    }
}

fn main() {
    let cli = Cli::parse();

    if matches!(cli.command, Commands::Rules) {
        print_rules("confluence");
        return;
    }

    let cfg = atlassian_api::config::Config::load().unwrap_or_else(|e| error_json(e));
    let svc = cfg.confluence.as_ref();
    let url =
        atlassian_api::config::resolve_url("CONFLUENCE_URL", svc).unwrap_or_else(|e| error_json(e));
    let pat = atlassian_api::config::resolve_token("CONFLUENCE_PERSONAL_TOKEN", svc)
        .unwrap_or_else(|e| error_json(e));
    let client = AtlassianClient::new(url, pat).unwrap_or_else(|e| error_json(e));

    let result: Result<()> = match cli.command {
        Commands::Rules => unreachable!(),
        Commands::Search(cmd) => commands::search::search(&client, cmd),
        Commands::GetPage(cmd) => commands::pages::get_page(&client, cmd),
        Commands::GetPageChildren(cmd) => commands::pages::get_page_children(&client, cmd),
        Commands::GetComments(cmd) => commands::pages::get_comments(&client, cmd),
        Commands::GetLabels(cmd) => commands::pages::get_labels(&client, cmd),
        Commands::CreatePage(cmd) => commands::pages::create_page(&client, cmd),
        Commands::UpdatePage(cmd) => commands::pages::update_page(&client, cmd),
        Commands::UpdateTitle(cmd) => commands::pages::update_title(&client, cmd),
        Commands::AddComment(cmd) => commands::pages::add_comment(&client, cmd),
        Commands::AddInlineComment(cmd) => commands::pages::add_inline_comment(&client, cmd),
        Commands::ReplyComment(cmd) => commands::pages::reply_comment(&client, cmd),
        Commands::AddLabel(cmd) => commands::pages::add_label(&client, cmd),
        Commands::UploadAttachment(cmd) => commands::pages::upload_attachment(&client, cmd),
        Commands::DownloadAttachment(cmd) => commands::pages::download_attachment(&client, cmd),
        Commands::GetSection(cmd) => commands::pages::get_section(&client, cmd),
        Commands::MergeSection(cmd) => commands::pages::merge_section(&client, cmd),
    };

    if let Err(e) = result {
        error_json(e);
    }
}
