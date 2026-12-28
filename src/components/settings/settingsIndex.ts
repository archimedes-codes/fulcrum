import type { SettingsSection } from "./SettingsSidebar";

export interface SettingsSearchContext {
  platform: string | null;
}

export interface SettingsIndexEntry {
  /** Matches `[data-setting-id="..."]` in the rendered section. */
  id: string;
  section: SettingsSection;
  sectionLabel: string;
  label: string;
  description: string;
  keywords: readonly string[];
  /** Optional platform/environment availability predicate. */
  available?: (ctx: SettingsSearchContext) => boolean;
}

const SECTION_ORDER: Record<SettingsSection, number> = {
  general: 0,
  accounts: 1,
  appearance: 2,
  reading: 3,
  composing: 4,
  notifications: 5,
  "smart-views": 6,
  privacy: 7,
  shortcuts: 8,
  models: 9,
  mcp: 10,
  "web-search": 11,
  updates: 12,
};

export const SETTINGS_INDEX: readonly SettingsIndexEntry[] = [
  // General
  {
    id: "general.start-at-login",
    section: "general",
    sectionLabel: "General",
    label: "Start at login",
    description: "Start Fulcrum automatically when you log in to your computer.",
    keywords: ["autostart", "startup", "boot", "launch", "login"],
  },
  {
    id: "general.close-to-tray",
    section: "general",
    sectionLabel: "General",
    label: "Hide to tray instead of quitting",
    description: "Closing the window hides it to the system tray instead of quitting.",
    keywords: ["tray", "minimize", "close", "quit", "background"],
  },
  {
    id: "general.swipe-right",
    section: "general",
    sectionLabel: "General",
    label: "Swipe right",
    description: "Action triggered when swiping right on a conversation row.",
    keywords: ["swipe", "gesture", "trackpad", "archive", "snooze", "triage"],
  },
  {
    id: "general.swipe-left",
    section: "general",
    sectionLabel: "General",
    label: "Swipe left",
    description: "Action triggered when swiping left on a conversation row.",
    keywords: ["swipe", "gesture", "trackpad", "snooze", "trash", "triage"],
  },
  {
    id: "general.swipe-left-full",
    section: "general",
    sectionLabel: "General",
    label: "Full swipe left",
    description: "Action triggered on a long swipe left across a conversation row.",
    keywords: ["swipe", "gesture", "full swipe", "trash", "delete"],
  },
  {
    id: "general.swipe-mouse",
    section: "general",
    sectionLabel: "General",
    label: "Mouse drag swipe",
    description: "Allow horizontal mouse dragging on conversation rows to trigger swipe actions.",
    keywords: ["swipe", "mouse", "drag", "pointer"],
  },
  {
    id: "general.onboarding",
    section: "general",
    sectionLabel: "General",
    label: "Onboarding",
    description: "Re-run the guided setup flow.",
    keywords: ["setup", "wizard", "first run", "welcome"],
  },
  {
    id: "general.linux-compat",
    section: "general",
    sectionLabel: "General",
    label: "Linux compatibility",
    description: "Display backend, WebKit renderer, and compositing workarounds for Linux.",
    keywords: ["linux", "wayland", "x11", "xwayland", "webkit", "dmabuf", "gpu", "compositing"],
    available: ({ platform }) => platform === "linux",
  },

  // Accounts
  {
    id: "accounts.connect",
    section: "accounts",
    sectionLabel: "Accounts",
    label: "Connected accounts",
    description: "Connect Fastmail accounts with OAuth2 or an API Token, sync, or disconnect.",
    keywords: ["email", "mail", "fastmail", "oauth", "api token", "jmap", "sync", "disconnect"],
  },
  {
    id: "accounts.sync-window",
    section: "accounts",
    sectionLabel: "Accounts",
    label: "Sync history window",
    description: "How far back to sync mail locally.",
    keywords: ["sync", "history", "window", "days", "year", "all mail", "backfill"],
  },
  {
    id: "accounts.max-threads",
    section: "accounts",
    sectionLabel: "Accounts",
    label: "Max synced threads",
    description: "Maximum number of recent conversations cached locally per account.",
    keywords: ["sync", "threads", "limit", "cache", "bootstrap"],
  },
  {
    id: "accounts.blob-cache",
    section: "accounts",
    sectionLabel: "Accounts",
    label: "Attachment cache limit",
    description: "Maximum local disk space for cached email attachments.",
    keywords: ["attachments", "blob", "cache", "storage", "disk", "mb", "gb"],
  },

  // Appearance
  {
    id: "appearance.theme",
    section: "appearance",
    sectionLabel: "Appearance",
    label: "Theme",
    description: "Choose System, Dark, or Light mode.",
    keywords: ["dark", "light", "system", "mode", "color"],
  },
  {
    id: "appearance.palette",
    section: "appearance",
    sectionLabel: "Appearance",
    label: "Palette",
    description: "Choose the color palette the app wears.",
    keywords: ["colors", "dracula", "everforest", "rose pine", "ayu", "theme"],
  },
  {
    id: "appearance.font-size",
    section: "appearance",
    sectionLabel: "Appearance",
    label: "Font size",
    description: "The UI base font size (12–20px).",
    keywords: ["text", "size", "zoom", "scale", "typography"],
  },
  {
    id: "appearance.ui-font",
    section: "appearance",
    sectionLabel: "Appearance",
    label: "UI font",
    description: "Font family used for the interface.",
    keywords: ["font", "typeface", "sans", "serif", "noto", "roboto"],
  },
  {
    id: "appearance.code-font",
    section: "appearance",
    sectionLabel: "Appearance",
    label: "Code font",
    description: "Monospace font family used for code blocks and headers.",
    keywords: ["monospace", "fira", "jetbrains", "font", "code"],
  },
  {
    id: "appearance.spinner",
    section: "appearance",
    sectionLabel: "Appearance",
    label: "Thinking spinner",
    description: "Animation shown while the AI assistant is working.",
    keywords: ["loader", "braille", "animation", "working", "busy"],
  },
  {
    id: "appearance.quick-actions",
    section: "appearance",
    sectionLabel: "Appearance",
    label: "Thread list quick actions",
    description: "Action icons shown on each conversation row in the thread list.",
    keywords: ["hover", "buttons", "archive", "star", "junk", "trash", "mark read"],
  },

  // Reading
  {
    id: "reading.mark-read-mode",
    section: "reading",
    sectionLabel: "Reading",
    label: "Mark as read",
    description: "Mark conversations as read immediately, after 2 seconds, or manually.",
    keywords: ["unread", "read", "seen", "delay", "manually", "automatically"],
  },
  {
    id: "reading.translation-model",
    section: "reading",
    sectionLabel: "Reading",
    label: "Translation model",
    description: "Optional separate model for translating email messages.",
    keywords: ["translate", "language", "llm", "model"],
  },
  {
    id: "reading.remote-images-default",
    section: "reading",
    sectionLabel: "Reading",
    label: "Load remote images by default",
    description:
      "When enabled, remote content and tracking pixels from every sender are loaded automatically.",
    keywords: [
      "images",
      "remote",
      "tracking",
      "pixels",
      "privacy",
      "automatic",
      "default",
    ],
  },
  {
    id: "reading.remote-images",
    section: "reading",
    sectionLabel: "Reading",
    label: "Allowed remote-image domains",
    description: "Sender domains permitted to load external images automatically.",
    keywords: ["images", "tracking", "pixels", "privacy", "domains", "sender"],
  },

  // Composing
  {
    id: "composing.undo-send",
    section: "composing",
    sectionLabel: "Composing",
    label: "Undo Send delay",
    description: "How long outgoing emails stay queued locally before dispatch.",
    keywords: ["send", "cancel", "outbox", "delay", "undo", "queue"],
  },
  {
    id: "composing.identities",
    section: "composing",
    sectionLabel: "Composing",
    label: "Sender identities",
    description: "From addresses and aliases synced from your connected mail accounts.",
    keywords: ["alias", "from", "address", "signature", "identity"],
  },

  // Notifications
  {
    id: "notifications.new-mail",
    section: "notifications",
    sectionLabel: "Notifications",
    label: "New mail notifications",
    description: "Show a desktop notification when new unread emails arrive in your Inbox.",
    keywords: ["desktop", "banner", "inbox", "email", "alerts"],
  },
  {
    id: "notifications.action-buttons",
    section: "notifications",
    sectionLabel: "Notifications",
    label: "Notification action buttons",
    description: "Quick-action buttons shown on single-email desktop notifications.",
    keywords: ["archive", "mark as read", "delete", "trash", "star", "junk", "buttons", "actions"],
  },
  {
    id: "notifications.attention-alerts",
    section: "notifications",
    sectionLabel: "Notifications",
    label: "Alert when the app is waiting on you",
    description: "Notify when an AI session finishes or needs your input while unfocused.",
    keywords: ["attention", "agent", "assistant", "notify", "waiting"],
  },
  {
    id: "notifications.attention-delay",
    section: "notifications",
    sectionLabel: "Notifications",
    label: "Delay before alerting",
    description: "How long a session must wait before raising an attention alert.",
    keywords: ["seconds", "countdown", "timer", "attention"],
  },
  {
    id: "notifications.attention-sound",
    section: "notifications",
    sectionLabel: "Notifications",
    label: "Alert sound",
    description: "Sound played when an alert arrives while the window is unfocused.",
    keywords: ["audio", "chime", "pop", "mute", "preview", "cue"],
  },

  // Rules & Smart Views
  {
    id: "smart-views.waiting-days",
    section: "smart-views",
    sectionLabel: "Rules & Smart Views",
    label: "Waiting for reply window",
    description: "How many days after you send a reply before an unanswered thread appears in Reminders.",
    keywords: ["reminders", "waiting", "reply", "follow up", "days", "smart views"],
  },
  {
    id: "smart-views.learn-once",
    section: "smart-views",
    sectionLabel: "Rules & Smart Views",
    label: "Learn-once AI classifier",
    description: "Classify unknown incoming senders once using your Mail AI model and save a local rule.",
    keywords: ["ai", "classifier", "learn once", "triage", "category", "rules", "automatic"],
  },
  {
    id: "smart-views.reapply",
    section: "smart-views",
    sectionLabel: "Rules & Smart Views",
    label: "Re-apply classification rules",
    description: "Re-evaluate locally cached emails against your current rules and built-in heuristics.",
    keywords: ["reapply", "reclassify", "rules", "heuristics", "smart views"],
  },
  {
    id: "smart-views.views",
    section: "smart-views",
    sectionLabel: "Rules & Smart Views",
    label: "Smart Views",
    description: "Manage dynamic sidebar views powered by local search queries.",
    keywords: ["smart views", "reminders", "notifications", "newsletters", "invitations", "queries"],
  },
  {
    id: "smart-views.rules",
    section: "smart-views",
    sectionLabel: "Rules & Smart Views",
    label: "Learned Rules",
    description: "Enable, disable, delete, or audit local sender and domain classification rules.",
    keywords: ["rules", "audit inbox", "learned", "sender", "domain", "classification"],
  },

  // Privacy & Safety
  {
    id: "privacy.safety-overview",
    section: "privacy",
    sectionLabel: "Privacy & Safety",
    label: "How Fulcrum keeps mail safe",
    description: "Draft-only AI invariant and OS keyring credential storage.",
    keywords: ["security", "send", "draft", "keyring", "prompt injection", "safety"],
  },
  {
    id: "privacy.sessions",
    section: "privacy",
    sectionLabel: "Privacy & Safety",
    label: "AI session history",
    description: "View and delete stored AI assistant sessions on disk.",
    keywords: ["history", "detached", "clear", "delete", "transcripts"],
  },
  {
    id: "privacy.permissions",
    section: "privacy",
    sectionLabel: "Privacy & Safety",
    label: "File and shell permissions",
    description: "Access posture for file reads, writes, shell execution, and path rules.",
    keywords: ["sandbox", "landlock", "rules", "allow", "deny", "bash", "policy"],
  },

  // Shortcuts
  {
    id: "shortcuts.mail-triage",
    section: "shortcuts",
    sectionLabel: "Shortcuts",
    label: "Mail triage shortcuts",
    description: "Keyboard shortcuts for navigating, archiving, snoozing, and starring mail.",
    keywords: ["keyboard", "hotkeys", "keybindings", "archive", "snooze", "compose"],
  },
  {
    id: "shortcuts.composer",
    section: "shortcuts",
    sectionLabel: "Shortcuts",
    label: "Composer shortcuts",
    description: "Keyboard shortcuts while writing or replying to a message.",
    keywords: ["send", "reply", "draft", "keyboard"],
  },
  {
    id: "shortcuts.app",
    section: "shortcuts",
    sectionLabel: "Shortcuts",
    label: "App shortcuts",
    description: "Global keyboard shortcuts for the Mail Assistant and settings search.",
    keywords: ["assistant", "search", "sidecar", "global"],
  },

  // Models
  {
    id: "models.default-model",
    section: "models",
    sectionLabel: "Models",
    label: "Default model",
    description: "The model new AI sessions start with.",
    keywords: ["llm", "ai", "provider", "claude", "gpt", "gemini"],
  },
  {
    id: "models.default-thinking",
    section: "models",
    sectionLabel: "Models",
    label: "Default thinking level",
    description: "The reasoning effort new AI sessions start with.",
    keywords: ["reasoning", "effort", "thinking", "budget"],
  },
  {
    id: "models.session-naming-enabled",
    section: "models",
    sectionLabel: "Models",
    label: "Name sessions automatically",
    description: "Generate a short title for each AI session after its first exchange.",
    keywords: ["title", "naming", "auto", "session"],
  },
  {
    id: "models.session-naming-model",
    section: "models",
    sectionLabel: "Models",
    label: "Session naming model",
    description: "Model used to write session titles.",
    keywords: ["title", "naming", "model"],
  },
  {
    id: "models.enabled-tools",
    section: "models",
    sectionLabel: "Models",
    label: "Enabled tools",
    description: "Choose which tools new AI sessions start with.",
    keywords: ["tools", "filter", "capabilities"],
  },
  {
    id: "models.mailAiModel",
    section: "models",
    sectionLabel: "Models",
    label: "Mail AI model",
    description: "Model used for composer writing help.",
    keywords: ["mail", "compose", "writing", "ai", "model", "draft"],
  },
  {
    id: "models.answerTokenLimit",
    section: "models",
    sectionLabel: "Models",
    label: "Answer length limit",
    description: "Maximum tokens generated per inline writing help response.",
    keywords: ["tokens", "limit", "length", "truncate", "compose", "ai"],
  },
  {
    id: "models.writeLikeMe",
    section: "models",
    sectionLabel: "Models",
    label: "Write like me",
    description: "Use up to 10 sent emails as style examples for writing help.",
    keywords: ["voice", "style", "tone", "sent", "examples", "compose", "ai"],
  },
  {
    id: "models.tryAiWriting",
    section: "models",
    sectionLabel: "Models",
    label: "Try it",
    description: "Run a quick grammar-fix check against your Mail AI model.",
    keywords: ["test", "check", "verify", "compose", "writing", "ai"],
  },
  {
    id: "models.providers",
    section: "models",
    sectionLabel: "Models",
    label: "Model providers",
    description: "Configure API keys, endpoints, OAuth, and external harnesses.",
    keywords: ["openai", "anthropic", "openrouter", "ollama", "litellm", "api key", "oauth"],
  },

  // MCP
  {
    id: "mcp.servers",
    section: "mcp",
    sectionLabel: "MCP",
    label: "MCP servers",
    description: "Add, test, authenticate, or disable Model Context Protocol servers.",
    keywords: ["model context protocol", "stdio", "http", "integrations", "tools"],
  },

  // Web search
  {
    id: "web-search.providers",
    section: "web-search",
    sectionLabel: "Web search",
    label: "Web search providers",
    description: "Configure Brave, Tavily, Perplexity, SearXNG, DuckDuckGo, and proxy settings.",
    keywords: ["search", "brave", "tavily", "perplexity", "searxng", "duckduckgo", "proxy", "specstream"],
  },

  // Updates
  {
    id: "updates.version",
    section: "updates",
    sectionLabel: "Updates",
    label: "Version",
    description: "The build of Fulcrum you are currently running.",
    keywords: ["about", "build", "release"],
  },
  {
    id: "updates.check",
    section: "updates",
    sectionLabel: "Updates",
    label: "Updates",
    description: "Check for new Fulcrum releases and install updates.",
    keywords: ["upgrade", "download", "release notes", "install"],
  },
  {
    id: "updates.auto-check",
    section: "updates",
    sectionLabel: "Updates",
    label: "Check for updates automatically",
    description: "Check for new releases every 12 hours in the background.",
    keywords: ["automatic", "background", "schedule", "updates"],
  },
  {
    id: "updates.diagnostics",
    section: "updates",
    sectionLabel: "Updates",
    label: "Diagnostics",
    description: "Copy a redacted summary of your app version and platform for bug reports.",
    keywords: ["debug", "bug report", "clipboard", "platform", "info"],
  },
];

