import { fireEvent, render } from "@testing-library/react";
import { afterEach, describe, it, expect, beforeEach, vi } from "vitest";
import { AgentMarkdown, safeUrlTransform } from "./AgentMarkdown";
import { SpaceCwdProvider } from "./SpaceCwd";
import { externalOpen } from "../lib/tauri";

// The IPC module is mocked with the `importActual` SPREAD form (the shape
// `SessionStalledBanner.test.tsx:11-22` uses) rather than a factory-only mock,
// because `OpenAnchor` imports `externalOpen` from that barrel and the mock must
// not let the REAL one `invoke` Tauri, which does not exist in jsdom. The spread
// is kept (rather than a factory naming only `externalOpen`) because this file
// renders a component whose transitive imports go through the same barrel — a
// factory would delete every other export and red the whole file if that render
// graph ever grows again, which is exactly the failure this form was adopted for.
vi.mock("../lib/tauri", async () => {
  const actual = await vi.importActual<Record<string, unknown>>("../lib/tauri");
  return { ...actual, externalOpen: vi.fn() };
});

/**
 * A CALL-COUNTING stub for the renderer, switched on only by the describe block
 * at the bottom of this file that measures parse work.
 *
 * `AgentMarkdown` renders one `<ReactMarkdown>` per top-level block, so the
 * number of calls in one render IS the number of blocks that got parsed — the
 * only observable this file has for "settled blocks are not re-parsed". Every
 * other describe above asserts the scale and the External-open policy through
 * the REAL renderer, because that is what a scale assertion is; a stub that
 * returned no output would blank the DOM every one of them reads, and a module
 * that reds 30 unrelated tests to prove a memo is not a probe.
 *
 * So the default is the REAL module (imported through `importActual`, the same
 * spread form the `../lib/tauri` mock above uses) and the count is taken
 * alongside it. `armCounting()` turns counting on, `disarmCounting()` turns it
 * off, and the rest of the file is provably untouched. `MessageBubble.test.tsx`
 * can use the bare factory form because mocking the renderer is the WHOLE of
 * that file's business; here it is one block's business.
 *
 * The spy lives in `vi.hoisted` because `vi.mock`'s factory is HOISTED above
 * every import, so a plain module-level `const` would still be in its
 * temporal dead zone when the factory runs. The factory is called ONCE and the
 * same spy is reused for the whole file, which is why `counting` is a switch
 * rather than a re-created mock.
 */
const { markdownStub } = vi.hoisted(() => ({ markdownStub: vi.fn() }));

let counting = false;
vi.mock("react-markdown", async () => {
  const actual = await vi.importActual<typeof import("react-markdown")>(
    "react-markdown",
  );
  return {
    ...actual,
    default: (props: Record<string, unknown>) =>
      counting ? markdownStub(props) : actual.default(props),
  };
});

/** Turn the counting stub on. Every arming is paired with a disarming. */
const armCounting = (): void => {
  counting = true;
};

/** Turn the counting stub off, so the real-renderer describes stay real. */
const disarmCounting = (): void => {
  counting = false;
};

/**
 * How many times the renderer was asked to parse, for ONE `text`, counting the
 * MOUNT and every `rerender`.
 *
 * The fixture is deliberately NOT a one-block message: with a single block
 * there is no settled block to distinguish, and a component that re-parses
 * everything on every render is indistinguishable from one that re-parses only
 * the block that grew. Three paragraphs are the shape a stream actually grows
 * into.
 */
const parseCallsFor = (text: string): number => {
  armCounting();
  try {
    const { rerender } = render(<AgentMarkdown text={text} />);
    const mounted = markdownStub.mock.calls.length;
    rerender(<AgentMarkdown text={text} />);
    return markdownStub.mock.calls.length - mounted;
  } finally {
    disarmCounting();
  }
};

afterEach(() => {
  disarmCounting();
  markdownStub.mockClear();
});

