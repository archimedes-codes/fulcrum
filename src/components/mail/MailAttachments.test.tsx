import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import {
  externalOpen,
  mailDownloadAttachment,
  type MailAttachment,
} from "../../lib/tauri";
import MailAttachments from "./MailAttachments";

vi.mock("../../lib/tauri", async () => {
  const actual =
    await vi.importActual<typeof import("../../lib/tauri")>("../../lib/tauri");
  return {
    ...actual,
    externalOpen: vi.fn().mockResolvedValue(undefined),
    mailDownloadAttachment: vi.fn(),
  };
});

const attachments: MailAttachment[] = [
  {
    blobId: "blob_1",
    partId: "a1",
    name: "roadmap.pdf",
    mimeType: "application/pdf",
    size: 4096,
    cid: null,
    isInline: false,
  },
  {
    blobId: "blob_2",
    partId: "a2",
    name: "notes.txt",
    mimeType: "text/plain",
    size: 1200,
    cid: null,
    isInline: false,
  },
];

describe("MailAttachments", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(mailDownloadAttachment).mockImplementation(
      async (_accountId, blobId) => ({
        filePath: `/tmp/${blobId}`,
        bytes: [],
      }),
    );
  });

  afterEach(() => {
    cleanup();
  });

  it("downloads one attachment from its right-side button, not its filename", async () => {
    render(<MailAttachments accountId="acc_1" attachments={attachments} />);

    fireEvent.click(screen.getByText("roadmap.pdf"));
    expect(mailDownloadAttachment).not.toHaveBeenCalled();

    fireEvent.click(
      screen.getByRole("button", { name: "Download roadmap.pdf" }),
    );

    await waitFor(() => {
      expect(mailDownloadAttachment).toHaveBeenCalledWith(
        "acc_1",
        "blob_1",
        "roadmap.pdf",
      );
      expect(externalOpen).toHaveBeenCalledWith("/tmp/blob_1");
    });
  });

  it("downloads only the selected attachment", async () => {
    render(<MailAttachments accountId="acc_1" attachments={attachments} />);

    expect(
      (screen.getByRole("button", { name: /^Download selected/ }) as HTMLButtonElement)
        .disabled,
    ).toBe(true);
    fireEvent.click(screen.getByRole("checkbox", { name: "Select roadmap.pdf" }));
    fireEvent.click(
      screen.getByRole("button", { name: /^Download selected/ }),
    );

    await waitFor(() => {
      expect(mailDownloadAttachment).toHaveBeenCalledTimes(1);
      expect(externalOpen).toHaveBeenCalledWith("/tmp/blob_1");
    });
    expect(mailDownloadAttachment).toHaveBeenCalledWith(
      "acc_1",
      "blob_1",
      "roadmap.pdf",
    );
    expect(mailDownloadAttachment).not.toHaveBeenCalledWith(
      "acc_1",
      "blob_2",
      "notes.txt",
    );
  });

  it("downloads multiple selected attachments", async () => {
    render(<MailAttachments accountId="acc_1" attachments={attachments} />);

    fireEvent.click(screen.getByRole("checkbox", { name: "Select roadmap.pdf" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "Select notes.txt" }));
    fireEvent.click(
      screen.getByRole("button", { name: /^Download selected/ }),
    );

    await waitFor(() => {
      expect(mailDownloadAttachment).toHaveBeenCalledTimes(2);
    });
    expect(mailDownloadAttachment).toHaveBeenNthCalledWith(
      1,
      "acc_1",
      "blob_1",
      "roadmap.pdf",
    );
    expect(mailDownloadAttachment).toHaveBeenNthCalledWith(
      2,
      "acc_1",
      "blob_2",
      "notes.txt",
    );
    expect(externalOpen).toHaveBeenCalledTimes(2);
  });
});