/**
 * 4-tier settings search ranker:
 * - Tier 0: exact title match
 * - Tier 1: title prefix match
 * - Tier 2: all query words match in title
 * - Tier 3: all query words match across title, section, description, and keywords
 * Tie-break by sidebar section order, then original index order.
 */
export function searchSettings(
  query: string,
  ctx: SettingsSearchContext = { platform: null },
): SettingsIndexEntry[] {
  const normalized = query.trim().toLowerCase();
  if (normalized.length === 0) return [];
  const words = normalized.split(/\s+/).filter(Boolean);

  const scored: {
    entry: SettingsIndexEntry;
    tier: number;
    sectionRank: number;
    index: number;
  }[] = [];

  for (let i = 0; i < SETTINGS_INDEX.length; i++) {
    const entry = SETTINGS_INDEX[i]!;
    if (entry.available && !entry.available(ctx)) continue;

    const title = entry.label.toLowerCase();
    let tier: number | null = null;

    if (title === normalized) {
      tier = 0;
    } else if (title.startsWith(normalized)) {
      tier = 1;
    } else if (words.every((w) => title.includes(w))) {
      tier = 2;
    } else {
      const haystack = [
        title,
        entry.sectionLabel.toLowerCase(),
        entry.description.toLowerCase(),
        ...entry.keywords.map((k) => k.toLowerCase()),
      ].join(" ");
      if (words.every((w) => haystack.includes(w))) {
        tier = 3;
      }
    }

    if (tier !== null) {
      scored.push({
        entry,
        tier,
        sectionRank: SECTION_ORDER[entry.section],
        index: i,
      });
    }
  }

  scored.sort(
    (a, b) =>
      a.tier - b.tier || a.sectionRank - b.sectionRank || a.index - b.index,
  );
  return scored.map((item) => item.entry);
}
