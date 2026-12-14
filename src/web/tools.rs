use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, RwLock};

use serde_json::{json, Value};

use crate::core_tool::{CoreToolEntry, CoreToolExecutor, ScriptAccess, ToolContext};
use crate::core_types::{ContentBlock, ToolResult};
use crate::provider_types::ToolSpec;
use crate::web::cache::{global_cache, StoredKind};
use crate::web::config::WebConfig;
use crate::web::extract::Mode;
use crate::web::providers::registry::{all_providers, execute_search_with_providers};
use crate::web::providers::types::{SearchOpts, SearchProvider};
use crate::web::{RenderRequester, WebCtx};

/// The parameter name the web tools' MODEL-VISIBLE prose calls the cache handle.
///
/// It is a `const` and not a literal repeated in each sentence for one reason:
/// the sentence is an INSTRUCTION ("call `get_search_content` with this"), so it
/// must name a key the advertised schema actually accepts — and the schema's
/// `required` names `response_id`. Telling the model `responseId` while
/// `required` names `response_id` is the same class of lie as issue #79's
/// `NOT re-parsed`: a strict provider rejects the documented call against its
/// own schema (`required` is not satisfied by an alias), and issue #78's
/// unknown-param checker CANNOT help, because by design it only looks at
/// `properties` — where both spellings sit. So the only feedback a strict model
/// got was the provider's own schema rejection, for a call the tool provoked.
///
/// The handlers still ACCEPT the camelCase dialect (issue #82's open option (b)
/// is about narrowing that, not this), and the specs still advertise it so the
/// #78 checker does not flag a call the handler would honour. What moved is the
/// sentence: the model is now told the key the schema REQUIRES.
/// `the_model_facing_web_prose_names_the_key_the_advertised_schema_requires`
/// pins the two together.
///
/// The `details` envelope keeps its camelCase `responseId` key on purpose: that
/// is the UI's output contract (`exec.rs`: `content` is what the LLM sees,
/// `details` is what the UI sees), the Client reads both spellings
/// (`src/lib/toolOutput.ts`), and none of it is a parameter the model sends.
pub const RESPONSE_ID_PARAM: &str = "response_id";

/// The head line of a `web_search` result set, shown to the model. The handle is
/// named by [`RESPONSE_ID_PARAM`] — see that doc for why the spelling matters.
pub fn search_summary_head(response_id: &str) -> String {
    format!("Search results ({RESPONSE_ID_PARAM}: {response_id}):")
}

/// The empty-result counterpart of [`search_summary_head`].
pub fn search_summary_empty(response_id: &str) -> String {
    format!("No search results found ({RESPONSE_ID_PARAM}: {response_id})")
}

/// The tail `fetch_content` appends when it truncates: the ONE place the tools
/// tell the model how to finish reading, so it is the sentence issue #82's
/// interim had to keep honest.
pub fn truncation_note(remaining: usize, response_id: &str) -> String {
    format!(
        "\n\n…[{remaining} chars truncated — get_search_content with \
         {RESPONSE_ID_PARAM} {response_id} for the rest]"
    )
}

pub async fn exec_web_search(ctx: &WebCtx, params: &Value) -> ToolResult {
    exec_web_search_with_providers(ctx, params, &all_providers()).await
}

