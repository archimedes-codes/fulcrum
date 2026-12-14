/**
 * Shared module-level scaffolding for `ChatStream` tests (issue #135 §5
 * "Split Test Suite").
 *
 * Everything here was MOVED VERBATIM out of `src/components/ChatStream.test.tsx`
 * (task chatstream-decomposition-task02). Behaviour is MOVED, not improved:
 * the seed helpers mutate the real zustand stores exactly as before, the
 * interaction helpers drive the RTL queries exactly as before, and the three
 * constants keep their exact values and doc comments.
 *
 * DO NOT call `vi.mock` from this file, and DO NOT move the `vi.mock` factories
 * here: `vi.mock` hoists per module — a factory body may reference only
 * bindings whose module is BOTH free of any transitive import of the mocked
 * specifier AND imported before anything that imports it. This module imports
 * `useSettings` and `useSessions`, whose stores both import `../lib/tauri`, so
 * it HAS a transitive path INTO the mocked barrel: a factory delegated here
 * fails as 0 tests run (`Cannot access '__vi_import_N__' before
 * initialization`). The two `vi.mock` CALLS AND their factory bodies therefore
 * stay in `src/components/ChatStream.test.tsx` — which is also what keeps
 * `src/lib/tauriBarrel.test.ts`'s mock-seam pin green (it scans every
 * `.test.tsx?` file under `src/` for `vi.mock` of a `lib/tauri` module path;
 * the call text, which contains `vi.importActual`, stays in the test file).
 *
 * The only barrel binding this module needs — `listSkills` for
 * `waitForCatalog` — is INJECTED as a parameter rather than imported, so this
 * module's dependency graph stays free of `../lib/tauri`. `./fixtures` here
 * resolves to the barrel at `src/test/fixtures/index.ts`.
 */
import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import { expect, vi } from "vitest";
import type { AppSettings } from "../lib/tauri";
import { useSessions } from "../store/sessions";
import { makeSessionRow, makeSettings } from "./fixtures";

/**
 * The monospace advance as a fraction of font size, used to turn a braille
 * grid's cell count into the px the `BrailleLoader` actually occupies at
 * `fontSize={14}`. 0.6em is the conventional mono advance and the one the
 * indicator's floor is derived from — the constant lives in the test so the
 * floor is checked against an INDEPENDENT statement of the arithmetic rather
 * than against the component's own number.
 */
export const MONO_ADVANCE_EM = 0.6;

/** A full settings fixture (the spinner-style tests seed the store with it).
 *  The shared fixture — this file's 22-field literal was byte-identical to
 *  `DEFAULT_SETTINGS`, which is the drift `src/test/fixtures/settings.ts`
 *  exists to make a compile error instead of a silent copy. */
export const SETTINGS_FIXTURE: AppSettings = makeSettings();

/**
 * Seed a live session (fresh transcript) in the sessions store.
 *
 * The rows and the Space come from `src/test/fixtures` (the rolling migration)
 * — the literals they replace were byte-identical to the fixture defaults plus
 * an override, so nothing about the seeded state changed.
 */
export function seedLiveSession(): void {
  useSessions.setState({
    activeSessionId: "s1",
    sessions: [makeSessionRow({ sessionId: "s1", cwd: "/home/u/proj" })],
    historySessions: [],
    messages: { s1: [] },
    inTurn: {},
    stopReasons: {},
    closeReasons: {},
    configOptions: {},
    compacting: {},
  });
}

/**
 * Seed a STORED (non-live) session: `sessions` is empty, the session lives
 * in `historySessions` (so `isLive` is false). `capabilities` defaults to `{}`
 * (history-only); pass `{ loadSession: true }` for the resumable case.
 */
export function seedStoredSession(
  capabilities: Record<string, unknown> = {},
): void {
  useSessions.setState({
    activeSessionId: "s1",
    sessions: [],
    historySessions: [
      makeSessionRow({ sessionId: "s1", cwd: "/home/u/proj", capabilities }),
    ],
    messages: { s1: [] },
    inTurn: {},
    stopReasons: {},
    closeReasons: {},
    configOptions: {},
  });
}

/**
 * Seed a session that lives ONLY in `archivedSessions` (opened from the
 * Archived section): `sessions` and `historySessions` are empty, so the
 * session is neither live nor in the stored list.
 */
export function seedArchivedSession(
  capabilities: Record<string, unknown> = {},
): void {
  useSessions.setState({
    activeSessionId: "s9",
    sessions: [],
    historySessions: [],
    archivedSessions: [
      makeSessionRow({
        sessionId: "s9",
        cwd: "/home/u/arch",
        capabilities,
        archived: true,
      }),
    ],
    messages: { s9: [] },
    inTurn: {},
    stopReasons: {},
    closeReasons: {},
    configOptions: {},
  });
}

/**
 * Seed a live session whose agent advertises `promptCapabilities.image`
 * (the image-attachment capability gate — fail-closed otherwise).
 */
/**
 * Seed a session that advertises `promptCapabilities.image` (live, fresh
 * transcript).
 *
 * THE CAPABILITY ONLY — this seeds NO attachment. That distinction is the whole
 * of card #101: `hasImages` is `attachments.length > 0 && imageCapable`, so a
 * session seeded here with nothing staged still has `hasImages === false`, and
 * every fail-closed marker guard trips on it. The two halves are seeded by two
 * different helpers on purpose — conflating them is what makes a marker-guard test
 * assert the opposite of its title.
 */
