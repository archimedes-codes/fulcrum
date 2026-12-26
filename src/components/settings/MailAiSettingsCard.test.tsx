import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react";
import type { ModelDto, ProviderConfig } from "@/lib/tauri";

vi.mock("@/lib/tauri", async () => {
  const actual =
    await vi.importActual<typeof import("@/lib/tauri")>("@/lib/tauri");
  return {
    ...actual,
    mailTestAiWriting: vi.fn(),
    mailSaveSettings: vi.fn(),
  };
});

import { mailSaveSettings, mailTestAiWriting } from "@/lib/tauri";
import { useMail } from "@/store/mail";
import { defaultMailSettings } from "@/store/mailOptimistic";
import { resetStores } from "@/test/resetStores";
import { MailAiSettingsCard } from "./MailAiSettingsCard";

const LOCAL_PROVIDER: ProviderConfig = {
  id: "ollama",
  name: "Ollama",
  baseUrl: "http://127.0.0.1:11434/v1",
  apiKey: "",
  api: "openai-completions",
  keyUrl: null,
};

const REMOTE_PROVIDER: ProviderConfig = {
  id: "openai",
  name: "OpenAI",
  baseUrl: "https://api.openai.com/v1",
  apiKey: "sk-test",
  api: "openai-responses",
  keyUrl: null,
};

const MODELS: ModelDto[] = [
  {
    id: "llama3.2",
    provider: "ollama",
    contextWindow: 128_000,
    supportsThinking: false,
    thinkingLevels: [],
    supportsTools: true,
    selectable: true,
  },
  {
    id: "gpt-4o-mini",
    provider: "openai",
    contextWindow: 128_000,
    supportsThinking: false,
    thinkingLevels: [],
    supportsTools: true,
    selectable: true,
  },
];

describe("MailAiSettingsCard", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetStores();
    vi.mocked(mailSaveSettings).mockResolvedValue(undefined);
    useMail.setState({ settings: defaultMailSettings() });
  });

  afterEach(() => {
    cleanup();
  });

  it("updates answerTokenLimit via segmented buttons", () => {
    render(
      <MailAiSettingsCard
        models={MODELS}
        providers={[LOCAL_PROVIDER, REMOTE_PROVIDER]}
      />,
    );

    const btn20k = screen.getByRole("button", { name: "20,000" });
    fireEvent.click(btn20k);

    expect(mailSaveSettings).toHaveBeenCalledWith(
      expect.objectContaining({ answerTokenLimit: 20_000 }),
    );
  });

  it("toggles Write like me and renders loopback vs remote locality caption", () => {
    useMail.setState({
      settings: {
        ...defaultMailSettings(),
        mailAiModel: "ollama/llama3.2",
      },
    });
    const { rerender } = render(
      <MailAiSettingsCard
        models={MODELS}
        providers={[LOCAL_PROVIDER, REMOTE_PROVIDER]}
      />,
    );

    expect(
      screen.getByText(/Stays on this device \(127\.0\.0\.1:11434\)/),
    ).toBeTruthy();

    fireEvent.click(screen.getByRole("switch", { name: "Write like me" }));
    expect(mailSaveSettings).toHaveBeenCalledWith(
      expect.objectContaining({ writeLikeMe: true }),
    );

    useMail.setState({
      settings: {
        ...defaultMailSettings(),
        mailAiModel: "openai/gpt-4o-mini",
      },
    });
    rerender(
      <MailAiSettingsCard
        models={MODELS}
        providers={[LOCAL_PROVIDER, REMOTE_PROVIDER]}
      />,
    );
    expect(
      screen.getByText(/Sent to api\.openai\.com with your request/),
    ).toBeTruthy();
  });

  it("runs Try it and displays success and error results", async () => {
    useMail.setState({
      settings: {
        ...defaultMailSettings(),
        mailAiModel: "openai/gpt-4o-mini",
      },
    });
    vi.mocked(mailTestAiWriting).mockResolvedValueOnce({
      fixedText: "Hello, let's meet tomorrow.",
      modelUsed: "openai/gpt-4o-mini",
      cut: false,
    });

    render(
      <MailAiSettingsCard
        models={MODELS}
        providers={[LOCAL_PROVIDER, REMOTE_PROVIDER]}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "Try" }));
    expect(mailTestAiWriting).toHaveBeenCalledWith("openai/gpt-4o-mini");

    await waitFor(() => {
      expect(screen.getByTestId("mail-ai-try-result").textContent).toContain(
        "It works:",
      );
    });
    expect(screen.getByTestId("mail-ai-try-result").textContent).toContain(
      "Hello, let's meet tomorrow.",
    );

    vi.mocked(mailTestAiWriting).mockRejectedValueOnce(
      new Error("Provider unreachable"),
    );
    fireEvent.click(screen.getByRole("button", { name: "Try" }));

    await waitFor(() => {
      expect(screen.getByTestId("mail-ai-try-error").textContent).toContain(
        "Provider unreachable",
      );
    });
  });

  it("renders Mail AI model picker with Default model option and How it works info card", () => {
    render(
      <MailAiSettingsCard
        models={MODELS}
        providers={[LOCAL_PROVIDER, REMOTE_PROVIDER]}
      />,
    );

    expect(screen.getByLabelText("Mail AI model")).toBeTruthy();
    expect(screen.getByText("How it works")).toBeTruthy();
    expect(
      screen.getByText(/Fulcrum's agent can never send email/),
    ).toBeTruthy();
  });
});