pub async fn exec_web_search_with_providers(
    ctx: &WebCtx,
    params: &Value,
    providers: &[Arc<dyn SearchProvider>],
) -> ToolResult {
    let mut queries = Vec::new();
    if let Some(arr) = params.get("queries").and_then(Value::as_array) {
        for val in arr {
            if let Some(s) = val.as_str() {
                let trimmed = s.trim();
                if !trimmed.is_empty() {
                    queries.push(trimmed.to_string());
                }
            }
        }
    }

    if queries.is_empty() {
        if let Some(s) = params.get("query").and_then(Value::as_str) {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                queries.push(trimmed.to_string());
            }
        }
    }

    if queries.is_empty() {
        let err_msg = "web_search requires 'query' or 'queries'".to_string();
        return ToolResult {
            content: vec![ContentBlock::Text {
                text: err_msg.clone(),
            }],
            details: Some(json!({ "error": err_msg })),
            is_error: true,
        };
    }

    let num_results = params
        .get("num_results")
        .or_else(|| params.get("numResults"))
        .and_then(Value::as_u64)
        .map(|n| (n as usize).clamp(1, 20))
        .unwrap_or(5);

    let provider = params
        .get("provider")
        .and_then(Value::as_str)
        .map(ToString::to_string);

    let recency_filter = params
        .get("recency_filter")
        .or_else(|| params.get("recencyFilter"))
        .and_then(Value::as_str)
        .map(ToString::to_string);

    let mut domain_filter = Vec::new();
    if let Some(arr) = params
        .get("domain_filter")
        .or_else(|| params.get("domainFilter"))
        .and_then(Value::as_array)
    {
        for val in arr {
            if let Some(s) = val.as_str() {
                let trimmed = s.trim();
                if !trimmed.is_empty() {
                    domain_filter.push(trimmed.to_string());
                }
            }
        }
    }

    let proxy = params
        .get("proxy")
        .and_then(Value::as_str)
        .map(ToString::to_string)
        .or_else(|| ctx.web.proxy.clone());

    let opts = SearchOpts {
        num_results,
        recency_filter,
        domain_filter,
        proxy,
        provider,
    };

    match execute_search_with_providers(providers, &queries, &opts, &ctx.web, &ctx.cancel).await {
        Ok(outcome) => {
            let response_id = crate::web::cache::generate_id();

            let mut formatted_entries = Vec::new();
            for r in &outcome.results {
                let mut entry = format!("[{}]({})", r.title, r.url);
                if !r.snippet.trim().is_empty() {
                    entry.push('\n');
                    entry.push_str(r.snippet.trim());
                }
                formatted_entries.push(entry);
            }

            let summary = if formatted_entries.is_empty() {
                search_summary_empty(&response_id)
            } else {
                format!(
                    "{}\n\n{}",
                    search_summary_head(&response_id),
                    formatted_entries.join("\n\n")
                )
            };

            global_cache().store_with_id(
                response_id.clone(),
                StoredKind::Search,
                summary.clone(),
                json!({
                    "provider": &outcome.provider,
                    "results": &outcome.results,
                }),
            );

            ToolResult {
                content: vec![ContentBlock::Text { text: summary }],
                details: Some(json!({
                    "responseId": response_id,
                    "provider": outcome.provider,
                    "resultCount": outcome.results.len(),
                    "results": outcome.results,
                })),
                is_error: false,
            }
        }
        Err(err) => ToolResult {
            content: vec![ContentBlock::Text { text: err.clone() }],
            details: Some(json!({ "error": err })),
            is_error: true,
        },
    }
}

pub async fn exec_fetch_content(ctx: &WebCtx, params: &Value) -> ToolResult {
    let url = match params.get("url").and_then(Value::as_str) {
        Some(u) if !u.trim().is_empty() => u.trim(),
        _ => {
            let err_msg = "fetch_content: missing `url` parameter".to_string();
            return ToolResult {
                content: vec![ContentBlock::Text {
                    text: err_msg.clone(),
                }],
                details: Some(json!({ "error": err_msg })),
                is_error: true,
            };
        }
    };

    let mode_str = params
        .get("mode")
        .and_then(Value::as_str)
        .unwrap_or("readable");

    let mode = match mode_str {
        "readable" => crate::web::extract::Mode::Readable,
        "raw" => crate::web::extract::Mode::Raw,
        other => {
            let err_msg = format!(
                "fetch_content: unknown mode `{}` (expected \"readable\" or \"raw\")",
                other
            );
            return ToolResult {
                content: vec![ContentBlock::Text {
                    text: err_msg.clone(),
                }],
                details: Some(json!({ "error": err_msg })),
                is_error: true,
            };
        }
    };

    let max_chars = params
        .get("max_chars")
        .or_else(|| params.get("maxChars"))
        .and_then(Value::as_u64)
        .map(|n| (n as usize).clamp(200, 200_000))
        .unwrap_or(20_000);

    match crate::web::extract::extract(url, mode, ctx).await {
        Ok(mut doc) => {
            let mut renderer_note: Option<String> = None;
            let mut renderer_used: Option<&'static str> = None;

            if mode != Mode::Raw && crate::web::extract::looks_blocked(&doc) {
                if let Some(requester) = &ctx.render_requester {
                    tokio::select! {
                        _ = ctx.cancel.cancelled() => {
                            let err_msg = "fetch_content render cancelled".to_string();
                            return ToolResult {
                                content: vec![ContentBlock::Text { text: err_msg.clone() }],
                                details: Some(json!({ "error": err_msg })),
                                is_error: true,
                            };
                        }
                        render_res = requester.request_render(url, 30_000) => {
                            match render_res {
                                Ok(rendered) => {
                                    let mut rendered_doc = crate::web::extract::article::extract(
                                        &rendered.html,
                                        &rendered.final_url,
                                        rendered.status,
                                    );
                                    rendered_doc.extractor = "webview";
                                    doc = rendered_doc;
                                    renderer_used = Some("webview");
                                }
                                Err(err) => {
                                    renderer_note = Some(format!("render failed: {err}"));
                                }
                            }
                        }
                    }
                }
            }

            let response_id = global_cache().store(
                StoredKind::Fetch,
                doc.markdown.clone(),
                json!({
                    "url": doc.url,
                    "title": doc.title,
                    "wordCount": doc.word_count,
                    "status": doc.status,
                    "extractor": doc.extractor,
                }),
            );

            let doc_len = doc.markdown.chars().count();
            let (head_text, truncated) = if doc_len > max_chars {
                let head: String = doc.markdown.chars().take(max_chars).collect();
                let remaining = doc_len.saturating_sub(max_chars);
                let suffix = truncation_note(remaining, &response_id);
                (format!("{}{}", head, suffix), true)
            } else {
                (doc.markdown.clone(), false)
            };

            let mut details = json!({
                "responseId": response_id,
                "url": doc.url,
                "title": doc.title,
                "wordCount": doc.word_count,
                "status": doc.status,
                "extractor": doc.extractor,
                "truncated": truncated,
            });
            if let Some(r) = renderer_used {
                details["renderer"] = json!(r);
            }
            if let Some(note) = renderer_note {
                details["rendererNote"] = json!(note);
            }

            ToolResult {
                content: vec![ContentBlock::Text { text: head_text }],
                details: Some(details),
                is_error: false,
            }
        }
        Err(err) => ToolResult {
            content: vec![ContentBlock::Text { text: err.clone() }],
            details: Some(json!({ "error": err })),
            is_error: true,
        },
    }
}

