# atlassian-api

Shared HTTP client and config library. Code belongs here only if it would be reused across multiple Atlassian products (Jira, Confluence, and any future binaries).

## What lives here

- `AtlassianClient` — blocking reqwest client with Bearer PAT auth, standard JSON headers
- `get_bytes` — binary download with auth preserved through redirects (Confluence uses redirects for attachments; a separate client with `default_headers` is required for this to work)
- `multipart_post` — strips `Content-Type` so reqwest can set it with the multipart boundary; adds `X-Atlassian-Token: no-check` to bypass Confluence's CSRF check
- `json_response` / `check_status` — response helpers used by every command
- `print_json` / `error_json` — output contract; `error_json` writes to stderr and exits non-zero
- `config` — TOML config loading, URL and token resolution (env var → `token_cmd` → error)

## `delete` on AtlassianClient

The `delete` method exists at the HTTP level but no binary exposes it as a command. See root CLAUDE.md for why. Don't add CLI commands that call it without explicit discussion.
