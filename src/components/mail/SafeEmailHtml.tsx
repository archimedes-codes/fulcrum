import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { ImageOff } from "lucide-react";
import {
  extractLinksFromHtml,
  inspectEmailLink,
  type InspectedEmailLink,
} from "../../lib/mailLinkSafety";
import { cn } from "../lib/utils";
import { Button } from "../ui/button";
import {
  EmailLinkHoverPreview,
  EmailLinksInspector,
} from "./EmailLinkSafetyBar";

export interface SafeEmailHtmlProps {
  html: string;
  hasRemoteImages: boolean;
  onOpenLink: (href: string) => void;
  /** Lowercased sender domain (e.g. `github.com`), remembered when loading remote images. */
  senderDomain?: string | null;
  /** Whether the sender's domain is already allowed to load remote images automatically. */
  autoLoadRemoteImages?: boolean;
  /** Called when the user loads remote images for a known sender domain so future messages remember it. */
  onAllowRemoteImagesDomain?: (domain: string) => void;
  /** Optional action controls rendered right-aligned on the links inspector row. */
  headerActions?: ReactNode;
}

interface LinkHotspot {
  key: string;
  href: string;
  info: InspectedEmailLink;
  top: number;
  left: number;
  width: number;
  height: number;
}

const DEFAULT_CSP =
  "default-src 'none'; style-src 'unsafe-inline'; img-src data:;";
const REMOTE_IMAGES_CSP =
  "default-src 'none'; style-src 'unsafe-inline'; img-src data: https:;";

