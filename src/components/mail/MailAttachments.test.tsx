import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react";
import {
  externalOpen,
  mailDownloadAttachment,
  type MailAttachment,
} from "../../lib/tauri";
import { useMail } from "../../store/mail";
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

// Two distinct MIME parts that share one blobId (same content, different parts).
const sharedBlobAttachments: MailAttachment[] = [
  {
    blobId: "blob_shared",
    partId: "part_1",
    name: "first-copy.pdf",
    mimeType: "application/pdf",
    size: 2048,
    cid: null,
    isInline: false,
  },
  {
    blobId: "blob_shared",
    partId: "part_2",
    name: "second-copy.pdf",
    mimeType: "application/pdf",
    size: 2048,
    cid: null,
    isInline: false,
  },
];

describe("MailAttachments", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useMail.setState({ actionNotice: null });
    vi.mocked(mailDownloadAttachment).mockImplementation(
      async (_accountId, blobId) => ({
        filePath: `/tmp/${blobId}`,
        bytes: [],
      }),
    );
  });

  afterEach(() => {
    cleanup();
    useMail.setState({ actionNotice: null });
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
      (
        screen.getByRole("button", {
          name: /^Download selected/,
        }) as HTMLButtonElement
      ).disabled,
    ).toBe(true);
    fireEvent.click(
      screen.getByRole("checkbox", { name: "Select roadmap.pdf" }),
    );
    fireEvent.click(screen.getByRole("button", { name: /^Download selected/ }));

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

    fireEvent.click(
      screen.getByRole("checkbox", { name: "Select roadmap.pdf" }),
    );
    fireEvent.click(screen.getByRole("checkbox", { name: "Select notes.txt" }));
    fireEvent.click(screen.getByRole("button", { name: /^Download selected/ }));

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

  it("selects attachments that share a blobId independently", async () => {
    render(
      <MailAttachments accountId="acc_1" attachments={sharedBlobAttachments} />,
    );

    const firstCheckbox = screen.getByRole("checkbox", {
      name: "Select first-copy.pdf",
    }) as HTMLInputElement;
    const secondCheckbox = screen.getByRole("checkbox", {
      name: "Select second-copy.pdf",
    }) as HTMLInputElement;

    fireEvent.click(firstCheckbox);

    expect(firstCheckbox.checked).toBe(true);
    expect(secondCheckbox.checked).toBe(false);
    expect(
      screen.getByRole("button", { name: /^Download selected/ }).textContent,
    ).toContain("(1)");

    fireEvent.click(screen.getByRole("button", { name: /^Download selected/ }));

    await waitFor(() => {
      expect(mailDownloadAttachment).toHaveBeenCalledTimes(1);
    });
    expect(mailDownloadAttachment).toHaveBeenCalledWith(
      "acc_1",
      "blob_shared",
      "first-copy.pdf",
    );
    expect(mailDownloadAttachment).not.toHaveBeenCalledWith(
      "acc_1",
      "blob_shared",
      "second-copy.pdf",
    );
    expect(externalOpen).toHaveBeenCalledTimes(1);
  });

  it("continues downloading later selected attachments after one fails and reports the failure", async () => {
    vi.mocked(mailDownloadAttachment).mockImplementation(
      async (_accountId, blobId, name) => {
        if (name === "roadmap.pdf") {
          throw new Error("attachment exceeds 50 MiB download limit");
        }
        return { filePath: `/tmp/${blobId}`, bytes: [] };
      },
    );

    render(<MailAttachments accountId="acc_1" attachments={attachments} />);

    fireEvent.click(
      screen.getByRole("checkbox", { name: "Select roadmap.pdf" }),
    );
    fireEvent.click(screen.getByRole("checkbox", { name: "Select notes.txt" }));
    fireEvent.click(screen.getByRole("button", { name: /^Download selected/ }));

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
    // The successful download still opens.
    expect(externalOpen).toHaveBeenCalledWith("/tmp/blob_2");
    expect(externalOpen).toHaveBeenCalledTimes(1);
    // The failure is reported through the mail action notice.
    await waitFor(() => {
      const notice = useMail.getState().actionNotice;
      expect(notice).not.toBeNull();
      expect(notice?.message).toContain("roadmap.pdf");
    });
    // The downloading state is reset so the buttons are usable again.
    await waitFor(() => {
      expect(
        (
          screen.getByRole("button", {
            name: "Download notes.txt",
          }) as HTMLButtonElement
        ).disabled,
      ).toBe(false);
    });
  });

  it("reports each failed attachment by name when several selected downloads fail", async () => {
    vi.mocked(mailDownloadAttachment).mockImplementation(
      async (_accountId, _blobId, name) => {
        if (name === "roadmap.pdf" || name === "notes.txt") {
          throw new Error("download failed");
        }
        return { filePath: "/tmp/other", bytes: [] };
      },
    );

    render(<MailAttachments accountId="acc_1" attachments={attachments} />);

    fireEvent.click(
      screen.getByRole("checkbox", { name: "Select roadmap.pdf" }),
    );
    fireEvent.click(screen.getByRole("checkbox", { name: "Select notes.txt" }));
    fireEvent.click(screen.getByRole("button", { name: /^Download selected/ }));

    await waitFor(() => {
      expect(mailDownloadAttachment).toHaveBeenCalledTimes(2);
    });
    expect(externalOpen).not.toHaveBeenCalled();
    await waitFor(() => {
      const notice = useMail.getState().actionNotice;
      expect(notice).not.toBeNull();
      expect(notice?.message).toContain("roadmap.pdf");
      expect(notice?.message).toContain("notes.txt");
    });
  });
});
