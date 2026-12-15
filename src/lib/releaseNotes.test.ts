import { describe, expect, it } from "vitest";
import { resolveReleaseNotesHref } from "./releaseNotes";

const RELEASE = "https://github.com/acme/fulcrum/releases/tag/v0.2.0";

/**
 * The resolver answers ONE link destination at a time. It is called by the
 * markdown renderer for real link nodes only, so a code span or a code block —
 * which parses to no link at all — is never handed to it and cannot be rewritten.
 * That boundary is the reason this is a per-href function and not a text pass.
 */
describe("resolveReleaseNotesHref", () => {
  it("resolves a relative file link against the release tag's tree on GitHub", () => {
    expect(resolveReleaseNotesHref("docs/guide.md", RELEASE)).toBe(
      "https://github.com/acme/fulcrum/blob/v0.2.0/docs/guide.md",
    );
  });

  it("resolves a root-relative link against the GitHub host", () => {
    expect(resolveReleaseNotesHref("/acme/fulcrum/wiki", RELEASE)).toBe(
      "https://github.com/acme/fulcrum/wiki",
    );
  });

  it("keeps a relative link's fragment when it resolves", () => {
    expect(resolveReleaseNotesHref("docs/guide.md#setup", RELEASE)).toBe(
      "https://github.com/acme/fulcrum/blob/v0.2.0/docs/guide.md#setup",
    );
  });

  it("leaves an absolute http(s) link exactly as written", () => {
    expect(resolveReleaseNotesHref("https://example.com/changelog", RELEASE)).toBe(
      "https://example.com/changelog",
    );
  });

  it("leaves a mailto link exactly as written", () => {
    expect(resolveReleaseNotesHref("mailto:dev@example.com", RELEASE)).toBe(
      "mailto:dev@example.com",
    );
  });

  it("leaves a fragment-only link alone, since it names no file to resolve", () => {
    expect(resolveReleaseNotesHref("#what-changed", RELEASE)).toBe("#what-changed");
  });

  it("leaves a protocol-relative link alone", () => {
    expect(resolveReleaseNotesHref("//example.com/x", RELEASE)).toBe("//example.com/x");
  });

  it("returns null for a relative link when there is no GitHub release to resolve against", () => {
    // Null means "render no anchor": nothing on this machine can answer a repo
    // path, and a live link here would open a local file.
    expect(resolveReleaseNotesHref("docs/guide.md", null)).toBeNull();
    expect(
      resolveReleaseNotesHref("docs/guide.md", "https://releases.example.com/v0.2.0"),
    ).toBeNull();
  });

  it("still passes an absolute link through when there is no release to resolve against", () => {
    expect(resolveReleaseNotesHref("https://example.com/changelog", null)).toBe(
      "https://example.com/changelog",
    );
  });
});
