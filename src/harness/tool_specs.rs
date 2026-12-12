use serde_json::{json, Map, Value};

use crate::harness::provider::{ToolCall, ToolSpec};
use crate::provider_types::MAX_DEFECT_RAW_BYTES;

/// What the `bash` tool tells the model about the shell it is about to get.
///
/// Two literals, keyed on the SAME predicate `exec_bash` branches on
/// (`unix` / `not(unix)`, not `windows` — keying the sentence and the executor
/// to one predicate is what makes them unable to disagree), because
/// `exec_bash` picks `sh -c` on Unix and `cmd.exe /d /s /c` on Windows. One
/// unconditional sentence is therefore a lie on one of them, and the lie is
/// what made issue #79 expensive: six detours, because the model — and the
/// reader — trusted `NOT re-parsed` on the one platform where it is false twice
/// over (the string IS re-quoted, on the way in, by std's command-line builder).
///
/// ADR 0017's invariant ("the `<tools>` section is byte-identical to the
/// `tools[]` API param") SURVIVES the `cfg`: `model_request`
/// (`harness/loop.rs:911`) and `advertised_specs` (`harness/loop.rs:926`) call
/// the same `advertised_tool_specs`, and `worker/core.rs` renders that same
/// value into the prompt — one process, one function, one target OS, so the two
/// consumers cannot disagree. A resume replays the STORED seq-0 prompt, so an
/// in-flight session keeps the sentence it started with.
///
/// The Unix literal is byte-identical to the single literal this replaced
/// (pinned by `the_bash_description_names_the_shell_this_platform_actually_runs`).
#[cfg(unix)]
const BASH_DESCRIPTION: &str =
    "Run a shell command (sh -c; NOT re-parsed), capturing interleaved stdout+stderr.";

/// The Windows sibling — see [`BASH_DESCRIPTION`]'s doc for why there are two.
///
/// HARD CONSTRAINT on the wording: the expanded string must contain NEITHER the
/// substring `read` NOR the substring `subagent`, because
/// `src-tauri/tests/worker_e2e.rs` (`full_turn_real_worker_canned_provider`)
/// asserts `!tools_section.contains("read") && !tools_section.contains("subagent")`
/// over the rendered `<tools>` section with only `bash` enabled, and that test
/// runs on the Windows CI leg. `the_bash_description_never_names_another_advertised_tool`
/// keeps that constraint visible from Linux. It rules out `already`, `reads`,
/// `reading`, `thread`, `spread` — hence "takes", not "reads".
///
/// The foreground-preference sentence ("Prefer a foreground call whose output
/// is redirected to a file…") is there because of a MEASUREMENT, not a worry.
/// Provenance: `docs/research/windows-child-console-window.md` in the
/// `archimedes-codes/archimedes` desktop repo, measured 2026-11-06 by issue
/// #156's harness on real hardware (Win11 Pro 10.0.26300), over 8,685 real
/// `bash` tool calls. It recorded the rate at which a call came back carrying
/// "a background process still held the output pipe open", bucketed by the
/// shape that spawned it: plain **15%** (1,418 of 8,685 overall, 16.3%),
/// `start /b` **63%**, `Start-Process` **9/10**, `start /min` **26/26 = 100%**.
/// Read the gradient rather than the top number: the cost tracks the EMITTER,
/// not the creation flag — every shape that detaches a descendant inherits a
/// held pipe, and `CREATE_NO_WINDOW` does not touch pipes. That gradient is
/// why the sentence names all three shapes rather than the worst one: the
/// pipe cost rides the emitter, so `/b` — the flag the doc calls the
/// documented no-window variant — is not the escape it looks like.
///
/// Separately, and NOT from that doc: a live session on a user's Windows
/// machine (Unreal Engine 5.6 project) faced the 15% baseline, fled to the
/// 100% shape (`start "title" /min wrapper.bat`, five times), and its own
/// post-mortem named the better primitive as available all along: "a
/// foreground invocation with output redirected to a file". That anecdote is
/// from that session — interviewed in-session on 2026-12-12 and recorded on the
/// desktop repo's task card — and it is NOT in the research doc, so it must not
/// be read as sourced there; the percentages above are, and they stand on
/// their own. The anecdote is still why the sentence exists: it is the shape a
/// real agent reaches for under pipe pressure, and the `> build.log 2>&1`
/// spelling rides along so the better one is copyable rather than merely named.
///
/// The window cost the sentence names is attributed by shape, and it is
/// measured rather than a worry — which is why it is stated flatly and never as
/// a "may". Same doc, same 2026-11-06 stamp: `CREATE_NO_WINDOW` + plain `cmd` →
/// **0/3** visible windows, but `CREATE_NO_WINDOW` + `start "" cmd /c` → **3/3**
/// visible windows, because `start` without `/b` passes `CREATE_NEW_CONSOLE` by
/// design and the child allocates its own console. The flag's TREE-WIDE reach
/// is therefore refuted by direct observation on the exact allocating-descendant
/// case, so no creation flag rescues a backgrounded child. `/b` IS the
/// documented no-window variant, which is why the sentence charges `/min` with
/// the window ("costs a minimized one") and puts the universal cost — the pipe
/// — on every shape instead. (`start /min` is worse still on windows: a
/// minimized `ConsoleWindowClass` window 3/3, which a naive
/// `IsWindowVisible`-plus-on-screen-rect oracle silently misses.)
///
/// Why this is description text and not a better runtime note: the fix cannot
/// be made at runtime here. `exec/bash.rs`'s `PIPE_HELD_SUCCESS` has a
/// `#[cfg(unix)]` arm that can say the process group was SIGKILLed, and a
/// `#[cfg(not(unix))]` arm that deliberately claims NOTHING about the
/// descendant — there is no negative-pid SIGKILL on Windows, and the
/// pipe-holder is by construction still alive when the note is written. The
/// note can only report the damage after the timeout has already been burned.
/// So the ADVERTISED TEXT is the only lever that can act BEFORE the damage, and
/// the guidance lives here. That is a statement about this lever's timing, not
/// a claim that no other lever exists: the drain/deadline policy itself
/// (`DRAIN_GRACE`, `src/tools/exec/bash.rs`) is a separate follow-up already
/// owned by this repo, and it is deliberately not this commit's scope.
///
/// Placement: after the two `start` traps and before the `timeout /t` →
/// `ping -n` workaround, so the three compose — the traps say how to VERIFY a
/// background launch (the log file, never the launcher's exit code) and how it
/// can FAIL (the batch file being locked), this sentence says which shape to
/// use instead and what each shape costs, and the workaround says how to WAIT
/// in that foreground shape (`timeout /t` cannot run here, so waiting is
/// `ping -n`). Nothing in the sentence tells the model to background, so it
/// cannot contradict the workaround.
///
/// The Windows literal carries no `issue #` identifier (pinned below) and no
/// `sh -c` promise; both constraints bind this sentence too.
#[cfg(not(unix))]
const BASH_DESCRIPTION: &str = "Run a shell command (cmd.exe /d /s /c; the string reaches \
    cmd.exe EXACTLY as written, so write quoting the way cmd.exe expects it), capturing \
    interleaved stdout+stderr. Two traps: `start` takes its FIRST quoted token as a window \
    title, so never pass `\"\"` there, and a background launch is verified by the log file \
    appearing — never by the launcher's exit code; and `start` of a batch file can fail with \
    \"The process cannot access the file because it is being used by another process\" — a \
    known, not-yet-understood limitation, not proof the command \
    failed. Prefer a foreground call whose output is redirected to a file \
    (`> build.log 2>&1`): `start` without `/b` costs a visible console window \
    per child (`/min` costs a minimized one), and `/b` avoids the window but \
    NOT the pipe — every background shape (`start /b`, `start /min`, \
    `Start-Process`) leaves a detached descendant holding the output pipe open, \
    so the call burns its whole timeout on the pipe instead of your build; \
    `timeout /t` cannot run here (this child has no console input) — wait with \
    `ping -n 20 127.0.0.1 > NUL`.";

/// The `codemode` tool description — the ONE literal (ADR 0017: the prompt's
/// `<tools>` section and the API `tools[]` both render `advertised_specs`, so
/// a second copy could only drift).
///
/// HARD CONSTRAINT on the wording, identical to [`BASH_DESCRIPTION`]'s: the
/// string must contain NEITHER the substring `read` NOR the substring
/// `subagent`, because `src-tauri/tests/worker_e2e.rs`
/// (`full_turn_real_worker_canned_provider`) asserts
/// `!tools_section.contains("read") && !tools_section.contains("subagent")`
/// over the rendered `<tools>` section — and that section is rendered from
/// this literal on every platform, so a stray `reads` / `thread` / `spread`
/// reddens the Windows CI leg. `the_codemode_description_never_names_another_advertised_tool`
/// keeps the ban visible from Linux. Hence `Evaluate`, `callable`, `discover`,
/// `built-in` — never `read`, `reads`, `thread`, `spread`, `already`.
///
/// The MCP sentence ("PREFER this tool for MCP servers…") was added because
/// codemode's real strength for MCP is that a nested call costs NO turn of its
/// own: one script can search a server, inspect a schema and call several tools
/// in a single step, where direct calls cost one tool row each and cannot branch
/// on what an earlier call returned. It also states the one thing a script
/// cannot do — `mcp` action `auth` — so a model does not discover the refusal by
/// trying it mid-script.
const CODEMODE_DESCRIPTION: &str = "Evaluate a JavaScript program and return its final \
    value. The program runs in an embedded JavaScript VM with memory, stack and wall-clock \
    limits; those limits bound the run, they are not a permission boundary. The program may \
    call any built-in or MCP tool through `tools.<name>(args)`, await them like any Promise, \
    and discover the full callable set through `ALL_TOOLS` / `searchTools` / `describeTool`. \
    Every nested call passes the same policy gate as a direct call, so a script cannot \
    reach past a denial — and a script that calls a gated tool in a loop can prompt you \
    once per call. PREFER this tool for MCP servers: each nested call costs no turn of its \
    own, so a script can search a server, inspect a schema and call several tools in ONE step \
    instead of one tool row per call — and it can branch on a result, so a second call need \
    not repeat the first one's work. MCP tools are reached as \
    `tools.mcp({ server, tool, args })`; note `mcp` action `auth` is NOT callable from a \
    script (it opens a browser and waits on a human), so authorize outside the script first.";

