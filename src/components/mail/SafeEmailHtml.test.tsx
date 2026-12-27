import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import SafeEmailHtml from "./SafeEmailHtml";

afterEach(() => {
  cleanup();
});

describe("SafeEmailHtml", () => {
  it("renders a sandboxed iframe with allow-same-origin and strictly NO allow-scripts", () => {
    const onOpenLink = vi.fn();
    render(
      <SafeEmailHtml
        html="<p>Hello world</p>"
        hasRemoteImages={false}
        onOpenLink={onOpenLink}
      />,
    );

    const iframe = screen.getByTitle("Email message") as HTMLIFrameElement;
    const sandbox = iframe.getAttribute("sandbox") ?? "";
    expect(sandbox).toBe("allow-same-origin");
    expect(sandbox.includes("allow-scripts")).toBe(false);

    const srcDoc = iframe.getAttribute("srcdoc") ?? "";
    expect(srcDoc).toContain(
      "default-src 'none'; style-src 'unsafe-inline'; img-src data:;",
    );
    expect(srcDoc).not.toContain("img-src data: https:");
    expect(screen.queryByText(/Remote images blocked/i)).toBeNull();
  });

  it("shows remote images banner when hasRemoteImages is true and enables https images for that message on click", () => {
    const onOpenLink = vi.fn();
    const html =
      '<p>Newsletter</p><img alt="Hero" data-remote-src="https://cdn.example.com/hero.png">';

    render(
      <SafeEmailHtml
        html={html}
        hasRemoteImages={true}
        onOpenLink={onOpenLink}
      />,
    );

    const iframe = screen.getByTitle("Email message") as HTMLIFrameElement;
    const initialSrcDoc = iframe.getAttribute("srcdoc") ?? "";
    expect(initialSrcDoc).toContain("img-src data:;");
    expect(initialSrcDoc).toContain(
      'data-remote-src="https://cdn.example.com/hero.png"',
    );
    expect(initialSrcDoc).not.toContain(
      ' src="https://cdn.example.com/hero.png"',
    );

    expect(screen.getByText(/Remote images blocked/i)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /Load remote images/i }));

    const updatedSrcDoc = iframe.getAttribute("srcdoc") ?? "";
    expect(updatedSrcDoc).toContain("img-src data: https:");
    expect(updatedSrcDoc).toContain(' src="https://cdn.example.com/hero.png"');
    expect(updatedSrcDoc).not.toContain("data-remote-src=");
    expect(screen.queryByText(/Remote images blocked/i)).toBeNull();
  });

  it("autoLoadRemoteImages restores every deferred source scheme-agnostically and relaxes the CSP to HTTPS-only", () => {
    const onOpenLink = vi.fn();
    const html = [
      '<p>Newsletter</p>',
      '<img alt="Https" data-remote-src="https://cdn.example.com/https.png">',
      '<img alt="Http" data-remote-src="http://cdn.example.com/http.png">',
      '<img alt="ProtocolRelative" data-remote-src="//cdn.example.com/proto.png">',
    ].join("");

    render(
      <SafeEmailHtml
        html={html}
        hasRemoteImages={true}
        autoLoadRemoteImages={true}
        onOpenLink={onOpenLink}
      />,
    );

    const iframe = screen.getByTitle("Email message") as HTMLIFrameElement;
    const srcDoc = iframe.getAttribute("srcdoc") ?? "";

    // Markup restoration is scheme-agnostic: all three deferred attributes
    // become plain src attributes, with no data-remote-src left behind.
    expect(srcDoc).toContain('src="https://cdn.example.com/https.png"');
    expect(srcDoc).toContain('src="http://cdn.example.com/http.png"');
    expect(srcDoc).toContain('src="//cdn.example.com/proto.png"');
    expect(srcDoc).not.toContain("data-remote-src=");

    // The remote-enabled CSP is exactly the HTTPS-only img-src directive.
    // This constrains what the browser may fetch; it does NOT by itself prove
    // that http:// or protocol-relative requests are blocked — the positive
    // guarantee tested here is deferred HTTPS restoration in the markup.
    expect(srcDoc).toContain(
      "default-src 'none'; style-src 'unsafe-inline'; img-src data: https:;",
    );
    expect(srcDoc).not.toContain("img-src data:;");

    expect(screen.queryByText(/Remote images blocked/i)).toBeNull();
  });

  it("resets remote image opt-in when switching to a different HTML message", () => {
    const onOpenLink = vi.fn();
    const { rerender } = render(
      <SafeEmailHtml
        html='<img data-remote-src="https://a.example/1.png">'
        hasRemoteImages={true}
        onOpenLink={onOpenLink}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: /Load remote images/i }));
    expect(screen.queryByText(/Remote images blocked/i)).toBeNull();

    rerender(
      <SafeEmailHtml
        html='<img data-remote-src="https://b.example/2.png">'
        hasRemoteImages={true}
        onOpenLink={onOpenLink}
      />,
    );

    expect(screen.getByText(/Remote images blocked/i)).toBeTruthy();
    const iframe = screen.getByTitle("Email message") as HTMLIFrameElement;
    expect(iframe.getAttribute("srcdoc") ?? "").toContain("img-src data:;");
  });

  it("intercepts anchor clicks inside the iframe and routes hrefs to onOpenLink", () => {
    const onOpenLink = vi.fn();
    render(
      <SafeEmailHtml
        html='<p><a href="https://fastmail.com/docs">Read docs</a></p>'
        hasRemoteImages={false}
        onOpenLink={onOpenLink}
      />,
    );

    const iframe = screen.getByTitle("Email message") as HTMLIFrameElement;

    // jsdom does not populate iframe.contentDocument from srcDoc automatically;
    // seed the iframe document so the onLoad handler binds to a real DOM tree.
    const doc = iframe.contentDocument;
    expect(doc).not.toBeNull();
    doc!.open();
    doc!.write('<p><a href="https://fastmail.com/docs"><span>Read docs</span></a></p>');
    doc!.close();

    fireEvent.load(iframe);

    const span = doc!.querySelector("a span") as HTMLElement;
    expect(span).not.toBeNull();
    const clickEvent = new MouseEvent("click", {
      bubbles: true,
      cancelable: true,
    });
    span.dispatchEvent(clickEvent);

    expect(clickEvent.defaultPrevented).toBe(true);
    expect(onOpenLink).toHaveBeenCalledTimes(1);
    expect(onOpenLink).toHaveBeenCalledWith("https://fastmail.com/docs");
  });

  it("defaults to a white background canvas and remembers sender domain on Load remote images", () => {
    const onOpenLink = vi.fn();
    const onAllowDomain = vi.fn();
    const { rerender } = render(
      <SafeEmailHtml
        html='<p>Hello</p><img data-remote-src="https://cdn.github.com/logo.png">'
        hasRemoteImages={true}
        senderDomain="github.com"
        autoLoadRemoteImages={false}
        onAllowRemoteImagesDomain={onAllowDomain}
        onOpenLink={onOpenLink}
      />,
    );

    const iframe = screen.getByTitle("Email message") as HTMLIFrameElement;
    expect(iframe.className).toContain("bg-white");
    const srcDoc = iframe.getAttribute("srcdoc") ?? "";
    expect(srcDoc).toContain("background: #ffffff");
    expect(srcDoc).toContain("color: #1f2328");

    fireEvent.click(screen.getByRole("button", { name: /Load remote images/i }));
    expect(onAllowDomain).toHaveBeenCalledWith("github.com");

    // A subsequent email from the same allowed domain auto-loads with no banner.
    rerender(
      <SafeEmailHtml
        html='<p>Second email</p><img data-remote-src="https://cdn.github.com/badge.png">'
        hasRemoteImages={true}
        senderDomain="github.com"
        autoLoadRemoteImages={true}
        onAllowRemoteImagesDomain={onAllowDomain}
        onOpenLink={onOpenLink}
      />,
    );
    expect(screen.queryByTestId("remote-images-banner")).toBeNull();
    expect(iframe.getAttribute("srcdoc") ?? "").toContain("img-src data: https:");
  });

  it("renders parent-DOM clickable/hoverable hotspots over iframe links and buttons with a URL safety preview", () => {
    const onOpenLink = vi.fn();
    const html =
      '<p><a href="https://github.com/org/repo/actions">Manage workflow</a></p>';
    render(
      <SafeEmailHtml
        html={html}
        hasRemoteImages={false}
        senderDomain="github.com"
        onOpenLink={onOpenLink}
      />,
    );

    const iframe = screen.getByTitle("Email message") as HTMLIFrameElement;
    const doc = iframe.contentDocument!;
    doc.open();
    doc.write(html);
    doc.close();

    const anchor = doc.querySelector("a") as HTMLAnchorElement;
    const rect = {
      top: 24,
      left: 16,
      width: 140,
      height: 36,
      right: 156,
      bottom: 60,
      x: 16,
      y: 24,
      toJSON: () => ({}),
    } as DOMRect;
    anchor.getBoundingClientRect = () => rect;
    anchor.getClientRects = () => [rect] as unknown as DOMRectList;

    fireEvent.load(iframe);

    const hotspot = screen.getByTestId("email-link-hotspot");
    expect(hotspot.getAttribute("data-href")).toBe(
      "https://github.com/org/repo/actions",
    );
    expect(hotspot.style.top).toBe("24px");
    expect(hotspot.style.left).toBe("16px");
    expect(hotspot.style.width).toBe("140px");
    expect(hotspot.style.height).toBe("36px");

    // Hover reveals the URL preview bar with destination host & sender match.
    fireEvent.mouseEnter(hotspot);
    const preview = screen.getByTestId("email-link-hover-preview");
    expect(preview.textContent).toContain("github.com");
    expect(preview.textContent).toContain("/org/repo/actions");
    expect(preview.textContent).toContain("Matches sender");

    // Clicking the parent-DOM hotspot opens the URL without relying on iframe JS listeners.
    fireEvent.click(hotspot);
    expect(onOpenLink).toHaveBeenCalledTimes(1);
    expect(onOpenLink).toHaveBeenCalledWith(
      "https://github.com/org/repo/actions",
    );

    fireEvent.mouseLeave(hotspot);
    expect(screen.queryByTestId("email-link-hover-preview")).toBeNull();
  });

  it("exposes a collapsible link safety inspector that flags deceptive link labels", () => {
    const onOpenLink = vi.fn();
    const html =
      '<p><a href="https://evil.example/phish">https://paypal.com/signin</a></p>';
    render(
      <SafeEmailHtml
        html={html}
        hasRemoteImages={false}
        senderDomain="paypal.com"
        onOpenLink={onOpenLink}
      />,
    );

    expect(screen.getByTestId("email-links-inspector").textContent).toContain(
      "1 link in email",
    );
    expect(screen.getByTestId("email-links-warning-count").textContent).toContain(
      "1 warning",
    );

    fireEvent.click(screen.getByTestId("email-links-inspector-toggle"));
    const list = screen.getByTestId("email-links-inspector-list");
    expect(list.textContent).toContain("evil.example");
    expect(list.textContent).toContain("Text says paypal.com");

    fireEvent.click(list.querySelector("button")!);
    expect(onOpenLink).toHaveBeenCalledWith("https://evil.example/phish");
  });
});