/**
 * The `AgentMarkdown` scale, asserted through the REAL `ReactMarkdown`
 * renderer (unlike `MessageBubble.test.tsx`, which mocks the module to spy
 * on parse frequency). These tests pin the ZCode markdown scale that
 * `AgentMarkdown` ports from `zcode/packages/ui/src/components/ai-elements/`:
 * root `leading-[1.75] tracking-wide`, `mt-6 mb-4` headings, margin-less
 * plain `p`s, `my-3`/`space-y-1.5` lists with subtle markers, the
 * `border-l-2` blockquote, the bordered scrollable table frame with
 * `px-3 py-2` cells, and the dotted hover-underline link.
 */
/**
 * `cwd` is the value the `SpaceCwdProvider` carries — the active **Space**'s
 * folder that `OpenAnchor` passes to `external_open` so a RELATIVE path has
 * something to resolve against.
 *
 * THE PROVIDER WRAPS IN TREE, UNCONDITIONALLY, IN EVERY ARM — one `render`, no
 * ternary. The provider's value is what each case pins (`null` for the default,
 * the Space path for the relative-path case), and `null` is exactly what
 * `useSpaceCwd()` answers with NO provider at all, so wrapping always preserves
 * the un-provided semantics instead of changing them. A two-arm helper would
 * have made the tree's top-level shape depend on the argument, and the DOM path
 * `markdownRoot` walks below is the same for every case only because it does not.
 */
function renderAgentText(text: string, cwd?: string | null) {
  const markdown = <AgentMarkdown text={text} />;
  const cwdForTree = cwd === undefined ? null : cwd;
  return render(
    <SpaceCwdProvider cwd={cwdForTree}>{markdown}</SpaceCwdProvider>,
  );
}

// `AgentMarkdown`'s root div IS the tree's first ELEMENT child — the
// `SpaceCwdProvider` renders NO element node of its own (a `Context.Provider`
// renders its children directly), so `firstElementChild` is the root div, not a
// wrapper. The band belonged to `MessageBubble`'s `AgentText`, which this test
// no longer renders.
function markdownRoot(container: HTMLElement): HTMLElement {
  return container.firstElementChild as HTMLElement;
}

beforeEach(() => {
  vi.clearAllMocks();
});