/// The tool specs sent to the model (the built-ins + the suite tools —
/// the schemas mirror the `tools.ts` override). `pub(crate)` so the
/// `dispatch_native` driver derives the child's tool set (the names
/// minus `subagent`) from it.
pub fn tool_specs() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            name: "bash".into(),
            description: BASH_DESCRIPTION.into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "command": { "type": "string" },
                    "timeout_ms": { "type": "number" }
                },
                "required": ["command"]
            }),
        },
        ToolSpec {
            name: "codemode".into(),
            description: CODEMODE_DESCRIPTION.into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "code": { "type": "string" }
                },
                "required": ["code"]
            }),
        },
        ToolSpec {
            name: "read".into(),
            description: "Read a file (or an image, as a base64 content block).".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "offset": { "type": "number" },
                    "limit": { "type": "number" }
                },
                "required": ["path"]
            }),
        },
        ToolSpec {
            name: "write".into(),
            description: "Write a file (creating parent directories).".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "content": { "type": "string" }
                },
                "required": ["path", "content"]
            }),
        },
        ToolSpec {
            name: "edit".into(),
            description: "Edit a file (exact text replacements).".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "old_text": { "type": "string" },
                    "new_text": { "type": "string" },
                    "replace_all": { "type": "boolean" }
                },
                "required": ["path", "old_text", "new_text"]
            }),
        },
        ToolSpec {
            name: "find".into(),
            description: "Find files by name (a glob).".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "pattern": { "type": "string" },
                    "path": { "type": "string" },
                    "max_results": { "type": "number" }
                },
                "required": ["pattern"]
            }),
        },
        ToolSpec {
            name: "grep".into(),
            description: "Search file contents (a regex).".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "pattern": { "type": "string" },
                    "path": { "type": "string" },
                    "glob": { "type": "string" },
                    "max_results": { "type": "number" },
                    "-i": { "type": "boolean" }
                },
                "required": ["pattern"]
            }),
        },
        ToolSpec {
            name: "ls".into(),
            description: "List a directory.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "long": { "type": "boolean" }
                },
                "required": ["path"]
            }),
        },
        ToolSpec {
            name: "list_skills".into(),
            description: "List the model-visible Skills (name, scope, description) — the catalog \
                          the `<skills>` system-prompt section advertises, re-read from disk."
                .into(),
            parameters: json!({ "type": "object" }),
        },
        ToolSpec {
            name: "read_skill".into(),
            description: [
                "Load a Skill's instructions by NAME — the sanctioned way to read a skill file.",
                "",
                "`name` matches a discovered Skill (see list_skills, or the `<available_skills>` \
                section); no `path` returns that skill's `SKILL.md` body. `path` reads a file \
                BUNDLED with that skill, resolved against the skill's directory — it must stay \
                inside it.",
                "",
                "A Skill whose frontmatter sets `disable-model-invocation: true` is model-hidden: \
                it is not advertised and this tool refuses it — ask the user to send it as a \
                `$name` Mention, or to load it explicitly if its name is outside the mention \
                token grammar.",
                "",
                "Skills live OUTSIDE the session `cwd` (`~/.agents/skills`, `.agents/skills`). \
                The skill tools are the sanctioned route: `read_skill` resolves a NAME against \
                the discovered catalog and confines every read to that skill's own directory.",
            ]
            .join("\n"),
            parameters: json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string", "description": "The Skill's name" },
                    "path": {
                        "type": "string",
                        "description": "A file inside the skill's directory (e.g. a referenced ./format.md)"
                    }
                },
                "required": ["name"]
            }),
        },
        ToolSpec {
            name: "ask".into(),
            description: "Ask the user a question (one or more, each with options).".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "questions": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "id": { "type": "string" },
                                "question": { "type": "string" },
                                // An option is a bare label string OR an object
                                // with a `label` — because that is what the
                                // parser ACCEPTS, and the app's own model has
                                // been sending the string form all along (80 of
                                // the 395 options in the session store). The
                                // schema used to say `{"type": "object"}`, which
                                // forbade the form the app was silently handling:
                                // a payload the model was told not to send, and
                                // that rendered fine anyway. `description` is
                                // spelled out because 312 recorded options carry
                                // one and the renderer shows it.
                                "options": {
                                    "type": "array",
                                    "items": {
                                        "anyOf": [
                                            { "type": "string" },
                                            {
                                                "type": "object",
                                                "properties": {
                                                    "label": { "type": "string" },
                                                    "description": { "type": "string" }
                                                },
                                                "required": ["label"]
                                            }
                                        ]
                                    }
                                },
                                "multi": { "type": "boolean" }
                            },
                            // `id` stays REQUIRED on purpose: the parser now
                            // synthesizes a positional id when one is missing
                            // (so a missing id can no longer break the card),
                            // but a real id is still what the model should send.
                            "required": ["id", "question", "options"]
                        }
                    }
                },
                "required": ["questions"]
            }),
        },
        ToolSpec {
            name: "sudo_exec".into(),
            description: "Run a command with elevated privileges (confirm + masked password)."
                .into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "command": { "type": "string" },
                    "reason": { "type": "string" },
                    "timeoutMs": { "type": "number" }
                },
                "required": ["command", "reason"]
            }),
        },
        ToolSpec {
            name: "manage_todo_list".into(),
            description: "Manage a structured todo list (write / read).".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "operation": { "type": "string", "enum": ["write", "read"] },
                    "todoList": { "type": "array" }
                },
                "required": ["operation"]
            }),
        },
        ToolSpec {
            name: "subagent".into(),
            description: "Delegate tasks to subagents. `task` is required. `agentName` names a discovered Agent definition (`list_agents`): its system-prompt body, model, thinking and tools apply, layered under any explicit params. Prefer `agentName` and put extra constraints in `task` — an explicit `systemPrompt` REPLACES the definition's body, it does not extend it. Omit `agentName` for a config-less dispatch (parent model, all tools, no system prompt).".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "task": { "type": "string" },
                    "agentName": { "type": "string" },
                    "model": { "type": "string" },
                    "thinking": { "type": "string" },
                    "systemPrompt": { "type": "string" },
                    "tools": { "type": "array", "items": { "type": "string" } }
                },
                "required": ["task"]
            }),
        },
        ToolSpec {
            name: "list_agents".into(),
            description: "List available subagent configurations (name, description, source, model/tools overrides). Call before dispatching if unsure which agents exist or which fits the task.".into(),
            parameters: json!({ "type": "object" }),
        },
        ToolSpec {
            name: "mcp".into(),
            description: [
                "Gateway to MCP (Model Context Protocol) servers. Use this tool to discover and call tools from connected MCP servers.",
                "",
                "Workflow:",
                "1. Search: mcp({ search: 'keyword' }) — find available tools; each line names the tool in the form you call it",
                "2. Describe: mcp({ describe: 'server_tool' }) — see full parameters",
                "3. Call: mcp({ tool: 'server_tool', args: { ... } }) — execute the tool",
                "",
                "Names: both 'search' and the server listing (mcp({ server: 'name' })) print each tool as 'server_tool', and that is the name to pass to 'describe' and 'tool' (the alias 'mcp__server__tool' is accepted too). The 'server_tool' prefix is a SPELLING this proxy understands and strips before the call — a server is never asked to run it, so pass the printed form; a bare tool name also works when only one server serves it, and a wrong prefix fails naming the likely tool.",
                "",
                "Other actions:",
                "  Status:  mcp({}) or mcp({ action: 'status' }) — list all servers and their connection status",
                "  List:    mcp({ server: 'name' }) — list all tools on a specific server",
                "  Connect: mcp({ connect: 'name' }) — eagerly connect to a server",
                "  Auth:    mcp({ action: 'auth', server: 'name' }) — run the interactive OAuth flow",
                "",
                "Use 'server' to disambiguate when two servers export a tool with the same name.",
                "",
                "BATCHING — prefer the `codemode` tool for MCP work: a nested call costs no turn of its own, so one script can search, inspect a schema and call several tools in ONE step instead of one tool row per call, and it can branch on a result so a second call need not repeat the first one's work. From inside a script the same calls are `tools.mcp({ server, tool, args })`. Everything here works that way EXCEPT `action: 'auth'`, which a script may not call (it opens a browser and waits on a human) — authorize outside the script first.",
            ]
            .join("\n"),
            parameters: json!({
                "type": "object",
                "properties": {
                    "tool": { "type": "string", "description": "Tool name to call (the prefixed form 'server_tool' that `search` prints is accepted, as is 'mcp__server__tool')" },
                    "args": { "description": "Tool arguments (a JSON string or an object)" },
                    "search": { "type": "string", "description": "Search tools by name/description keyword" },
                    "describe": { "type": "string", "description": "Tool name to show full parameter schema for (accepts the prefixed 'server_tool' form)" },
                    "connect": { "type": "string", "description": "Server name to eagerly connect" },
                    "server": { "type": "string", "description": "Scopes the call to one server (search, describe, that server's tool list, or a tool call), and it must name a server this session holds — an entry the config marks disabled (or a legacy sse / malformed one) is not held, so a name outside that set fails rather than answering 'not found'" },
                    "action": { "type": "string", "description": "Action string ('status' or 'auth')" }
                }
            }),
        },
        ToolSpec {
            name: "web_search".into(),
            description: "Search the web using DuckDuckGo or configured search providers.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Single search query string" },
                    "queries": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Multiple search queries executed concurrently"
                    },
                    "num_results": { "type": "number", "description": "Maximum number of results to return (1-20, default 5)" },
                    // (issue #82, interim) The camelCase aliases the handler
                    // actually accepts (`params.get("num_results").or_else(||
                    // params.get("numResults"))`), plus `proxy`, which the
                    // handler reads and the spec never mentioned. Advertised ==
                    // accepted is what keeps the #78 unknown-param checker from
                    // rejecting a legal call; the aliases stay undocumented
                    // behaviour otherwise.
                    "numResults": { "type": "number", "description": "Alias for num_results" },
                    "provider": { "type": "string", "description": "Search provider to use (default: auto)" },
                    "recency_filter": { "type": "string", "description": "Time filter for results" },
                    "recencyFilter": { "type": "string", "description": "Alias for recency_filter" },
                    "domain_filter": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "List of domains to restrict results to"
                    },
                    "domainFilter": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Alias for domain_filter"
                    },
                    "proxy": { "type": "string", "description": "Proxy URL override for this search (defaults to the session proxy)" }
                }
            }),
        },
        ToolSpec {
            name: "fetch_content".into(),
            description: "Fetch web content from a URL and extract readable markdown or raw content.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "url": { "type": "string", "description": "URL to fetch and extract content from" },
                    "mode": {
                        "type": "string",
                        "enum": ["readable", "raw"],
                        "description": "Extraction mode: readable (default, converted to Markdown) or raw (original body)"
                    },
                    "max_chars": {
                        "type": "number",
                        "description": "Maximum characters to return in head (default 20,000, clamp 200..=200,000)"
                    },
                    // (issue #82, interim) The camelCase alias the handler
                    // accepts — see the `web_search` note.
                    "maxChars": { "type": "number", "description": "Alias for max_chars" }
                },
                "required": ["url"]
            }),
        },
        ToolSpec {
            name: "get_search_content".into(),
            // (issue #82, round 2) The handle is named in its SNAKE_CASE form —
            // the spelling `required` names, and the spelling every
            // model-visible web sentence now uses
            // (`web::tools::RESPONSE_ID_PARAM`). The camelCase alias stays
            // ADVERTISED below (the handler accepts it, so the #78 checker must
            // not flag it) but is no longer the form the tool tells the model to
            // type: `required: ["response_id"]` is not satisfied by `responseId`,
            // so a description that named the alias documented a call its own
            // schema rejects.
            description: "Get cached search content or full document from a previous fetch/search by response_id.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "response_id": { "type": "string", "description": "Response ID returned by web_search or fetch_content" },
                    // (issue #82, interim) `fetch_content`'s own truncation
                    // note tells the model to call this tool with `responseId`,
                    // and the handler accepts the camelCase form — so the alias
                    // must be advertised or the #78 checker flags the call the
                    // tool itself provoked.
                    "responseId": { "type": "string", "description": "Alias for response_id" },
                    "offset": { "type": "number", "description": "Character offset to start reading from (default 0)" },
                    "limit": { "type": "number", "description": "Maximum characters to read (capped at 20,000)" },
                    "find_text": { "type": "string", "description": "Substring to search for in cached content" },
                    "findText": { "type": "string", "description": "Alias for find_text" }
                },
                "required": ["response_id"]
            }),
        },
    ]
}

// (issue #193, review FIX 3) The most raw argument text the head arm's refusal
// sentence quotes.
//
// **This is [`crate::provider_types::MAX_DEFECT_RAW_BYTES`], re-exported, not
// a second number.** Two bounds on the same field in two files is one too
// many — a reader who raises one and not the other gets a sentence that
// quotes more than the field can hold, or one that cuts bytes the field
// stored. Fix 4 moved the canonical constant next to the field it bounds
// (because the field is now bounded at the parse site too); this is the alias
// that keeps the interpolation site reading the same value.
//
// WHY A BOUND AT ALL: `raw` is the accumulated argument stream. The refusal is
// the WHOLE tool result, so an unbounded quote makes it an unbounded tool
// result — the card's `rawOutput`, a `native_messages` row, and part of the
// NEXT request body, where it can itself cause the context overflow the
// refusal exists to survive.
//
// WHY 2 KB: it is the in-repo precedent for "how much of one oversized thing
// does one line carry" — [`crate::debuglog`]'s `MAX_LINE_BYTES` /
// `log_truncated` cut every IPC line at 2048 for exactly this reason. A real
// tool result is a few KB, and the head of a JSON argument object is where the
// keys that arrived live, which is the half the model needs in order to not
// re-send the identical call. The number is a shape, not a measurement.
//
// WHAT THIS ONE BOUNDS is the interpolation into this single sentence. Since
// review FIX 4 the FIELD is bounded too, at the parse site
// (`cap_defect_raw`, `provider_types`), so on the wire this arm quotes a value
// that is already capped and the cut below fires only on a `defect` built
// directly by a test or a future producer. Both bounds stay, because the
// arm's input is any `ArgumentDefect` and not only one this crate parsed.
//
// The constant itself is [`crate::provider_types::MAX_DEFECT_RAW_BYTES`],
// imported at the top of this file — one value, two bound sites.

/// The head arm's quoted raw text: the first [`MAX_DEFECT_RAW_BYTES`] bytes of
/// `raw`, cut at the last character boundary at or below that index, plus a
/// trailing note naming the true length when a cut happened.
///
/// The boundary walk is the stable stand-in for `str::floor_char_boundary`, which
/// is still unstable on the pinned toolchain (`rust-toolchain.toml`) — and a
/// byte-indexed slice would PANIC on a multi-byte character, which a model
/// streaming CJK content into a `write` body will eventually hit. Cutting a
/// refusal sentence must never be able to panic.
fn quoted_defect_raw(raw: &str) -> String {
    if raw.len() <= MAX_DEFECT_RAW_BYTES {
        return raw.to_string();
    }
    // Walk back to a boundary at or below the cap. `is_char_boundary` is true at
    // index 0 and at `len`, and the cap is past `len` only when no cut is needed,
    // so this terminates and never underflows.
    let mut end = MAX_DEFECT_RAW_BYTES;
    while !raw.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}… (truncated, {} bytes total)", &raw[..end], raw.len())
}

