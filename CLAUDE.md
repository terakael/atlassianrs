# atlassianrs

Lean Rust CLI workspace replacing a 45-tool Atlassian MCP server. Designed for agent use — progressive disclosure via `--help`, not upfront schema loading.

## Why CLIs, not MCP

- MCP servers load all tool schemas at startup — 45+ tools with full descriptions bloats the context window before any work begins
- CLIs expose the surface lazily: a ~100-token pointer in the agent's config, then `--help` on demand
- MCP servers require explicit startup; you may not realise one is needed until mid-session

## Safety Principle

The CLI surface area defines what an agent *can* do. Destructive operations (delete page, delete issue) are excluded from the binaries entirely — not guarded by prompts.

This came from a real incident: an agent tried to delete a Confluence page after completing test work rather than reverting its changes. A prompt safeguard caught it, but that safeguard won't always be present in autonomous mode. Destructive operations are rare enough that manual execution is acceptable.

`AtlassianClient` exposes a `delete` method at the HTTP level, but no binary surfaces it as a command. Don't add delete subcommands to binaries — if a destructive capability becomes genuinely necessary, evaluate it case by case.

## Output Contract

- All commands output JSON — including errors (via `error_json`)
- Every response returns the minimum fields an agent needs for further tool calls — no more
- The point of these CLIs over MCP is avoiding the context window filling up; every field added to a response works against that goal
- List views return less than detail views

## Config

- `~/.config/atlassian/config.toml` (XDG — `$XDG_CONFIG_HOME` if set, else `~/.config`)
- Env vars always override config file
- `token_cmd` in config runs a shell command to fetch a token (e.g. from a secret manager)
- `dirs::config_dir()` is not used — it resolves to `~/Library/Application Support` on macOS, not XDG

## Rules Subcommand

Both binaries expose a `rules` subcommand that prints `~/.config/{tool}/rules.md`. No bundled defaults — rules are personal and workspace-specific (default project keys, space IDs, worktree conventions). The subcommand doc string must give concrete examples so agents understand what to expect; vague labels like "agent-specific rules" don't convey enough.

## Workspace Structure

- **atlassian-api** — shared lib; anything that would be reused across any Atlassian product
- **jira** — CLI binary; Jira-specific commands
- **confluence** — CLI binary; Confluence-specific commands

## Tests

Write tests in `#[cfg(test)]` blocks inside the source file. `tests/` integration tests only see `pub` items — private helpers would need duplication or unnecessary exposure. This already caused a real bug: a test copy of an XML helper had a stale fix that the source copy had already corrected.