describe("AgentMarkdown (the ZCode markdown scale)", () => {
  it("renders the markdown root on the ZCode reading scale", () => {
    const { container } = renderAgentText("hello");
    const root = markdownRoot(container);
    expect(root.className).toContain("text-ui-base");
    expect(root.className).toContain("leading-[1.75]");
    expect(root.className).toContain("tracking-wide");
    expect(root.className).toContain("[overflow-wrap:anywhere]");
    expect(root.className).not.toContain("break-words");
    expect(root.className).toContain("min-w-0");
    expect(root.className).toContain("max-w-full");
    expect(root.className).toContain("[&>*:first-child]:mt-0");
    expect(root.className).toContain("[&>*:last-child]:mb-0");
  });

  it("renders inline code with [overflow-wrap:anywhere]", () => {
    const { container } = renderAgentText("here is `some_code` text");
    const code = container.querySelector("code");
    expect(code?.className).toContain("[overflow-wrap:anywhere]");
    expect(code?.className).not.toContain("break-words");
  });

  it("renders h1 on the ZCode heading scale (mt-6 mb-4 text-ui-xl font-semibold)", () => {
    const { container } = renderAgentText("# Big");
    const h1 = container.querySelector("h1");
    expect(h1?.className).toContain("mt-6");
    expect(h1?.className).toContain("mb-4");
    expect(h1?.className).toContain("text-ui-xl");
    expect(h1?.className).toContain("font-semibold");
  });

  it("renders h6 at the bottom of the ZCode weight ramp (text-ui-base font-normal)", () => {
    const { container } = renderAgentText("###### Small");
    const h6 = container.querySelector("h6");
    expect(h6?.className).toContain("mt-6");
    expect(h6?.className).toContain("mb-4");
    expect(h6?.className).toContain("text-ui-base");
    expect(h6?.className).toContain("font-normal");
  });

  it("renders a plain p WITHOUT a margin class (the ZCode scale — paragraphs ride the 1.75 leading)", () => {
    const { container } = renderAgentText("para one\n\npara two");
    const ps = container.querySelectorAll("p");
    expect(ps.length).toBe(2);
    // Unmapped (or margin-less) p: no `my-*` class of its own.
    for (const p of ps) {
      expect(p.className).not.toMatch(/my-/);
    }
  });

  it("renders strong as font-medium (not the default bold)", () => {
    const { container } = renderAgentText("some **bold** text");
    const strong = container.querySelector("strong");
    expect(strong?.className).toContain("font-medium");
  });

  it("renders ul on the ZCode list scale (my-3, space-y-1.5, subtle marker)", () => {
    const { container } = renderAgentText("- a\n- b");
    const ul = container.querySelector("ul");
    expect(ul?.className).toContain("my-3");
    expect(ul?.className).toContain("list-disc");
    expect(ul?.className).toContain("space-y-1.5");
    expect(ul?.className).toContain("marker:text-foreground-subtlest");
    const li = container.querySelector("li");
    expect(li?.className).toContain("pl-1");
  });

  it("renders blockquote on the ZCode scale (border-l-2 pl-3, subtle text)", () => {
    const { container } = renderAgentText("> quoted words");
    const blockquote = container.querySelector("blockquote");
    expect(blockquote?.className).toContain("my-4");
    expect(blockquote?.className).toContain("border-l-2");
    expect(blockquote?.className).toContain("pl-3");
    expect(blockquote?.className).toContain("text-foreground-subtle");
  });

  it("renders links on the ZCode scale (icon-blue, dotted, underline on hover)", () => {
    const { container } = renderAgentText("[example](https://example.com)");
    const a = container.querySelector("a");
    expect(a?.className).toContain("text-ui-base");
    expect(a?.className).toContain("font-medium");
    expect(a?.className).toContain("text-icon-blue");
    expect(a?.className).toContain("no-underline");
    expect(a?.className).toContain("decoration-dotted");
    expect(a?.className).toContain("hover:underline");
  });

  describe("tables (the ZCode markdown-table scale)", () => {
    const tableMarkdown = "| a | b |\n| - | - |\n| 1 | 2 |\n| 3 | 4 |";

    it("wraps the table in a bordered, horizontally-scrollable frame", () => {
      const { container } = renderAgentText(tableMarkdown);
      const table = container.querySelector("table");
      const frame = table?.parentElement;
      expect(frame?.className).toContain("overflow-x-auto");
      expect(frame?.className).toContain("rounded-xl");
      expect(frame?.className).toContain("border-border");
      // The table itself is content-width but at least fills the frame.
      expect(table?.className).toContain("w-max");
      expect(table?.className).toContain("min-w-full");
    });

    it("styles header cells (px-3 py-2, border-b, unbolded, subtle)", () => {
      const { container } = renderAgentText(tableMarkdown);
      const th = container.querySelector("th");
      expect(th?.className).toContain("px-3");
      expect(th?.className).toContain("py-2");
      expect(th?.className).toContain("border-b");
      expect(th?.className).toContain("border-border");
      expect(th?.className).toContain("font-normal");
      expect(th?.className).toContain("text-foreground-subtlest");
      expect(th?.className).toContain("text-left");
    });

    it("styles body cells (px-3 py-2, border-b, align-top, wrapping)", () => {
      const { container } = renderAgentText(tableMarkdown);
      const td = container.querySelector("td");
      expect(td?.className).toContain("px-3");
      expect(td?.className).toContain("py-2");
      expect(td?.className).toContain("border-b");
      expect(td?.className).toContain("border-border");
      expect(td?.className).toContain("align-top");
      expect(td?.className).toContain("break-words");
    });

    it("highlights rows on hover and drops the last row's border", () => {
      const { container } = renderAgentText(tableMarkdown);
      const tr = container.querySelector("tbody tr");
      expect(tr?.className).toContain("hover:bg-hover/20");
      expect(tr?.className).toContain("last:[&>td]:border-b-0");
    });
  });
});

