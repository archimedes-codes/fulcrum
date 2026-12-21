<div align="center">

<img src="public/app-icon-large.png" alt="Fulcrum" width="96" height="96" />

# Fulcrum

**An agentic email client.** Your inbox, your rules, and an agent that reads,
researches, drafts and triages — but never sends.

[![Platform](https://img.shields.io/badge/platform-Linux%20%7C%20Windows%20%7C%20macOS-blue?style=flat-square)](#build-from-source)
[![Release](https://img.shields.io/github/v/release/archimedes-codes/fulcrum?style=flat-square)](https://github.com/archimedes-codes/fulcrum/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-green?style=flat-square)](LICENSE)

**[Download](https://github.com/archimedes-codes/fulcrum/releases/latest)** ·
[What it can do](#what-it-can-do) ·
[Why it can't send](#why-it-cannot-send) ·
[Build from source](#build-from-source)

</div>

---

Most "AI email" tools earn your trust by asking for it: they read your mail, and
then an untrusted sentence in someone's newsletter can talk the model into doing
something you never approved.

**Fulcrum removes the capability instead.** The agent gets to *read* — search your
inbox, pull a thread, summarise an attachment, draft a reply, file things away —
and it gets **no way to send anything**. Not a confirmation dialog, not a
permission prompt: the verb does not exist in its tool registry. Every email that
leaves your account is one you personally composed, reviewed, and clicked Send on.

It's a native **Rust + Tauri 2** desktop app with the agent engine built in — no
Electron, no external agent CLI, no cloud service in the loop, and your mail stays
on your machine.

## Install

**One command on Linux** — it detects your package manager and installs the right
asset:

```sh
curl -fsSL https://raw.githubusercontent.com/archimedes-codes/fulcrum/main/scripts/install.sh | bash
```

Read it before you run it — [`scripts/install.sh`](scripts/install.sh) is the whole
script, and it is deliberately *not* `curl | sudo sh`: root is requested once, for
a named command, after the download. To see the plan without touching the system,
add `--dry-run` (pin a version with `FULCRUM_VERSION=vX.Y.Z` to stay fully
offline; unpinned, it makes one request to resolve `latest`).

Two things worth knowing before you run it:

- **`.rpm` hosts** get the package *verified against the release key in a fresh
  isolated keyring first*, and the release key imported so the in-app updater
  works afterwards — one `sudo`, for both. Verification was **measured on
  RPM 4.20, 6.0 and 6.1**; later major versions are accepted by the compatibility
  probe but have not been measured. RPMs older than 4.20 are refused with an
  explicit compatibility diagnostic. A
  release whose rpm is **unsigned** or fails verification is refused with the
  `.AppImage` as the next step, because an unverified rpm installs perfectly
  and then fails every in-app update. Force either way with
  `FULCRUM_FORCE=appimage` or `FULCRUM_FORCE=rpm` — the latter bypasses
  package verification only (key download and fingerprint validation still
  run) and prints a prominent warning.
- **macOS refuses** — no `.dmg` has ever been published; the release's macOS leg is
  gated on Apple signing secrets and skips when they are absent.

Both are the script telling the truth about what is published, not limitations of
the script.

Prefer to install by hand? The assets are below.

**Windows** `Fulcrum_<version>_x64-setup.exe`, or **Linux** as `.AppImage`, `.deb`
or `.rpm` → **[Releases](https://github.com/archimedes-codes/fulcrum/releases/latest)**.

*macOS builds are wired up but nothing is published yet — no `.dmg` today. Build it
yourself from source below.*

#### Installing the `.rpm` by hand: validate the signing key, then import it once

`install.sh` above does this for you, verifying the fingerprint as it goes —
**prefer it**. This section is for installing by hand, and the order matters:
the key must be **validated before** it is imported, not after.

The `.rpm` carries a second signature — an **OpenPGP** signature over the package
header, distinct from the minisign `.sig` that signs the *download*. Fedora 45 and
later set `%_pkgverify_level all`, so `rpm -U` — the exact command the in-app
updater runs — refuses a package whose key it does not already trust.

Download the key, then **validate it before importing**: it must contain exactly
one primary key whose primary fingerprint is
**`6FD50559C91CE60F3EF724E2C0201B3ADBC3BF4C`**
(`Fulcrum Release Signing <rpm-signing@fulcrum.codes>`). The same check
`install.sh` performs is reproduced below: it counts `pub` (primary key)
records, takes the `fpr` fingerprint of the **primary** key only (a subkey's
`fpr` never counts), and prints one line of the form `pub_count|fingerprint`:

```sh
curl -fsSL -o /tmp/fulcrum-rpm-key.asc \
  https://raw.githubusercontent.com/archimedes-codes/fulcrum/main/keys/fulcrum-rpm-key.asc
gpg --show-keys --with-colons /tmp/fulcrum-rpm-key.asc | awk -F: '
  /^pub/ { pubs++; primary=1; next }
  /^sub/ { primary=0; next }
  /^fpr/ { if (primary && !seen) { fp = $10; seen = 1 } }
  END { printf "%d|%s\n", pubs + 0, (seen ? fp : "") }
'
# The output must be exactly one line:
#   1|6FD50559C91CE60F3EF724E2C0201B3ADBC3BF4C
# The first field is the number of primary keys in the file (must be 1);
# the second is that primary key's fingerprint (must match the value above).
# If the output is anything else — a different fingerprint, more or fewer
# than one primary key, or no fingerprint at all — STOP: do not import this key.
```

Only once the fingerprint matches, import it:

```sh
sudo rpmkeys --import /tmp/fulcrum-rpm-key.asc
```

The `sudo` is not optional — rpm's keyring is root-owned, so an unprivileged import
fails and the update still will not work.

You can confirm what is now trusted with `rpmkeys --list`; the fingerprint must
still be **`6FD50559C91CE60F3EF724E2C0201B3ADBC3BF4C`**. A release whose rpm carries
no header signature at all cannot be imported into; `install.sh` refuses those and
points at the `.AppImage`, which needs no key.

First launch walks you through two steps — connect a model provider, pick a theme —
then you connect your mail account under **Settings → Email**. Fulcrum checks for
updates every 12 hours and installs them in-app from signed artifacts.

## What it can do

Ask it to *"find every flight confirmation from the last month and draft a reply
asking about the layover"* and it will search, read, and hand you a draft sitting in
your Composer — recipients, subject and body included — for you to edit and send.

It runs in a sidecar beside your inbox (**⌘J** to toggle), and has exactly eight
verbs: `search_mail`, `get_conversation`, `get_message_attachment`,
`list_mailboxes`, `organize_mail` — archive, flag, move, mark seen/unseen, all
reversible — `save_mail_draft`, which writes a real provider draft and opens it in
your Composer, plus `mark_done` and `specstream_search` for web lookups. **That list
is the whole surface**: [ADR 0131](docs/decisions/0131-draft-only-agent-mail-host-tools.md)
is the record, and a test pins it in both directions so a verb nobody implemented
can never be advertised.

Separately, four one-click actions on any thread — **Summarise**, **Translate**,
**Check phishing**, **Quick draft reply** — which fire only when you press them.

## Why it cannot send

Every incoming body and attachment is **untrusted third-party input**. Fulcrum wraps
fetched content in `<untrusted_email_content>` delimiters and instructs the model to
treat it as data — but compliance is *probabilistic*, and a prompt injection buried
in a newsletter is a real attack, not a theoretical one. So instead of trying to
make the model behave:

- **No send verb exists.** There is no `send_mail` to be talked into. Autonomous
  exfiltration or impersonation is structurally impossible, not merely discouraged.
- **Sending is a human action** — only through the Composer, queued through a
  crash-safe SQLite outbox with an **Undo Send** window (8 seconds by default,
  configurable 0–30).
- **Drafting is fine, because it's reversible.** A draft is a real provider draft you
  can inspect, edit, discard, or send.

An interactive "are you sure?" gate was considered and rejected: host tools sit
outside the permission layer and are reachable from scripts, so confirmation fatigue
on untrusted email input is strictly weaker than omitting the verb.

## Mail is local-first

Everything lives in one platform **data** directory — `~/.local/share/fulcrum` on
Linux, `%APPDATA%\fulcrum` on Windows, `~/Library/Application Support/fulcrum` on
macOS — with settings in the platform config directory.

- **`mail.db`** — accounts, mailboxes, threads, sanitised messages, the FTS5 search
  index, sync state, and the Undo Send outbox. Rebuildable: lose it and it re-syncs
  from your provider. Kept separate from the agent's `fulcrum.db` so a bursty sync
  can never contend with a live turn. Attachments download to `mail-blobs/` beside
  it, LRU-evicted against a 256 MB cap.
- **Mail credentials never touch that database.** Tokens and API keys live in the OS
  keyring, with an atomic `0600` file fallback (`email-auth.json`).
- **HTML is sanitised before it renders** (`ammonia`), remote images stay unfetched
  until you allow them per sender — so tracking pixels don't fire on open — and links
  are inspected for label/domain mismatch, punycode hosts, raw IP hosts and plain
  `http`.

Mail syncs over **JMAP** with server-sent events for delta updates, so the inbox is
live rather than polled. Fastmail connects via OAuth2 or an API token, with a
5-minute safety poll behind the event stream.

## Bring your own model

Fulcrum is model- and gateway-agnostic. **Settings → Models** ships 20 known provider
templates (OpenAI, Anthropic, xAI, OpenRouter, DeepSeek, Kimi, MiniMax, Z.ai,
BigModel, Alibaba Cloud, Xiaomi MiMo, OpenCode Go/Zen) plus a free-form row for
**any OpenAI- or Anthropic-compatible endpoint** — including LiteLLM and a local
model on `localhost`. Auth modes: API key, OAuth, OIDC, Google Cloud ADC. Pick a
model per session, and switch mid-conversation.

Web search works out of the box with keyless DuckDuckGo; Brave, Tavily, Perplexity,
Keenable, SearXNG and SpecStream keys are optional upgrades.

## Build from source

Needs Rust (pinned by [`rust-toolchain.toml`](rust-toolchain.toml), so `rustup`
installs it), **Node ≥ 22.19** and [pnpm](https://pnpm.io), plus your platform's
Tauri dependencies. Then, from the repo root:

```sh
make setup    # install JS dependencies (+ Linux icons/desktop entry)
make dev      # run in dev mode (Vite HMR + Rust backend)
make check    # the full validation bar: fmt, clippy, tests, frontend build
make install  # build the AppImage and wire up the desktop entry (Linux only)
```

The repo is one Cargo member (`src-tauri/`) plus the React 19 / TypeScript frontend
in `src/`. The agent engine is **not** vendored here — it's consumed from crates.io
as six `archimedes-codes-harness-*` crates at an exact pin, so read engine behaviour
in the published crate's sources, not this tree.
[`AGENTS.md`](AGENTS.md) carries the build bar and the traps that change how you
work; [`CONTEXT.md`](CONTEXT.md) is the terminology;
[`docs/decisions/`](docs/decisions/) holds the ADRs.

## Troubleshooting

**The window crashes or stutters on Linux startup.** WebKitGTK's DMABUF renderer is
usually the culprit. Set exactly one variable, matching your GPU — WebKit checks
`DISABLE` first, so setting both makes the other dead code: **NVIDIA**
`WEBKIT_DISABLE_DMABUF_RENDERER=1`, **AMD / Intel** `WEBKIT_DMABUF_RENDERER_FORCE_SHM=1`.

**Filing a bug.** Set `ARCHIMEDES_DEBUG=1` *before* launching; `supervisor.log` then
records Worker IPC and stderr.

> [!CAUTION]
> **`supervisor.log` contains your email content, prompts and file paths verbatim.**
> Review and redact before attaching it anywhere public.

---

MIT — see [LICENSE](LICENSE); bundled-asset provenance in
[`LICENSES.md`](LICENSES.md).