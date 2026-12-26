//! Built-in known-provider templates for the Settings provider picker
//! (ADR 0024).

use crate::agent::harness::WireApi;

/// A known provider template (the built-in catalog — the Settings'
/// known-providers picker's data source; ADR 0024). Seeded from the
/// ZCode builtin provider catalog (`config/provider/zcode-builtin.json`
/// `templateRules` — base URLs / key URLs / wire APIs VERBATIM; ids +
/// display names ADAPTED (see the `KNOWN_PROVIDERS` comment).
pub struct KnownProvider {
    pub id: &'static str,
    pub name: &'static str,
    pub base_url: &'static str,
    pub api: WireApi,
    pub key_url: &'static str,
}

pub const KNOWN_PROVIDERS: &[KnownProvider] = &[
    // (the 20 ZCode entries — seeded from the ZCode catalog: base URLs / key
    // URLs / wire apis VERBATIM from `templateRules`; ids + display names
    // ADAPTED — ZCode `zai-standard-api` → `zai-api`, `moonshot-kimi` →
    // `kimi`, `qwen-alibaba-model-studio-cn`/`-intl` → `alibaba-cn`/`-intl`,
    // `opencode-*-messages` → `opencode-*-anthropic`, names simplified
    // (`Z.ai Coding Plan` → `Z.ai`, `BigModel Coding Plan` → `BigModel`);
    // the order is the ZCode catalog's order with the six OpenCode entries
    // regrouped: go-chat, go-anthropic, go-responses, zen-chat,
    // zen-anthropic, zen-responses — plus Gemini and local Ollama / LM Studio)
    KnownProvider {
        id: "zai",
        name: "Z.ai",
        base_url: "https://api.z.ai/api/anthropic",
        api: WireApi::AnthropicMessages,
        key_url: "https://z.ai/manage-apikey/apikey-list",
    },
    KnownProvider {
        id: "zai-api",
        name: "Z.ai API",
        base_url: "https://api.z.ai/api/paas/v4",
        api: WireApi::OpenAiCompletions,
        key_url: "https://z.ai/manage-apikey/apikey-list",
    },
    KnownProvider {
        id: "bigmodel",
        name: "BigModel",
        base_url: "https://open.bigmodel.cn/api/anthropic",
        api: WireApi::AnthropicMessages,
        key_url: "https://bigmodel.cn/coding-plan/personal/overview",
    },
    KnownProvider {
        id: "bigmodel-api",
        name: "BigModel API",
        base_url: "https://open.bigmodel.cn/api/paas/v4",
        api: WireApi::OpenAiCompletions,
        key_url: "https://bigmodel.cn/usercenter/proj-mgmt/apikeys",
    },
    KnownProvider {
        id: "kimi",
        name: "Kimi",
        base_url: "https://api.moonshot.cn/anthropic",
        api: WireApi::AnthropicMessages,
        key_url: "https://platform.kimi.com/console/api-keys",
    },
    KnownProvider {
        id: "minimax",
        name: "MiniMax",
        base_url: "https://api.minimaxi.com/anthropic",
        api: WireApi::AnthropicMessages,
        key_url: "https://platform.minimaxi.com/console/access?tab=api-keys",
    },
    KnownProvider {
        id: "deepseek",
        name: "DeepSeek",
        base_url: "https://api.deepseek.com/anthropic",
        api: WireApi::AnthropicMessages,
        key_url: "https://platform.deepseek.com/api_keys",
    },
    KnownProvider {
        id: "alibaba-cn",
        name: "Alibaba Cloud (China)",
        base_url: "https://dashscope.aliyuncs.com/apps/anthropic",
        api: WireApi::AnthropicMessages,
        key_url: "https://bailian.console.aliyun.com/cn-beijing?tab=model",
    },
    KnownProvider {
        id: "alibaba-intl",
        name: "Alibaba Cloud (Global)",
        base_url: "https://dashscope-intl.aliyuncs.com/compatible-mode/v1",
        api: WireApi::OpenAiCompletions,
        key_url: "https://modelstudio.console.aliyun.com/ap-southeast-1?tab=dashboard",
    },
    KnownProvider {
        id: "xiaomi-mimo",
        name: "Xiaomi MiMo",
        base_url: "https://api.xiaomimimo.com/anthropic",
        api: WireApi::AnthropicMessages,
        key_url: "https://platform.xiaomimimo.com/",
    },
    KnownProvider {
        id: "openai",
        name: "OpenAI",
        base_url: "https://api.openai.com/v1",
        api: WireApi::OpenAiResponses,
        key_url: "https://platform.openai.com/api-keys",
    },
    KnownProvider {
        id: "anthropic",
        name: "Anthropic",
        base_url: "https://api.anthropic.com/v1",
        api: WireApi::AnthropicMessages,
        key_url: "https://console.anthropic.com/settings/keys",
    },
    KnownProvider {
        id: "xai",
        name: "xAI",
        base_url: "https://api.x.ai/v1",
        api: WireApi::OpenAiResponses,
        key_url: "https://console.x.ai",
    },
    KnownProvider {
        id: "openrouter",
        name: "OpenRouter",
        base_url: "https://openrouter.ai/api",
        api: WireApi::AnthropicMessages,
        key_url: "https://openrouter.ai/keys",
    },
    KnownProvider {
        id: "opencode-go-chat",
        name: "OpenCode Go (Chat)",
        base_url: "https://opencode.ai/zen/go/v1",
        api: WireApi::OpenAiCompletions,
        key_url: "https://opencode.ai/auth",
    },
    KnownProvider {
        id: "opencode-go-anthropic",
        name: "OpenCode Go (Anthropic)",
        base_url: "https://opencode.ai/zen/go/v1",
        api: WireApi::AnthropicMessages,
        key_url: "https://opencode.ai/auth",
    },
    KnownProvider {
        id: "opencode-go-responses",
        name: "OpenCode Go (Responses)",
        base_url: "https://opencode.ai/zen/go/v1",
        api: WireApi::OpenAiResponses,
        key_url: "https://opencode.ai/auth",
    },
    KnownProvider {
        id: "opencode-zen-chat",
        name: "OpenCode Zen (Chat)",
        base_url: "https://opencode.ai/zen/v1",
        api: WireApi::OpenAiCompletions,
        key_url: "https://opencode.ai/auth",
    },
    KnownProvider {
        id: "opencode-zen-anthropic",
        name: "OpenCode Zen (Anthropic)",
        base_url: "https://opencode.ai/zen/v1",
        api: WireApi::AnthropicMessages,
        key_url: "https://opencode.ai/auth",
    },
    KnownProvider {
        id: "opencode-zen-responses",
        name: "OpenCode Zen (Responses)",
        base_url: "https://opencode.ai/zen/v1",
        api: WireApi::OpenAiResponses,
        key_url: "https://opencode.ai/auth",
    },
    KnownProvider {
        id: "gemini",
        name: "Gemini",
        base_url: "https://generativelanguage.googleapis.com/v1beta/openai",
        api: WireApi::OpenAiCompletions,
        key_url: "https://aistudio.google.com/apikey",
    },
    KnownProvider {
        id: "ollama",
        name: "Ollama (Local)",
        base_url: "http://localhost:11434/v1",
        api: WireApi::OpenAiCompletions,
        key_url: "https://ollama.com",
    },
    KnownProvider {
        id: "lm-studio",
        name: "LM Studio (Local)",
        base_url: "http://localhost:1234/v1",
        api: WireApi::OpenAiCompletions,
        key_url: "https://lmstudio.ai",
    },
];
