mod commands;

use anyhow::Result;
use atlassian_api::{error_json, AtlassianClient};
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "jira",
    about = "Jira CLI — agent-optimized, outputs JSON."
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Print user-configured defaults and agent preferences (default project, worktree conventions, etc.)
    Rules,
    /// Get a single issue
    GetIssue(commands::issues::GetIssue),
    /// Search issues with JQL
    Search(commands::search::Search),
    #[command(hide = true)]
    GetAllProjects(commands::projects::GetAllProjects),
    /// Get available status transitions for an issue
    GetTransitions(commands::issues::GetTransitions),
    /// Create a new issue
    CreateIssue(commands::issues::CreateIssue),
    /// Update an existing issue
    UpdateIssue(commands::issues::UpdateIssue),
    /// Transition an issue to a new status
    TransitionIssue(commands::issues::TransitionIssue),
    /// Add a comment to an issue
    AddComment(commands::issues::AddComment),
    #[command(hide = true)]
    AddWorklog(commands::worklog::AddWorklog),
    #[command(hide = true)]
    GetWorklog(commands::worklog::GetWorklog),
    #[command(hide = true)]
    GetBoards(commands::boards::GetBoards),
    #[command(hide = true)]
    GetSprints(commands::boards::GetSprints),
    #[command(hide = true)]
    GetSprintIssues(commands::boards::GetSprintIssues),
    #[command(hide = true)]
    GetProjectVersions(commands::projects::GetProjectVersions),
    /// Create a new issue link
    CreateIssueLink(commands::links::CreateIssueLink),
    /// Get all issue link types
    GetLinkTypes(commands::links::GetLinkTypes),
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
        print_rules("jira");
        return;
    }

    let cfg = atlassian_api::config::Config::load().unwrap_or_else(|e| error_json(e));
    let svc = cfg.jira.as_ref();
    let url = atlassian_api::config::resolve_url("JIRA_URL", svc).unwrap_or_else(|e| error_json(e));
    let pat = atlassian_api::config::resolve_token("JIRA_PERSONAL_TOKEN", svc)
        .unwrap_or_else(|e| error_json(e));
    let client = AtlassianClient::new(url, pat).unwrap_or_else(|e| error_json(e));

    let result: Result<()> = match cli.command {
        Commands::Rules => unreachable!(),
        Commands::GetIssue(cmd) => commands::issues::get_issue(&client, cmd),
        Commands::Search(cmd) => commands::search::search(&client, cmd),
        Commands::GetAllProjects(cmd) => commands::projects::get_all_projects(&client, cmd),
        Commands::GetTransitions(cmd) => commands::issues::get_transitions(&client, cmd),
        Commands::CreateIssue(cmd) => commands::issues::create_issue(&client, cmd),
        Commands::UpdateIssue(cmd) => commands::issues::update_issue(&client, cmd),
        Commands::TransitionIssue(cmd) => commands::issues::transition_issue(&client, cmd),
        Commands::AddComment(cmd) => commands::issues::add_comment(&client, cmd),
        Commands::AddWorklog(cmd) => commands::worklog::add_worklog(&client, cmd),
        Commands::GetWorklog(cmd) => commands::worklog::get_worklog(&client, cmd),
        Commands::GetBoards(cmd) => commands::boards::get_boards(&client, cmd),
        Commands::GetSprints(cmd) => commands::boards::get_sprints(&client, cmd),
        Commands::GetSprintIssues(cmd) => commands::boards::get_sprint_issues(&client, cmd),
        Commands::GetProjectVersions(cmd) => commands::projects::get_project_versions(&client, cmd),
        Commands::CreateIssueLink(cmd) => commands::links::create_issue_link(&client, cmd),
        Commands::GetLinkTypes(cmd) => commands::links::get_link_types(&client, cmd),
    };

    if let Err(e) = result {
        error_json(e);
    }
}