/**
 * A transcript anchor is an **External open** (ADR 0051), never a navigation of
 * the Client's own webview — which is what a bare `<a href>` did before (and the
 * bug the user reported: clicking a link in an agent's reply replaced the app).
 * These tests pin the three things that make that true, through the REAL
 * `ReactMarkdown` renderer rather than by inspecting the component:
 * (1) the click goes to `external_open` with the context cwd; (2) the click is
 * CANCELLED, so no navigation is even attempted; (3) the `href` SURVIVES to the
 * DOM for the schemes the Rust policy allows — which needs `safeUrlTransform`,
 * because `react-markdown`'s own filter blanks everything outside
 * `http|https|irc|ircs|mailto|xmpp` and would make the wide policy unreachable.
 */
describe("AgentMarkdown links (External open)", () => {
  const anchor = (container: HTMLElement) =>
    container.querySelector("a") as HTMLAnchorElement;

  it("keeps the href and External-opens it on click, with no cwd outside the provider", () => {
    const { container } = renderAgentText("[docs](https://x.test/a)");
    const a = anchor(container);
    expect(a.getAttribute("href")).toBe("https://x.test/a");
    // `fireEvent.click` returns FALSE when the handler called `preventDefault`
    // — the pin for "this anchor cannot navigate the Client" (a bare `<a>`
    // returns true, i.e. the browser would have navigated).
    expect(fireEvent.click(a)).toBe(false);
    expect(externalOpen).toHaveBeenCalledTimes(1);
    expect(externalOpen).toHaveBeenCalledWith("https://x.test/a", null);
  });

  it("resolves a relative path against the provider's Space cwd", () => {
    const { container } = renderAgentText(
      "[main.rs](src/main.rs)",
      "/home/u/proj",
    );
    const a = anchor(container);
    expect(a.getAttribute("href")).toBe("src/main.rs");
    fireEvent.click(a);
    // The cwd is the whole point of the provider: `main.rs` means
    // `<Space>/main.rs`, and Rust owns the join (a Windows join is not a `/`).
    expect(externalOpen).toHaveBeenCalledWith("src/main.rs", "/home/u/proj");
  });

  it("refuses a relative path when the Space is known to be absent (cwd null inside the provider)", () => {
    // The in-tree "no active Session" state. `external_open` answers
    // `relative-without-cwd`; the Client must not invent a base.
    const { container } = renderAgentText("[main.rs](src/main.rs)", null);
    fireEvent.click(anchor(container));
    expect(externalOpen).toHaveBeenCalledWith("src/main.rs", null);
  });

  it("carries the allowed schemes through to the DOM (ssh:// / slack:// / file://)", () => {
    // THE regression this pins: react-markdown's DEFAULT `urlTransform` returns
    // `""` for anything outside `http|https|irc|ircs|mailto|xmpp`, so without
    // `safeUrlTransform` these render `href=""` and the Rust-side policy never
    // sees them. If this test passes BEFORE the override exists, the renderer is
    // not the default filter — investigate rather than moving on.
    for (const href of ["ssh://host/repo", "slack://join", "file:///tmp/x"]) {
      const { container } = renderAgentText(`[GH](${href})`);
      expect(anchor(container).getAttribute("href"), href).toBe(href);
    }
  });

  it("renders an executable scheme as an empty href, and does not throw", () => {
    // The href is blanked BEFORE the DOM (so no script-bearing href is ever in
    // it — a middle click or an `Enter` on a focused anchor does not pass
    // through a cancelable click), and the click hands `""` to Rust, which
    // refuses it as `empty`.
    const { container } = renderAgentText("[x](javascript:alert(1))");
    const a = anchor(container);
    expect(a.getAttribute("href")).toBe("");
    expect(() => fireEvent.click(a)).not.toThrow();
    expect(externalOpen).toHaveBeenCalledWith("", null);
  });

  it("rides the GFM autolink literal for a bare URL in prose (same handler)", () => {
    // `remark-gfm@4` already turns a bare `https://…` into a link node, so the
    // autolink inherits all of the above with no extra code — pinned here so a
    // future "let's add a prose linkifier" is visibly redundant.
    const { container } = renderAgentText("see https://x.test/a");
    const a = anchor(container);
    expect(a.getAttribute("href")).toBe("https://x.test/a");
    expect(a.textContent).toBe("https://x.test/a");
    fireEvent.click(a);
    expect(externalOpen).toHaveBeenCalledWith("https://x.test/a", null);
  });

  it("leaves inline code inert (no anchor inside a code span)", () => {
    const { container } = renderAgentText("run `https://x.test/a` now");
    expect(container.querySelector("a")).toBeNull();
    expect(container.querySelector("code")?.textContent).toBe(
      "https://x.test/a",
    );
  });
});