pub async fn exec_get_search_content(_ctx: &WebCtx, params: &Value) -> ToolResult {
    let response_id = match params
        .get("response_id")
        .or_else(|| params.get("responseId"))
        .and_then(Value::as_str)
    {
        Some(id) if !id.trim().is_empty() => id.trim(),
        _ => {
            let err_msg = "get_search_content: missing `response_id` parameter".to_string();
            return ToolResult {
                content: vec![ContentBlock::Text {
                    text: err_msg.clone(),
                }],
                details: Some(json!({ "error": err_msg })),
                is_error: true,
            };
        }
    };

    let item = match global_cache().get(response_id) {
        Some(it) => it,
        None => {
            return ToolResult {
                content: vec![ContentBlock::Text {
                    text: "Response not found".into(),
                }],
                details: None,
                is_error: true,
            };
        }
    };

    let find_text = params
        .get("find_text")
        .or_else(|| params.get("findText"))
        .and_then(Value::as_str)
        .map(|s| s.trim())
        .filter(|s| !s.is_empty());

    if let Some(needle) = find_text {
        let content = &item.content;
        let mut matches = Vec::new();

        let pattern = format!("(?i){}", regex::escape(needle));
        if let Ok(re) = regex::Regex::new(&pattern) {
            for m in re.find_iter(content) {
                let match_start = m.start();
                let match_end = m.end();
                let window_start = match_start.saturating_sub(200);
                let window_end = (match_end + 200).min(content.len());

                // Safely slice on char boundaries
                let safe_start = floor_char_boundary(content, window_start);
                let safe_end = ceil_char_boundary(content, window_end);

                let passage = &content[safe_start..safe_end];
                let match_str = m.as_str();

                matches.push(json!({
                    "passage": passage,
                    "offset": match_start,
                    "match": match_str,
                }));

                if matches.len() >= 20 {
                    break;
                }
            }
        }

        if matches.is_empty() {
            let text = format!("get_search_content: no match for \"{}\"", needle);
            return ToolResult {
                content: vec![ContentBlock::Text { text }],
                details: Some(json!({
                    "responseId": response_id,
                    "matches": []
                })),
                is_error: false,
            };
        }

        let lines: Vec<String> = matches.iter().map(|m| m.to_string()).collect();
        return ToolResult {
            content: vec![ContentBlock::Text {
                text: lines.join("\n"),
            }],
            details: Some(json!({
                "responseId": response_id,
                "matches": matches
            })),
            is_error: false,
        };
    }

    let offset = params.get("offset").and_then(Value::as_u64).unwrap_or(0) as usize;

    let limit = params
        .get("limit")
        .and_then(Value::as_u64)
        .map(|n| (n as usize).min(20_000))
        .unwrap_or(20_000);

    let content_chars: Vec<char> = item.content.chars().collect();
    let total_chars = content_chars.len();

    let sliced = if offset >= total_chars {
        String::new()
    } else {
        let end = (offset + limit).min(total_chars);
        content_chars[offset..end].iter().collect::<String>()
    };

    ToolResult {
        content: vec![ContentBlock::Text { text: sliced }],
        details: Some(json!({ "responseId": response_id })),
        is_error: false,
    }
}

