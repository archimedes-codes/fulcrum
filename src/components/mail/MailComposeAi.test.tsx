import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from "@testing-library/react";
import type {
  ComposeAssistEvent,
  ComposeAssistRequest,
  MailAccount,
  MailIdentity,
  ProviderConfig,
} from "@/lib/tauri";

vi.mock("@/lib/tauri", async () => {
  const actual =
    await vi.importActual<typeof import("@/lib/tauri")>("@/lib/tauri");
  return {
    ...actual,
    mailComposeAssist: vi.fn(),
    mailCancelComposeAssist: vi.fn(),
    mailSaveSettings: vi.fn(),
    mailSaveDraft: vi.fn(),
    mailDeleteDraft: vi.fn(),
    mailQueueSend: vi.fn(),
    mailUploadAttachment: vi.fn(),
  };
});

import {
  mailCancelComposeAssist,
  mailComposeAssist,
  mailSaveDraft,
  mailSaveSettings,
} from "@/lib/tauri";
import { useAppMode } from "@/store/appMode";
import { useMail } from "@/store/mail";
import { defaultMailSettings } from "@/store/mailOptimistic";
import { resetStores } from "@/test/resetStores";
import MailComposer from "./MailComposer";
import { resolveMailAiProviderHost } from "./useComposeAi";

const ACCOUNT_1: MailAccount = {
  id: "acc_1",
  provider: "fastmailJmap",
  authKind: "oauth",
  email: "alice@fastmail.com",
  displayName: "Alice",
  jmapAccountId: "u1",
  status: "idle",
  lastError: null,
  lastSyncedAt: 1_700_000_000_000,
  credentialBackend: "keyring",
};

const IDENTITY_1: MailIdentity = {
  id: "id_1",
  accountId: "acc_1",
  name: "Alice",
  email: "alice@fastmail.com",
  replyTo: [],
  textSignature: "",
  htmlSignature: "",
  mayDelete: false,
};

function seedComposer(overrides: {
  inReplyTo?: string | null;
  threadId?: string | null;
  textBody?: string;
  subject?: string;
} = {}) {
  useMail.setState({
    accounts: [ACCOUNT_1],
    activeAccountId: "acc_1",
    identities: [IDENTITY_1],
    settings: defaultMailSettings(),
  });
  useMail.getState().openComposer({
    accountId: "acc_1",
    identityId: "id_1",
    inReplyTo: overrides.inReplyTo ?? null,
    threadId: overrides.threadId ?? null,
    to: [{ name: "Bob", email: "bob@example.com" }],
    subject: overrides.subject ?? "Quarterly update",
    textBody: overrides.textBody ?? "",
  });
}