/**
 * The transform in isolation. The External-open POLICY is Rust-side (ADR 0051);
 * this function exists only to stop `react-markdown` blanking the schemes the
 * policy ALLOWS, while still refusing the executable ones so no script-bearing
 * href is ever in the DOM. It is deliberately NOT percent-encoding — the href
 * reaches the OS verbatim.
 */
describe("safeUrlTransform", () => {
  it("passes through the destinations whose scheme Rust decides (or that have none)", () => {
    for (const url of [
      "https://a",
      "a/b.md",
      "C:/x",
      "ssh://h/r",
      "slack://join",
      "file:///tmp/x",
      "mailto:a@b.test",
      "#fragment",
      "?q=1",
    ]) {
      expect(safeUrlTransform(url), url).toBe(url);
    }
  });

  it("refuses the executable schemes, case-insensitively", () => {
    expect(safeUrlTransform("JavaScript:alert(1)")).toBe("");
    expect(safeUrlTransform("javascript:alert(1)")).toBe("");
    expect(safeUrlTransform("data:text/html,x")).toBe("");
    expect(safeUrlTransform("VBScript:msgbox(1)")).toBe("");
    expect(safeUrlTransform("blob:https://a/uuid")).toBe("");
    expect(safeUrlTransform("filesystem:http://a/p")).toBe("");
  });

  it("refuses a scheme that is not a legal scheme token (java%09script:)", () => {
    // THE row that earns the scheme-shape test its place. micromark hands this
    // function an ALREADY-percent-encoded destination, so markdown
    // `[x](java&#9;script:alert(1))` arrives as `java%09script:alert(1)`. A `%`
    // is illegal in a scheme, so the token before `:` fails the shape test —
    // without it this override would let through a class the DEFAULT filter
    // refused. (Rust normalises tabs/newlines before it parses; this layer does
    // not need to, because it refuses the encoded form outright.)
    expect(safeUrlTransform("java%09script:alert(1)")).toBe("");
    expect(safeUrlTransform("java%0Ascript:alert(1)")).toBe("");
  });

  it("treats a colon that is not a scheme separator as relative", () => {
    // `docs/notes:2024.md` and `a?b:c#d:p` are paths/queries, not schemes — the
    // first `/`, `?` or `#` before the `:` decides that (and Rust owns what the
    // path means).
    expect(safeUrlTransform("docs/notes:2024.md")).toBe("docs/notes:2024.md");
    expect(safeUrlTransform("a?b:c")).toBe("a?b:c");
    expect(safeUrlTransform("a#b:c")).toBe("a#b:c");
    expect(safeUrlTransform("")).toBe("");
  });

  it("is what the markdown renderer runs, so `ssh://` reaches the DOM", () => {
    // The wiring pin: the DOM case above proves the override is installed, but
    // this states the causality — the DEFAULT transform is what broke `ssh://`.
    expect(safeUrlTransform("ssh://h/r")).toBe("ssh://h/r");
  });
});