fn floor_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

fn ceil_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx < s.len() && !s.is_char_boundary(idx) {
        idx += 1;
    }
    idx
}

/// Canonical `web_search` tool schema (shared by mobile and desktop).
pub fn web_search_spec() -> ToolSpec {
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
    }
}

/// Canonical `fetch_content` tool schema (shared by mobile and desktop).
pub fn fetch_content_spec() -> ToolSpec {
    ToolSpec {
        name: "fetch_content".into(),
        description: "Fetch web content from a URL and extract readable markdown or raw content."
            .into(),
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
                "maxChars": { "type": "number", "description": "Alias for max_chars" }
            },
            "required": ["url"]
        }),
    }
}

/// Canonical `get_search_content` tool schema (shared by mobile and desktop).
pub fn get_search_content_spec() -> ToolSpec {
    ToolSpec {
        name: "get_search_content".into(),
        description: "Get cached search content or full document from a previous fetch/search by response_id.".into(),
        parameters: json!({
            "type": "object",
            "properties": {
                "response_id": { "type": "string", "description": "Response ID returned by web_search or fetch_content" },
                "responseId": { "type": "string", "description": "Alias for response_id" },
                "offset": { "type": "number", "description": "Character offset to start reading from (default 0)" },
                "limit": { "type": "number", "description": "Maximum characters to read (capped at 20,000)" },
                "find_text": { "type": "string", "description": "Substring to search for in cached content" },
                "findText": { "type": "string", "description": "Alias for find_text" }
            },
            "required": ["response_id"]
        }),
    }
}

/// All three web tool schemas in canonical order (`web_search`, `fetch_content`,
/// `get_search_content`).
pub fn web_tool_specs() -> Vec<ToolSpec> {
    vec![
        web_search_spec(),
        fetch_content_spec(),
        get_search_content_spec(),
    ]
}

#[derive(Clone, Copy)]
enum WebToolKind {
    Search,
    Fetch,
    GetCached,
}

struct WebToolExecutor {
    kind: WebToolKind,
    config: Arc<RwLock<WebConfig>>,
    render_requester: Option<Arc<dyn RenderRequester>>,
}

impl CoreToolExecutor for WebToolExecutor {
    fn execute(
        &self,
        ctx: &ToolContext,
        params: Value,
    ) -> Pin<Box<dyn Future<Output = ToolResult> + Send>> {
        let kind = self.kind;
        let web = self
            .config
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        let wctx = WebCtx {
            web,
            render_requester: self.render_requester.clone(),
            cancel: ctx.cancel.clone(),
        };
        Box::pin(async move {
            match kind {
                WebToolKind::Search => exec_web_search(&wctx, &params).await,
                WebToolKind::Fetch => exec_fetch_content(&wctx, &params).await,
                WebToolKind::GetCached => exec_get_search_content(&wctx, &params).await,
            }
        })
    }
}

