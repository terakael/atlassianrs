# confluence

CLI binary for Confluence. Covers page read/write, section editing, search, labels, comments, and attachments.

## Storage XML

Pages are fetched and stored as Confluence storage XML (`body.storage`), not markdown or rendered HTML.

- Storage XML is lossless — it's what the API accepts for updates, so no conversion step is needed
- Markdown conversion is lossy and would introduce unintended changes on re-upload
- Agents read XML adequately; human readability is not the goal here

## Local-first editing model

`get-section` and `merge-section` are local file operations only. `update-page` is the sole command that uploads to Confluence.

This separation exists so agents can make multiple section edits before publishing — immediate upload after each splice would risk partial or mid-edit state reaching Confluence.

## Download-to-/tmp pattern

`get-page` writes `page.xml` (pretty-printed storage XML) to `/tmp/confluence/<PAGE_ID>/` and returns the file path plus an outline (headings with line numbers). Nothing is inlined into the response.

The API returns minified XML. `get-page` pretty-prints it before writing — minified XML runs as a single line, which makes it impossible for an agent to locate and extract specific sections.

This keeps the context window small. The agent reads the file when it needs to, and only what it needs.

## Attachments

`get-page` returns no attachment data. Agents call `download-attachment` explicitly for files they need, identified from `ri:attachment ri:filename="..."` macros in the XML.

Auto-downloading all attachments on `get-page` is unacceptable — some pages have 100+ attachments.

## Adding commands

- No destructive commands (see root CLAUDE.md)
- Return the minimum fields an agent needs for further tool calls
- Any command returning large content should follow the download-to-/tmp pattern, not inline it
