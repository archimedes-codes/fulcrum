import { describe, expect, it, vi } from "vitest";
import { act, renderHook } from "@testing-library/react";
import type { MailThreadSummary } from "../../lib/tauri";
import { useThreadSelection } from "./ThreadSelection";

function thread(id: string): MailThreadSummary {
  return {
    id, accountId: "acc_1", subject: id, snippet: id, participants: [],
    lastReceivedAt: 1, messageCount: 1, unreadCount: 0, isFlagged: false,
    hasAttachments: false, smartCategory: "people", mailboxIds: ["mb_inbox"], spaceLinks: [],
  };
}

const threads = ["t1", "t2", "t3", "t4", "t5"].map(thread);
const event = (modifiers: Partial<React.MouseEvent> = {}) => ({
  shiftKey: false, ctrlKey: false, metaKey: false, preventDefault: vi.fn(), ...modifiers,
} as React.MouseEvent);

describe("useThreadSelection", () => {
  it("toggles with Ctrl/Cmd and opens on a plain click", () => {
    const { result } = renderHook(() => useThreadSelection(threads, ["inbox"]));
    const open = vi.fn();
    act(() => result.current.handleThreadClick(event({ ctrlKey: true }), threads[0], open));
    act(() => result.current.handleThreadClick(event({ metaKey: true }), threads[2], open));
    expect([...result.current.selectedIds]).toEqual(["t1", "t3"]);
    expect(open).not.toHaveBeenCalled();
    act(() => result.current.handleThreadClick(event({ ctrlKey: true }), threads[0], open));
    expect([...result.current.selectedIds]).toEqual(["t3"]);
    act(() => result.current.handleThreadClick(event(), threads[4], open));
    expect(open).toHaveBeenCalledWith("t5");
    expect(result.current.selectedIds.size).toBe(0);
  });

  it("selects inclusive forward and reverse ranges from the range anchor", () => {
    const { result } = renderHook(() => useThreadSelection(threads, ["inbox"]));
    const open = vi.fn();
    act(() => result.current.handleThreadClick(event({ ctrlKey: true }), threads[1], open));
    act(() => result.current.handleThreadClick(event({ shiftKey: true }), threads[4], open));
    expect([...result.current.selectedIds]).toEqual(["t2", "t3", "t4", "t5"]);
    act(() => result.current.handleThreadClick(event({ shiftKey: true }), threads[0], open));
    expect([...result.current.selectedIds]).toEqual(["t1", "t2"]);
    act(() => result.current.handleThreadClick(event({ shiftKey: true }), threads[2], open));
    expect([...result.current.selectedIds]).toEqual(["t2", "t3"]);
  });

  it("starts a range when Shift is used without an anchor", () => {
    const { result } = renderHook(() => useThreadSelection(threads, ["inbox"]));
    const open = vi.fn();
    act(() => result.current.handleThreadClick(event({ shiftKey: true }), threads[2], open));
    expect([...result.current.selectedIds]).toEqual(["t3"]);
    act(() => result.current.handleThreadClick(event({ shiftKey: true }), threads[4], open));
    expect([...result.current.selectedIds]).toEqual(["t3", "t4", "t5"]);
  });

  it("uses the last remaining row as the anchor after deselection", () => {
    const { result } = renderHook(() => useThreadSelection(threads, ["inbox"]));
    const open = vi.fn();
    act(() => result.current.handleThreadClick(event({ ctrlKey: true }), threads[1], open));
    act(() => result.current.handleThreadClick(event({ ctrlKey: true }), threads[3], open));
    act(() => result.current.handleThreadClick(event({ ctrlKey: true }), threads[1], open));
    expect([...result.current.selectedIds]).toEqual(["t4"]);
    act(() => result.current.handleThreadClick(event({ shiftKey: true }), threads[0], open));
    expect([...result.current.selectedIds]).toEqual(["t1", "t2", "t3", "t4"]);
  });

  it("prunes removed rows and clears when the view changes", () => {
    const { result, rerender } = renderHook(
      ({ rows, view }) => useThreadSelection(rows, [view]),
      { initialProps: { rows: threads, view: "inbox" } },
    );
    const open = vi.fn();
    act(() => result.current.handleThreadClick(event({ ctrlKey: true }), threads[0], open));
    act(() => result.current.handleThreadClick(event({ ctrlKey: true }), threads[4], open));
    rerender({ rows: threads.slice(0, 4), view: "inbox" });
    expect([...result.current.selectedIds]).toEqual(["t1"]);
    rerender({ rows: threads, view: "archive" });
    expect(result.current.selectedIds.size).toBe(0);
  });
});