/// Build the three web tools (`web_search`, `fetch_content`,
/// `get_search_content`) as [`CoreToolEntry`] values ready to register with an
/// in-process `CoreAgentLoop` (e.g. Archimedes Mobile Chat/Mail).
pub fn web_tools(
    config: Arc<RwLock<WebConfig>>,
    render_requester: Option<Arc<dyn RenderRequester>>,
) -> Vec<CoreToolEntry> {
    vec![
        CoreToolEntry::new(
            web_search_spec(),
            Arc::new(WebToolExecutor {
                kind: WebToolKind::Search,
                config: Arc::clone(&config),
                render_requester: render_requester.clone(),
            }),
            ScriptAccess::Allowed,
        ),
        CoreToolEntry::new(
            fetch_content_spec(),
            Arc::new(WebToolExecutor {
                kind: WebToolKind::Fetch,
                config: Arc::clone(&config),
                render_requester: render_requester.clone(),
            }),
            ScriptAccess::Allowed,
        ),
        CoreToolEntry::new(
            get_search_content_spec(),
            Arc::new(WebToolExecutor {
                kind: WebToolKind::GetCached,
                config,
                render_requester,
            }),
            ScriptAccess::Allowed,
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_ctx() -> WebCtx {
        WebCtx::default()
    }

    #[tokio::test]
    async fn test_exec_web_search_missing_query() {
        let ctx = test_ctx();
        let res = exec_web_search(&ctx, &json!({})).await;
        assert!(res.is_error);
        match &res.content[0] {
            ContentBlock::Text { text } => {
                assert!(text.contains("web_search requires 'query' or 'queries'"));
            }
            _ => panic!("expected text block"),
        }
    }

    #[tokio::test]
    async fn test_exec_web_search_failover_to_duckduckgo_wiremock() {
        use crate::web::providers::brave::BraveProvider;
        use crate::web::providers::duckduckgo::DuckDuckGoProvider;
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let brave_server = MockServer::start().await;
        let ddg_server = MockServer::start().await;

        // Brave fails with 429
        Mock::given(method("GET"))
            .and(path("/res/v1/web/search"))
            .respond_with(ResponseTemplate::new(429).set_body_string("Rate limited"))
            .mount(&brave_server)
            .await;

        // DuckDuckGo succeeds with HTML fixture
        let ddg_fixture = include_str!("fixtures/duckduckgo_results.html");
        Mock::given(method("GET"))
            .and(path("/html/"))
            .respond_with(ResponseTemplate::new(200).set_body_string(ddg_fixture))
            .mount(&ddg_server)
            .await;

        let providers: Vec<Arc<dyn SearchProvider>> = vec![
            Arc::new(BraveProvider::with_base_url(format!(
                "{}/res/v1/web/search",
                brave_server.uri()
            ))),
            Arc::new(DuckDuckGoProvider::with_base_url(format!(
                "{}/html/",
                ddg_server.uri()
            ))),
        ];

        let mut ctx = test_ctx();
        ctx.web.brave_api_key = Some("test-brave-key".into());
        ctx.web.default_provider = "auto".into();

        let res = exec_web_search_with_providers(
            &ctx,
            &json!({ "query": "rust programming" }),
            &providers,
        )
        .await;

        assert!(
            !res.is_error,
            "expected success via failover, got error: {:?}",
            res.content
        );
        let details = res.details.expect("details should exist");
        assert_eq!(details["provider"], "duckduckgo");
        assert_eq!(details["resultCount"], 3);
    }

    #[tokio::test]
    async fn test_exec_web_search_explicit_provider_no_failover_wiremock() {
        use crate::web::providers::brave::BraveProvider;
        use crate::web::providers::duckduckgo::DuckDuckGoProvider;
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let brave_server = MockServer::start().await;
        let ddg_server = MockServer::start().await;

        // Brave fails with 429
        Mock::given(method("GET"))
            .and(path("/res/v1/web/search"))
            .respond_with(ResponseTemplate::new(429).set_body_string("Rate limited"))
            .mount(&brave_server)
            .await;

        // DuckDuckGo must NEVER be called
        Mock::given(method("GET"))
            .and(path("/html/"))
            .respond_with(ResponseTemplate::new(200))
            .expect(0)
            .mount(&ddg_server)
            .await;

        let providers: Vec<Arc<dyn SearchProvider>> = vec![
            Arc::new(BraveProvider::with_base_url(format!(
                "{}/res/v1/web/search",
                brave_server.uri()
            ))),
            Arc::new(DuckDuckGoProvider::with_base_url(format!(
                "{}/html/",
                ddg_server.uri()
            ))),
        ];

        let mut ctx = test_ctx();
        ctx.web.brave_api_key = Some("test-brave-key".into());

        let res = exec_web_search_with_providers(
            &ctx,
            &json!({
                "query": "rust programming",
                "provider": "brave"
            }),
            &providers,
        )
        .await;

        assert!(res.is_error, "expected explicit brave error");
        match &res.content[0] {
            ContentBlock::Text { text } => {
                assert!(text.contains("[brave] error: HTTP 429"), "got: {text}");
            }
            _ => panic!("expected text block"),
        }
    }

    #[tokio::test]
    async fn test_exec_web_search_with_unknown_provider() {
        let ctx = test_ctx();
        let res = exec_web_search(
            &ctx,
            &json!({
                "query": "rust",
                "provider": "unknown_search_engine"
            }),
        )
        .await;

        assert!(res.is_error);
        match &res.content[0] {
            ContentBlock::Text { text } => {
                assert!(text.contains("Unknown provider: unknown_search_engine"));
            }
            _ => panic!("expected text block"),
        }
    }

    #[tokio::test]
    async fn test_exec_fetch_content_missing_url() {
        let ctx = test_ctx();
        let res = exec_fetch_content(&ctx, &json!({})).await;
        assert!(res.is_error);
        match &res.content[0] {
            ContentBlock::Text { text } => {
                assert_eq!(text, "fetch_content: missing `url` parameter");
            }
            _ => panic!("expected text block"),
        }
    }

    #[tokio::test]
    async fn test_exec_fetch_content_unknown_mode() {
        let ctx = test_ctx();
        let res = exec_fetch_content(
            &ctx,
            &json!({
                "url": "https://example.com",
                "mode": "invalid_mode"
            }),
        )
        .await;
        assert!(res.is_error);
        match &res.content[0] {
            ContentBlock::Text { text } => {
                assert_eq!(
                    text,
                    "fetch_content: unknown mode `invalid_mode` (expected \"readable\" or \"raw\")"
                );
            }
            _ => panic!("expected text block"),
        }
    }

    #[tokio::test]
    async fn test_exec_fetch_content_head_truncation_and_get_search_content() {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        // Construct article body > 500 chars
        let long_para = "A".repeat(800);
        let html = format!(
            "<html><head><title>Long Document</title></head><body><article><p>{}</p></article></body></html>",
            long_para
        );

        Mock::given(method("GET"))
            .and(path("/long"))
            .respond_with(ResponseTemplate::new(200).set_body_string(html))
            .mount(&server)
            .await;

        let ctx = test_ctx();
        let url = format!("{}/long", server.uri());
        // max_chars clamped to min 200
        let res = exec_fetch_content(
            &ctx,
            &json!({
                "url": url,
                "max_chars": 200
            }),
        )
        .await;

        assert!(
            !res.is_error,
            "fetch_content should succeed: {:?}",
            res.content
        );
        let details = res.details.expect("details should exist");
        let response_id = details["responseId"]
            .as_str()
            .expect("responseId")
            .to_string();
        assert_eq!(details["title"], "Long Document");

        let text = match &res.content[0] {
            ContentBlock::Text { text } => text.clone(),
            _ => panic!("expected text block"),
        };
        // The exact tail the model reads when the document is truncated, pinned
        // BYTE-FOR-BYTE including the parameter name. This is the sentence that
        // used to say `responseId` while `get_search_content`'s advertised schema
        // declares `"required": ["response_id"]` — a documented call its own
        // schema rejects, invisible to the #78 checker (which reads `properties`
        // only). The literal is spelled out here rather than built from
        // `RESPONSE_ID_PARAM` on purpose: a test that interpolates the same const
        // the production code interpolates is a tautology and cannot redden.
        assert!(
            text.contains("chars truncated — get_search_content with response_id "),
            "the truncation note must name the key the schema requires: {text:?}"
        );
        assert!(
            !text.contains("with responseId"),
            "the truncation note must not name the camelCase alias — `required` \
             names `response_id`, so the alias form is a schema-invalid \
             instruction: {text:?}"
        );

        // Now test get_search_content slice
        let get_res = exec_get_search_content(
            &ctx,
            &json!({
                "response_id": response_id,
                "offset": 0,
                "limit": 50
            }),
        )
        .await;
        assert!(!get_res.is_error);
        match &get_res.content[0] {
            ContentBlock::Text { text } => {
                assert_eq!(text.len(), 50);
            }
            _ => panic!("expected text block"),
        }

        // Test get_search_content find_text hit
        let find_res = exec_get_search_content(
            &ctx,
            &json!({
                "response_id": response_id,
                "find_text": "AAAA"
            }),
        )
        .await;
        assert!(!find_res.is_error);
        match &find_res.content[0] {
            ContentBlock::Text { text } => {
                assert!(text.contains("\"match\":\"AAAA\""));
            }
            _ => panic!("expected text block"),
        }

        // Test get_search_content find_text unicode case-insensitive match without panicking on length differences (e.g. Kelvin sign \u{212a})
        let cached_unicode_id = global_cache().store(
            StoredKind::Fetch,
            "Dies ist Ké und ein ÉLÉGANT Kleid.".to_string(),
            json!({}),
        );
        let kelvin_res = exec_get_search_content(
            &ctx,
            &json!({
                "response_id": cached_unicode_id,
                "find_text": "é"
            }),
        )
        .await;
        assert!(!kelvin_res.is_error);
        match &kelvin_res.content[0] {
            ContentBlock::Text { text } => {
                assert!(text.contains("\"match\":\"é\"") || text.contains("\"match\":\"É\""));
            }
            _ => panic!("expected text block"),
        }

        let accent_res = exec_get_search_content(
            &ctx,
            &json!({
                "response_id": cached_unicode_id,
                "find_text": "élégant"
            }),
        )
        .await;
        assert!(!accent_res.is_error);
        match &accent_res.content[0] {
            ContentBlock::Text { text } => {
                assert!(text.contains("ÉLÉGANT"));
            }
            _ => panic!("expected text block"),
        }

        // Test get_search_content find_text no match is success
        let no_match_res = exec_get_search_content(
            &ctx,
            &json!({
                "response_id": response_id,
                "find_text": "nonexistent_phrase_xyz"
            }),
        )
        .await;
        assert!(!no_match_res.is_error);
        match &no_match_res.content[0] {
            ContentBlock::Text { text } => {
                assert_eq!(
                    text,
                    "get_search_content: no match for \"nonexistent_phrase_xyz\""
                );
            }
            _ => panic!("expected text block"),
        }
    }

    #[tokio::test]
    async fn test_exec_get_search_content_missing_id_and_not_found() {
        let ctx = test_ctx();
        let missing = exec_get_search_content(&ctx, &json!({})).await;
        assert!(missing.is_error);
        match &missing.content[0] {
            ContentBlock::Text { text } => {
                assert_eq!(text, "get_search_content: missing `response_id` parameter");
            }
            _ => panic!("expected text block"),
        }

        let not_found = exec_get_search_content(
            &ctx,
            &json!({
                "response_id": "nonexistent_id_12345"
            }),
        )
        .await;
        assert!(not_found.is_error);
        match &not_found.content[0] {
            ContentBlock::Text { text } => {
                assert_eq!(text, "Response not found");
            }
            _ => panic!("expected text block"),
        }
    }

    struct MockRenderRequester {
        reply: Result<crate::web::RenderedPage, String>,
    }

    impl crate::web::RenderRequester for MockRenderRequester {
        fn request_render(
            &self,
            _url: &str,
            _timeout_ms: u64,
        ) -> std::pin::Pin<
            Box<dyn std::future::Future<Output = Result<crate::web::RenderedPage, String>> + Send>,
        > {
            let reply = self.reply.clone();
            Box::pin(async move { reply })
        }
    }

    #[tokio::test]
    async fn test_exec_fetch_content_escalates_to_rendered_fetch_when_blocked() {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/blocked"))
            .respond_with(
                ResponseTemplate::new(403).set_body_string("<html><body>Forbidden</body></html>"),
            )
            .mount(&server)
            .await;

        let url = format!("{}/blocked", server.uri());
        let mut ctx = test_ctx();
        let rendered_html = format!(
            "<html><head><title>Rendered Page</title></head><body><article><p>{}</p></article></body></html>",
            "word ".repeat(90)
        );
        ctx.render_requester = Some(Arc::new(MockRenderRequester {
            reply: Ok(crate::web::RenderedPage {
                html: rendered_html,
                status: 200,
                final_url: url.clone(),
            }),
        }));

        let res = exec_fetch_content(
            &ctx,
            &json!({
                "url": url,
            }),
        )
        .await;

        assert!(!res.is_error);
        let details = res.details.expect("details");
        assert_eq!(details["extractor"], "webview");
        assert_eq!(details["renderer"], "webview");
    }

    #[tokio::test]
    async fn test_exec_fetch_content_raw_mode_does_not_escalate() {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/blocked-raw"))
            .respond_with(ResponseTemplate::new(403).set_body_string("Forbidden raw"))
            .mount(&server)
            .await;

        let url = format!("{}/blocked-raw", server.uri());
        let mut ctx = test_ctx();
        ctx.render_requester = Some(Arc::new(MockRenderRequester {
            reply: Ok(crate::web::RenderedPage {
                html: "<html><body>Rendered</body></html>".into(),
                status: 200,
                final_url: url.clone(),
            }),
        }));

        let res = exec_fetch_content(
            &ctx,
            &json!({
                "url": url,
                "mode": "raw",
            }),
        )
        .await;

        assert!(!res.is_error);
        let details = res.details.expect("details");
        assert_eq!(details["extractor"], "raw");
        assert!(details.get("renderer").is_none());
    }

    #[tokio::test]
    async fn test_exec_fetch_content_escalation_failure_falls_back_to_plain_doc() {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/short"))
            .respond_with(
                ResponseTemplate::new(200).set_body_string("<html><body>Short shell</body></html>"),
            )
            .mount(&server)
            .await;

        let url = format!("{}/short", server.uri());
        let mut ctx = test_ctx();
        ctx.render_requester = Some(Arc::new(MockRenderRequester {
            reply: Err("connection timed out".into()),
        }));

        let res = exec_fetch_content(
            &ctx,
            &json!({
                "url": url,
            }),
        )
        .await;

        assert!(!res.is_error);
        let details = res.details.expect("details");
        assert_eq!(details["extractor"], "article");
        assert_eq!(
            details["rendererNote"],
            "render failed: connection timed out"
        );
        assert!(details.get("renderer").is_none());
    }

    #[tokio::test]
    async fn test_exec_web_search_content_formatting_and_cache() {
        use crate::web::providers::duckduckgo::DuckDuckGoProvider;
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let ddg_server = MockServer::start().await;
        let html_body = r#"
        <div class="result">
            <h2><a class="result__a" href="https://example.com/item1">Item One</a></h2>
            <div class="result__snippet">This is the snippet for item one.</div>
        </div>
        "#;
        Mock::given(method("GET"))
            .and(path("/html/"))
            .respond_with(ResponseTemplate::new(200).set_body_string(html_body))
            .mount(&ddg_server)
            .await;

        let providers: Vec<Arc<dyn SearchProvider>> = vec![Arc::new(
            DuckDuckGoProvider::with_base_url(format!("{}/html/", ddg_server.uri())),
        )];

        let mut ctx = test_ctx();
        ctx.web.default_provider = "duckduckgo".into();

        let res =
            exec_web_search_with_providers(&ctx, &json!({ "query": "test query" }), &providers)
                .await;

        assert!(!res.is_error);
        let text = match &res.content[0] {
            ContentBlock::Text { text } => text.clone(),
            _ => panic!("expected text block"),
        };

        let details = res.details.expect("details should exist");
        // The `details` envelope keeps its camelCase `responseId` key (the UI's
        // output contract, not a parameter the model sends) — see
        // `RESPONSE_ID_PARAM`'s doc for why only the model-facing SPELLING moved.
        let response_id = details["responseId"]
            .as_str()
            .expect("responseId")
            .to_string();

        // Check model text contains markdown link, snippet, and the cache handle
        // (the VALUE; the key naming it is the snake_case one the schema requires).
        assert!(text.contains("[Item One](https://example.com/item1)"));
        assert!(text.contains("This is the snippet for item one."));
        assert!(text.contains(&response_id));

        // Check cache contains the exact same text
        let cached = global_cache()
            .get(&response_id)
            .expect("cached item exists");
        assert_eq!(cached.content, text);
    }

    #[tokio::test]
    async fn test_exec_fetch_content_render_cancellation() {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/slow-render"))
            .respond_with(ResponseTemplate::new(403).set_body_string("Forbidden"))
            .mount(&server)
            .await;

        struct HangingRenderRequester;
        impl crate::web::RenderRequester for HangingRenderRequester {
            fn request_render(
                &self,
                _url: &str,
                _timeout_ms: u64,
            ) -> std::pin::Pin<
                Box<
                    dyn std::future::Future<Output = Result<crate::web::RenderedPage, String>>
                        + Send,
                >,
            > {
                Box::pin(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                    Err("timeout".into())
                })
            }
        }

        let url = format!("{}/slow-render", server.uri());
        let mut ctx = test_ctx();
        ctx.render_requester = Some(Arc::new(HangingRenderRequester));

        // Pre-cancel the context token
        ctx.cancel.cancel();

        let res = exec_fetch_content(
            &ctx,
            &json!({
                "url": url,
            }),
        )
        .await;

        assert!(res.is_error);
        match &res.content[0] {
            ContentBlock::Text { text } => {
                assert!(text.contains("cancelled"));
            }
            _ => panic!("expected text block"),
        }
    }
}