describe("AgentMarkdown — the opt-in link resolver (release notes)", () => {
  // The release-notes caller hands in a resolver that maps a relative path to its
  // GitHub URL, or to `null` (render no anchor). These tests pin that the
  // resolver sees REAL links only: a code span or a code block is never resolved.
  const resolve = (dest: string): string | null =>
    dest.startsWith("docs/") ? `https://github.com/acme/fulcrum/blob/v1/${dest}` : dest;

  it("resolves a real relative link through the supplied resolver", () => {
    const { container } = render(
      <AgentMarkdown text="See [the guide](docs/guide.md)." resolveLink={resolve} />,
    );
    const a = container.querySelector("a")!;
    expect(a.getAttribute("href")).toBe("https://github.com/acme/fulcrum/blob/v1/docs/guide.md");
  });

  it("leaves a link inside an inline code span exactly as written", () => {
    const { container } = render(
      <AgentMarkdown text="Write `[Guide](docs/guide.md)` here." resolveLink={resolve} />,
    );
    expect(container.querySelector("a")).toBeNull();
    expect(container.querySelector("code")!.textContent).toBe("[Guide](docs/guide.md)");
  });

  it("leaves a link inside an indented code block exactly as written", () => {
    const { container } = render(
      <AgentMarkdown text={"Example:\n\n    [Guide](docs/guide.md)\n"} resolveLink={resolve} />,
    );
    expect(container.querySelector("a")).toBeNull();
    expect(container.textContent).toContain("[Guide](docs/guide.md)");
  });

  it("renders no anchor when the resolver answers null, keeping the words as text", () => {
    const { container } = render(
      <AgentMarkdown text="See [the guide](docs/guide.md)." resolveLink={() => null} />,
    );
    expect(container.querySelector("a")).toBeNull();
    expect(container.textContent).toContain("the guide");
  });

  it("keeps the default behaviour when no resolver is supplied (the transcript and artifacts)", () => {
    const { container } = render(<AgentMarkdown text="See [the guide](docs/guide.md)." />);
    expect(container.querySelector("a")!.getAttribute("href")).toBe("docs/guide.md");
  });
});

describe("AgentMarkdown — the opt-in resolver covers images too (release notes)", () => {
  const resolve = (dest: string): string | null =>
    dest.startsWith("/") ? `https://github.com${dest}` : dest;

  it("resolves a relative image source through the supplied resolver", () => {
    const { container } = render(
      <AgentMarkdown
        text="![Screenshot](/acme/fulcrum/raw/v1/shot.png)"
        resolveLink={resolve}
      />,
    );
    const img = container.querySelector("img")!;
    expect(img.getAttribute("src")).toBe(
      "https://github.com/acme/fulcrum/raw/v1/shot.png",
    );
  });

  it("leaves an image inside a code span untouched", () => {
    const { container } = render(
      <AgentMarkdown text="Write `![Shot](/a/b.png)` here." resolveLink={resolve} />,
    );
    expect(container.querySelector("img")).toBeNull();
    expect(container.querySelector("code")!.textContent).toBe("![Shot](/a/b.png)");
  });

  it("keeps the image source as written when no resolver is supplied", () => {
    const { container } = render(<AgentMarkdown text="![S](/a/b.png)" />);
    expect(container.querySelector("img")!.getAttribute("src")).toBe("/a/b.png");
  });
});

describe("AgentMarkdown — the img override keeps every attribute except src", () => {
  // The override exists to resolve `src`. It must not drop anything else the
  // markdown carried, or every caller — including the transcript, which passes no
  // resolver — silently loses it.
  it("keeps an image's title tooltip on the default path (no resolver)", () => {
    const { container } = render(
      <AgentMarkdown text={'![Chart](https://example.com/chart.png "Monthly totals")'} />,
    );
    const img = container.querySelector("img")!;
    expect(img.getAttribute("title")).toBe("Monthly totals");
    expect(img.getAttribute("alt")).toBe("Chart");
  });

  it("keeps the title tooltip while resolving the src through a resolver", () => {
    const { container } = render(
      <AgentMarkdown
        text={'![Chart](/acme/fulcrum/raw/v1/chart.png "Monthly totals")'}
        resolveLink={(dest) => `https://github.com${dest}`}
      />,
    );
    const img = container.querySelector("img")!;
    expect(img.getAttribute("src")).toBe("https://github.com/acme/fulcrum/raw/v1/chart.png");
    expect(img.getAttribute("title")).toBe("Monthly totals");
  });
});

