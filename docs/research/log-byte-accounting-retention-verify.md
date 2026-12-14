---
status: current
last-verified: 2026-11-26
verified-by: >
  First-hand re-measurement of every card figure against the real log artifacts on this machine
  (`supervisor.log` + `supervisor.log.old`, byte-identical to what the card measured), the live
  `fulcrum-harness` registry crate for the cap constant, and read-only SQLite queries. No web research.
  Re-confirmed 2026-12-02 at the then-pinned `fulcrum-harness`: `MAX_LOG_BYTES` and `MAX_LINE_BYTES`
  are unchanged across every published version in the local registry, so the arithmetic below holds.
task: tsk_6c7cabd3-9e28-4ded-92e4-397ef6206455
---

# Verification: supervisor.log byte accounting & retention math

**Angle:** re-measure the card's numbers from the real files on this machine — do not trust.
**Predecessor:** `docs/research/silent-turn-settle-after-announcing-a-write.md` §5a/§5b, §11 item 6.
**Card figures under test:** 7,809,884 / 7,813,687 B = 99.95% frame lines · 72.1 KiB per streaming
second over 71 distinct active seconds · 5 MB cap ≈ 71 s of streaming · gating frame bodies ⇒ ~4.7 h.

Source of the cap constant: `~/.cargo/registry/src/index.crates.io-*/fulcrum-harness-0.3.1/src/debuglog.rs`
(the desktop app's `agent/` has no `debuglog.rs`; the writer lives in the registry crate).

```
$ grep -n "MAX_LOG_BYTES\|MAX_LINE_BYTES" .../fulcrum-harness-0.3.1/src/debuglog.rs
21:pub const MAX_LOG_BYTES: u64 = 5 * 1024 * 1024;
24:pub const MAX_LINE_BYTES: usize = 2048;
87:        if meta.len() >= MAX_LOG_BYTES {
103:    let _ = writeln!(f, "{ts} {line}");
```

**The cap is 5,242,880 B, not 5,000,000 B.** The card's "5 MB" wording is loose; all arithmetic below
uses 5,242,880 unless stated.

---

## Verdict table (card figures)

| # | Card figure | Status | My figure |
|---|---|---|---|
| 1 | Total 7,813,687 B across the two files | **REPRODUCED** | 7,813,687 B exactly |
| 2 | 7,809,884 B are frame lines | **REPRODUCED as arithmetic** — but the definition is wrong | reproduces only as "total − attention − worker − blank" |
| 3 | 99.95% frame lines | **DIVERGED** | **99.274%** strict / 99.951% over-inclusive |
| 4 | `supervisor.log.old` = 5,243,384 B over 71 distinct active seconds | **REPRODUCED** | 5,243,384 B / 71 exactly |
| 5 | 72.1 KiB per streaming second | **REPRODUCED** | 73,850 B/active-s = 72.12 KiB |
| 6 | 5 MB cap holds ≈ 71 s of a streaming turn | **REPRODUCED** | 71.0 s at 5,242,880 |
| 7 | Files span 2026-10-12 14:28 → 17:07 | **REPRODUCED** (UTC; local is 16:28 → 19:07) | 2.65 h |
| 8 | "702 `attention:` lines in `.old`" | **DIVERGED** | **0** line-start `attention:` in `.old`; 37 total, all in `supervisor.log` |
| 9 | Gating frame bodies ⇒ **~4.7 h** retention | **NOT SUPPORTED** | **0.11 h if the envelope is kept; 3.77 h only if frame lines vanish entirely** |
| 10 | README "this file only exists if you asked for it" | **REPRODUCED** (README text) — contradicts the card's framing | see §7 |

---

## 1. Current state of the files

```
$ ls -la ~/.local/share/archimedes/supervisor.log*
-rw-r--r--. 1 daniel daniel 2570303 Oct 12 19:07 supervisor.log
-rw-r--r--. 1 daniel daniel 5243384 Oct 12 16:30 supervisor.log.old

$ wc -c supervisor.log supervisor.log.old
  2570303 supervisor.log
  5243384 supervisor.log.old
  7813687 total

$ wc -l supervisor.log supervisor.log.old
    4477 supervisor.log
    7524 supervisor.log.old
   12001 total
```

Inodes / mtimes (`stat`):

| file | inode | size | mtime | birth |
|---|---|---|---|---|
| `supervisor.log` | 63735988 | 2,570,303 | 2026-10-12 19:07:44 +0200 | 2026-10-12 16:30:00 |
| `supervisor.log.old` | 63733605 | 5,243,384 | 2026-10-12 16:30:00 +0200 | 2026-10-12 16:28:47 |

**The files have not changed since 2026-10-12.** `.old`'s mtime (16:30:00) is the instant the rename
happened and `supervisor.log`'s birth (16:30:00) is the instant the fresh file started — the rotation is
contiguous. Both files end in `\n`; `wc -l` therefore equals the true line count. All 15 non-conforming
lines in `supervisor.log` are empty lines (verified: `awk '!/^[0-9]{13} /'` → 15 lines, all blank).

**Line timestamp format** — epoch-milliseconds, space, a direction glyph, space, then a JSON object:

```
$ head -2 supervisor.log
1791815400645 ← {"type":"event","event":{"type":"message_update",...}}
1791815400645 ← {"type":"sink-frame","event":"session-update",...}

$ tail -3 supervisor.log
1791824864300 → {"type":"close"}

1791824864361 worker exit: arch_f61f0dcc-ce77-4999-92ce-0c1906e59d1c (code Some(0))
```

`←` = inbound Worker frame, `→` = outbound Supervisor frame, plus bare `ts attention: …` and
`ts worker …` prose lines. Direction tokens, whole corpus:

```
$ awk 'NF>0{print $2}' supervisor.log supervisor.log.old | sort | uniq -c | sort -rn
  11917 ←
     37 attention:
     19 →
     13 worker
```

**Time span each file covers** (derived from the leading ms timestamp of its own lines):

```
$ python3  # min/max of ^(\d{13}) per file
supervisor.log.old: lines_with_ts=7524 distinct_seconds=71
  first=1791815327408 2026-10-12 16:28:47.408 (local)
  last =1791815400642 2026-10-12 16:30:00.642
  wall_span=73.234s = 0.0203h
supervisor.log: lines_with_ts=4462 distinct_seconds=77
  first=1791815400645 2026-10-12 16:30:00.645
  last =1791824864361 2026-10-12 19:07:44.361
  wall_span=9463.716s = 2.6288h
COMBINED distinct active seconds = 147
COMBINED wallclock span = 9537s = 2.6492h
duty cycle = 1.54% of seconds are active
```

The card's "14:28 → 17:07" is **UTC** (machine TZ is Europe/Oslo, +0200); local is 16:28 → 19:07.
**REPRODUCED.**

Note `.old` covers **71 active seconds but 73.23 s of wall clock** — the "71" is the distinct-active-second
count, not a duration. Two of the 73 seconds contain no log line.

---

## 2. Line classification (bytes and lines per category)

Classification command (abridged Python; the full script is quoted at the end of this section): split on
`^(\d{13}) `, then dispatch on the token after the timestamp — `attention:`, `worker`, `→ `, or `← `
followed by the JSON `"type"`. Bytes counted as raw file bytes including `\n`.

| category | bytes | lines | % bytes |
|---|---:|---:|---:|
| `← display-upsert` | 5,873,649 | 3,719 | 75.17% |
| `← sink-frame` | 955,781 | 3,758 | 12.23% |
| `← event` | 927,529 | 4,356 | 11.87% |
| `← transcript-insert` | 28,840 | 35 | 0.37% |
| `← interactive-request` | 9,579 | 6 | 0.12% |
| `→` outbound | 9,245 | 19 | 0.12% |
| `← context-usage` | 4,981 | 39 | 0.06% |
| `attention:` | 2,768 | 37 | 0.04% |
| `worker` lifecycle | 1,020 | 13 | 0.01% |
| `← ready` | 280 | 4 | 0.00% |
| blank | 15 | 15 | 0.00% |
| **total** | **7,813,687** | **12,001** | 100% |

`event` subtypes (bytes): `message_update` 870,050 (4,281 lines) is 93.8% of `event`;
`message_end` 25,178; `tool_execution_start` 15,307; `tool_execution_end` 10,016; `turn_end` 4,374;
`message_start` 1,683; `turn_start` 390; `agent_end` 327; `agent_settled` 204.
`sink-frame` subtypes: `agent_thought_chunk` 841,433; `agent_message_chunk` 60,205; `tool_call_update`
24,156; `tool_call` 15,052; `context_usage_update` 8,725.

### 99.95% — DIVERGED, and the divergence is a definition error

The literal 7,809,884 figure reproduces **only** under one specific definition:

```
$ python3 -c '...'
total - attention - worker - blank = 7809884   <- card says 7,809,884
match: True
that def pct = 99.9513%

strict streaming-frame set (display-upsert+sink-frame+event) = 7756959 = 99.2740%
over-inclusive slack vs strict = 52925 B
  = outbound(9245)+transcript-insert(28840)+ctx-usage(4981)+interactive-req(9579)+ready(280)
```

So the card's "frame lines" is defined as **"everything that is not an `attention:` line, a `worker`
lifecycle line, or blank"**. That residual includes `→` outbound prompt frames, `transcript-insert`,
`context-usage`, `interactive-request` and `ready` — 52,925 B that are **not** verbatim conversation
token deltas, and some of which (outbound prompts, `transcript-insert`) are *exactly* the diagnostics a
retention fix would want to preserve, but which the card sweeps into "conversation".

Measured strictly — the three frame types that actually carry token deltas/text —
**99.274%** (7,756,959 of 7,813,687). The card's 99.95% is an **overestimate by 0.68 points**; the
qualitative claim ("the log is essentially all conversation") survives, the figure does not.
**DIVERGED → 99.274%.**

**Reproduction script (both §2 and §5 tables):**

```python
import re, collections
FRAME={"display-upsert","sink-frame","event"}
cat=collections.Counter(); ln=collections.Counter(); total=0
for fn in ["supervisor.log.old","supervisor.log"]:
    for raw in open(fn,"rb"):
        total+=len(raw); s=raw.decode("utf-8","replace").rstrip("\n")
        m=re.match(r"^(\d{13}) (.*)$",s,re.S)
        if not m:
            k="BLANK" if not s.strip() else "NO_TS"; cat[k]+=len(raw); ln[k]+=1; continue
        rest=m.group(2)
        if rest.startswith("attention:"): k="attention:"
        elif rest.startswith("worker"):   k="worker"
        elif rest.startswith("\u2192 "):  k="outbound"
        elif rest.startswith("\u2190 "):
            mm=re.match(r'^\{"type":"([^"]*)"',rest[2:]); k="left:"+(mm.group(1) if mm else "?")
        else: k="OTHER"
        cat[k]+=len(raw); ln[k]+=1
```

---

## 3. The 72.1 KiB/streaming-second figure — REPRODUCED

"Distinct active second" defined identically: `len(set(ts // 1000))` over all lines beginning with a
13-digit ms timestamp, per file.

```
$ python3  # per-file totals, active seconds, and non-frame remainder
supervisor.log.old  total= 5243384  active_s= 71
   frame-set(display-upsert+sink-frame+event) = 5228236 B  (99.7111%)
   non-frame remainder = 15148 B over 71 active s = 213.4 B/active-s
   total rate = 73850 B/active-s = 72.1 KiB/active-s
supervisor.log  total= 2570303  active_s= 77
   frame-set = 2528723 B (98.3823%)
   non-frame remainder = 41580 B over 77 active s = 540.0 B/active-s
   total rate = 33381 B/active-s = 32.6 KiB/active-s
```

Arithmetic, spelled out:

- `5,243,384 B ÷ 71 active s = 73,850.5 B/active-s`
- `73,850.5 / 1024 = 72.12 KiB` → card's **72.1 KiB** ✔
- `5,242,880 ÷ 73,850.5 = 70.996 s` → card's **≈71 s** ✔ (and at a literal 5,000,000 B it is 67.7 s)

The cap's overshoot corroborates the `>=` check in `debuglog.rs:87`: `.old` is 5,243,384 B = the
5,242,880 threshold **+ 504 B**, i.e. rotation happened when the current file crossed the threshold, one
overshooting line later. ✔

**Note the two files are not homogeneous:** 72.1 KiB/active-s is entirely an `.old` number. The live
`supervisor.log` streamed at **32.6 KiB/active-s** — less than half as dense. Reasons visible in the
data: `.old` carries 105.5 frame lines/active-s vs the live file's 56.4, and `.old`'s window is a
continuous 71-second burst of one turn, while `supervisor.log` covers a 2.63-hour, 77-active-second
window (many separate short bursts, each with fixed per-turn overhead). **The single "72.1 KiB per
streaming second" number is a peak-turn figure, not a typical one**; a typical streaming second in the
live file is ~33 KiB.

**Files unchanged since the card was written** — mtimes are 2026-10-12, the card is dated 2026-11-15,
and nothing has appended since. So there is no "correct-at-the-time" excuse available: these figures are
being measured on the byte-identical files the card measured. REPRODUCED, not stale.

---

## 4. THE RETENTION PREDICTION — this is where the card fails

### 4a. The naive computation the card appears to have done

```
$ python3  # 5 MB / (non-frame bytes per active second)
non-frame(.old)      = 15148/71  = 213.4 B/act-s -> 5242880 -> 24574 s = 6.83 h
non-frame(new)       = 41580/77  = 540.0 B/act-s -> 5242880 ->  9709 s = 2.70 h
non-frame(combined)  = 56728/147 = 383.3 B/act-s -> 5242880 -> 13678 s = 3.80 h
```

So the naive range is **2.70 h – 6.83 h**, pooled **3.80 h**. The card's 4.7 h sits inside this range —
it is closest to the **harmonic mean** of the two file rates:

```
$ python3
arith mean of the two rates    376.7  3.87h
geometric mean                 339.4  4.29h
harmonic mean                  305.9  4.76h   <-- matches "~4.7 h"
min rate (.old alone)          213.4  6.83h
max rate (new alone)           540.0  2.70h
pooled 56728/147               383.3  3.80h
```

**~4.7 h is arithmetically supportable only as "delete every frame line and keep nothing" under a
harmonic-mean pooling.** It is a legitimate upper-middle estimate of that scenario — but that scenario is
not what the card describes.

### 4b. Why the card's stated remedy does not produce 4.7 h

The card says *"Gating frame **bodies** behind a second opt-in takes retention from 71 seconds to ~4.7
hours."* Gating **bodies** means the frame line is still written, with its envelope (timestamp, arrow,
`{"type":…}`, `sessionId`, `messageId`, `sessionUpdate`, `payload_json` keys) and only the *text*
suppressed. The envelope is **not** free:

