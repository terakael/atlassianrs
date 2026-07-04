# atlassianrs

Lean Rust CLI workspace for Jira and Confluence. Designed for use with AI agents — commands are discovered progressively via `--help` rather than loading a full MCP schema upfront.

## Binaries

| Binary | What |
|---|---|
| `jira` | Jira issues, transitions, worklogs, sprints, links |
| `confluence` | Confluence pages, sections, attachments, labels, comments |

## Build from Source

### Prerequisites

- [Rust toolchain](https://rustup.rs/) — `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`

### Build & Install

```bash
cargo build --release
cp target/release/jira ~/.local/bin/
cp target/release/confluence ~/.local/bin/
```

Make sure `~/.local/bin` is on your `PATH`.

## Config

Create `~/.config/atlassian/config.toml`:

```toml
[jira]
url = "https://jira.example.com/jira"
token_cmd = "security find-generic-password -a $USER -s jira-pat -w"

[confluence]
url = "https://confluence.example.com/confluence"
token_cmd = "security find-generic-password -a $USER -s confluence-pat -w"
```

`token_cmd` is a shell command that returns your PAT. The example above reads from macOS Keychain — see below.

Alternatively, set `JIRA_TOKEN` / `CONFLUENCE_TOKEN` environment variables directly (env vars take precedence).

## Rules (optional)

Both tools support a `rules` subcommand that prints a personal rules file for agents to load:

```bash
confluence rules
jira rules
```

Create `~/.config/confluence/rules.md` and `~/.config/jira/rules.md` with your own defaults — preferred space, default project, conventions. Example:

```markdown
# Confluence Agent Rules
- Personal space key is ~your.name
- Use get-section and merge-section when updating a page
```

## Quick Start

```bash
# Confluence
confluence --help
confluence get-page 6598487251
confluence search "some query"

# Jira
jira --help
jira get-issue FPDA-1234
jira search --jql "project = FPDA AND assignee = currentUser() AND status != Done"
```