function restoreRemoteImages(html: string): string {
  return html.replace(
    /\bdata-remote-src=(["'])(.*?)\1/gi,
    (_match, quote: string, url: string) => `src=${quote}${url}${quote}`,
  );
}

function buildSrcDoc(bodyHtml: string, csp: string): string {
  return [
    "<!doctype html>",
    "<html>",
    "<head>",
    '<meta charset="utf-8" />',
    `<meta http-equiv="Content-Security-Policy" content="${csp}" />`,
    "<style>",
    "html, body { margin: 0; padding: 12px; color-scheme: light; background: #ffffff; color: #1f2328; font-family: system-ui, -apple-system, sans-serif; font-size: 13px; line-height: 1.5; word-wrap: break-word; overflow-wrap: break-word; }",
    "img { max-width: 100%; height: auto; }",
    "a { color: #0284c7; text-decoration: underline; }",
    "blockquote { margin: 0.5rem 0; padding-left: 0.75rem; border-left: 2px solid rgba(128,128,128,0.35); opacity: 0.85; }",
    "pre { overflow-x: auto; }",
    "</style>",
    "</head>",
    `<body>${bodyHtml}</body>`,
    "</html>",
  ].join("");
}

function collectLinkHotspots(
  contentDoc: Document,
  senderDomain?: string | null,
): LinkHotspot[] {
  const anchors = Array.from(contentDoc.querySelectorAll("a[href]"));
  const hotspots: LinkHotspot[] = [];

  anchors.forEach((anchor, anchorIndex) => {
    const href = anchor.getAttribute("href")?.trim() ?? "";
    if (!href || href.startsWith("#")) return;

    const imgAlt = anchor.querySelector("img")?.getAttribute("alt")?.trim() ?? "";
    const label =
      (anchor.textContent ?? "").replace(/\s+/g, " ").trim() ||
      imgAlt ||
      anchor.getAttribute("aria-label")?.trim() ||
      href;
    const info = inspectEmailLink(href, label, senderDomain);

    const bounding = anchor.getBoundingClientRect();
    const clientRects =
      typeof anchor.getClientRects === "function"
        ? Array.from(anchor.getClientRects()).filter(
            (r) => r.width >= 1 && r.height >= 1,
          )
        : [];

    let rects: DOMRect[];
    if (clientRects.length > 1) {
      rects = clientRects;
    } else if (bounding.width >= 1 && bounding.height >= 1) {
      rects = [bounding];
    } else {
      const childRect = anchor.firstElementChild?.getBoundingClientRect();
      rects =
        childRect && childRect.width >= 1 && childRect.height >= 1
          ? [childRect]
          : [];
    }

    rects.forEach((rect, rectIndex) => {
      hotspots.push({
        key: `${anchorIndex}-${rectIndex}-${href}`,
        href,
        info,
        top: Math.round(rect.top),
        left: Math.round(rect.left),
        width: Math.max(Math.round(rect.width), 4),
        height: Math.max(Math.round(rect.height), 4),
      });
    });
  });

  return hotspots;
}

function sameHotspots(a: LinkHotspot[], b: LinkHotspot[]): boolean {
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    const x = a[i]!;
    const y = b[i]!;
    if (
      x.key !== y.key ||
      x.top !== y.top ||
      x.left !== y.left ||
      x.width !== y.width ||
      x.height !== y.height
    ) {
      return false;
    }
  }
  return true;
}

export default function SafeEmailHtml({
  html,
  hasRemoteImages,
  onOpenLink,
  senderDomain,
  autoLoadRemoteImages = false,
  onAllowRemoteImagesDomain,
  headerActions,
}: SafeEmailHtmlProps) {
  const [remoteLoaded, setRemoteLoaded] = useState(false);
  const [linkHotspots, setLinkHotspots] = useState<LinkHotspot[]>([]);
  const [hoveredLink, setHoveredLink] = useState<InspectedEmailLink | null>(
    null,
  );
  const [highlightedHref, setHighlightedHref] = useState<string | null>(null);
  const [showLinks, setShowLinks] = useState(false);

  const frameWrapRef = useRef<HTMLDivElement | null>(null);
  const iframeRef = useRef<HTMLIFrameElement | null>(null);
  const onOpenLinkRef = useRef(onOpenLink);
  const senderDomainRef = useRef(senderDomain);
  const detachListenerRef = useRef<(() => void) | null>(null);

  onOpenLinkRef.current = onOpenLink;
  senderDomainRef.current = senderDomain;

  useEffect(() => {
    setRemoteLoaded(false);
    setHoveredLink(null);
    setHighlightedHref(null);
    setShowLinks(false);
    setLinkHotspots([]);
  }, [html]);

  const effectiveRemoteLoaded = remoteLoaded || autoLoadRemoteImages;

  const extractedLinks = useMemo(
    () => extractLinksFromHtml(html, senderDomain),
    [html, senderDomain],
  );

  const doc = useMemo(() => {
    const bodyHtml = effectiveRemoteLoaded ? restoreRemoteImages(html) : html;
    const csp = effectiveRemoteLoaded ? REMOTE_IMAGES_CSP : DEFAULT_CSP;
    return buildSrcDoc(bodyHtml, csp);
  }, [html, effectiveRemoteLoaded]);

  const syncLayoutAndLinks = useCallback(() => {
    const iframe = iframeRef.current;
    const contentDoc = iframe?.contentDocument;
    if (!iframe || !contentDoc) return;

    const scrollHeight =
      contentDoc.documentElement?.scrollHeight ||
      contentDoc.body?.scrollHeight ||
      0;
    if (scrollHeight > 0) {
      iframe.style.height = `${Math.max(scrollHeight, 48)}px`;
    }

    const nextHotspots = collectLinkHotspots(
      contentDoc,
      senderDomainRef.current,
    );
    setLinkHotspots((prev) =>
      sameHotspots(prev, nextHotspots) ? prev : nextHotspots,
    );
  }, []);

  useEffect(() => {
    return () => {
      detachListenerRef.current?.();
      detachListenerRef.current = null;
    };
  }, []);

  // Re-measure hotspots when the reading pane resizes or remote images finish loading.
  useEffect(() => {
    const wrap = frameWrapRef.current;
    let ro: ResizeObserver | null = null;
    if (wrap && typeof ResizeObserver !== "undefined") {
      ro = new ResizeObserver(() => {
        syncLayoutAndLinks();
      });
      ro.observe(wrap);
    }

    const timers: number[] = [];
    if (effectiveRemoteLoaded) {
      for (const delay of [300, 1000, 2500]) {
        timers.push(window.setTimeout(syncLayoutAndLinks, delay));
      }
    }

    return () => {
      ro?.disconnect();
      for (const id of timers) {
        window.clearTimeout(id);
      }
    };
  }, [doc, effectiveRemoteLoaded, syncLayoutAndLinks]);

  const handleLoad = useCallback(() => {
    detachListenerRef.current?.();
    detachListenerRef.current = null;

    const iframe = iframeRef.current;
    const contentDoc = iframe?.contentDocument;
    if (!iframe || !contentDoc) return;

    // Fallback click listener for engines where iframe document listeners fire
    // (Chromium/WebView2/jsdom). WebKitGTK suppresses listeners inside scriptless
    // sandboxed iframes, which is why the parent-DOM hotspot overlay below owns
    // primary click + hover interaction without ever enabling `allow-scripts`.
    const onClick = (event: MouseEvent) => {
      const rawTarget = event.target as Node | null;
      const el =
        rawTarget instanceof Element ? rawTarget : rawTarget?.parentElement;
      const anchor = el?.closest?.("a[href]") as HTMLAnchorElement | null;
      if (!anchor) return;
      const href = anchor.getAttribute("href")?.trim();
      if (!href || href.startsWith("#")) return;
      event.preventDefault();
      onOpenLinkRef.current(href);
    };

    contentDoc.addEventListener("click", onClick);

    let bodyObserver: ResizeObserver | null = null;
    if (contentDoc.body && typeof ResizeObserver !== "undefined") {
      try {
        bodyObserver = new ResizeObserver(() => {
          syncLayoutAndLinks();
        });
        bodyObserver.observe(contentDoc.body);
      } catch {
        bodyObserver = null;
      }
    }

    const rafId = window.requestAnimationFrame(syncLayoutAndLinks);
    detachListenerRef.current = () => {
      contentDoc.removeEventListener("click", onClick);
      bodyObserver?.disconnect();
      window.cancelAnimationFrame(rafId);
    };

    syncLayoutAndLinks();
  }, [syncLayoutAndLinks]);

  return (
    <div className="flex flex-col gap-2">
      {hasRemoteImages && !effectiveRemoteLoaded ? (
        <div
          data-testid="remote-images-banner"
          className="flex items-center justify-between gap-2 rounded-xl border border-m3-outline-variant/75 bg-m3-surface-low px-3 py-2 text-ui-sm text-foreground-subtle"
        >
          <span className="flex items-center gap-1.5">
            <ImageOff className="size-3.5 shrink-0" />
            Remote images blocked
            {senderDomain ? ` (${senderDomain})` : ""}
          </span>
          <Button
            type="button"
            variant="outline"
            size="xs"
            onClick={() => {
              setRemoteLoaded(true);
              if (senderDomain && onAllowRemoteImagesDomain) {
                onAllowRemoteImagesDomain(senderDomain);
              }
            }}
          >
            Load remote images
          </Button>
        </div>
      ) : null}

      <EmailLinksInspector
        links={extractedLinks}
        open={showLinks}
        onToggleOpen={() => setShowLinks((v) => !v)}
        onOpenLink={(href) => onOpenLinkRef.current(href)}
        onHighlightHref={setHighlightedHref}
        trailingActions={headerActions}
      />

      <div ref={frameWrapRef} className="relative w-full">
        <iframe
          ref={iframeRef}
          title="Email message"
          sandbox="allow-same-origin"
          srcDoc={doc}
          onLoad={handleLoad}
          className="block w-full rounded-2xl border-0 bg-white ring-1 ring-black/8"
        />
        {linkHotspots.length > 0 ? (
          <div
            data-testid="email-link-overlay"
            className="pointer-events-none absolute inset-0 overflow-hidden"
          >
            {linkHotspots.map((spot) => (
              <button
                key={spot.key}
                type="button"
                data-testid="email-link-hotspot"
                data-href={spot.href}
                aria-label={`${spot.info.label} (${spot.href})`}
                title={spot.href}
                onClick={(e) => {
                  e.preventDefault();
                  e.stopPropagation();
                  onOpenLinkRef.current(spot.href);
                }}
                onMouseEnter={() => setHoveredLink(spot.info)}
                onMouseLeave={() =>
                  setHoveredLink((cur) =>
                    cur?.href === spot.href ? null : cur,
                  )
                }
                onFocus={() => setHoveredLink(spot.info)}
                onBlur={() =>
                  setHoveredLink((cur) =>
                    cur?.href === spot.href ? null : cur,
                  )
                }
                style={{
                  top: `${spot.top}px`,
                  left: `${spot.left}px`,
                  width: `${spot.width}px`,
                  height: `${spot.height}px`,
                }}
                className={cn(
                  "pointer-events-auto absolute cursor-pointer rounded-[3px] border-0 bg-transparent p-0 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-brand",
                  highlightedHref === spot.href
                    ? "bg-brand/15 ring-2 ring-brand/70"
                    : "hover:bg-brand/10 hover:ring-1 hover:ring-brand/50",
                )}
              />
            ))}
          </div>
        ) : null}
      </div>

      {hoveredLink ? (
        <div className="sticky bottom-2 z-10">
          <EmailLinkHoverPreview link={hoveredLink} />
        </div>
      ) : null}
    </div>
  );
}