```
$ python3  # body vs envelope, per-frame-type, untruncated lines, real JSON parse
type                lines      bytes   stringLeaves   nonString   str%
display-upsert       1451    1178889       956936      221953   81.2%
sink-frame           3755     949571       399469      550102   42.1%
event                4347     908899       225749      683150   24.8%
FRAME TOTAL          9553    3037359      1582154     1455205   52.1%
```

Across all frame lines, body text is **~52–68% of frame bytes**, and the structural remainder is
**2,442,781 B — 31% of the log's 7.8 MB**. Crucially, frame lines fire at high density:

```
supervisor.log.old: frame_lines=7492 display-upsert=2320 active_s=71 -> 105.5 frame lines/active-s
supervisor.log:     frame_lines=4341 display-upsert=1399 active_s=77 ->  56.4 frame lines/active-s
```

**~80 stub lines per active second on average** (11,833 frame lines over 147 active seconds). A stub is
not free when there are 80 of them per second.

Replacing the *body* with nothing, keeping the real envelope:

```
NON-FRAME remainder rate = 56728/147 = 385.9 B/active-s
median envelope/line (complete frame lines) = 150 B
```

| frame-body treatment | frame bytes kept | total bytes | B/active-s | retention | hours |
|---|---:|---:|---:|---:|---:|
| **N = 0** (body gated, envelope kept) | 1,797,166 | 1,853,894 | 12,611.5 | 416 s | **0.115 h** |
| **N = 100** | 2,720,491 | 2,777,219 | 18,892.6 | 278 s | **0.077 h** |
| **N = 500** | 4,075,689 | 4,132,417 | 28,111.7 | 187 s | **0.052 h** |
| **N = 1000** | 5,504,554 | 5,561,282 | 37,831.9 | 139 s | **0.038 h** |
| N = 2048 (today's cap, no change) | 8,049,068 | 8,105,796 | 55,141.5 | 95 s | 0.026 h |

*(Model: envelope measured per-line for untruncated lines, median 150 B/line assigned to the 2,282 lines
already truncated at the 2048 cap; body = sum of JSON string-leaf lengths.)*

**Gating bodies while keeping the envelope makes retention dramatically WORSE than 4.7 h — 0.04–0.12 h,
i.e. 2.3 to 7 minutes.** It is barely an improvement on today's 71 s, because the log's bulk is
per-frame JSON scaffolding (`display-upsert` re-sends the whole row structure on every chunk, 3,719
times), not the token text.

The mechanism: `display-upsert` re-emits the **entire accumulated row** on every streamed chunk. That is
why **2,282 lines (60.45% of all bytes) are truncated at the 2048-byte `MAX_LINE_BYTES` cap** — 2,270 of
them `display-upsert`:

```
frame/truncated            2282 lines  4723727 B  60.45%
frame/truncated/display-upsert 2270     4698887 B  60.14%
frame/complete             9551 lines  3033232 B  38.82%
nonframe                    153 lines    56713 B   0.73%
```

A truncated line is pure cost with no value: it re-sends a prefix of a row already logged, then gets cut
at 2 KB. 60% of the log is this.

### 4c. The stub variants the card's own suggestion implies

If instead the frame **line** is replaced by a fixed-size stub (envelope dropped, which is what "stop
logging the conversation" actually means):

| stub | frame bytes | total | B/active-s | retention | hours |
|---|---:|---:|---:|---:|---:|
| drop line entirely | 0 | 56,728 | 385.9 | 13,586 s | **3.77 h** |
| 60 B/line | 709,980 | 766,708 | 5,215.7 | 1,005 s | **0.279 h** |
| 100 B/line | 1,183,300 | 1,240,028 | 8,435.6 | 622 s | **0.173 h** |
| 120 B/line | 1,419,960 | 1,476,688 | 10,045.5 | 522 s | **0.145 h** |

**A 60–120 B stub yields 0.15–0.28 h (9–17 minutes), not hours.** Even 60 B/line costs 710 KB of the
5 MB budget. To reach 4.7 h you need the per-line cost to fall to
`5,242,880/(4.7·3600) = 309.9 B/active-s` **total** — which with 80 frame lines per active second means
a **budget of about 4 bytes per frame line** (309.9 − 385.9 non-frame is already negative, so in fact
**any** per-line stub precludes 4.7 h). Only **complete deletion of frame lines** gets there, at 3.77 h.

### 4d. What is actually supportable

| scenario | retention @ 5,242,880 B |
|---|---|
| today (all frames) | **71 s** (measured, `.old`) |
| typical live-file density | **160 s** (5,242,880 / 32,600) |
| body gated, envelope kept (card's *stated* remedy) | **0.04–0.12 h (2.3–7 min)** |
| 60–120 B stub | **0.15–0.28 h (9–17 min)** |
| frame lines deleted entirely | **3.77 h** (pooled) / 2.70–6.83 h range |
| card's claim | **~4.7 h** ✗ |

**~4.7 h is NOT supportable as stated.** It is reachable only under "delete every frame line" plus
harmonic-mean pooling of two very different densities; the honest statement of that scenario is
**2.7–6.8 h, pooled 3.8 h**. And under the remedy the card actually describes — gating *bodies* — the
answer is **minutes, not hours**, because 31% of the log is frame envelope and 60% is truncated
re-emissions. **DIVERGED.**

A secondary caveat on all of the above: these are **active-second** figures. At the measured 1.54% duty
cycle the current file takes **1.78 h of wall clock** to rotate, and a frames-deleted log would take
**~245 h of wall clock** to rotate — so "retention" in wall-clock terms is ~39× the active-time figure.
The card mixes the two registers ("71 seconds of streaming" vs "4.7 hours"), and both active-second
figures understate wall-clock retention by that duty factor.

---

## 5. Privacy sampling — what is actually in the frame bodies

Pattern counts only (no content dumped), whole corpus:

```
$ for pat in ...; do grep -aoi -- "$pat" supervisor.log supervisor.log.old | wc -l; done
  sk-[A-Za-z0-9]                    0
  Bearer                            0
  eyJ[A-Za-z0-9_-]{10,}             0      # JWT
  BEGIN ... PRIVATE KEY             0
  password= / passwd=               0
  api_key / api-key                 0
  ghp_ / xoxb- / AKIA[0-9A-Z]{16}   0
  Authorization:                    0
  sk-ant / sk-proj                  0
  eyJ / ssh-rsa / BEGIN OPENSSH     0
```

**No credential-shaped strings at all.** Content categories present in frame bodies:

```
pattern-in-log (frames)                occurrences
file paths (/home,/tmp,src/)           3957
code fences (```)                      1170
shell commands (cd/mv/grep/cargo)       313
tool names (read/bash/edit/write)        90
session ids (arch_<uuid>)             7596
user-prompt markers ("type":"prompt")     6
git SHAs                                  0
URLs                                      0
PII-ish (emails): 0 ; /home/daniel paths: 38 ; distinct cwd-ish paths: 7
```

Two short excerpts (both `display-upsert` bodies, the same assistant-thought text re-emitted; the
`/tmp` path is a scratch dir, nothing sensitive):

> `"payload_json":{"text":"The running binary DOES contain the trace strings. But no \`attention:\` lines appear in sup…`

> `"rawInput":{"command":"cd /tmp/attention-test && mv notify.log notify.log …"}`

**Categories found:** (a) **assistant reasoning and prose** — dominant, 75% of bytes; (b) **tool-call
inputs/outputs** — shell commands, `rawInput.command`, patch-like content; (c) **absolute filesystem
paths** including `/home/daniel/...` working directories (3,957 path occurrences, 7 distinct roots);
(d) **session ids** (7,596); (e) **benchmark/fixture identifiers** (`arch_…`); (f) **model output about
this very codebase** — i.e. substantive technical narrative about Fulcrum internals, including
references to the earlier investigation.
**Not found:** credentials, tokens, JWTs, private keys, emails, URLs, git SHAs.

Sampled content is therefore **private in the ordinary sense** (the user's prompts and the assistant's
full reasoning about their code), but contains **no secrets**. One nuance worth flagging: the log records
the assistant's *thinking*, and per the sibling card (`§7b`) the DB holds 135,528 `agent-thought` rows —
so the reasoning is persisted regardless of the log.

---

## 6. The README privacy claim — REPRODUCED, and it contradicts the card's framing

`README.md` (lines ~393–401 and 442–447):

> - **`supervisor.log`** (+ **`supervisor.log.old`**) — the protocol log: Worker lifecycle (spawn /
>   ready / exit / crash), the raw Worker IPC lines, and every rejected session command as
>   `ipc <name> FAILED: <sentence>`. It rotates by size: past **5 MB** the current file is renamed to
>   `.old` (overwriting the old one) and a fresh file starts. **This file only exists if you asked for
>   it** — see the switch below. … **It holds your conversation:** the raw lines are the Worker's frames
>   written verbatim, so an outbound (`→`) line carries the prompt you sent and, on a resumed session,
>   the whole transcript the Supervisor handed the Worker.

> **Read it before you send it — it holds your conversation.** The log records the raw Worker frames,
> and they are written verbatim: an outbound (`→`) frame is the prompt you sent, and a resumed session's
> `Start` frame carries the whole transcript rehydrated from the database. The 2 KB-per-line cutoff only
> cuts long frames, so a short prompt — the usual case in a bug report — lands in the file whole.
> Paths, session ids and the model name are in it too.

**Does the sample match the warning? Yes, closely — with one important structural difference.**

- ✔ "Paths, session ids and the model name are in it too" — confirmed (3,957 path occurrences, 7,596
  session ids).
- ✔ "The 2 KB-per-line cutoff only cuts long frames" — confirmed and **quantified**: 2,282 lines sit
  exactly at the 2048-byte cap (max full line 2,070 B), i.e. 60% of bytes are cut frames.
- ✔ "raw Worker frames written verbatim" — confirmed; `←` lines are the Worker's JSON, not a
  human-readable rendering.
- ✘ **The warning overweights the `→` outbound direction.** It says the privacy exposure is that "an
  outbound (`→`) frame is the prompt you sent… a short prompt lands in the file whole." But `→` is only
  **19 lines / 9,245 B = 0.12%** of the log, and all four `Start` frames are already truncated at the
  2,070-byte cap. The actual exposure — **99.27%** — is the **inbound `←` frame stream**, specifically
  the assistant's reasoning and tool I/O, which the warning describes only in passing.
- ✘ **"This file only exists if you asked for it" (`FULCRUM_DEBUG=1`, read once at startup, exact
  value `1`)** — this is an opt-in by construction, which the card's framing ("the README flags as a
  privacy liability") does not convey. The README warns the user *how to scrub the file they deliberately
  asked for*; it does not claim the app logs conversations by default.

**Net:** the README's factual description is accurate and matches the bytes. Its *emphasis* points at the
smallest exposure (outbound prompts) and under-sells the dominant one (inbound reasoning stream).

---

## 7. Duplication into SQLite — the log's transcript content is NOT redundant, but the DB holds the same *kind* of content

DB path: `~/.local/share/archimedes/fulcrum.db` — **2,414,338,048 B (2.25 GiB)**, plus a 6.97 MB
`-wal` and 32 KB `-shm`. Opened strictly read-only (`file:fulcrum.db?mode=ro`); nothing modified.

```
$ sqlite3 "file:fulcrum.db?mode=ro" ".tables"
messages            sessions     stages             task_sessions
native_messages     spaces       task_artifacts     tasks

$ sqlite3 "file:fulcrum.db?mode=ro" "select 'messages',count(*) from messages union all select 'sessions',count(*) from sessions union all select 'native_messages',count(*) from native_messages;"
messages|383561
sessions|2367
native_messages|349686

$ sqlite3 "file:fulcrum.db?mode=ro" "select kind,count(*) from messages group by kind order by 2 desc;"
tool-call|198160
agent-thought|135528
agent-text|49543
user|379
```

### The decisive test: are the log's two sessions in the DB?

```
$ grep -ao 'arch_[0-9a-f-]\{36\}' supervisor.log* | sort -u
arch_308ca2d1-2e9e-468b-b7a7-e1da6be256c2
arch_f61f0dcc-ce77-4999-92ce-0c1906e59d1c

$ sqlite3 "file:fulcrum.db?mode=ro" "select ... where id='$s';"
--- arch_308ca2d1-2e9e-468b-b7a7-e1da6be256c2
sessions|0   messages|0   native|0
--- arch_f61f0dcc-ce77-4999-92ce-0c1906e59d1c
sessions|0   messages|0   native|0
```

**Zero rows.** Both sessions in the log are **absent from the database** — the log content for those
sessions exists nowhere else.

And this is not a matter of the DB not covering that time period:

```
$ sqlite3 ... "select min(created_at),max(created_at),count(*) from sessions;"
1791114461127|1794770186220|2367      # 2026-10-04 .. 2026-11-15
$ sqlite3 ... "select count(*) from sessions where created_at between 1791700000000 and 1792000000000;"
30                                     # 30 sessions DO exist on 2026-10-12
$ sqlite3 ... "select count(*) from sessions where id like '%308ca2d1%' or id like '%f61f0dcc%';"
0
```

The DB spans Oct 4 → Nov 15 and holds **30 sessions created on 2026-10-12**, yet neither log session is
among them. The log's sessions were never persisted (or were deleted/cascaded), while other sessions from
the same day survive.

### Content-level duplication sample

```
$ python3  # 25 random display-upsert body phrases (60-200 chars) searched in messages + native_messages
sampled 25 display-upsert body phrases (60-200 chars)
  found in messages OR native_messages: 2/25
  matched kinds: {'tool-call': 4}
```

**Only 2 of 25 phrases appear in the DB.** The two matches are `tool-call` rows in *different, later*
sessions (`arch_25ec873d…`, `arch_460cd536…`) that coincidentally contain the same text — presumably
re-runs of similar investigations — not the log sessions.

**But** the DB holds this content at much higher fidelity when it holds it at all: largest `agent-text`
payload is **226,161 B** and largest `agent-thought` is **259,978 B**, versus the log's 2,048-byte-per-line
cut. So the DB is the fuller record — of the sessions it kept.

**Answer:** the log's transcript content is **not pure redundancy**. For the two sessions it covers, the
DB has **nothing**, so deleting the log would delete those turns outright. Conversely the log is a
**truncated, lossy** shadow (60% of its bytes are lines cut at 2 KB) of a store that has 383k message rows
across 2,367 sessions. Neither is a backup of the other. The retention argument is therefore about
**diagnostic survivability**, not about de-duplicating storage — and the 2.25 GiB DB is ~300× the log's
size, so log retention is not a *storage* problem.

---

## Corrections to the card (no fixes proposed, per brief)

1. **§5b "7,809,884 of 7,813,687 bytes are frame lines (99.95%)"** — the figure reproduces only as
   "everything except `attention:`/`worker`/blank". Strict frame types = **99.274%**. The residual it
   includes holds the outbound prompt frames and `transcript-insert`, which the card's own remedy would
   want to keep.
2. **§5b "702 lines in `.old`" for `attention:`** — measured **0** line-start `attention:` lines in
   `.old`; **37** in the whole corpus, all in `supervisor.log`. The 2,050 lines in `.old` containing the
   *word* `attention` are inside JSON payloads (verified — this is the same trap the card's own §5b
   paragraph warns about for `harness:`).
3. **§11 item 6 "gating frame bodies … 71 seconds → ~4.7 hours"** — not supportable. Keeping the
   envelope while gating bodies yields **0.04–0.12 h**; a 60–120 B stub yields **0.15–0.28 h**; only
   deleting frame lines outright reaches **3.77 h** (range 2.70–6.83 h). 4.7 h is the harmonic mean of
   two file densities under the delete-everything scenario.
4. **"72.1 KiB per streaming second"** — reproduces exactly, but is an `.old`-only peak-burst number; the
   live file streams at **32.6 KiB/active-s**.
5. **5 MB** = **5,242,880 B** (`MAX_LOG_BYTES = 5*1024*1024`), not 5,000,000.
6. Active-second figures understate **wall-clock** retention by the measured **1.54% duty cycle** (a
   frames-deleted log takes ~245 h of wall clock to rotate, not 3.77 h).

## Reproducibility notes

- Files are byte-identical to what the card measured (mtime 2026-10-12; nothing appended since — ATOM
  access time 2026-11-15 18:47 is my own read).
- Machine TZ Europe/Oslo (+0200); the card's 14:28→17:07 is UTC.
- DB queries were `mode=ro` only; no writes, no VACUUM, no WAL checkpoint.
- The `debuglog` cap constant lives in the **registry crate** `fulcrum-harness-0.3.1`, not in
  `src-tauri/src/agent/` — `grep MAX_LOG_BYTES` in this repo finds only a comment in `crashlog.rs:49`.