/// (issue #93) The rejection text for a tool call that passes a key the model
/// was never told about, or `None` when there is nothing to say.
/// `run_tool_batch` (`harness/loop/turn.rs`) consumes the text as a REJECTION:
/// the call is not dispatched and the sentence becomes the whole tool result.
///
/// WHY IT LIVES HERE: this file owns the advertised shapes, so the known-key
/// set and the shape the model was shown stay in one place. Callers MUST pass
/// `AgentLoop::advertised_specs()` (`harness/loop.rs`) — the SAME value
/// `model_request` sends as `tools[]` and `build_main_prompt` renders into
/// `<tools>` (ADR 0017's byte-identity) — so a check can never disagree with
/// the prompt and there is no second table to drift.
///
/// The rule, in order:
/// 0. (issue #193) The call CARRIED a defect → the honest sentence, and NO spec
///    lookup. This arm runs FIRST precisely because there is nothing to look
///    up: the arguments never became a value, so the key-by-key check below has
///    no input, and a lookup by name would answer "no spec" for a tool that
///    does have one and let the call through to dispatch.
///    THE PRECEDENCE THIS IMPLIES, stated because it is a choice and not an
///    oversight: callers pass `advertised_specs()`, which `enabled_tools` and
///    child status FILTER, so a name missing from `specs` is a DISABLED tool or
///    an unknown one — and a defective call to either gets this sentence instead
///    of `dispatch_tool`'s ``tool not enabled: …`` / ``unknown tool: …``. Kept
///    that way: the call is refused and never dispatched on BOTH routes, and
///    "your arguments did not parse" is the more actionable of the two, since
///    the enablement list is not something a re-send can fix while a mangled
///    payload may well be. Pinned by
///    `a_defective_call_to_a_disabled_tool_reports_the_defect_not_the_disablement`,
///    which contrasts the same disabled name called WELL-FORMED (that one IS
///    `dispatch_tool`'s business — rule 1 excuses it here).
/// 1. No spec for the (alias-normalized) name → NO check. An unknown tool is
///    already a hard error in `dispatch_tool`'s `unknown tool:` arm
///    (`loop/tools.rs`), and a tool the session disabled is not in
///    `advertised_specs()` either — the model was never told it existed.
/// 2. `parameters.properties` absent or not an object → NO check.
///    Load-bearing: `list_agents` / `list_skills` are a bare
///    `{"type":"object"}`, so inferring "nothing is allowed" there would flag
///    EVERY key on EVERY call.
/// 3. Every TOP-LEVEL argument key absent from `properties` is reported.
///    `required` is irrelevant — only `properties` defines legality — and
///    nested keys are never inspected (an `ask` question's `recommended` is
///    legal, unadvertised and nested, so it stays untouched).
/// 4. At most one suggestion, drawn from the `properties` keys ONLY, by
///    case-insensitive containment in either direction — so `agent` →
///    `agentName`. Never suggested from anything but the advertised shape.
///
/// Rules 1 and 2 are FALSE for a defective call, and that is the point of
/// rule 0: a malformed payload has no keys to check and — because it is `{}` —
/// walks past every key test into the tool, where `read` refuses with
/// ``missing `path` parameter``. That sentence was a lie whenever the model HAD
/// sent `path` and its JSON arrived broken, and because it reads as "you
/// omitted a required parameter" the model re-sent the identical call. Rule 0
/// says what actually happened and shows the raw text — bounded to
/// [`MAX_DEFECT_RAW_BYTES`] with a trailing note naming the true length, because
/// this sentence IS the tool result and rides the next request body. The bound
/// is applied ONCE, at the parse site, by
/// [`cap_defect_raw`](crate::provider_types::cap_defect_raw), so the stored
/// `defect.raw` this rule reads is ALREADY capped — it is not an unbounded
/// field, and it never was after `c34254e`; what survives here is the
/// sentence's OWN second bound (see [`quoted_defect_raw`]), which composes with
/// the stored one rather than re-cutting it.
///
/// TOP-LEVEL ONLY, and it never mutates: a pure function of `(specs, tc)`
/// returning display text, so it is safe to call before a dispatch has
/// decided anything. Malformed JSON is no longer invisible to this check —
/// `parse_arguments` (`provider/openai.rs`) hands the parse error and the raw
/// text up as `ToolCall::defect`, which rule 0 reports. A non-object payload
/// (a top-level JSON string) still simply has no keys and stays uncheckable.
pub(crate) fn unknown_param_error(specs: &[ToolSpec], tc: &ToolCall) -> Option<String> {
    // (issue #193) THE HEAD ARM. Before any spec lookup, and deliberately so:
    // the arguments never parsed, so there is nothing to check keys against and
    // no spec is needed to say what went wrong. `tc.name` is used VERBATIM —
    // resolving the `dispatch_subagent` alias would require the very lookup
    // this arm exists to skip, and the alias matters only for that one tool.
    // Textually distinct from the schema sentence below on purpose: that one
    // says "fix the key and retry", and retrying an identical payload is the
    // 303-calls-in-19-minutes loop this arm closes.
    if let Some(defect) = &tc.defect {
        return Some(format!(
            "invalid arguments for `{}`: {} — the call was rejected. Received arguments:\n{}",
            tc.name,
            defect.error,
            quoted_defect_raw(&defect.raw)
        ));
    }
    // The `dispatch_subagent` alias resolves to the `subagent` spec — the same
    // `effective_tool_name` `is_tool_enabled` gates on, so the alias is checked
    // against the shape the model was actually shown and the message names the
    // canonical tool, not the alias it guessed at.
    let spec = specs
        .iter()
        .find(|s| s.name == crate::harness::dispatch::effective_tool_name(&tc.name))?;
    let properties = spec.parameters.get("properties")?.as_object()?;
    let args = tc.arguments.as_object()?;
    let mut items: Vec<String> = args
        .keys()
        .filter(|key| !properties.contains_key(key.as_str()))
        .map(|key| match suggest(key, properties) {
            Some(hit) => format!("`{key}` (did you mean `{hit}`?)"),
            None => format!("`{key}`"),
        })
        .collect();
    if items.is_empty() {
        return None;
    }
    // `serde_json`'s default `Map` is a `BTreeMap` (`Cargo.toml` never enables
    // `preserve_order`, so `args.keys()` — and `properties.keys()` — iterate in
    // sorted order already). The sort is therefore redundant-but-intentional:
    // it makes the determinism local rather than a dependency on serde_json's
    // map type, which is what lets a test pin the message byte-for-byte.
    items.sort();
    Some(format!(
        "unknown param(s) for `{}`: {} — the call was rejected, fix the key and retry.",
        spec.name,
        items.join(", ")
    ))
}

/// The ONE suggested name for `key`: the first advertised property that shares
/// a case-insensitive substring with it in either direction — so `agent` →
/// `agentName` (the advertised name contains the typed one) and a hypothetical
/// `name` → `agentName` too. Searching the advertised keys ONLY is the point: a
/// suggestion the model cannot legally send is worse than none.
///
/// Deliberately separator-blind: `agent_name` gets NO suggestion (the `_`
/// survives `to_lowercase`, so neither string contains the other) — it is still
/// REPORTED, which is the half that matters; normalizing separators would
/// suggest across unrelated names and buys nothing the report does not already
/// say.
fn suggest(key: &str, properties: &Map<String, Value>) -> Option<String> {
    let lower = key.to_lowercase();
    properties
        .keys()
        .find(|name| {
            let l = name.to_lowercase();
            l.contains(&lower) || lower.contains(&l)
        })
        .cloned()
}

#[cfg(test)]
mod tests {
    use serde_json::Value;
    use std::collections::BTreeSet;

    use super::*;
    // Test-only: importing it at the module head would be an unused import in
    // the non-test build (only the defect-shaped fixtures below name it).
    use crate::harness::provider::ArgumentDefect;

    /// A tool call with the given name + arguments (the checker input).
    fn call(name: &str, args: Value) -> ToolCall {
        ToolCall {
            id: "t1".into(),
            name: name.into(),
            arguments: args,
            defect: None,
        }
    }

    /// (issue #193) A call whose arguments ARRIVED but did not parse: `{}` in
    /// `arguments`, the defect carrying the error and the raw text. The head
    /// arm's input — and the shape the 566 database rows arrived in.
    fn defective_call(name: &str, raw: &str) -> ToolCall {
        ToolCall {
            id: "t1".into(),
            name: name.into(),
            arguments: Value::Object(Default::default()),
            defect: Some(ArgumentDefect {
                error: "EOF while parsing an object at line 1 column 41".into(),
                raw: raw.into(),
            }),
        }
    }

    /// (issue #193) THE head arm, pinned BYTE-FOR-BYTE — this file is the
    /// single home of the literal (`param_rejection.rs` keeps its
    /// `starts_with`/`contains` discipline, per its own module doc).
    ///
    /// Three things this pin holds:
    /// - the sentence names the tool VERBATIM (`read`, no spec lookup, no alias
    ///   resolution) and the parse error;
    /// - `Received arguments:` shows the raw text the provider sent — the half
    ///   that lets the model see what actually arrived instead of re-sending it;
    /// - it is TEXTUALLY DISTINCT from the schema sentence. The schema one ends
    ///   `fix the key and retry.`; there is no key to fix here and retrying the
    ///   identical payload is the loop this closes, so any drift that makes the
    ///   two converge reddens this test.
    #[test]
    fn a_malformed_payload_is_reported_with_the_error_and_the_raw_text() {
        let raw = r#"{"path": "/tmp/x", "content": "truncated he"#;
        let rejection = unknown_param_error(&tool_specs(), &defective_call("read", raw))
            .expect("a defective call is always rejected");
        assert_eq!(
            rejection,
            "invalid arguments for `read`: EOF while parsing an object at line 1 \
             column 41 — the call was rejected. Received arguments:\n\
             {\"path\": \"/tmp/x\", \"content\": \"truncated he",
            "the whole sentence is the wire text the model reads"
        );
        // The distinctness pin, stated separately so a convergence names itself.
        assert!(
            !rejection.contains("fix the key and retry"),
            "there is no key to fix and retry — that is the schema sentence: \
             {rejection}"
        );
        assert!(
            !rejection.contains("unknown param"),
            "no key was unknown; the payload never parsed: {rejection}"
        );
    }