export function seedLiveSessionWithImages(): void {
  useSessions.setState({
    activeSessionId: "s1",
    sessions: [makeSessionRow({ sessionId: "s1", cwd: "/home/u/proj", capabilities: { promptCapabilities: { image: true } } })],
    historySessions: [],
    messages: { s1: [] },
    inTurn: {},
    stopReasons: {},
    closeReasons: {},
    configOptions: {},
    compacting: {},
  });
}

/**
 * Seed a live session whose stored row advertises images but whose ARCHIVED twin
 * does not — the same id, two rows, two capabilities.
 *
 * WHY THIS SHAPE EXISTS. It is the only way to put a session in a state the app
 * cannot otherwise produce: `useChatSessionDerivations.imageCapable` reads
 * capabilities through `lib/sessionLookup.ts`'s three-list walk, which returns the
 FIRST row that knows the id, so `sessions` wins over `archivedSessions`. A session
 * that advertises no images can therefore never stage an attachment (both
 * `handlePaste` and `handleDrop` return early on `!imageCapable`), and with no
 * staged attachment there is no `[image-N]` in the draft — so the fail-closed
 * marker guard looks unreachable on that surface.
 *
 * It is NOT unreachable in production: the walk is re-run on every render, so a
 * session whose capability regresses mid-session (or a row that arrives from a
 * resume while the archived twin is still in the list) lands exactly here. Seeding
 * it directly is how the guard's non-empty branch is pinned without stubbing the
 * derivation itself.
 */
export function seedLiveSessionWithArchivedTwinWithoutImages(): void {
  useSessions.setState({
    activeSessionId: "s1",
    sessions: [
      makeSessionRow({
        sessionId: "s1",
        cwd: "/home/u/proj",
        capabilities: { promptCapabilities: { image: true } },
      }),
    ],
    historySessions: [],
    archivedSessions: [
      makeSessionRow({
        sessionId: "s1",
        cwd: "/home/u/proj",
        capabilities: {},
        archived: true,
      }),
    ],
    messages: { s1: [] },
    inTurn: {},
    stopReasons: {},
    closeReasons: {},
    configOptions: {},
    compacting: {},
  });
}

// `fireEvent.paste` wraps the dispatch in `act` (a raw `dispatchEvent` does NOT —
// state changes then need `await act(...)` to become visible) and jsdom has no
// `DataTransfer`, so the plain `clipboardData` object is attached as-is and
// reaches React's `onPaste` with `e.clipboardData.items` intact. A pasted image
// lives in `items` as a `ClipboardItem` you pull via `getAsFile()`; `files` is
// EMPTY in real webviews (WebKit/WebView2), so the stub mirrors that — it builds
// `items` (NOT `files`) and each item models the real `ClipboardItem` shape.
export function pasteToComposer(
  files: File[],
  extra: { text?: string; html?: string } = {},
): boolean {
  const target = screen.getByRole("textbox") as HTMLTextAreaElement;
  return fireEvent.paste(target, {
    clipboardData: {
      items: files.map((f) => ({
        kind: "file",
        type: f.type,
        getAsFile: () => f,
      })),
      getData: (type: string) =>
        type === "text/plain" ? (extra.text ?? "") : (extra.html ?? ""),
    },
  });
}

export function dropOnComposer(files: File[]): void {
  // `getByRole("textbox")` (the placeholder is the single static
  // "Ask anything, @ for agents, $ for skills, / for commands" — state-independent).
  const target = screen.getByRole("textbox");
  fireEvent.drop(target, { dataTransfer: { files } });
}

/**
 * Flush the microtask queue (the mocked IPC promises resolve after
 * `render` — their state updates must land BEFORE the assertions,
 * wrapped in `act` so React applies them to the DOM).
 */
export async function flush(): Promise<void> {
  await act(async () => {
    await Promise.resolve();
  });
}

/**
 * A promise that has NOT settled yet, plus its resolvers — the shape an
 * in-flight IPC has. `deferred` (rather than a plain pending promise) so a
 * test can settle it on purpose and assert what the NEXT keystroke does, and
 * so a test that means to leave one hanging can still unwind it.
 */
export function deferred<T>(): {
  promise: Promise<T>;
  resolve: (v: T) => void;
  reject: (e: unknown) => void;
} {
  let resolve!: (v: T) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

/**
 * Wait for the skill catalog to load AND render. The mocked `listSkills`
 * resolves in a microtask; the hook's `p.then` then runs `setRows` one or
 * more microtasks later. A `setTimeout(0)` macrotask wait guarantees every
 * pending microtask (the whole promise chain) has run, so the re-render with
 * the loaded rows has landed. (Needed for the send-expansion test, where the
 * picker is NOT open — `findByText` can't be used as the wait signal.)
 */
export async function waitForCatalog(
  listSkills: typeof import("../lib/tauri")["listSkills"],
): Promise<void> {
  await waitFor(() => expect(vi.mocked(listSkills)).toHaveBeenCalled());
  await act(async () => {
    await new Promise((r) => setTimeout(r, 0));
  });
}
