<div align="center">

<img src="public/app-icon-large.png" alt="Fulcrum" width="96" height="96" />

# Fulcrum

**An agentic email client.** Your inbox, your rules, and an agent that reads, researches, drafts and triages — but never sends.

[![Platform](https://img.shields.io/badge/platform-Linux%20%7C%20Windows%20%7C%20macOS-blue?style=flat-square)](#build-from-source)
[![Built with Tauri 2 + Rust](https://img.shields.io/badge/built%20with-Tauri%202%20%2B%20Rust-orange?style=flat-square)](https://tauri.app)
[![License: MIT](https://img.shields.io/badge/license-MIT-green?style=flat-square)](LICENSE)

[What the agent does](#what-the-agent-does) · [Why it can't send](#why-it-cannot-send) · [Build from Source](#build-from-source)

</div>

---

Most "AI email" tools earn your trust by asking for it: they read your mail, and then an untrusted sentence in someone's newsletter can talk the model into doing something you never approved.

**Fulcrum takes a different approach.** The agent gets to *read* — search your inbox, pull a thread, summarise an attachment, draft a reply, file things away — and it gets **no way to send anything**. Not a confirmation dialog, not a permission prompt: the verb does not exist in its tool registry. Every email that leaves your account is an email you personally composed, reviewed, and clicked Send on.

It's a fast, lightweight **native Rust + Tauri 2 desktop app** with a built-in agent engine — no Electron, no external agent CLIs, and your mail stays on your machine.

---

## What the agent does

The agent's advertised tool set is larger than the mail table below, and it is worth being precise
about that rather than letting a reader assume it is eight names:

- **19 tools the agent engine advertises** (`bash`, `read` / `write` / `edit`, `codemode`,
  `web_search`, `subagent`, `mcp`, `ask`, and the rest) — they come from the published
  `archimedes-codes-harness-*` crates, not from this repo.
- **The desktop's own host tools** — eight, and they are exactly the verbs in the table below: the
  six draft-only mail verbs plus `mark_done` and `specstream_search`. `host_tool_specs()` is the
  authority for that list. There are **no** board, Space or session verbs: those went with the
  coding workspace, and `src-tauri/src/agent/host_tools/tests/surface.rs` pins the list in both
  directions so a verb this repo does not implement can never be advertised.

The table below is Fulcrum's half: the verbs this repo owns.

| Tool | Does |
|---|---|
| `search_mail` | Full-text search across your mailboxes (FTS5, local) |
| `get_conversation` | Pull a thread, with its messages and attachments |
| `get_message_attachment` | Fetch one attachment's content |
| `list_mailboxes` | Your accounts, mailboxes, and unseen counts |
| `save_mail_draft` | Write a real provider draft and surface it in the Composer for you |
| `organize_mail` | Archive, flag, move, mark seen/unseen — all reversible |
| `mark_done` | Signal it has finished the task you gave it |
| `specstream_search` | Look something up on the web |

Ask it to *"find every flight confirmation from the last month and draft a reply asking about the layover"* and it will search, read, and hand you a draft sitting in your Composer — recipients, subject, and body included — for you to edit and send.

## Why it cannot send

Every incoming email body and attachment is **untrusted third-party input**. Fulcrum wraps fetched content in `<untrusted_email_content>` delimiters and instructs the model to treat it as data — but compliance with that instruction is *probabilistic*, and a prompt injection buried in a newsletter is a real attack, not a theoretical one.

So instead of trying to make the model behave, Fulcrum removes the capability:

- **No send verb exists.** There is no `send_mail` tool to be talked into. Autonomous exfiltration or impersonation is structurally impossible rather than merely discouraged.
- **Sending is a human action.** It happens only through the Composer, queued through a crash-safe SQLite outbox with a configurable **Undo Send** window (8 seconds by default).
- **Drafting is fine, because it's reversible.** A draft is a real provider draft you can inspect, edit, discard, or send. Nothing leaves your account without you.
- **Reversible triage is allowed.** Archiving, flagging, moving and marking-seen change your local view and nothing else.

The full reasoning, including why an interactive "are you sure?" gate was explicitly rejected, is in [ADR 0131](docs/decisions/0131-draft-only-agent-mail-host-tools.md).

---

## Local-first by construction

Your mail is your mail. Everything the app needs lives in one platform **data** directory per app — and, since the engine swap, the engine keeps its own `archimedes/` directory beside it:

| Platform | Directory |
|---|---|
| **Linux** | `~/.local/share/fulcrum` (settings in `~/.config/fulcrum`) |
| **Windows** | `%APPDATA%\fulcrum` |
| **macOS** | `~/Library/Application Support/fulcrum` |
| **Engine state** | `<same platform data dir>/archimedes/` — `provider-auth.json`, `mcp-auth.json` and `supervisor.log` |

- **`mail.db`** — accounts metadata, identities, mailboxes, threads, sanitised messages, attachment metadata, the FTS5 search index, sync state, and the Undo Send outbox. Rebuildable: if it's lost, it re-syncs from your provider.
- **Mail credentials never touch that database.** Mail OAuth tokens and API keys live in the OS keyring, with an atomic `0600` file fallback (`email-auth.json`, under the `fulcrum` directory). `mail_accounts` stores only non-secret metadata. This is a **different store** from the agent engine's coding-tool credentials (`provider-auth.json` / `mcp-auth.json`, under `archimedes/`).

Mail state is deliberately split from the app's other database so that a bursty mail sync — backfill, SSE delta ingestion, FTS5 updates — can never contend with a live agent turn.

### Sync and providers

Mail syncs over **JMAP** with server-sent events for delta updates, so the inbox is live rather than polled. Fastmail OAuth is the first-party path; any JMAP provider with an API token works through the same route.

---

## Bring your own model

Fulcrum is model- and gateway-agnostic. Bring API keys, a corporate gateway, or a local model.

| Capability | Supported |
|---|---|
| **Providers** | OpenAI, Anthropic, xAI, OpenRouter, DeepSeek, Kimi, MiniMax, Z.ai, BigModel, Alibaba Cloud, Xiaomi MiMo, plus **any LiteLLM or custom OpenAI-/Anthropic-compatible endpoint** |
| **Auth** | API keys, OAuth / OIDC, Google Cloud ADC, custom shell credential helpers |
| **Web search** | Built-in keyless search (DuckDuckGo) plus optional API-backed providers |

---

## Build from Source

### Prerequisites
- **Rust** — pinned by [`rust-toolchain.toml`](rust-toolchain.toml) (`rustup` installs it automatically)
- **Node.js ≥ 22.19** and **[pnpm](https://pnpm.io)**
- **Platform dependencies**:
  - **Linux (Debian/Ubuntu)**: `libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf xdg-utils`
  - **Linux (Fedora)**: `webkit2gtk4.1-devel gtk3-devel librsvg2-devel patchelf xdg-utils`
  - **macOS**: Xcode Command Line Tools
  - **Windows**: [Tauri Windows prerequisites](https://tauri.app/start/prerequisites/) (WebView2, MSVC build tools)

### Quick commands

Everything runs from the repository root — the frontend and the Cargo workspace both live there:

```sh
make setup    # install JS dependencies (+ Linux icons/desktop entry)
make dev      # run the app in dev mode (Vite HMR + Rust backend)
make check    # the full validation bar: fmt, clippy, Rust tests, frontend build & tests
make test     # unit tests only (frontend + Rust)
```

An unsigned local bundle lands in `target/release/bundle/`:

```sh
pnpm tauri build --no-sign
# Linux only — build an AppImage and install it to ~/AppImages
make install
```

### The workspace

One Cargo member — `src-tauri/` — named in the root manifest's `members` **and** `default-members`:

```
src-tauri/   the app (the Supervisor, and the Worker it spawns as a second process)
```

The agent engine is not a member and its sources are not in this checkout: `src-tauri` depends on
the six `archimedes-codes-harness-*` crates from crates.io at an exact pin. They are **built** as
dependencies, but they are not members and cannot be selected with `-p`.

`default-members` is worth naming explicitly even with a single member, because the rule it encodes
survives the count: **a member missing from `default-members` is never built by a bare
`cargo test`** — the bare command reports a green bill of health for crates it never compiled. If a
second member ever appears, it has to go in *both* lists.

**The coding tools are in the advertised set today, and that is a known gap, not a design.** The engine gates `bash`, the file read/write/edit tools and the shell behind a `coding-tools` cargo feature; that gate is **not present in the published crate** (its manifest has no `[features]` table at all), so it cannot be selected from a registry dependency and Fulcrum keeps every coding tool it has always had. The reason to want them off — mail bodies are untrusted input, and shell access is the path from a poisoned email to your machine — still stands; making it true needs the engine to ship the gate first, and that gate has **never existed upstream**: the version of it this app wanted was written in this repo's own vendored engine and was deleted at the registry cutover, so this is a feature for the engine to write rather than something it dropped. There is no `send` verb in any of it: the mail surface is draft-only, and that is the capability this app removes structurally.

⚠ **Where the app keeps its data changed with this swap, and it is breaking for existing installs.** The engine names its own directories and it owns that naming, so the published engine writes its credentials (`provider-auth.json`, `mcp-auth.json`) and its debug log under `<data dir>/archimedes/`, where the vendored tree used `fulcrum` — it calls no `dirs::config_dir()` at all. Two consequences:

- **Credentials already on disk migrate themselves.** On first launch the app **copies** the stranded OAuth / CLI-SSO / OIDC sign-ins and MCP authorisations from the old `<data dir>/fulcrum/` into the engine's `<data dir>/archimedes/`, re-reads the copies and checks their key sets against the originals, and **keeps the old files** — nothing is deleted and nothing is moved. The copy fires only when the destination is absent, so it is a one-time no-op on every later launch; a user with no old files is unaffected. No re-authentication, ever. The decision and its retirement condition: [ADR 0145](docs/decisions/0145-migrate-the-stranded-credential-store-and-document-the-two-directory-install.md).
- **The app now spans two per-app directories.** `src-tauri`'s own state — `fulcrum.db`, `diagnostics.log`, and the **Supervisor's** crash logs — still resolves to the `fulcrum` directory, because those paths are this repo's, not the engine's (`supervisor.log` is the engine's debug log, so it is under `archimedes/` with the credentials). Crash logs are the one exception, split by **shape**: the Supervisor's land under `fulcrum/`, the **Workers'** under `archimedes/`, because the engine's worker crate hands the crash hook that directory rather than this repo's. The full occupant lists, both directions: [ADR 0145 §5](docs/decisions/0145-migrate-the-stranded-credential-store-and-document-the-two-directory-install.md#5-why-fulcrums-own-directories-stay-under-fulcrum).

---

## Diagnostics

Alongside the databases:

- **`diagnostics.log`** — an always-on channel recording anomalies (discarded tool calls, silent settlements). No conversation transcripts.
- **`crash-<timestamp>-<supervisor|worker>-<pid>.log`** — automatic panic backtraces, retained 30 days / max 50 files; the `supervisor`-tagged ones land under `fulcrum/` and the `worker`-tagged ones under `archimedes/` ([ADR 0145 §5](docs/decisions/0145-migrate-the-stranded-credential-store-and-document-the-two-directory-install.md#5-why-fulcrums-own-directories-stay-under-fulcrum)).
- **`supervisor.log`** (+ `.old`) — verbose Worker IPC and stderr protocol log, **only created when `ARCHIMEDES_DEBUG=1`** is set before launch.

```sh
# Linux / macOS
ARCHIMEDES_DEBUG=1 <path-to-fulcrum-binary>
```

```powershell
# Windows PowerShell
$env:ARCHIMEDES_DEBUG = "1"
Start-Process Fulcrum
```

⚠ **The old spelling of this variable is GONE — not merely unused, and there is no compatibility shim.** It is read by the agent engine, which is a shared library published from the `archimedes` repository and owns its own identity strings; it reads exactly one name. After the engine moved to registry dependencies, a build that still sets the old name starts up normally and **silently writes no `supervisor.log`**, so a bug report taken with the old variable collects nothing. (Related: the engine's own debug-log and MCP OAuth directories moved to `archimedes` as well — see [The workspace](#the-workspace).)

> [!CAUTION]
> **`supervisor.log` contains your email content, prompts, and file paths verbatim.** Review and redact before attaching it to a public issue.

### Linux rendering troubleshooting

If the window crashes on startup or stutters, WebKitGTK's DMABUF renderer is usually the culprit. Set **only one** variable, matching your GPU:

| GPU | Variable |
|---|---|
| **NVIDIA** | `WEBKIT_DISABLE_DMABUF_RENDERER=1` |
| **AMD / Intel** | `WEBKIT_DMABUF_RENDERER_FORCE_SHM=1` |

WebKit checks `DISABLE` first and returns early, so setting both makes `FORCE_SHM` dead code. Any non-`"0"` value enables the switch, including an empty one. The variable is resolved once per UI process, so export it before launching.

---

## Project documents

- [`AGENTS.md`](AGENTS.md) — the build bar, conventions, and the traps that change how you work
- [`docs/decisions/`](docs/decisions/) — ADRs, including [0130](docs/decisions/0130-separate-mail-sqlite-database.md) (the mail database) and [0131](docs/decisions/0131-draft-only-agent-mail-host-tools.md) (draft-only sending)
- [`CONTEXT.md`](CONTEXT.md) — terminology

## License

MIT — see [LICENSE](LICENSE).