describe("MailComposer AI flyout", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetStores();
    vi.mocked(mailSaveSettings).mockResolvedValue(undefined);
    vi.mocked(mailCancelComposeAssist).mockResolvedValue(undefined);
  });

  afterEach(() => {
    cleanup();
  });

  it("shows Reply… only when replying, and lists the other 8 actions on new messages", () => {
    seedComposer({ inReplyTo: null });
    render(<MailComposer />);

    fireEvent.click(screen.getByTestId("mail-composer-ai-trigger"));
    const menu = screen.getByTestId("mail-composer-ai-menu");

    expect(within(menu).queryByRole("menuitem", { name: "Reply…" })).toBeNull();
    for (const label of [
      "Write…",
      "Improve",
      "Fix grammar",
      "Shorten",
      "Expand",
      "Change tone…",
      "Translate to…",
      "Ask…",
    ]) {
      expect(within(menu).getByRole("menuitem", { name: label })).toBeTruthy();
    }

    cleanup();
    seedComposer({ inReplyTo: "<msg-1@example.com>", threadId: "T_1" });
    render(<MailComposer />);
    fireEvent.click(screen.getByTestId("mail-composer-ai-trigger"));
    expect(
      within(screen.getByTestId("mail-composer-ai-menu")).getByRole(
        "menuitem",
        { name: "Reply…" },
      ),
    ).toBeTruthy();
  });

  it("⌘J inside composer opens the AI menu", () => {
    seedComposer({ textBody: "Draft text" });
    render(<MailComposer />);

    const body = screen.getByLabelText("Message");
    body.focus();
    fireEvent.keyDown(body, { key: "j", metaKey: true });

    expect(screen.getByTestId("mail-composer-ai-menu")).toBeTruthy();
  });

  it("streams deltas live, applies with Insert/Replace without dirtying before apply, and supports Undo AI edit", async () => {
    let emit: ((event: ComposeAssistEvent) => void) | null = null;
    vi.mocked(mailComposeAssist).mockImplementation(async (_req, onEvent) => {
      emit = onEvent;
    });

    seedComposer({ textBody: "" });
    render(<MailComposer />);

    fireEvent.click(screen.getByTestId("mail-composer-ai-trigger"));
    fireEvent.click(screen.getByRole("menuitem", { name: "Write…" }));

    const input = screen.getByLabelText("Write");
    fireEvent.change(input, { target: { value: "Ask Bob about Friday" } });
    fireEvent.click(screen.getByRole("button", { name: "Go" }));

    expect(mailComposeAssist).toHaveBeenCalledTimes(1);
    const req = vi.mocked(mailComposeAssist).mock
      .calls[0]![0] as ComposeAssistRequest;
    expect(req.action).toEqual({
      kind: "write",
      instruction: "Ask Bob about Friday",
    });

    // While running, Insert is disabled and draft has not been dirtied/saved.
    expect(screen.getByText("Thinking…")).toBeTruthy();
    expect(
      (screen.getByRole("button", { name: "Insert" }) as HTMLButtonElement)
        .disabled,
    ).toBe(true);
    expect(mailSaveDraft).not.toHaveBeenCalled();

    act(() => {
      emit!({ kind: "voiceUsed", count: 4 });
      emit!({ kind: "delta", text: "Hi Bob, " });
      emit!({ kind: "delta", text: "are we still on for Friday?" });
    });

    expect(screen.getByText("· like 4 of your emails")).toBeTruthy();
    expect(screen.getByTestId("mail-compose-ai-output").textContent).toBe(
      "Hi Bob, are we still on for Friday?",
    );
    expect((screen.getByLabelText("Message") as HTMLTextAreaElement).value).toBe(
      "",
    );

    act(() => {
      emit!({
        kind: "done",
        text: "Hi Bob, are we still on for Friday?",
        cut: false,
        modelUsed: "openai/gpt-4o-mini",
      });
    });

    const insertBtn = screen.getByRole("button", {
      name: "Insert",
    }) as HTMLButtonElement;
    expect(insertBtn.disabled).toBe(false);
    fireEvent.click(insertBtn);

    expect((screen.getByLabelText("Message") as HTMLTextAreaElement).value).toBe(
      "Hi Bob, are we still on for Friday?",
    );
    expect(screen.queryByTestId("mail-compose-ai-card")).toBeNull();

    // 1-step Undo AI edit restores previous body.
    fireEvent.click(screen.getByTestId("mail-compose-ai-undo"));
    expect((screen.getByLabelText("Message") as HTMLTextAreaElement).value).toBe(
      "",
    );
    expect(screen.queryByTestId("mail-compose-ai-undo")).toBeNull();
  });

  it("supports Reply… quick chips", () => {
    vi.mocked(mailComposeAssist).mockResolvedValue(undefined);
    seedComposer({
      inReplyTo: "<msg-1@example.com>",
      threadId: "T_1",
      textBody: "",
    });
    render(<MailComposer />);

    fireEvent.click(screen.getByTestId("mail-composer-ai-trigger"));
    fireEvent.click(screen.getByRole("menuitem", { name: "Reply…" }));
    fireEvent.click(screen.getByRole("button", { name: "Decline politely" }));

    expect(mailComposeAssist).toHaveBeenCalledTimes(1);
    expect(vi.mocked(mailComposeAssist).mock.calls[0]![0].action).toEqual({
      kind: "reply",
      instruction: "Decline politely",
    });
  });

  it("supports Change tone… and Translate to… with free-text fallback and persists lastTranslateLanguage", () => {
    vi.mocked(mailComposeAssist).mockResolvedValue(undefined);
    seedComposer({ textBody: "Hello team, please review this doc." });
    render(<MailComposer />);

    // Change tone…
    fireEvent.click(screen.getByTestId("mail-composer-ai-trigger"));
    fireEvent.click(screen.getByRole("menuitem", { name: "Change tone…" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "More direct" }));

    expect(vi.mocked(mailComposeAssist).mock.calls[0]![0].action).toEqual({
      kind: "changeTone",
      tone: "moreDirect",
    });

    // Translate to… with free-text fallback
    fireEvent.click(screen.getByTestId("mail-composer-ai-trigger"));
    fireEvent.click(screen.getByRole("menuitem", { name: "Translate to…" }));
    fireEvent.change(screen.getByLabelText("Language"), {
      target: { value: "Esperanto" },
    });
    fireEvent.click(
      screen.getByRole("menuitem", { name: "Translate to “Esperanto”" }),
    );

    expect(vi.mocked(mailComposeAssist).mock.calls[1]![0].action).toEqual({
      kind: "translate",
      language: "Esperanto",
    });
    expect(mailSaveSettings).toHaveBeenCalledWith(
      expect.objectContaining({ lastTranslateLanguage: "Esperanto" }),
    );
  });

  it("Stop cancels the active request and preserves partial text", () => {
    let emit: ((event: ComposeAssistEvent) => void) | null = null;
    vi.mocked(mailComposeAssist).mockImplementation(async (_req, onEvent) => {
      emit = onEvent;
    });

    seedComposer({ textBody: "Original text to improve." });
    render(<MailComposer />);

    fireEvent.click(screen.getByTestId("mail-composer-ai-trigger"));
    fireEvent.click(screen.getByRole("menuitem", { name: "Improve" }));

    const requestId = vi.mocked(mailComposeAssist).mock.calls[0]![0].requestId;
    act(() => {
      emit!({ kind: "delta", text: "Improved draft so far" });
    });

    fireEvent.click(screen.getByRole("button", { name: "Stop" }));

    expect(mailCancelComposeAssist).toHaveBeenCalledWith(requestId);
    expect(screen.getByTestId("mail-compose-ai-output").textContent).toBe(
      "Improved draft so far",
    );
    expect(screen.getByText("Stopped.")).toBeTruthy();
  });

  it("shows amber warning on cut: true with Change limit button and still allows Replace", () => {
    let emit: ((event: ComposeAssistEvent) => void) | null = null;
    vi.mocked(mailComposeAssist).mockImplementation(async (_req, onEvent) => {
      emit = onEvent;
    });

    seedComposer({ textBody: "Original text to shorten." });
    render(<MailComposer />);

    fireEvent.click(screen.getByTestId("mail-composer-ai-trigger"));
    fireEvent.click(screen.getByRole("menuitem", { name: "Shorten" }));

    act(() => {
      emit!({
        kind: "done",
        text: "Shortened partial...",
        cut: true,
        modelUsed: "openai/gpt-4o-mini",
      });
    });

    expect(screen.getByTestId("mail-compose-ai-cut-warning")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Change limit" }));
    expect(useAppMode.getState().pendingSettingsSection).toBe("models");

    fireEvent.click(screen.getByRole("button", { name: "Replace" }));
    expect((screen.getByLabelText("Message") as HTMLTextAreaElement).value).toBe(
      "Shortened partial...",
    );
  });

  it("focuses the AI card automatically so Enter applies and Escape discards on done without clicking inside", () => {
    let emit: ((event: ComposeAssistEvent) => void) | null = null;
    vi.mocked(mailComposeAssist).mockImplementation(async (_req, onEvent) => {
      emit = onEvent;
    });

    seedComposer({ textBody: "Draft to polish." });
    render(<MailComposer />);

    // Enter applies on done without clicking inside the card first.
    fireEvent.click(screen.getByTestId("mail-composer-ai-trigger"));
    fireEvent.click(screen.getByRole("menuitem", { name: "Improve" }));
    act(() => {
      emit!({
        kind: "done",
        text: "Polished draft.",
        cut: false,
        modelUsed: "openai/gpt-4o-mini",
      });
    });

    const card = screen.getByTestId("mail-compose-ai-card");
    expect(document.activeElement).toBe(card);
    fireEvent.keyDown(document.activeElement!, { key: "Enter" });
    expect((screen.getByLabelText("Message") as HTMLTextAreaElement).value).toBe(
      "Polished draft.",
    );
    expect(screen.queryByTestId("mail-compose-ai-card")).toBeNull();

    // Escape discards on done without clicking inside the card first.
    fireEvent.click(screen.getByTestId("mail-composer-ai-trigger"));
    fireEvent.click(screen.getByRole("menuitem", { name: "Shorten" }));
    act(() => {
      emit!({
        kind: "done",
        text: "Short.",
        cut: false,
        modelUsed: "openai/gpt-4o-mini",
      });
    });

    const card2 = screen.getByTestId("mail-compose-ai-card");
    expect(document.activeElement).toBe(card2);
    fireEvent.keyDown(document.activeElement!, { key: "Escape" });
    expect(screen.queryByTestId("mail-compose-ai-card")).toBeNull();
    expect((screen.getByLabelText("Message") as HTMLTextAreaElement).value).toBe(
      "Polished draft.",
    );
  });

  it("resolveMailAiProviderHost fails closed for unmatched/remote providers and never falls back to a local providers[0]", () => {
    const localOllama: ProviderConfig = {
      id: "ollama",
      name: "Ollama",
      baseUrl: "http://localhost:11434/v1",
      api: "openai-completions",
      apiKey: "",
    };
    const bindAll: ProviderConfig = {
      id: "bindall",
      name: "Bind All",
      baseUrl: "http://0.0.0.0:11434/v1",
      api: "openai-completions",
      apiKey: "",
    };
    const ipv4Loopback: ProviderConfig = {
      id: "local-ip",
      name: "Local IP",
      baseUrl: "http://127.0.0.1:1234/v1",
      api: "openai-completions",
      apiKey: "",
    };
    const ipv6Loopback: ProviderConfig = {
      id: "local-v6",
      name: "Local V6",
      baseUrl: "http://[::1]:8080/v1",
      api: "openai-completions",
      apiKey: "",
    };

    // Unmatched explicit provider/model must NOT fall back to local providers[0].
    expect(
      resolveMailAiProviderHost("openai/gpt-4o-mini", [localOllama]),
    ).toEqual({
      host: "openai",
      hostname: "openai",
      isLoopback: false,
      providerName: "openai",
    });

    // Bare model ID resolved through catalog must also fail closed if provider is unconfigured.
    expect(
      resolveMailAiProviderHost(
        "gpt-4o-mini",
        [localOllama],
        [{ id: "gpt-4o-mini", provider: "openai" }],
      ),
    ).toEqual({
      host: "openai",
      hostname: "openai",
      isLoopback: false,
      providerName: "openai",
    });

    // 0.0.0.0 is NOT loopback; localhost, 127.x.y.z, and [::1] ARE loopback.
    expect(
      resolveMailAiProviderHost("bindall/llama3", [bindAll])?.isLoopback,
    ).toBe(false);
    expect(
      resolveMailAiProviderHost("ollama/llama3", [localOllama])?.isLoopback,
    ).toBe(true);
    expect(
      resolveMailAiProviderHost("local-ip/llama3", [ipv4Loopback])?.isLoopback,
    ).toBe(true);
    expect(
      resolveMailAiProviderHost("local-v6/llama3", [ipv6Loopback])?.isLoopback,
    ).toBe(true);
  });
});
