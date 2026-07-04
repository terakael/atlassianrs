# jira

CLI binary for Jira. Covers issue lifecycle, search, transitions, comments, and issue links.

## Hidden commands

Several subcommands are `#[command(hide = true)]` — worklog, boards, sprints, project versions. These are unimplemented stubs, not just undocumented. Don't use or build on them without implementing and testing them first.

## Adding commands

- No destructive commands (see root CLAUDE.md)
- Return the minimum fields an agent needs for further tool calls — key, summary, status, assignee; not the full API response
- Detail commands (e.g. `get-issue`) can return more than list commands (e.g. `search`)
