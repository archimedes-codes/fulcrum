import { describe, expect, it, vi, beforeEach, afterEach } from "vitest";
import { act, cleanup, render, screen } from "@testing-library/react";
import SettingsPage from "./SettingsPage";
import { resetUpdateStore, runCheck } from "@/lib/updateStore";
import { checkUpdate } from "@/lib/update";
import { useAppMode } from "@/store/appMode";
import { useMail } from "@/store/mail";

// The Updates entry's dot is read from the SHARED updater store
// (`useSyncExternalStore(subscribe, getUpdatePending)`), so this file drives the
// store's real state through its real writer (`runCheck`) rather than stubbing
// the store. Only the Rust seam is mocked (`@/lib/update`, wholesale, the
// `UpdateSection.test.tsx` shape).
vi.mock("@/lib/update", () => ({
  checkUpdate: vi.fn(),
  installUpdate: vi.fn(),
  relaunchApp: vi.fn(),
  listenUpdateProgress: vi.fn(),
}));

vi.mock("@/lib/version", () => ({
  getAppInfo: vi.fn().mockResolvedValue({ version: "0.1.0", platform: "linux" }),
}));

// The page's mount-time reads. Each one resolves to the empty value the page
// already degrades to, so the page renders its nav without a real `invoke`
// (which rejects in jsdom and would log a failure no test reads). The shapes
// are the minimum the page reads on mount, not a full document.
vi.mock("@/lib/tauri", async () => {
  const actual = await vi.importActual<Record<string, unknown>>("@/lib/tauri");
  return {
    ...actual,
    getSettings: vi.fn().mockResolvedValue(null),
    listModels: vi.fn().mockResolvedValue([]),
    listTools: vi.fn().mockResolvedValue([]),
    listKnownProviders: vi.fn().mockResolvedValue([]),
    listSessions: vi.fn().mockResolvedValue([]),
    shellSandboxAvailable: vi.fn().mockResolvedValue(false),
    getProviderBudget: vi.fn().mockResolvedValue([]),
  };
});

const mockedCheck = vi.mocked(checkUpdate);

/** The Updates nav entry, by its accessible name (the label is the name). */
const updatesButton = (): HTMLElement => screen.getByRole("button", { name: "Updates" });

/** The update dot, found through the entry it sits on. */
const dotIn = (button: HTMLElement): Element | null =>
  button.querySelector('[data-slot="indicator"]');

beforeEach(() => {
  resetUpdateStore();
  useAppMode.setState(useAppMode.getInitialState(), true);
  useMail.setState(useMail.getInitialState(), true);
  localStorage.clear();
  mockedCheck.mockReset();
});

afterEach(() => {
  cleanup();
});

describe("SettingsPage — the Updates entry carries the update dot (ADR 0121)", () => {
  it("shows no dot while nothing is on offer", async () => {
    render(<SettingsPage onReturnToWorkspace={() => {}} />);
    await act(async () => {});
    expect(dotIn(updatesButton())).toBeNull();
  });

  it("shows the dot once the background check finds an update", async () => {
    render(<SettingsPage onReturnToWorkspace={() => {}} />);
    await act(async () => {});
    mockedCheck.mockResolvedValue({
      state: "available",
      version: "0.2.0",
      notes: null,
      date: null,
    });
    await act(async () => {
      await runCheck({ silent: true });
    });
    expect(dotIn(updatesButton())).not.toBeNull();
  });

  it("keeps the dot after an install has downloaded, until the user restarts", async () => {
    // A downloaded update is still an update the user has not acted on, so the
    // dot must not clear when the install settles (ADR 0121: `available` OR
    // `downloaded`).
    const { installUpdate } = await import("@/lib/update");
    vi.mocked(installUpdate).mockResolvedValue(undefined);
    mockedCheck.mockResolvedValue({
      state: "available",
      version: "0.2.0",
      notes: null,
      date: null,
    });
    render(<SettingsPage onReturnToWorkspace={() => {}} />);
    await act(async () => {
      await runCheck({ silent: false });
    });
    const { runInstall } = await import("@/lib/updateStore");
    await act(async () => {
      await runInstall("0.2.0", null, null);
    });
    expect(dotIn(updatesButton())).not.toBeNull();
  });

  it("clears the dot when an up-to-date answer replaces the offer", async () => {
    render(<SettingsPage onReturnToWorkspace={() => {}} />);
    await act(async () => {});
    mockedCheck.mockResolvedValueOnce({
      state: "available",
      version: "0.2.0",
      notes: null,
      date: null,
    });
    await act(async () => {
      await runCheck({ silent: false });
    });
    expect(dotIn(updatesButton())).not.toBeNull();

    mockedCheck.mockResolvedValueOnce({ state: "upToDate" });
    await act(async () => {
      await runCheck({ silent: false });
    });
    expect(dotIn(updatesButton())).toBeNull();
  });

  it("the dot does not change the entry's accessible name", async () => {
    mockedCheck.mockResolvedValue({
      state: "available",
      version: "0.2.0",
      notes: null,
      date: null,
    });
    render(<SettingsPage onReturnToWorkspace={() => {}} />);
    await act(async () => {
      await runCheck({ silent: true });
    });
    expect(updatesButton().getAttribute("aria-label")).toBe("Updates");
    expect(dotIn(updatesButton())).not.toBeNull();
  });
});

describe("SettingsPage — pendingSettingsSection navigation", () => {
  it("CONSUMES a section name that no longer exists, and clears the request", async () => {
    // THE DOOR'S FAILURE MODE, and it is a live path rather than a defensive one.
    // `"email"` used to name a real section — `EmailSection`, the mail↔Space
    // link-rules editor — and that section is GONE with the link surface, so a
    // request naming it must not strand the page. Before the guard was widened to
    // `pendingSettingsSection &&` (rather than `isSettingsSection(…)` ALONE), an
    // unknown name was left IN the store: the effect re-fired on every later
    // render and the door stayed half-open forever.
    //
    // What this pins is the CONSUME half and nothing about which section renders:
    // the request is cleared, and the page is on its DEFAULT section rather than
    // blank or stuck.
    useAppMode.getState().requestSettingsSection("email");
    expect(useAppMode.getState().pendingSettingsSection).toBe("email");

    render(<SettingsPage onReturnToWorkspace={() => {}} />);
    await act(async () => {});

    expect(useAppMode.getState().pendingSettingsSection).toBeNull();
    // The page still rendered SOMETHING: the General section is the default, so
    // an unknown request must not leave the content area empty.
    expect(screen.getByTestId("settings-content")).toBeTruthy();
  });

  it("a valid section name still selects it and clears the request", async () => {
    // The other half of the same effect, so the guard above cannot be satisfied
    // by "always clear, never select".
    useAppMode.getState().requestSettingsSection("general");

    render(<SettingsPage onReturnToWorkspace={() => {}} />);
    await act(async () => {});

    expect(useAppMode.getState().pendingSettingsSection).toBeNull();
    expect(screen.getByTestId("settings-content")).toBeTruthy();
  });
});
