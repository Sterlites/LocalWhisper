# Offline Deterministic Prompt Templates (Zero-LLM Tier 0)

# Used by Win+Shift+D when running LocalWhisper without an LLM.
# Format rules:
# - Never invent facts, requirements, or tech choices.
# - Strip explicit routing phrases ("this is for X", "ask X", "in X").
# - Keep verbatim dictated text inside the body section.
# - Each section header begins with `## [target_id]` matching OfflinePromptFormatter.

## [coding_agent]
# Matches: Antigravity, Cursor, Windsurf, Claude Code, Codex, Copilot
### Goal
{BODY}

### Working Style
- Inspect the relevant files first before making changes.
- For multi-step or multi-file work, outline a short plan before editing.
- Keep changes minimal and reviewable; summarize what changed and how it was verified.
- State assumptions or ask clarifying questions instead of guessing.

## [claude]
# Matches: Claude
<task>
{BODY}
</task>

<guidelines>
- Clearly separate context, instructions, and any constraints.
- If anything is uncertain or missing, say so explicitly rather than guessing.
</guidelines>

## [chatgpt]
# Matches: ChatGPT
### Task
{BODY}

### Notes
- Present the response clearly with concise headings or bullets.
- Ask clarifying questions if any requirement is underspecified.

## [gemini]
# Matches: Gemini
### Context & Task
{BODY}

### Expected Response
- Provide a clear, structured response covering only what is requested above.

## [grok]
# Matches: Grok
{BODY}

(Be direct and specific; note if up-to-date or real-time verification is needed.)

## [perplexity]
# Matches: Perplexity
{BODY}

(Include authoritative sources and publication dates.)

## [generic]
### Request
{BODY}

### Notes
- State any assumptions or ask clarifying questions if anything above is ambiguous.