describe("AgentMarkdown — one render per top-level block", () => {
  // The streaming cost item 4 removes: `react-markdown`'s `Markdown` is a plain
  // function component with no memo cache, so it parses whatever string it is
  // handed on EVERY call. With the whole message in one call, a reply that grows
  // to 80 steps re-parses all 80 steps ~60x a second; with one call per block
  // only the trailing block — the one that is actually growing — carries that.
  // The property is the one `markdownBlocks`' stability contract sells: a block
  // is append-only during a stream, so the EARLIER blocks' output must not move.
  //
  // Asserted on the RENDERED TREE, not on `react-markdown`'s call counts: this
  // file does not mock the renderer (unlike `MessageBubble.test.tsx`), and a
  // count assertion here would test the renderer's internals rather than this
  // component. Block boundaries are what the tree's top level shows.

  /** The root div's top-level children — one per block, in document order. */
  const blocks = (root: HTMLElement): Element[] =>
    Array.from(root.children);

  it("renders one top-level container per block, and a fenced block with a blank line stays one", () => {
    const { container } = renderAgentText("one\n\ntwo\n\nthree");
    const root = markdownRoot(container);
    const topLevel = blocks(root);
    expect(topLevel.length).toBe(3);
    expect(topLevel.map((block) => block.textContent)).toEqual([
      "one",
      "two",
      "three",
    ]);

    // A fence's blank line is INSIDE the block, so a fenced block holding one is
    // still a single top-level container — the split rule's carve-out, asserted
    // through the tree rather than through `markdownBlocks` directly.
    const fenced = renderAgentText("para\n\n```ts\nconst a = 1;\n\nconst b = 2;\n```\n\nafter");
    const fencedTopLevel = blocks(markdownRoot(fenced.container));
    expect(fencedTopLevel.length).toBe(3);
    expect(fencedTopLevel[1].querySelector("code")!.textContent).toBe(
      "const a = 1;\n\nconst b = 2;",
    );
  });

  it("leaves an earlier block's HTML untouched while the trailing block grows", () => {
    const { container, rerender } = renderAgentText("## Heading\n\nfirst paragraph");
    const root = markdownRoot(container);
    expect(blocks(root).length).toBe(2);
    const before = blocks(root)[0].innerHTML;
    expect(before).toContain("Heading");

    rerender(
      <SpaceCwdProvider cwd={null}>
        <AgentMarkdown text={"## Heading\n\nfirst paragraph\n\nsecond para, still growing"} />
      </SpaceCwdProvider>,
    );

    const grownRoot = markdownRoot(container);
    const grown = blocks(grownRoot);
    expect(grown.length).toBe(3);
    // The earlier block did not move and did not change: same HTML, same text.
    expect(grown[0].innerHTML).toBe(before);
    expect(grown[0].textContent).toBe("Heading");
    expect(grown[2].textContent).toBe("second para, still growing");
  });
});

/**
 * The premise the per-block split was made on, and the ONE thing the two tree
 * tests above CANNOT see.
 *
 * Splitting the string gave each `<ReactMarkdown>` less text to parse, on the
 * claim that a growing reply then "re-parses only the trailing block". That
 * claim was false as shipped: `Markdown` calls `createProcessor` on EVERY
 * invocation, and `createProcessor` builds a fresh
 * `unified().use(remarkParse).use(remarkPlugins).use(remarkRehype).use(rehypePlugins)`
 * pipeline every time — there is no memo and no cache anywhere in the package. So
 * every re-render re-ran the WHOLE pipeline for EACH block, and the base cost went
 * UP by a factor of N on exactly the hot path the split exists to fix. `key={index}`
 * preserves DOM *placement*; it preserves no *parse work*.
 *
 * The two tests above assert the tree, and the tree is identical either way — a
 * wrong split handing the renderer a half-open fence WOULD change it, which is why
 * they stay. This block asserts the thing that actually moved: the number of
 * parses. It is measured against a call-counting stub because a settled block's
 * parse is invisible in the DOM by definition — the DOM is what a re-parse
 * reproduces.
 */
