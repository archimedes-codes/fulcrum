import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import SwipeableThreadRow, { resolveSwipeAction } from "./SwipeableThreadRow";

describe("Thread-List Swipe Actions", () => {
  afterEach(() => {
    cleanup();
  });

  it("resolves context-aware swipe actions for Inbox, Archive, Trash, and Junk", () => {
    // Archive in Inbox -> Archive
    const archiveInbox = resolveSwipeAction("archive", "inbox", false, false);
    expect(archiveInbox?.label).toBe("Archive");
    expect(archiveInbox?.mutation).toEqual({ kind: "archive" });

    // Archive in Archive -> Inbox (restoreToInbox)
    const archiveInArchive = resolveSwipeAction(
      "archive",
      "archive",
      false,
      false,
    );
    expect(archiveInArchive?.label).toBe("Inbox");
    expect(archiveInArchive?.mutation).toEqual({ kind: "restoreToInbox" });

    // Archive in Trash -> Inbox (restoreToInbox)
    const archiveInTrash = resolveSwipeAction("archive", "trash", false, false);
    expect(archiveInTrash?.label).toBe("Inbox");
    expect(archiveInTrash?.mutation).toEqual({ kind: "restoreToInbox" });

    // Archive in Junk -> Not junk (clears $junk + mailboxIds/<junk>)
    const archiveInJunk = resolveSwipeAction("archive", "junk", false, false);
    expect(archiveInJunk?.label).toBe("Not junk");
    expect(archiveInJunk?.mutation).toEqual({ kind: "junk", junk: false });

    // Trash in Trash -> omitted (null)
    expect(resolveSwipeAction("trash", "trash", false, false)).toBeNull();

    // none -> null
    expect(resolveSwipeAction("none", "inbox", false, false)).toBeNull();
  });

  it("deduplicates swipeLeft === swipeLeftFull and omits none slots", () => {
    const onExecute = vi.fn();
    render(
      <SwipeableThreadRow
        threadId="t-1"
        enabled={true}
        mouseEnabled={false}
        swipeRight="none"
        swipeLeft="trash"
        swipeLeftFull="trash"
        activeMailboxRole="inbox"
        unread={false}
        isFlagged={false}
        onExecuteAction={onExecute}
      >
        <div>Row content</div>
      </SwipeableThreadRow>,
    );

    expect(screen.queryByTestId("mail-swipe-right-action-t-1")).toBeNull();
    expect(screen.getByTestId("mail-swipe-left-action-0-t-1")).toBeTruthy();
    expect(screen.queryByTestId("mail-swipe-left-action-1-t-1")).toBeNull();

    fireEvent.click(screen.getByTestId("mail-swipe-left-action-0-t-1"));
    expect(onExecute).toHaveBeenCalledWith(
      expect.objectContaining({
        id: "trash",
        mutation: { kind: "trash" },
      }),
    );
  });

  it("only prevents default on horizontally locked pixel wheel events", () => {
    vi.useFakeTimers();
    try {
      const onExecute = vi.fn();
      render(
        <SwipeableThreadRow
          threadId="t-2"
          enabled={true}
          mouseEnabled={false}
          swipeRight="archive"
          swipeLeft="snooze"
          swipeLeftFull="trash"
          activeMailboxRole="inbox"
          unread={true}
          isFlagged={false}
          onExecuteAction={onExecute}
        >
          <div>Row 2</div>
        </SwipeableThreadRow>,
      );

      const row = screen.getByTestId("mail-swipe-row-t-2");

      // Line-mode wheel (deltaMode = 1) is ignored.
      const lineEvent = new WheelEvent("wheel", {
        deltaX: 30,
        deltaY: 0,
        deltaMode: 1,
        cancelable: true,
      });
      row.dispatchEvent(lineEvent);
      expect(lineEvent.defaultPrevented).toBe(false);

      // Vertical pixel wheel is NOT prevented.
      const vertEvent = new WheelEvent("wheel", {
        deltaX: 2,
        deltaY: 25,
        deltaMode: 0,
        cancelable: true,
      });
      row.dispatchEvent(vertEvent);
      expect(vertEvent.defaultPrevented).toBe(false);

      // Wait for the vertical gesture's release window before starting a horizontal gesture.
      vi.advanceTimersByTime(150);

      // Horizontal pixel wheel locks and calls preventDefault.
      const horizEvent = new WheelEvent("wheel", {
        deltaX: 30,
        deltaY: 2,
        deltaMode: 0,
        cancelable: true,
      });
      row.dispatchEvent(horizEvent);
      expect(horizEvent.defaultPrevented).toBe(true);
    } finally {
      vi.useRealTimers();
    }
  });

  it("fires revealed action pill click when parked open at Stage 1 without swallowing it", () => {
    vi.useFakeTimers();
    try {
      const onExecute = vi.fn();
      const onRowClick = vi.fn();
      render(
        <SwipeableThreadRow
          threadId="t-3"
          enabled={true}
          mouseEnabled={false}
          swipeRight="archive"
          swipeLeft="snooze"
          swipeLeftFull="trash"
          activeMailboxRole="inbox"
          unread={false}
          isFlagged={false}
          onExecuteAction={onExecute}
        >
          <button
            type="button"
            data-testid="mail-row-body-t-3"
            onClick={onRowClick}
          >
            Row 3
          </button>
        </SwipeableThreadRow>,
      );

      const row = screen.getByTestId("mail-swipe-row-t-3");

      // Swipe right via trackpad wheel to park open at Stage 1 (dx = -deltaX = +100).
      act(() => {
        row.dispatchEvent(
          new WheelEvent("wheel", {
            deltaX: -100,
            deltaY: 0,
            deltaMode: 0,
            cancelable: true,
          }),
        );
        vi.advanceTimersByTime(150);
      });

      // Clicking the revealed action pill must fire onExecute (not be swallowed by onClickCapture).
      fireEvent.click(screen.getByTestId("mail-swipe-right-action-t-3"));
      expect(onExecute).toHaveBeenCalledTimes(1);
      expect(onExecute).toHaveBeenCalledWith(
        expect.objectContaining({
          id: "archive",
          mutation: { kind: "archive" },
        }),
      );

      // Re-open Stage 1 and verify clicking the foreground row still suppresses selection and closes.
      act(() => {
        vi.advanceTimersByTime(600);
        row.dispatchEvent(
          new WheelEvent("wheel", {
            deltaX: -100,
            deltaY: 0,
            deltaMode: 0,
            cancelable: true,
          }),
        );
        vi.advanceTimersByTime(150);
      });

      fireEvent.click(screen.getByTestId("mail-row-body-t-3"));
      expect(onRowClick).not.toHaveBeenCalled();
    } finally {
      vi.useRealTimers();
    }
  });
});