    /// (issue #193, review FIX 3) The refusal SENTENCE bounds the raw text.
    ///
    /// `raw` is the accumulated argument stream, so a `write` whose stream died
    /// after 8 MB of body produced an 8 MB refusal. That sentence becomes the
    /// whole tool result, which makes it the card's `rawOutput`, a
    /// `native_messages` row, AND part of the NEXT request body — where it can
    /// itself trigger the context overflow the refusal exists to avoid. The
    /// bound is on the INTERPOLATION, and it is deliberately SEPARATE from the
    /// one on the field.
    ///
    /// Review FIX 4 added a second bound, at the parse site (`cap_defect_raw`,
    /// `provider_types`), because the field turned out not to be disk-only — it
    /// rides `content_json` onto the daemon socket. Both bounds are the same
    /// constant, and BOTH stay: `unknown_param_error` takes any
    /// `ArgumentDefect`, including one a caller constructed with an uncapped
    /// `raw`, so the sentence cannot assume the field arrived bounded. That is
    /// why this test builds its `ToolCall` by hand rather than through
    /// `parse_arguments` — it pins the interpolation bound against an
    /// over-cap input, which is exactly the input the field bound cannot be
    /// relied on to have removed.
    #[test]
    fn a_huge_raw_is_bounded_in_the_sentence_and_the_note_names_the_true_length() {
        // 8 MB of body, the shape the finding names. Multi-byte characters are
        // in the payload so a byte-indexed cut would panic or split a char.
        let body = "α".repeat(1_000_000); // 3 MB of UTF-8 in 1M chars
        let raw = format!(r#"{{"path": "/tmp/x", "content": "{body}"#);
        let total = raw.len();
        let rejection = unknown_param_error(&tool_specs(), &defective_call("write", &raw))
            .expect("a defective call is always rejected");

        assert!(
            rejection.len() < 4096,
            "the refusal is bounded ({} bytes) — it is a tool result and it rides \
             the next request body, so an unbounded one is a self-inflicted context \
             overflow",
            rejection.len()
        );
        assert!(
            rejection.contains(&format!("(truncated, {total} bytes total)")),
            "the note names the TRUE length of the raw text, so the model knows \
             how much it lost and the human reading the card can tell a cut from \
             a short payload: {rejection}"
        );
        assert!(
            rejection.starts_with("invalid arguments for `write`: "),
            "the head of the sentence is unchanged: {rejection}"
        );
        // The prefix is the HEAD of the raw text (the part that shows which keys
        // arrived), and it is cut on a character boundary.
        let shown = rejection
            .split("Received arguments:\n")
            .nth(1)
            .expect("the raw section is still there")
            .strip_suffix(&format!("… (truncated, {total} bytes total)"))
            .unwrap_or_else(|| panic!("the note is the sentence's tail: {rejection}"));
        assert!(
            shown.len() <= MAX_DEFECT_RAW_BYTES,
            "the quoted prefix is at most the cap (got {})",
            shown.len()
        );
        assert!(
            raw.starts_with(shown) && shown.len() < raw.len(),
            "the prefix is a genuine PREFIX of the raw text, cut short"
        );
        // The real property: the cut did not split a character. `shown` is a
        // `&str` slice of the raw `String` and the slicing itself would PANIC on
        // a non-boundary index, so the assertion that matters is that the lines
        // above ran at all; this states it as a fact about the prefix.
        assert!(
            shown.chars().count() * 3 >= shown.len(),
            "the prefix is whole characters: {} bytes / {} chars",
            shown.len(),
            shown.chars().count()
        );
    }

    /// (issue #193, review FIX 3) The bound does NOT touch a payload that fits,
    /// and a raw whose byte length is exactly the cap is not marked truncated.
    /// The guard against an off-by-one that cuts ordinary refusals — the ordinary
    /// case is what the 566 database rows were, and they must stay byte-exact.
    #[test]
    fn a_raw_within_the_cap_is_quoted_verbatim_with_no_note() {
        let raw = r#"{"path": "/tmp/x", "content": "truncated he"#;
        let rejection = unknown_param_error(&tool_specs(), &defective_call("read", raw))
            .expect("a defective call is always rejected");
        assert!(
            rejection.ends_with(raw),
            "a short raw is quoted to the END of the sentence, verbatim: {rejection}"
        );
        assert!(
            !rejection.contains("truncated,"),
            "no truncation note on a payload that never needed one: {rejection}"
        );

        // Exactly at the cap: still verbatim, still no note.
        let exact = "b".repeat(MAX_DEFECT_RAW_BYTES);
        let at_cap =
            unknown_param_error(&tool_specs(), &defective_call("read", &exact)).expect("rejected");
        assert!(
            at_cap.ends_with(&exact) && !at_cap.contains("bytes total"),
            "a raw of exactly the cap is not truncated (len {})",
            exact.len()
        );

        // One byte over: now it is, and the byte BEFORE the note is the marker.
        let over = "b".repeat(MAX_DEFECT_RAW_BYTES + 1);
        let past =
            unknown_param_error(&tool_specs(), &defective_call("read", &over)).expect("rejected");
        assert!(
            past.ends_with(&format!("… (truncated, {} bytes total)", over.len())),
            "one byte past the cap truncates: {past}"
        );
        assert!(
            !past.ends_with(&over),
            "and the tail byte is what was dropped"
        );
    }

    /// (review FIX 4) The two bounds on `defect.raw` COMPOSE instead of
    /// fighting.
    ///
    /// The field is now capped at the parse site (`cap_defect_raw`,
    /// `provider_types`) and quoted through this file's `quoted_defect_raw`, at
    /// the SAME constant. That is only safe because the parse-site cap counts
    /// the note inside itself. Were it `cap + note`, this cut would slice the
    /// field's own note in half and append a fresh one naming the **capped**
    /// length — an 8 MB payload reported as "2081 bytes total", silently
    /// undoing the "the note names the true length" property the previous round
    /// added, and doing it in a way that reads as a passing truncation.
    ///
    /// So: a value that came from `cap_defect_raw` must pass through
    /// `quoted_defect_raw` byte-identical.
    #[test]
    fn a_parse_site_capped_raw_passes_through_the_sentence_unchanged() {
        let huge = format!(
            r#"{{"path": "/tmp/x", "content": "{}"#,
            "α".repeat(3_000_000)
        );
        let total = huge.len();
        let capped = crate::provider_types::cap_defect_raw(&huge);

        assert!(
            capped.len() <= MAX_DEFECT_RAW_BYTES,
            "the stored field fits the constant ({capped} bytes stored)",
            capped = capped.len()
        );
        assert_eq!(
            quoted_defect_raw(&capped),
            capped,
            "the sentence must not re-cut a value the parse site already \
             bounded — a re-cut would replace the true length with the cap"
        );
        assert!(
            capped.contains(&format!("(truncated, {total} bytes total)")),
            "and the note that survives into the sentence names the {total}-byte \
             payload, not the cap it was cut to"
        );
    }

    /// (issue #193) The head arm runs BEFORE the spec lookup, so it fires for a
    /// name with NO spec at all and for a tool whose spec has no `properties` —
    /// the two shapes rules 1 and 2 excuse. A malformed payload on a bare spec
    /// (`list_agents`, a bare `{"type":"object"}`) would otherwise walk past
    /// both rules untouched.
    #[test]
    fn the_defect_arm_fires_without_a_spec_lookup() {
        // No spec named `read` in the list at all.
        let without_spec = unknown_param_error(&[], &defective_call("read", "{oops"));
        assert!(
            without_spec
                .as_deref()
                .is_some_and(|t| t.starts_with("invalid arguments for `read`")),
            "a defective call is rejected even where no spec exists to check: \
             {without_spec:?}"
        );
        // A bare spec (rule 2's exemption: no `properties` → no check).
        let bare = unknown_param_error(&tool_specs(), &defective_call("list_agents", "{oops"))
            .expect("the bare spec's exemption does not excuse a malformed payload");
        assert!(
            bare.starts_with("invalid arguments for `list_agents`"),
            "{bare}"
        );
        // The alias name is reported VERBATIM (no `effective_tool_name` — the
        // arm deliberately does no lookup).
        let aliased =
            unknown_param_error(&tool_specs(), &defective_call("dispatch_subagent", "{o"))
                .expect("a defective `dispatch_subagent` call is rejected too");
        assert!(
            aliased.starts_with("invalid arguments for `dispatch_subagent`:"),
            "the name rides verbatim, unresolved: {aliased}"
        );
    }

    /// (issue #193) A well-formed call carries NO defect and the head arm is
    /// simply not taken — rules 1–4 behave exactly as before. The guard against
    /// an arm that fires on `None`.
    #[test]
    fn a_call_without_a_defect_takes_the_schema_rules() {
        assert_eq!(
            unknown_param_error(&tool_specs(), &call("read", json!({ "path": "/x" }))),
            None,
            "a well-formed, fully advertised call is still clean"
        );
    }

    fn exec_param_keys() -> [(&'static str, &'static [&'static str]); 13] {
        [
            ("bash", &["command", "timeout_ms"]),
            ("codemode", &["code"]),
            ("read", &["path", "offset", "limit"]),
            ("write", &["path", "content"]),
            ("edit", &["path", "old_text", "new_text", "replace_all"]),
            ("find", &["pattern", "path", "max_results"]),
            ("grep", &["pattern", "path", "glob", "max_results", "-i"]),
            ("ls", &["path", "long"]),
            ("list_skills", &[]),
            ("read_skill", &["name", "path"]),
            (
                "web_search",
                &[
                    "query",
                    "queries",
                    "num_results",
                    "numResults",
                    "provider",
                    "recency_filter",
                    "recencyFilter",
                    "domain_filter",
                    "domainFilter",
                    "proxy",
                ],
            ),
            ("fetch_content", &["url", "mode", "max_chars", "maxChars"]),
            (
                "get_search_content",
                &[
                    "response_id",
                    "responseId",
                    "offset",
                    "limit",
                    "find_text",
                    "findText",
                ],
            ),
            // (ADR 0102 / issue #183 F3) The table ends at the 13 engine-owned
            // names. The 7 board / artifact verbs were here until F3 moved their
            // SPECS to the desktop, where they ride `StartEnv::host_tools`; a host
            // spec's parameter keys are now the desktop's business and this crate
            // cannot see them from here. The censuses below therefore compare
            // specs ↔ the REGISTRY, not specs ↔ `execute_tool`'s `match` — the
            // `match` is gone and `BUILTIN_TOOLS` is the list that replaced it.
        ]
    }

    /// The loop-internal tools `exec_param_keys()` deliberately omits (their
    /// handlers are not the `execute_tool` executors the census compares
    /// against). The census-of-censuses
    /// (`every_loop_internal_tool_is_covered_by_a_param_key_census`) closes the
    /// union of the two tables, so a sixth loop-internal tool cannot escape
    /// both.
    const LOOP_INTERNAL_TOOLS: &[&str] = &[
        "ask",
        "sudo_exec",
        "manage_todo_list",
        "subagent",
        "list_agents",
        "mcp",
    ];

    // (issue #180 F1, retired by F3) The seven Task specs used to be advertised
    // from here, and `no_task_tool_description_names_read_or_subagent` kept their
    // descriptions free of the substrings `read` / `subagent` so the desktop's
    // `worker_e2e.rs` substring assertion stayed honest. F3 moves those seven SPECS
    // desktop-side, so there is nothing left here to census — the test goes with
    // them rather than being re-pointed at an empty list, which would be a pin that
    // passes on nothing. (A `//` block and not a doc comment: no item follows it.)
    //
    // What SURVIVES, and why the Windows-leg guard is not weakened: the ban was
    // about the seven specs specifically because the pre-existing `read` /
    // `read_skill` specs are legitimately in the full section (the desktop's e2e
    // renders that assertion with ONLY `bash` enabled). The two descriptions that
    // render alone in that fixture are pinned by
    // `the_bash_description_never_names_another_advertised_tool` and
    // `the_codemode_description_never_names_another_advertised_tool`, both of which
    // are untouched. The obligation for the 7 moved specs transfers to the desktop,
    // which now owns their text.

    /// `tool_specs()` is **19**: the 12 native/web built-ins + the 7 loop-internal
    /// arms. It was 26 until F3, which moved the 7 board/artifact verbs to the
    /// desktop as `StartEnv::host_tools`.
    ///
    /// The count is pinned because the two censuses below are SUBSET-shaped
    /// (`every spec is in the table` / `every table row has a spec`) and both stay
    /// green if a spec is DELETED — a deleted spec silently un-advertises a tool.
    /// The `odd` fixture in this module's own tests is NOT in `tool_specs()` and
    /// must not be counted.
    ///
    /// # The split the message names
    ///
    /// 19 is the ENGINE's table and it is no longer the model's surface. The model
    /// is still shown 26 names: 19 here + 7 host-owned board/artifact verbs that
    /// arrive per session as data. A count of this table alone therefore says
    /// nothing about whether the model's surface moved — that claim is the composed
    /// census, `the_composed_advertised_set_is_exactly_the_twenty_six_names` — and
    /// this pin's job is narrower: catch a name leaving the ENGINE's table without
    /// anyone meaning it to.
    #[test]
    fn tool_specs_advertises_the_nineteen_engine_owned_tools() {
        assert_eq!(
            tool_specs().len(),
            19,
            "`tool_specs()` is the ENGINE's table: 12 native/web built-ins + the 7 \
             loop-internal arms = 19. The model is still advertised 26 names — the \
             other 7 are the host-owned board/artifact verbs, which F3 moved to the \
             desktop and which arrive as `StartEnv::host_tools`, NOT from this \
             function. If this count moved by accident, an engine tool was dropped \
             or a test fixture leaked into `tool_specs()`; the 26-name invariant \
             lives in `the_composed_advertised_set_is_exactly_the_twenty_six_names`."
        );
    }

    #[test]
    fn every_tool_spec_is_in_the_param_key_table() {
        let param_keys = exec_param_keys();
        // (ADR 0102 / issue #183 F3) The registry is the third side of this
        // comparison now. F1 replaced `execute_tool`'s `match` with
        // `BUILTIN_TOOLS`, so "the executor's param keys" means "the param keys of
        // a name the REGISTRY carries" — and after F3 the registry's engine half is
        // exactly the non-loop-internal half of `tool_specs()`. Asserting that
        // equality is what stops the table from quietly keeping a row for a name no
        // executor exists for any more (which is precisely what deleting the 7 board
        // verbs would leave behind if the rows were left in place).
        let registry = crate::tools::exec::builtins();
        for spec in tool_specs() {
            if LOOP_INTERNAL_TOOLS.contains(&spec.name.as_str()) {
                continue;
            }
            assert!(
                param_keys.iter().any(|(name, _)| *name == spec.name),
                "tool `{}` from `tool_specs()` is missing from `exec_param_keys()`",
                spec.name
            );
            // `codemode` is the one name `exec_param_keys()` carries that is NOT a
            // registry entry — its handler is a loop arm — so the registry half of
            // this census skips the loop-internal set, not just the six names
            // `LOOP_INTERNAL_TOOLS` lists.
            if LOOP_INTERNAL_SET.contains(&spec.name.as_str()) {
                continue;
            }
            assert!(
                crate::tools::exec::lookup(&registry, &spec.name).is_some(),
                "tool `{}` is advertised and NOT loop-internal, so it must be a \
                 registry entry — `builtins()` (`tools/exec/registry.rs`) is the only \
                 thing that can answer it now that `execute_tool` is a thin wrapper",
                spec.name
            );
        }
        // And the reverse: no row without a name the registry can answer. The
        // loop-internal names are exempt for the reason their own census gives —
        // `codemode` HAS a row here (its spec advertises `code`) and is not an
        // entry, because its executor is `&mut AgentLoop`.
        for (name, _) in param_keys {
            if LOOP_INTERNAL_SET.contains(&name) {
                continue;
            }
            assert!(
                crate::tools::exec::lookup(&registry, name).is_some(),
                "`exec_param_keys()` still carries a row for `{name}` and no registry \
                 entry answers it — a stranded row makes this census prove less than \
                 it appears to",
            );
        }
    }

    #[test]
    fn tool_specs_advertise_exactly_the_executor_param_keys() {
        let specs = tool_specs();
        for (name, keys) in exec_param_keys() {
            let spec = specs
                .iter()
                .find(|s| s.name == name)
                .unwrap_or_else(|| panic!("no `tool_specs` entry for `{name}`"));
            let advertised: BTreeSet<String> = spec
                .parameters
                .get("properties")
                .and_then(Value::as_object)
                .map(|o| o.keys().cloned().collect())
                .unwrap_or_default();
            let expected: BTreeSet<String> = keys.iter().map(|s| s.to_string()).collect();
            assert_eq!(
                advertised, expected,
                "tool `{name}`: advertised {advertised:?} != executor keys {expected:?}"
            );
        }
    }

    /// The sibling of `exec_param_keys()` for the five loop-internal tools it
    /// omits. As a WARNING the gap was cosmetic; as a REJECTION (issue #93) an
    /// unadvertised-but-legal key breaks that tool's EVERY call, and by-hand
    /// agreement between a spec and a handler is not a guard.
    ///
    /// Where each set was read from (at the commit this table was written):
    /// see the per-tool comments. `list_agents` is deliberately absent — it is
    /// a bare `{"type":"object"}` with NO `properties`, so rule 2 exempts it
    /// from any check and there is nothing to census (its exemption is pinned
    /// by `a_spec_with_no_properties_is_never_checked`; do not add it here).
    fn suite_param_keys() -> [(&'static str, &'static [&'static str]); 5] {
        [
            // `questions` — harness/ask.rs (normalize_ask_params reads ONLY
            // this at top level).
            ("ask", &["questions"]),
            // interactive/mod.rs: `command`, `reason`, `timeoutMs`. NOT
            // `confirmed` / `password` — those ride the interactive RESPONSE
            // value, never the tool args.
            ("sudo_exec", &["command", "reason", "timeoutMs"]),
            ("manage_todo_list", &["operation", "todoList"]),
            // interactive::dispatch_params + dispatch::dispatch_subagent
            // (`agentName`).
            (
                "subagent",
                &[
                    "task",
                    "agentName",
                    "model",
                    "thinking",
                    "systemPrompt",
                    "tools",
                ],
            ),
            // mcp/tool.rs.
            (
                "mcp",
                &[
                    "tool", "args", "search", "describe", "connect", "server", "action",
                ],
            ),
        ]
    }

    /// (issue #93) The five loop-internal tools' specs advertise EXACTLY the
    /// keys their handlers read — the same exact-set-equality shape as
    /// `tool_specs_advertise_exactly_the_executor_param_keys`, so both a
    /// dropped key and an unadvertised extra redden it.
    #[test]
    fn the_suite_tool_specs_advertise_every_key_their_handlers_read() {
        let specs = tool_specs();
        for (name, keys) in suite_param_keys() {
            let spec = specs
                .iter()
                .find(|s| s.name == name)
                .unwrap_or_else(|| panic!("no `tool_specs` entry for `{name}`"));
            let advertised: BTreeSet<String> = spec
                .parameters
                .get("properties")
                .and_then(Value::as_object)
                .map(|o| o.keys().cloned().collect())
                .unwrap_or_default();
            let expected: BTreeSet<String> = keys.iter().map(|s| s.to_string()).collect();
            assert_eq!(
                advertised, expected,
                "tool `{name}`: advertised {advertised:?} != handler keys {expected:?}"
            );
        }
    }

    /// The census-of-censuses: every tool `tool_specs()` advertises is covered
    /// by exactly one of the two param-key tables, so a sixth loop-internal
    /// tool cannot quietly escape both.
    #[test]
    fn every_loop_internal_tool_is_covered_by_a_param_key_census() {
        // LOOP_INTERNAL_TOOLS (from `every_tool_spec_is_in_the_param_key_table`)
        // minus the bare `{"type":"object"}` specs — `list_agents` /
        // `list_skills` have NO `properties`, so rule 2 exempts them and there
        // is nothing to census. Their exemption is pinned by
        // `a_spec_with_no_properties_is_never_checked`; do not add them here.
        const BARE_SPECS: &[&str] = &["list_agents", "list_skills"];
        for name in LOOP_INTERNAL_TOOLS {
            if BARE_SPECS.contains(name) {
                continue;
            }
            assert!(
                suite_param_keys().iter().any(|(tool, _)| tool == name),
                "loop-internal tool `{name}` is in neither `exec_param_keys()` \
                 nor `suite_param_keys()` — a rejection would then guard a shape \
                 no census checks"
            );
        }
        // And the union covers the whole advertised set: every spec is either
        // in one of the two tables or is an exempt bare spec.
        for spec in tool_specs() {
            let covered = exec_param_keys().iter().any(|(name, _)| *name == spec.name)
                || suite_param_keys()
                    .iter()
                    .any(|(name, _)| *name == spec.name)
                || BARE_SPECS.contains(&spec.name.as_str());
            assert!(
                covered,
                "tool `{}` from `tool_specs()` is covered by neither param-key \
                 census and is not a bare spec",
                spec.name
            );
        }
    }

    // ---------------------------------------------------------------------
    // (issue #93) `unknown_param_error` — an unadvertised top-level key
    // REJECTS the call (the text names the key and the closest advertised one).
    // ---------------------------------------------------------------------

    /// The exact wire text the model reads on its next turn, pinned
    /// byte-for-byte: the `(s)`, the backticks, the em dash and the closing
    /// `fix the key and retry.` are all part of the contract — a drift in any
    /// of them is a regression, because the model learns the habit from this
    /// sentence. Both names are pinned on purpose: the UNKNOWN key (`` `agent` ``)
    /// and the SUGGESTED one (`` `agentName` ``) — the suggestion is the half the
    /// model needs to fix the call, so a `suggest()` that stopped firing would
    /// redden this test rather than quietly degrade it.
    ///
    /// (issue #93) The sentence changed shape when the verdict did: the `⚠ `
    /// prefix marked a warning riding inside a SUCCESS, and the `— ignored.`
    /// suffix became a lie once the call was rejected instead of tolerated. T01
    /// shipped the new wording and handed this pin to T02, which re-pinned it
    /// byte-for-byte — the checker's own test is the single home of the literal
    /// (`param_rejection.rs` asserts `starts_with`/`contains` only, on purpose).
    #[test]
    fn an_unknown_param_is_reported_with_a_suggestion() {
        let rejection = unknown_param_error(
            &tool_specs(),
            &call("subagent", json!({ "task": "t", "agent": "reviewer" })),
        );
        assert_eq!(
            rejection.as_deref(),
            Some(
                "unknown param(s) for `subagent`: `agent` (did you mean `agentName`?) — the call was rejected, fix the key and retry."
            ),
            "the whole sentence is the wire text the model reads"
        );
    }

    /// A key with no substring relation to any advertised property is still
    /// REPORTED, just without a suggestion — the report is the half that
    /// matters. `agent_name` is the realistic second misspelling and pins the
    /// separator-blind decision in `suggest`: the `_` survives `to_lowercase`,
    /// so neither `agent_name` nor `agentName` contains the other. `zzzz` is
    /// the control that proves the `agent_name` half is not passing by accident.
    #[test]
    fn an_unknown_param_without_a_close_match_is_still_reported() {
        let agent_name_rejection = unknown_param_error(
            &tool_specs(),
            &call("subagent", json!({ "task": "t", "agent_name": "reviewer" })),
        )
        .expect("`agent_name` is not an advertised property, so it is reported");
        assert!(
            agent_name_rejection.contains("`subagent`"),
            "{agent_name_rejection}"
        );
        assert!(
            agent_name_rejection.contains("`agent_name`"),
            "{agent_name_rejection}"
        );
        assert!(
            !agent_name_rejection.contains("did you mean"),
            "`agent_name` must get NO suggestion (suggest is deliberately \
             separator-blind): {agent_name_rejection}"
        );

        let zzzz_rejection = unknown_param_error(
            &tool_specs(),
            &call("subagent", json!({ "task": "t", "zzzz": 1 })),
        )
        .expect("`zzzz` is not an advertised property, so it is reported");
        assert!(zzzz_rejection.contains("`zzzz`"), "{zzzz_rejection}");
        assert!(
            !zzzz_rejection.contains("did you mean"),
            "a key with no substring relation at all gets no suggestion: {zzzz_rejection}"
        );
    }

    /// A spec whose `parameters.properties` is absent or not an object is
    /// NEVER checked. Load-bearing: `list_agents` / `list_skills` are a bare
    /// `{"type":"object"}`, so treating "no properties" as "nothing allowed"
    /// would flag EVERY key on EVERY call and turn the rejection into noise.
    #[test]
    fn a_spec_with_no_properties_is_never_checked() {
        for bare in ["list_agents", "list_skills"] {
            assert_eq!(
                unknown_param_error(&tool_specs(), &call(bare, json!({ "anything": 1 }))),
                None,
                "`{bare}` is a bare `{{\"type\":\"object\"}}` — no properties, no check"
            );
        }
        // The "properties exists but is not an object" branch, which no real
        // spec exercises today.
        let odd = vec![ToolSpec {
            name: "odd".into(),
            description: String::new(),
            parameters: json!({ "type": "object", "properties": "not-an-object" }),
        }];
        assert_eq!(
            unknown_param_error(&odd, &call("odd", json!({ "anything": 1 }))),
            None,
            "a non-object `properties` must disable the check, not enable it"
        );
    }

    /// An unknown TOOL is not checked — `dispatch_tool`'s `unknown tool:` arm
    /// (`loop/tools.rs`) already returns a hard `is_error: true` result, and a
    /// second message from the checker would double-report it.
    #[test]
    fn an_unknown_tool_name_is_never_checked() {
        assert_eq!(
            unknown_param_error(
                &tool_specs(),
                &call("no_such_tool", json!({ "whatever": 1 }))
            ),
            None
        );
    }

    /// A call that passes only advertised keys is silent (the false-positive
    /// guard), and the `dispatch_subagent` ALIAS is checked against the
    /// `subagent` spec — the `effective_tool_name` lookup is what makes this
    /// non-vacuous, and the message names the canonical tool.
    #[test]
    fn a_well_formed_call_produces_no_rejection() {
        assert_eq!(
            unknown_param_error(
                &tool_specs(),
                &call(
                    "subagent",
                    json!({
                        "task": "t",
                        "agentName": "scout",
                        "thinking": "high",
                        "model": "m",
                        "systemPrompt": "s",
                        "tools": ["read"]
                    })
                )
            ),
            None,
            "every key here is advertised, so nothing may be reported"
        );
        let alias_rejection = unknown_param_error(
            &tool_specs(),
            &call("dispatch_subagent", json!({ "task": "t", "agent": "x" })),
        )
        .expect("`dispatch_subagent` is an ALIAS of `subagent`, not an unknown tool");
        assert!(alias_rejection.contains("`subagent`"), "{alias_rejection}");
        assert!(alias_rejection.contains("`agent`"), "{alias_rejection}");
        assert!(alias_rejection.contains("`agentName`"), "{alias_rejection}");
    }

    /// The `subagent` spec advertises exactly the set of keys the executor
    /// reads — pinned by EXACT set equality, so both a dropped `thinking` and
    /// an unadvertised sixth key redden this test.
    ///
    /// Where each key is consumed: `task` / `systemPrompt` / `model` /
    /// `thinking` / `tools` in `interactive::dispatch_params`; `agentName` in
    /// `dispatch::dispatch_subagent`. A future key added to either reader must
    /// be advertised here — this is the test that goes RED when it is not.
    #[test]
    fn the_subagent_spec_advertises_every_param_the_executor_reads() {
        let spec = tool_specs()
            .into_iter()
            .find(|s| s.name == "subagent")
            .expect("subagent");
        let advertised: BTreeSet<String> = spec.parameters["properties"]
            .as_object()
            .expect("properties")
            .keys()
            .cloned()
            .collect();
        assert_eq!(
            advertised,
            [
                "agentName",
                "model",
                "systemPrompt",
                "task",
                "thinking",
                "tools"
            ]
            .into_iter()
            .map(String::from)
            .collect::<BTreeSet<String>>()
        );
    }

    /// (issue #82, interim) The three web tools' handlers accept camelCase
    /// aliases and `proxy` that the specs must advertise — the checker added
    /// for #78 is generic, so an unadvertised-but-legal key would be rejected
    /// on every web call — the misspelled call would fail instead of riding
    /// along. `exec_param_keys()` is the census this test shares with
    /// `tool_specs_advertise_exactly_the_executor_param_keys`; it must list
    /// EVERY key the handler reads (`.get("…")`, including the
    /// `.or_else(|| params.get("…"))` alias arms) in `agent/web/tools.rs`.
    #[test]
    fn the_web_tool_specs_advertise_every_key_the_handlers_read() {
        let read = |name: &str| -> BTreeSet<String> {
            tool_specs()
                .into_iter()
                .find(|s| s.name == name)
                .unwrap_or_else(|| panic!("no spec for `{name}`"))
                .parameters["properties"]
                .as_object()
                .unwrap_or_else(|| panic!("`{name}` must advertise properties"))
                .keys()
                .cloned()
                .collect()
        };
        assert_eq!(
            read("web_search"),
            [
                "query",
                "queries",
                "num_results",
                "numResults",
                "provider",
                "recency_filter",
                "recencyFilter",
                "domain_filter",
                "domainFilter",
                "proxy"
            ]
            .into_iter()
            .map(String::from)
            .collect::<BTreeSet<String>>(),
            "exec_web_search reads all of these (web/tools.rs)"
        );
        assert_eq!(
            read("fetch_content"),
            ["url", "mode", "max_chars", "maxChars"]
                .into_iter()
                .map(String::from)
                .collect::<BTreeSet<String>>(),
            "exec_fetch_content reads all of these (web/tools.rs)"
        );
        assert_eq!(
            read("get_search_content"),
            [
                "response_id",
                "responseId",
                "offset",
                "limit",
                "find_text",
                "findText"
            ]
            .into_iter()
            .map(String::from)
            .collect::<BTreeSet<String>>(),
            "exec_get_search_content reads all of these (web/tools.rs) — the \
             camelCase alias stays ADVERTISED because the handler honours it, even \
             though nothing model-facing tells the model to SEND it any more \
             (see `the_model_facing_web_prose_names_the_key_the_advertised_schema_requires`)"
        );
    }

    /// The advertised `bash` description names the shell THIS platform's
    /// executor actually picks, and never names the other one.
    ///
    /// This is issue #79's lie-as-regression: the sentence the model is given
    /// must match the shell `exec_bash` branches to (`sh -c` on Unix,
    /// `cmd.exe /d /s /c` on Windows). It was `sh -c; NOT re-parsed` on Windows
    /// too, and that single false clause is what turned one quoting bug into six
    /// detours — the model trusted it, and so did the reader of the output.
    ///
    /// Reads the description out of `tool_specs()` rather than comparing the
    /// const to itself: the claim worth pinning is that the ADVERTISED spec is
    /// honest. The Unix arm's exact-equality assertion is also the guard that
    /// moving the literal into a const did not disturb one byte of the sentence
    /// every Linux and macOS session prompt carries.
    ///
    /// The Windows arm's last three assertions pin a SECOND claim, and the
    /// reason they sit here rather than in a test of their own is that this is
    /// the test whose subject is "is the sentence the model is given true of,
    /// and useful on, the platform it runs on" — the foreground-preference
    /// sentence is the same kind of object as the `cmd.exe /d /s /c` clause
    /// above it, not a new subject needing a test of its own.
    ///
    /// Why guidance in the description rather than a runtime note: see the
    /// `BASH_DESCRIPTION` doc.
    #[test]
    fn the_bash_description_names_the_shell_this_platform_actually_runs() {
        let d = bash_description();
        #[cfg(unix)]
        {
            assert_eq!(
                d,
                "Run a shell command (sh -c; NOT re-parsed), capturing interleaved stdout+stderr.",
                "the Unix description is byte-frozen (it is printed into every \
                 Unix session prompt and persisted as seq 0 of every session)"
            );
            assert!(
                !d.contains("cmd.exe"),
                "a Unix run never touches `cmd.exe`, so the description must not name it"
            );
        }
        #[cfg(not(unix))]
        {
            assert!(
                d.contains("cmd.exe") && d.contains("/d /s /c"),
                "the Windows description must name the shell the executor picks — \
                 `exec_bash` runs `cmd.exe /d /s /c` here, got {d:?}"
            );
            assert!(
                !d.contains("sh -c"),
                "the Windows description must not promise `sh -c` (that was #79's \
                 lie: the model trusted a sentence about a shell it never got), got {d:?}"
            );
            assert!(
                d.contains("being used by another process"),
                "the Windows description must RECORD the `start /B` file-lock \
                 limitation as a SYMPTOM — the error text it can actually meet, and \
                 the conclusion to draw from it (not proof the command failed), \
                 got {d:?}"
            );
            assert!(
                !d.contains("issue #"),
                "this literal is printed into every Windows session's <tools> prompt \
                 and persisted as seq 0 of every session, so it must carry NO \
                 project-tracker identifier — a number the model cannot follow and \
                 the user has no way to open is noise in shipped model text, and it \
                 goes stale the moment the tracker moves, got {d:?}"
            );
            // The FOREGROUND preference, pinned as the CLAIMS it makes rather than
            // as the sentence's bytes, so the wording can still be improved without
            // reddening this. A session under output-pipe pressure faces a 15%
            // pipe-death rate on a plain foreground call and can "fix" it by
            // backgrounding — which costs 63% under `start /b`, 9/10 under
            // `Start-Process` and 26/26 = 100% under `start /min`, and burns the
            // whole tool timeout doing it. Measured 2026-11-06 over 8,685 calls —
            // see the doc comment on the `#[cfg(not(unix))]` literal for the
            // provenance, and the test's own doc for why the runtime note cannot
            // carry this instead.
            //
            // The three asserts below are the sentence's three claims: the preferred
            // shape and its direction, the held-pipe consequence, and the window
            // cost.
            //
            // The first needle is the SHAPE *AND* its DIRECTION: a bare
            // `contains("foreground")` would also pass on a sentence that said the
            // opposite ("Avoid a foreground call; 2>&1 is irrelevant"), which is the
            // one failure this pin exists to catch. "Prefer a foreground" is still
            // not the sentence's bytes — the clause after it can still be rewritten —
            // but it cannot be inverted while passing.
            assert!(
                d.contains("Prefer a foreground") && d.contains("2>&1"),
                "the Windows description must steer the model to the shape that \
                 AVOIDS the pipe deadline in the measured majority of background \
                 runs — a FOREGROUND call whose output is redirected to a file — and \
                 must give the concrete spelling (`> build.log 2>&1`), because a \
                 model under output-pipe pressure otherwise flees to a background \
                 shape whose hit rate is 26/26 = 100% under `start /min`, 9/10 under \
                 `Start-Process` and 63% under `start /b`, against a plain call's 15% \
                 — so backgrounding greatly reduces the odds of a clean return, it \
                 does not guarantee one, and where it does bite it burns the whole \
                 tool timeout on the pipe instead of on the build. `2>&1` is the \
                 redirect, not a bare word, so the shape is copyable rather than \
                 merely mentioned. got {d:?}"
            );
            assert!(
                d.contains("output pipe"),
                "the Windows description must NAME the consequence of backgrounding — \
                 a detached descendant holds the OUTPUT PIPE open — or the model has no \
                 reason to prefer the foreground shape: the held pipe is what turns a \
                 command that already exited 0 into a full-timeout run, and on Windows \
                 nothing is killed to end the capture (the `#[cfg(not(unix))]` \
                 `PIPE_HELD_SUCCESS` claims no kill, because there is no negative-pid \
                 SIGKILL here). got {d:?}"
            );
            assert!(
                d.contains("console window"),
                "the Windows description must name the window cost of a backgrounded \
                 child — one VISIBLE CONSOLE WINDOW per child — and must state it \
                 flatly rather than as a possibility: `CREATE_NO_WINDOW`'s reach into \
                 an allocating descendant was measured on real hardware and REFUTED, \
                 `start \"\" cmd /c` under the flag giving 3/3 visible windows, so a \
                 bare `start` is charged the window while `/b` is charged the pipe and \
                 `/min` a minimized one. A \"may\" here would let the model treat the \
                 window as a maybe and background anyway. got {d:?}"
            );
        }
    }

    /// The `bash` description may not contain the substring `read` or the
    /// substring `subagent` — on ANY platform.
    ///
    /// Why a whole substring ban and not a word-boundary one: the `<tools>`
    /// section of the system prompt is rendered from the advertised specs
    /// (`harness/prompt.rs`'s `- {name}: {description}`), and
    /// `src-tauri/tests/worker_e2e.rs::full_turn_real_worker_canned_provider`
    /// asserts `!tools_section.contains("read") &&
    /// !tools_section.contains("subagent")` with only `bash` enabled — the
    /// assertion is a plain `contains`, so a `bash` description that merely
    /// contains the letters `read` (in `already`, `reads`, `thread`) reddens a
    /// Worker e2e. That test is not `cfg`-gated, so on a `windows`-only wording
    /// change the failure would appear ONLY on the Windows CI leg — the worst
    /// possible place to discover it. This test moves the constraint to a
    /// Linux-visible one.
    #[test]
    fn the_bash_description_never_names_another_advertised_tool() {
        let d = bash_description();
        assert!(
            !d.contains("read"),
            "`worker_e2e.rs`'s `full_turn_real_worker_canned_provider` asserts the \
             rendered <tools> section does not contain `read`; the section is built \
             from this description, so the substring is banned outright (this is why \
             the Windows wording says `takes`, not `reads`). got {d:?}"
        );
        assert!(
            !d.contains("subagent"),
            "same guard as above for `subagent`: the e2e asserts the <tools> section \
             with only `bash` enabled contains neither tool name, and a description \
             that trips it reddens the Worker e2e. got {d:?}"
        );
    }

    /// Both descriptions POINT AT EACH OTHER for MCP batching, and say so in the
    /// direction a model actually reads them.
    ///
    /// Why this is worth a pin rather than prose: codemode's real strength for MCP
    /// is invisible from either description alone. A nested call costs no turn of
    /// its own, so one script can search a server, inspect a schema and call
    /// several tools in ONE step — where direct calls cost one tool row each and
    /// cannot branch on what an earlier call returned. Without the sentence in
    /// BOTH places, a model reading only `mcp` never learns it can batch, and a
    /// model reading only `codemode` does not know MCP is the case to reach for it.
    ///
    /// Each half also carries the ONE exception, because a model that discovers
    /// `mcp` action `auth` is refused only by trying it mid-script has already lost
    /// the turn: `interactive_args` (`loop/codemode.rs`) refuses it, so both
    /// descriptions say to authorize outside the script.
    #[test]
    fn the_mcp_and_codemode_descriptions_point_at_each_other_for_batching() {
        let specs = tool_specs();
        let codemode = specs
            .iter()
            .find(|s| s.name == "codemode")
            .expect("`codemode` is advertised")
            .description
            .clone();
        let mcp = specs
            .iter()
            .find(|s| s.name == "mcp")
            .expect("`mcp` is advertised")
            .description
            .clone();

        // codemode says MCP is the case to reach for it, and gives the call shape.
        assert!(
            codemode.contains("MCP servers") && codemode.contains("tools.mcp("),
            "`codemode` should say MCP work is what to prefer it FOR and name the call \
             shape `tools.mcp(...)`. got {codemode:?}"
        );
        // mcp points back at codemode by NAME — a model reading only `mcp` has no
        // other way to learn batching exists.
        assert!(
            mcp.contains("codemode"),
            "`mcp` should point at the `codemode` tool for batching. got {mcp:?}"
        );
        // BOTH name the one thing a script cannot do, so neither sends a model to
        // discover the refusal by hitting it.
        for (name, text) in [("codemode", &codemode), ("mcp", &mcp)] {
            assert!(
                text.contains("auth") && text.to_lowercase().contains("script"),
                "`{name}` should state that the `auth` action is not callable from a \
                 script (interactive_args refuses it), so the model authorizes outside \
                 first. got {text:?}"
            );
        }
    }

    /// The `codemode` description carries the SAME ban as `bash`'s — `read`
    /// and `subagent` may not appear as substrings, on any platform — for the
    /// same reason, with one extra sharpness: `codemode`'s own prose is ABOUT
    /// calling other tools, so the ban is far easier to trip by accident than
    /// `bash`'s is (a sentence saying what the script may "read" is the natural
    /// phrasing this forbids). `worker_e2e.rs`'s enabled-only `<tools>` section
    /// renders every advertised description, so the trip is a Windows-CI-only
    /// failure without this pin.
    ///
    /// NOTE the ban this asserts is LOWERCASE-ONLY, and it is now STRICTER than
    /// what it guards: the desktop's `worker_e2e.rs` replaced its
    /// `!tools_section.contains("read")` substring test with an ENUMERATED NAMES
    /// comparison (issue #180 F1 called the substring form vacuous — any tool
    /// whose description merely said "read a board" would satisfy it while proving
    /// nothing). So `Reads` would pass the desktop's check today; this pin still
    /// refuses only the lowercase spelling, which is the conservative direction.
    /// The `codemode` description carries the SAME ban as `bash`'s — `read`
    /// and `subagent` may not appear as substrings, on any platform — for the
    /// same reason, with one extra sharpness: `codemode`'s own prose is ABOUT
    /// calling other tools, so the ban is far easier to trip by accident than
    /// `bash`'s is (a sentence saying what the script may "read" is the natural
    /// phrasing this forbids). `worker_e2e.rs`'s enabled-only `<tools>` section
    /// renders every advertised description, so the trip is a Windows-CI-only
    /// failure without this pin.
    #[test]
    fn the_codemode_description_never_names_another_advertised_tool() {
        let d = tool_specs()
            .into_iter()
            .find(|s| s.name == "codemode")
            .expect("`codemode` is advertised")
            .description;
        assert!(
            !d.contains("read"),
            "`worker_e2e.rs`'s `full_turn_real_worker_canned_provider` asserts the \
             rendered <tools> section does not contain `read`; the section is built \
             from this description, so the substring is banned outright. got {d:?}"
        );
        assert!(
            !d.contains("subagent"),
            "same guard as above for `subagent`: a description that trips it reddens \
             the Worker e2e on the Windows leg. got {d:?}"
        );
    }

    /// The parameter name the web tools' MODEL-VISIBLE prose uses for the cache
    /// handle must be a key the advertised schema REQUIRES — not merely one it
    /// tolerates.
    ///
    /// This is issue #82's residual lie-as-regression, the sibling of
    /// [`the_bash_description_names_the_shell_this_platform_actually_runs`]. The
    /// interim fix for #82 made the specs advertise what the handlers accept,
    /// which is right for the CHECKER but wrong for the SENTENCE: while
    /// `required` named `response_id`, `fetch_content`'s truncation note told the
    /// model to call `get_search_content with responseId …` and the
    /// `get_search_content` description said "by responseId". That call is
    /// schema-INVALID (`required` is not satisfied by an alias), and the #78
    /// checker is structurally blind to it — its rule 3 says `required` is
    /// irrelevant, because only `properties` defines legality, and BOTH
    /// spellings sit there. So the only feedback a strict model got was the
    /// provider's own rejection, for a call the tool itself provoked.
    ///
    /// The test is the anti-drift pin between the two files: the prose is built
    /// from `web::tools::RESPONSE_ID_PARAM`, the schema is a literal here, and
    /// the assertions use literals of their own so the test cannot be satisfied
    /// by editing the const alone. Narrowing the handler to the snake_case
    /// dialect is still open on issue #82 — the LAST assertion pins that the
    /// alias is still ADVERTISED, so if that option is ever taken the census
    /// tests (this file's two web tests plus `exec_param_keys()`) are the place
    /// that changes, not this sentence.
    #[test]
    fn the_model_facing_web_prose_names_the_key_the_advertised_schema_requires() {
        use crate::web::tools::{
            search_summary_empty, search_summary_head, truncation_note, RESPONSE_ID_PARAM,
        };

        let spec = tool_specs()
            .into_iter()
            .find(|s| s.name == "get_search_content")
            .expect("`get_search_content` is advertised");

        // 1. The schema, read as the model's provider reads it.
        let required: Vec<&str> = spec.parameters["required"]
            .as_array()
            .expect("`get_search_content` declares `required`")
            .iter()
            .map(|v| v.as_str().expect("a string key"))
            .collect();
        assert_eq!(
            required,
            vec!["response_id"],
            "the required key is the snake_case one — the sentence below has to \
             agree with THIS literal, not with a const"
        );

        // 2. The prose is built from a name that IS that required key.
        assert_eq!(
            RESPONSE_ID_PARAM, required[0],
            "the web tools' model-visible sentences interpolate a parameter name \
             that `get_search_content`'s `required` does not name"
        );

        // 3. Every model-visible sentence the web tools emit names the handle in
        //    the required spelling and NEVER in the alias spelling. Literals,
        //    deliberately — see the doc above.
        let id = "resp-1";
        let prose = [
            spec.description.clone(),
            search_summary_head(id),
            search_summary_empty(id),
            truncation_note(1234, id),
        ];
        for text in &prose {
            assert!(
                text.contains("response_id"),
                "model-visible web prose must name `response_id` (the key the \
                 schema requires), got {text:?}"
            );
            assert!(
                !text.contains("responseId"),
                "model-visible web prose must not name the `responseId` alias: a \
                 call written from this sentence fails `required: \
                 [\"response_id\"]` at the provider, and the #78 checker cannot \
                 flag it because both spellings are in `properties`. got {text:?}"
            );
        }

        // 4. The alias is still ACCEPTED and still ADVERTISED (issue #82's
        //    option (b) is still open; the #78 checker must keep staying quiet
        //    about a call the handler would honour).
        assert!(
            spec.parameters["properties"]
                .as_object()
                .expect("`get_search_content` advertises properties")
                .contains_key("responseId"),
            "`exec_get_search_content` still reads `responseId`, so the alias must \
             stay advertised — removing it from the handler is issue #82's open \
             option (b), and it moves the census tests with it"
        );
    }

    /// The `mcp` tool's `server` param, read out of `tool_specs()` — the
    /// sentence the model writes its call from.
    fn mcp_server_param_description() -> String {
        tool_specs()
            .into_iter()
            .find(|s| s.name == "mcp")
            .expect("`mcp` is advertised")
            .parameters["properties"]["server"]["description"]
            .as_str()
            .expect("`server` is advertised with a description")
            .to_string()
    }

    #[test]
    fn the_mcp_server_param_prose_tells_the_model_what_the_scope_actually_does() {
        // `bd07fbf` widened the CONTRACT — `server` scopes the ANSWER on
        // `describe` as well as `search`, and a name that was never configured
        // FAILS instead of returning a clean "not found" — but the advertised
        // sentence still described the old, narrower one ("Filter to a specific
        // server (for list, search, or disambiguating calls)"). A model reading
        // that sentence has two wrong beliefs: that `describe` ignores `server`
        // (so it would not pass it, and would get a schema from the wrong
        // server), and that a guessed name is a safe probe (issue #68's
        // credibility bug — an empty scope must not read as "it doesn't exist").
        // Pinned as substrings rather than a byte-for-byte copy so the sentence
        // can still be reworded; the two CLAIMS are the contract.
        let d = mcp_server_param_description();
        assert!(
            d.contains("describe"),
            "the sentence must say `describe` is scoped, or the model will not pass `server` \
             to it: {d}"
        );
        assert!(d.contains("search"), "and `search`: {d}");
        // The requirement clause names the set the manager HOLDS, exactly the
        // way `mcp::tool`'s failure message does (`unknown_server_scope`). It
        // must NOT say "configured": `types::classify_server` drops a
        // `disabled: true` (or legacy `sse` / malformed) entry before the
        // manager ever sees it, so a server the user DID configure answers
        // `Unknown MCP server` — a sentence calling the requirement
        // "configured" contradicts the user's own settings file, which is why
        // `bd07fbf`'s other half abandoned that wording in `tool.rs`. Pinned
        // both ways: the positive claim, and the absence of the two WRONG
        // PHRASES that make membership of the config the requirement. Banning
        // the bare word "configured" would over-reach — it reddens a correct
        // rewording ("a configured-but-disabled entry is not held"), which is
        // the very distinction this clause exists to protect.
        let lower = d.to_lowercase();
        assert!(
            d.contains("this session holds"),
            "the requirement is a server the session HOLDS (the wording \
             `unknown_server_scope` fails with), not a name from the config: {d}"
        );
        assert!(
            !lower.contains("must name a configured") && !lower.contains("actually configured"),
            "the requirement must not be membership of the config — a configured-but-disabled \
             server is not held and answers Unknown: {d}"
        );
        assert!(
            d.contains("fails"),
            "and that a name outside that set is a FAILURE, not a 'not found': {d}"
        );
        // One sentence: this is the model's only briefing on the param, and the
        // surrounding workflow lines carry the rest. (No sentence-terminating
        // period mid-string — a two-sentence param description is one the model
        // skims.)
        assert!(
            !d.contains(". "),
            "the param description stays ONE sentence: {d}"
        );
    }

    /// The advertised `bash` description, read out of `tool_specs()` (the same
    /// call the loop advertises from) rather than from the const.
    fn bash_description() -> String {
        tool_specs()
            .into_iter()
            .find(|s| s.name == "bash")
            .expect("`bash` is in `tool_specs()`")
            .description
    }

    // ─────────────────────────────────────────────────────────────────────────
    // (ADR 0102 / issue #183 F1, re-anchored by F3) The 26-name advertised-set
    // INVARIANCE census.
    //
    // F1 wrote this on the untouched tree, where it passed against `tool_specs()`
    // directly. F3 is the commit the run's safety claim is about — "the crate
    // forgets Tasks exist" while "the model is still advertised the same 26 names"
    // — and it makes the SUBJECT of this census no longer a single in-crate
    // function: `tool_specs()` drops to 19 and the other 7 names arrive per
    // session as `StartEnv::host_tools`, framed by F2's
    // `host_entries_attached`. So the census moved from "what `tool_specs()`
    // returns" to "what the model is actually SHOWN", which is the composition
    // `default_build_loop` performs: `builtins()` ++ the host specs, and the loop
    // arms beside them. Same 26 names, different owners — and the claim is only
    // honest if the census walks all three owners, which it now does.
    //
    // # Why a frozen literal and not `tool_specs().len()`
    //
    // `tool_specs_advertises_nineteen_tools` above pins the COUNT of the engine's
    // own table. A count is the wrong shape for the invariant: a dropped entry and
    // an added entry cancel out in the arithmetic and the count holds while the
    // model's surface silently changes. A SET literal cannot be satisfied by a
    // swap — and since F3 the composed set is built from THREE sources, so a swap
    // across two of them is now an easier mistake to make than it was.
    //
    // # Why the failure message names the SPLIT
    //
    // The whole job is to catch a SILENT drop, and a bare set difference says
    // `list_board` vanished without saying whether the ENGINE lost a built-in or
    // the HOST lost a verb it was supposed to be handing over. Those are opposite
    // bugs in opposite repos, so the message classifies every missing name into
    // the half it belongs to and prints both halves. Since F3 this is not a
    // nicety: the two halves now live in different repos, so a message that
    // cannot say which one broke sends the reader to the wrong checkout.
    // ─────────────────────────────────────────────────────────────────────────

    /// The 26 names the model is advertised. FROZEN — this is the invariant the
    /// whole run exists to preserve, so it is spelled out and not derived.
    ///
    /// `dispatch_subagent` is deliberately ABSENT: it is an ALIAS resolved by
    /// `dispatch::is_subagent_call` BEFORE the `match`, never a `tool_specs()`
    /// entry, so it is reachable-but-not-advertised. Listing it here would birth
    /// this census red on a tree that is fine.
    const ADVERTISED_SET: &[&str] = &[
        "bash",
        "codemode",
        "read",
        "write",
        "edit",
        "find",
        "grep",
        "ls",
        "list_skills",
        "read_skill",
        "ask",
        "sudo_exec",
        "manage_todo_list",
        "subagent",
        "list_agents",
        "mcp",
        "web_search",
        "fetch_content",
        "get_search_content",
        "list_board",
        "get_task",
        "create_task",
        "edit_task",
        "move_task",
        "get_artifact",
        "write_artifact",
    ];

    /// The 7 board / artifact verbs — the names whose SUBSTANCE is the desktop's
    /// SQLite and which F2 therefore hands over as data.
    ///
    /// **F3 is the commit that completes that move**: they are no longer engine
    /// names at all (no `tool_specs()` entry, no `builtins()` entry, no
    /// `dispatch_tool` arm), and this list is now a FROZEN FIXTURE standing in for
    /// what the desktop puts in `StartEnv::host_tools` — not a description of
    /// anything this crate owns. The count on BOTH sides of the move is 7, and
    /// this split is what the failure messages below report on.
    ///
    /// The names stay frozen HERE on purpose. This crate can no longer see them
    /// from production code, so the only remaining in-repo witness that the 7 the
    /// desktop hands over are the 7 the model was promised is this literal.
    const HOST_BOUND_SET: &[&str] = &[
        "list_board",
        "get_task",
        "create_task",
        "edit_task",
        "move_task",
        "get_artifact",
        "write_artifact",
    ];

    /// The 7 host-bound verbs AS DATA — the fixture stand-in for
    /// `StartEnv::host_tools`, the same shape `host_entries_attached` consumes in
    /// production (`worker/core.rs::default_build_loop`).
    ///
    /// The descriptions and `parameters` are FIXTURES, not the 0.7.0 text: the
    /// real specs moved desktop-side with F3 and byte-identity of the DESCRIPTION
    /// is now the desktop's obligation (its `toolDetailsRegistry.test.ts` is the
    /// guard). Only the NAMES are load-bearing here — this census is about which
    /// names the model is shown, and it cannot see a desktop string from here.
    fn host_bound_specs() -> Vec<ToolSpec> {
        HOST_BOUND_SET
            .iter()
            .map(|name| ToolSpec {
                name: (*name).to_string(),
                description: format!("a host-owned board verb ({name})"),
                parameters: json!({"type": "object", "properties": {}}),
            })
            .collect()
    }

    /// The 7 loop-internal names — the tools whose executor is `&mut AgentLoop`
    /// and NOT a `ToolCtx`, so they are advertised and engine-owned but they are
    /// NOT registry entries, permanently and honestly. `codemode`'s bridge needs
    /// the live loop (that is precisely why it is excluded from scripts at all),
    /// `subagent` needs the parent's catalog and the cost fold, `ask` needs the
    /// pending-gate map, and `mcp_tool(&McpManager, …)` is not expressible as a
    /// `ToolExecutor` over `&ToolCtx` at all.
    const LOOP_INTERNAL_SET: &[&str] = &[
        "ask",
        "sudo_exec",
        "manage_todo_list",
        "subagent",
        "list_agents",
        "mcp",
        "codemode",
    ];

    /// The names the engine can actually REACH, as opposed to the names it
    /// advertises: the COMPOSED registry's entries plus the loop-internal arms.
    ///
    /// **F3 re-anchors this from 19 built-ins to 12 built-ins ++ the 7 host
    /// specs**, which is exactly what `default_build_loop` composes in production
    /// (`builtins() ++ host_entries_attached(env.host_tools, …)`). The 26-name
    /// invariant therefore still holds after F3, but it is now a statement about a
    /// composition and not about one table — which is the whole point the run
    /// exists to prove: same 26 names to the model, different owners underneath.
    ///
    /// `host_entries` and not `host_entries_attached`: F2's attached builder CALLS
    /// `host_entries` and replaces only each entry's `executor`, so the names, the
    /// order and the specs are identical by construction (pinned there, by
    /// `host_entries_attached`'s own census). This census is about NAMES, and it
    /// cannot build a Worker channel from a unit test in this module.
    fn reachable_names() -> Vec<String> {
        // The composed registry's membership, plus the seven names whose executor
        // is `&mut AgentLoop` and which are therefore NOT entries — permanently,
        // and for the reasons at `LOOP_INTERNAL_SET`.
        let mut names: Vec<String> = composed_registry_names();
        names.extend(LOOP_INTERNAL_SET.iter().map(|s| s.to_string()));
        names
    }

    /// The COMPOSED registry: the engine's built-ins plus the host-bound specs
    /// arriving as data. This is the set a session's loop dispatches through.
    fn composed_registry_names() -> Vec<String> {
        let mut names: Vec<String> = crate::tools::exec::builtins()
            .into_iter()
            .map(|entry| entry.spec.name)
            .collect();
        names.extend(
            crate::tools::exec::host_entries(host_bound_specs())
                .into_iter()
                .map(|entry| entry.spec.name),
        );
        names
    }

    /// The ENGINE registry's own membership (the half that is entries the crate
    /// builds itself — not loop arms, and not host entries).
    fn registry_names() -> Vec<String> {
        crate::tools::exec::builtins()
            .into_iter()
            .map(|entry| entry.spec.name)
            .collect()
    }

    /// The invariant itself: the set the model is SHOWN is EXACTLY the 26 names,
    /// the engine can reach every one of them, and what it reaches is the COMPOSED
    /// registry disjoint-union the loop arms.
    ///
    /// # What F3 changed, and what it did not
    ///
    /// The NAME said "advertised", and the subject used to be `tool_specs()` alone.
    /// Since F3 `tool_specs()` is 19 and the other 7 names ride in per session as
    /// `StartEnv::host_tools`, so the name now says COMPOSED and the subject is
    /// `tool_specs()` ++ the host specs — the same composition
    /// `advertised_tool_specs` performs for a real loop and
    /// `default_build_loop` performs for a real Worker. **The 26 did not move; the
    /// number of tables it is built from did.** The invariant the run's safety
    /// claim rests on is that the model still sees all 26, and asserting that over
    /// a 19-entry table would have been the lie.
    #[test]
    fn the_composed_advertised_set_is_exactly_the_twenty_six_names() {
        // The composed set: what `tool_specs()` advertises (the engine's own
        // table, 19 since F3) PLUS the host-bound specs arriving as data (7),
        // which `advertised_tool_specs` appends from the registry. Deduped into a
        // set below, so an engine name a host also handed over cannot inflate it.
        let mut shown: Vec<String> = tool_specs().into_iter().map(|spec| spec.name).collect();
        shown.extend(host_bound_specs().into_iter().map(|spec| spec.name));
        let advertised: BTreeSet<String> = shown.into_iter().collect();
        let expected: BTreeSet<String> = ADVERTISED_SET.iter().map(|s| s.to_string()).collect();

        let missing: Vec<&str> = ADVERTISED_SET
            .iter()
            .filter(|name| !advertised.contains::<str>(*name))
            .copied()
            .collect();
        let extra: Vec<&str> = advertised
            .iter()
            .filter(|name| !expected.contains::<str>(*name))
            .map(String::as_str)
            .collect();

        // The reachable half, counted SEPARATELY — a name can be advertised and
        // unreachable, which is the one failure this refactor can hide.
        let reachable: BTreeSet<String> = reachable_names().into_iter().collect();
        let unreachable: Vec<&str> = ADVERTISED_SET
            .iter()
            .filter(|name| advertised.contains::<str>(*name) && !reachable.contains::<str>(*name))
            .copied()
            .collect();

        // The split, computed BEFORE the assert so the message can name it.
        // Since F3 the ENGINE half is measured, not derived — `builtins()` ++ the
        // loop arms is the crate's own contribution and `tool_specs()`'s count is
        // exactly that (12 + 7 = 19), which is what makes the message able to say
        // WHICH half of the model's surface vanished instead of guessing.
        let host_half = HOST_BOUND_SET.len();
        let engine_half = registry_names().len() + LOOP_INTERNAL_SET.len();
        let missing_host: Vec<&str> = missing
            .iter()
            .filter(|name| HOST_BOUND_SET.contains(name))
            .copied()
            .collect();
        let missing_engine: Vec<&str> = missing
            .iter()
            .filter(|name| !HOST_BOUND_SET.contains(name))
            .copied()
            .collect();
        // The same classification for an EXTRA name — a swap (one name dropped,
        // another added) is the shape a silent surface change actually arrives in,
        // and the message has to blame a half for BOTH halves of the swap.
        let extra_host: Vec<&str> = extra
            .iter()
            .filter(|name| HOST_BOUND_SET.contains(name))
            .copied()
            .collect();
        let extra_engine: Vec<&str> = extra
            .iter()
            .filter(|name| !HOST_BOUND_SET.contains(name))
            .copied()
            .collect();

        assert!(
            missing.is_empty() && extra.is_empty(),
            "the COMPOSED advertised tool set is no longer the 26 names ADR 0102 \
             pins as invariant.\n  \
             split: engine-owned {engine_half} + host-bound {host_half} = {} \
             (engine-owned = the {} `tool_specs()` advertises, i.e. the built-ins \
             `builtins()` carries + the {} loop-internal arms; host-bound = the {} \
             board/artifact verbs that arrive as `StartEnv::host_tools` and are \
             OWNED BY THE DESKTOP since F3)\n  \
             MISSING {missing:?}  →  HOST half {missing_host:?} | ENGINE half \
             {missing_engine:?}\n  \
             EXTRA   {extra:?}  →  HOST half {extra_host:?} | ENGINE half \
             {extra_engine:?}\n  \
             A drop in the HOST half means a board/artifact verb left THIS fixture \
             — the desktop's `host_tools` list and the model's promised surface have \
             parted, and the fix is in the desktop repo. A drop in the ENGINE half \
             means a built-in or a loop arm was lost, and the fix is in \
             `tools/exec/registry.rs` or `loop/tools.rs`. Either way the model's \
             surface changed; the fix is on the side the list above names.",
            ADVERTISED_SET.len(),
            engine_half,
            LOOP_INTERNAL_SET.len(),
            host_half,
        );

        // The split must ADD UP, and when it does not the message has to say which
        // half is wrong. `engine_half` is MEASURED (`builtins()` + the loop arms),
        // so an excess here is an ENGINE-side over-count and a shortfall can only
        // come from the host fixture — which is exactly the attribution the rest of
        // this census is about. Signed arithmetic, because the drift goes BOTH
        // ways: F3's tree lands on 26, a registry that keeps the 7 lands on 33, and
        // an unsigned subtraction panics on the first one instead of reporting it.
        let measured_total = engine_half + host_half;
        let engine_expected = ADVERTISED_SET.len() - HOST_BOUND_SET.len();
        assert_eq!(
            measured_total,
            ADVERTISED_SET.len(),
            "the split must ADD UP to the invariant: measured engine-owned \
             {engine_half} + host-bound {host_half} = {measured_total}, and the \
             invariant is {}. The engine half is supposed to be {engine_expected} \
             (`builtins()`'s entries + the {} loop arms) and the host half \
             {host_half}. The drift is {drift:+}, and it is ENTIRELY on the engine \
             side ({} measured against {engine_expected} expected) — the host-bound \
             fixture contributes exactly {host_half} either way, so a name the ENGINE \
             owns is in `builtins()` (`tools/exec/registry.rs`) or a loop arm \
             (`loop/tools.rs`) when it should not be, or missing from them when it \
             should. Without this the census above would blame the wrong half.",
            ADVERTISED_SET.len(),
            LOOP_INTERNAL_SET.len(),
            engine_half,
            drift = measured_total as i64 - ADVERTISED_SET.len() as i64,
        );
        // `HOST_BOUND_SET` ⊆ `ADVERTISED_SET`, else the split above double-counts.
        for name in HOST_BOUND_SET {
            assert!(
                ADVERTISED_SET.contains(name),
                "`{name}` is host-bound but not advertised — the split's arithmetic \
                 above silently over-counts"
            );
        }
        // Since F3 the two halves must be DISJOINT, and that is a real constraint
        // and not a tidiness rule: `advertised_tool_specs` appends only the
        // registry entries the table does NOT carry, so a host spec that reused an
        // engine name would be dropped from the advertised set while still being
        // dispatched through the engine's entry — a name counted twice here and
        // shown once to the model.
        for name in HOST_BOUND_SET {
            assert!(
                !tool_specs().iter().any(|spec| spec.name == *name),
                "`{name}` is host-bound AND still in `tool_specs()` — F3 is the \
                 commit that removes it from the table, and while it is in both the \
                 composed set above double-counts it (`advertised_tool_specs` \
                 appends only names the table lacks, so the model sees it once)"
            );
        }
        assert!(
            unreachable.is_empty(),
            "advertised and UNREACHABLE: {unreachable:?} — the composed advertised \
             set shows the model these names and `reachable_names()` cannot reach \
             them. That is the failure class this census exists for: a tool the model \
             calls for the whole session and gets `unknown tool` for."
        );

        // ── the partition: COMPOSED registry set ⊎ loop-internal set = advertised ──
        // The BOUNDED claim of ADR 0102 §2.2, asserted rather than asserted-about.
        // Since F3 the registry side is the COMPOSED one — `builtins()` (12) plus
        // the host entries (7) — because that is the registry a loop actually
        // dispatches through. `builtins()` returning an empty Vec reddens here as
        // loudly as it reddens the set check above: the union below loses 12 of its
        // 26 members, and the message classifies the loss into the ENGINE half so
        // the reader knows which repo to fix.
        let registry: BTreeSet<String> = composed_registry_names().into_iter().collect();
        let loop_internal: BTreeSet<String> =
            LOOP_INTERNAL_SET.iter().map(|s| s.to_string()).collect();

        // Disjoint: a name in BOTH would be dispatched by the registry lookup that
        // runs BEFORE `dispatch_tool`'s `match`, silently shadowing its loop arm —
        // which is the failure mode that turns `ask` into a non-interactive stub.
        let both: Vec<&str> = registry
            .iter()
            .filter(|name| loop_internal.contains::<str>(name))
            .map(String::as_str)
            .collect();
        assert!(
            both.is_empty(),
            "not disjoint — {both:?} is BOTH a registry entry and a loop-internal \
             arm. `dispatch_tool` resolves the registry FIRST, so a name in both \
             silently loses its loop arm: the `&mut AgentLoop` half that makes it \
             interactive, recursive or turn-raced never runs."
        );

        // Union = advertised, exactly.
        let union: BTreeSet<String> = registry
            .iter()
            .chain(loop_internal.iter())
            .cloned()
            .collect();
        // The missing names, classified into the half that owns them — the same
        // split the assert above reports, because the failure mode differs by
        // owner: an ENGINE name missing from the union is a `builtins()`/loop-arm
        // drop in THIS repo, a HOST name missing is the desktop failing to hand the
        // spec over. A bare set difference cannot say which checkout to open.
        let union_missing: Vec<&str> = expected
            .iter()
            .filter(|name| !union.contains::<str>(*name))
            .map(String::as_str)
            .collect();
        let union_missing_host: Vec<&str> = union_missing
            .iter()
            .filter(|name| HOST_BOUND_SET.contains(name))
            .copied()
            .collect();
        let union_missing_engine: Vec<&str> = union_missing
            .iter()
            .filter(|name| !HOST_BOUND_SET.contains(name))
            .copied()
            .collect();
        assert_eq!(
            union,
            expected,
            "COMPOSED registry set ⊎ loop-internal set != advertised set. The \
             composed registry has {} entries ({} built-ins + {} host entries), the \
             loop arms contribute {}, the union is {} and the invariant is {}. \
             Registry-only: {:?}. Advertised-but-in-neither: {union_missing:?}  →  \
             HOST half {union_missing_host:?} | ENGINE half {union_missing_engine:?}. \
             An ENGINE-half name is `builtins()` (`tools/exec/registry.rs`) or a loop \
             arm (`loop/tools.rs`) losing a name in THIS repo; a HOST-half name is \
             the desktop's `host_tools` list, in the other repo.",
            registry.len(),
            registry_names().len(),
            HOST_BOUND_SET.len(),
            loop_internal.len(),
            union.len(),
            expected.len(),
            union
                .iter()
                .filter(|name| !expected.contains::<str>(name))
                .collect::<Vec<_>>(),
        );
    }

    /// The partition's counts, pinned separately so a drift names the number that
    /// moved: **12 engine built-ins ⊎ 7 loop arms = the 19 names `tool_specs()`
    /// advertises**, and the other 7 of the model's 26 arrive as host data.
    ///
    /// F1 wrote this against 19 registry entries and its own message said F3 was
    /// the commit that moved the 7 and dropped this to 12, in the same commit that
    /// took `tool_specs()` 26 → 19. That is what happened, and the message now
    /// states the post-F3 arithmetic.
    #[test]
    fn the_registry_and_the_loop_arms_partition_the_advertised_set() {
        let registry = registry_names();
        assert_eq!(
            registry.len(),
            12,
            "the engine registry carries 12 entries (the native/web built-ins). F2 \
             was ADDITIVE and left this at 19; F3 is the commit that moved the 7 \
             board verbs out of `builtins()` and out of `tool_specs()` — this dropped \
             to 12 in the same commit that took `tool_specs()` 26 → 19, and the 7 are \
             now the desktop's, arriving as `StartEnv::host_tools`."
        );
        assert_eq!(
            LOOP_INTERNAL_SET.len(),
            7,
            "and 7 names are loop arms, so 12 + 7 = the 19 names `tool_specs()` \
             still advertises (the model's other 7 come from the host)"
        );
        assert_eq!(
            registry.len() + LOOP_INTERNAL_SET.len(),
            tool_specs().len(),
            "12 + 7 must be `tool_specs()`'s 19 — the arithmetic the census above \
             asserts as sets (the engine's own table; the 26-name invariant is the \
             composed set and is asserted there, not here)"
        );
        assert_eq!(
            tool_specs().len() + HOST_BOUND_SET.len(),
            ADVERTISED_SET.len(),
            "and `tool_specs()`'s 19 plus the 7 host-bound names must be the \
             advertised 26 — the run's safety claim, in one line"
        );
    }

    /// The 7 host-bound verbs are 7, and the engine half is 19 — the two numbers
    /// every later commit in this run is stated against (`tool_specs()` 26 → 19,
    /// `host_tools` 0 → 7). Pinned apart from the big census so a drift says which
    /// number moved.
    #[test]
    fn the_advertised_split_is_nineteen_engine_owned_and_seven_host_bound() {
        assert_eq!(
            HOST_BOUND_SET.len(),
            7,
            "the host-bound half is the 7 board/artifact verbs the spec names"
        );
        assert_eq!(
            ADVERTISED_SET.len() - HOST_BOUND_SET.len(),
            19,
            "and the engine half is therefore 19"
        );
        assert_eq!(
            LOOP_INTERNAL_SET.len(),
            7,
            "the loop-internal set is 7 (6 `match` arms + the `subagent` branch that \
             runs BEFORE the match — `dispatch_subagent` the NAME is an alias, not an \
             8th arm and not an advertised name)"
        );
    }
}