describe("AgentMarkdown — a settled block is not re-parsed when the trailing block grows", () => {
  /** Three paragraphs: blocks 0 and 1 settle, block 2 is the one a stream grows. */
  const settled = "one\n\ntwo\n\nthree";

  it("parses each block exactly once for a re-render with unchanged text", () => {
    const calls = parseCallsFor(settled);
    // Zero, not three — and that is the property. Every prop of every block is
    // reference-equal (text, the memoised `components` map, module-scope
    // `REMARK_PLUGINS` and `safeUrlTransform`), so `Block`'s memo skips all three
    // and nothing is handed to `createProcessor` at all. It reads 3 BEFORE the
    // memo exists: the settled blocks were re-run through the whole pipeline for a
    // render whose text never changed.
    expect(calls).toBe(0);
  });

  it("keeps the parse skipped across the STREAM's repeated re-renders", () => {
    // The shape the item is actually about. A reply grows in a few trailing
    // characters per animation frame, and blocks 0 and 1 stay byte-identical for
    // the whole stream, so every frame after the first owes them nothing.
    // Asserting ONE such frame (the test above) cannot tell a memo from a lucky
    // first render; asserting the ACCUMULATED total can — an unmemoised
    // component reaches 15 here.
    //
    // This is also what pins the `remarkPlugins` prop to module scope, which is
    // the trap the whole fix turns on: the prop was a fresh `[remarkGfm]` array
    // literal per render, so `memo`'s shallow prop comparison would have missed
    // EVERY time and the memo would have been silently inert. A regression that
    // un-hoists the array turns this test red with no other signal.
    const frames = [
      "one\n\ntwo\n\nthree",
      "one\n\ntwo\n\nthree an",
      "one\n\ntwo\n\nthree and",
      "one\n\ntwo\n\nthree and s",
      "one\n\ntwo\n\nthree and st",
    ];
    armCounting();
    const { rerender } = render(<AgentMarkdown text={frames[0]} />);
    markdownStub.mockClear();
    // MEASURED, per frame — not read off the source. Each entry is the text the
    // renderer was handed in THAT rerender, so the four calls below are four
    // frames, each one re-parsing block 2 and nothing else. The accounting the
    // assertion claims is the one this log shows, so the log stays in the file
    // rather than in a scratch note. (`children` is the block string; the stub's
    // other two props print as placeholders — `remarkPlugins` `[null]`,
    // `components` `{}` — because the mock spreads over the real module, and
    // neither is what this pins.)
    const parsedPerFrame: string[] = [];
    for (const frame of frames) {
      rerender(<AgentMarkdown text={frame} />);
      parsedPerFrame.push(
        ...markdownStub.mock.calls
          .slice(parsedPerFrame.length)
          .map((call) => String(call[0].children)),
      );
    }
    disarmCounting();

    // The mount's three parses are cleared; what is left is the five frames.
    // Settled blocks 0 and 1: never again — `markdownBlocks` returns them
    // byte-identical in all five frames, so `Block`'s memo skips them.
    //
    // THE TRAILING BLOCK: four parses, not five, and not for the reason this
    // comment used to give. It is NOT "frames 1→2, 2→3 and 3→4 append inside
    // block 2, then frame 4→5 ends in a blank line which `markdownBlocks` holds
    // back, so block 2 is skipped" — the five frames end in `three`, `three an`,
    // `three and`, `three and s`, `three and st`: none of them ends in a blank
    // line, and every one of the five changes block 2's text. The accounting that
    // does produce 4: the FIRST rerender passes `frames[0]`, the text the
    // component MOUNTED with, so all three block strings are identical to the
    // mount's and the memo short-circuits — that frame costs 0 parses. The four
    // frames after it each change block 2's text while its index does not, so
    // React keeps the same child and `Block` re-renders it: 1 parse each, 4 in
    // all. Nothing is held back; `markdownBlocks` has no trailing-blank hold-back
    // to do here.
    //
    // The total is the same 4 either way, which is why the wrong story went
    // unnoticed: it credited the appended frames with one parse too many and the
    // held-back frame with one parse too few, and the two errors cancelled. The 11
    // parses that are gone against the unmemoised 15 are settled work either way.
    //
    // `parsedPerFrame` is the log the paragraph above describes, asserted rather
    // than left as a `console.info`: it pins WHICH block each parse re-ran, so the
    // count alone cannot carry the claim. An extra rerender of unchanged text adds
    // no parse (the memo skips it) yet shows up here as a fifth entry, and a
    // re-parse of a settled block would show up as an extra entry naming `one` or
    // `two` — neither of which the bare count can see.
    expect(parsedPerFrame).toEqual([
      "three an",
      "three and",
      "three and s",
      "three and st",
    ]);
    expect(markdownStub.mock.calls.length).toBe(4);
  });
});
