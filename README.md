# Albite

## Overview
Albite is a Rust MCP stdio server built on rmcp. It exposes four MCP tools backed by xAI, Kimi, and DeepSeek:

- `xai_search_web`
- `xai_write_text`
- `kimi_write_text`
- `deepseek_write_text`

## Features
- xAI-backed web search with citations
- xAI-backed drafting, rewriting, polishing, and summarization
- Kimi Code-backed drafting, rewriting, polishing, and summarization
- DeepSeek v4-backed drafting, rewriting, polishing, and summarization
- Automatic key rotation and failover for configured keys
- TOML-based local configuration with environment override support

## Tool Surface

| Tool | Description | Provider |
|---|---|---|
| `xai_search_web` | Current web search with cited results | xAI |
| `xai_write_text` | Drafting, rewriting, polishing, and summarizing text | xAI |
| `kimi_write_text` | Drafting, rewriting, polishing, and summarizing text | Kimi Code |
| `deepseek_write_text` | Drafting, rewriting, polishing, and summarizing text | DeepSeek v4 |

## Configuration
Configuration loads from `~/.albite/albite.toml` by default. You can override the path with `ALBITE_CONFIG_PATH`.

The config file contains these sections:

- `[server]`
- `[xai]`
- `[kimi]`
- `[deepseek]`

See [`config.example.toml`](./config.example.toml) for a complete example.

Notes:

- At least one xAI API key is required because search depends on xAI.
- Kimi is optional and only powers `kimi_write_text`.
- DeepSeek is optional and only powers `deepseek_write_text`.
- The current Kimi integration relies on `User-Agent: KimiCLI/1.3`.

## Running
Start the MCP stdio server from the repository root:

```bash
cargo run
```

## Testing
Run the full test suite:

```bash
cargo test
```

## Notes
- The server is implemented with `rmcp` over stdio transport.
- xAI powers both `xai_search_web` and `xai_write_text`.
- Kimi and DeepSeek do not currently provide search tools in this project.
- Configured keys are rotated automatically and temporarily cooled down or removed based on failure type.
