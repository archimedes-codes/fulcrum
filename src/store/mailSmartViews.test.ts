import { beforeEach, describe, expect, it, vi } from "vitest";
import type {
  ClassificationRule,
  MailThreadSummary,
  SmartView,
  SmartViewThreadItem,
  SmartViewWithCount,
} from "../lib/tauri";

const mocks = vi.hoisted(() => ({
  mailListSmartViews: vi.fn(),
  mailSaveSmartView: vi.fn(),
  mailDeleteSmartView: vi.fn(),
  mailListSmartViewThreads: vi.fn(),
  mailReclassifyThread: vi.fn(),
  mailSaveClassificationRule: vi.fn(),
  mailDismissThreadReminder: vi.fn(),
}));

vi.mock("@/lib/tauri", async () => {
  const actual = await vi.importActual<typeof import("../lib/tauri")>(
    "../lib/tauri",
  );
  return {
    ...actual,
    mailListSmartViews: mocks.mailListSmartViews,
    mailSaveSmartView: mocks.mailSaveSmartView,
    mailDeleteSmartView: mocks.mailDeleteSmartView,
    mailListSmartViewThreads: mocks.mailListSmartViewThreads,
    mailReclassifyThread: mocks.mailReclassifyThread,
    mailSaveClassificationRule: mocks.mailSaveClassificationRule,
    mailDismissThreadReminder: mocks.mailDismissThreadReminder,
  };
});

import { useMail } from "./mail";
import {
  applySmartViewOptimisticPatch,
  useMailSmartViews,
} from "./mailSmartViews";
import { useMailSnooze } from "./mailSnooze";

function makeThread(id: string): MailThreadSummary {
  return {
    id,
    accountId: "acc_1",
    subject: `Subject ${id}`,
    snippet: "Preview snippet",
    participants: [{ name: "Alice", email: "alice@example.com" }],
    lastReceivedAt: Date.now(),
    messageCount: 1,
    unreadCount: 1,
    isFlagged: false,
    hasAttachments: false,
    smartCategory: "people",
    mailboxIds: ["mb_inbox"],
    spaceLinks: [],
  };
}

const BUILTIN_VIEWS: SmartViewWithCount[] = [
  {
    id: "builtin:reminders",
    accountId: null,
    name: "Reminders",
    icon: "bell",
    query: "needs:action OR is:waiting",
    sortOrder: 0,
    isBuiltin: true,
    isHidden: false,
    createdAtMs: 1000,
    badgeCount: 2,
  },
  {
    id: "builtin:notifications",
    accountId: null,
    name: "Notifications",
    icon: "bell-ring",
    query: "in:inbox category:notifications",
    sortOrder: 1,
    isBuiltin: true,
    isHidden: false,
    createdAtMs: 1000,
    badgeCount: 1,
  },
];

describe("useMailSmartViews", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useMail.setState({
      activeAccountId: "acc_1",
      activeMailboxId: "mb_archive",
      threads: [makeThread("t1")],
      activeThread: null,
      activeThreadId: null,
      searchResults: null,
      searchQuery: "",
      actionNotice: null,
      error: null,
    });
    useMailSnooze.setState({ snoozedViewActive: false, snoozes: [] });
    useMailSmartViews.setState({
      views: [],
      activeSmartViewId: null,
      threads: [],
      threadOffset: 0,
      threadsHasMore: false,
      loading: false,
      error: null,
    });
  });

  it("loads views and selects a Smart View while clearing snoozed view", async () => {
    useMailSnooze.setState({ snoozedViewActive: true });
    mocks.mailListSmartViews.mockResolvedValue(BUILTIN_VIEWS);
    const items: SmartViewThreadItem[] = [
      {
        thread: makeThread("t1"),
        reminder: {
          kind: "needs_action",
          summary: null,
          dueAtMs: null,
          lastMessageId: "m1",
          updatedAtMs: 1000,
          waitingDays: null,
        },
      },
    ];
    mocks.mailListSmartViewThreads.mockResolvedValue(items);

    await useMailSmartViews.getState().loadViews("acc_1");
    expect(useMailSmartViews.getState().views).toHaveLength(2);

    await useMailSmartViews
      .getState()
      .selectSmartView("acc_1", "builtin:reminders");
    expect(useMailSnooze.getState().snoozedViewActive).toBe(false);
    expect(useMail.getState().activeMailboxId).toBeNull();
    expect(useMailSmartViews.getState().activeSmartViewId).toBe(
      "builtin:reminders",
    );
    expect(useMailSmartViews.getState().threads).toHaveLength(1);
    expect(useMailSmartViews.getState().threads[0]?.reminder?.kind).toBe(
      "needs_action",
    );
  });

  it("dismisses a reminder and removes it immediately from the active list", async () => {
    useMailSmartViews.setState({
      views: BUILTIN_VIEWS,
      activeSmartViewId: "builtin:reminders",
      threads: [
        {
          thread: makeThread("t1"),
          reminder: {
            kind: "needs_action",
            summary: null,
            dueAtMs: null,
            lastMessageId: "m1",
            updatedAtMs: 1000,
            waitingDays: null,
          },
        },
      ],
    });
    mocks.mailDismissThreadReminder.mockResolvedValue(true);
    mocks.mailListSmartViews.mockResolvedValue([
      { ...BUILTIN_VIEWS[0]!, badgeCount: 0 },
      BUILTIN_VIEWS[1]!,
    ]);
    mocks.mailListSmartViewThreads.mockResolvedValue([]);

    const ok = await useMailSmartViews
      .getState()
      .dismissReminder("acc_1", "t1");
    expect(ok).toBe(true);
    expect(useMailSmartViews.getState().threads).toEqual([]);
    expect(useMail.getState().actionNotice?.message).toBe("Reminder dismissed");
  });

  it("reclassifies a thread and saves a learned sender rule", async () => {
    const updated: MailThreadSummary = {
      ...makeThread("t1"),
      smartCategory: "notifications",
    };
    const savedRule: ClassificationRule = {
      id: "rule_1",
      accountId: "acc_1",
      matchType: "sender_email",
      matchValue: "alice@example.com",
      targetCategory: "notifications",
      source: "user",
      reason: null,
      enabled: true,
      createdAtMs: 1000,
      lastMatchedAtMs: null,
    };
    mocks.mailReclassifyThread.mockResolvedValue(updated);
    mocks.mailSaveClassificationRule.mockResolvedValue(savedRule);
    mocks.mailListSmartViews.mockResolvedValue(BUILTIN_VIEWS);

    const res = await useMailSmartViews
      .getState()
      .reclassifyThread("acc_1", "t1", "notifications");
    expect(res?.smartCategory).toBe("notifications");
    expect(useMail.getState().threads[0]?.smartCategory).toBe("notifications");

    const rule = await useMailSmartViews.getState().saveClassificationRule({
      accountId: "acc_1",
      matchType: "sender_email",
      matchValue: "alice@example.com",
      targetCategory: "notifications",
      source: "user",
    });
    expect(rule?.id).toBe("rule_1");
  });

  it("creates and deletes a custom Smart View", async () => {
    const custom: SmartView = {
      id: "sv_1",
      accountId: "acc_1",
      name: "GitHub",
      icon: "filter",
      query: "domain:github.com",
      sortOrder: 4,
      isBuiltin: false,
      isHidden: false,
      createdAtMs: 2000,
    };
    mocks.mailSaveSmartView.mockResolvedValue(custom);
    mocks.mailDeleteSmartView.mockResolvedValue(true);
    mocks.mailListSmartViews.mockResolvedValue([
      ...BUILTIN_VIEWS,
      { ...custom, badgeCount: 3 },
    ]);

    const saved = await useMailSmartViews.getState().saveSmartView({
      accountId: "acc_1",
      name: "GitHub",
      icon: "filter",
      query: "domain:github.com",
    });
    expect(saved?.id).toBe("sv_1");

    useMailSmartViews.setState({ activeSmartViewId: "sv_1" });
    const deleted = await useMailSmartViews.getState().deleteSmartView("sv_1");
    expect(deleted).toBe(true);
    expect(useMailSmartViews.getState().activeSmartViewId).toBeNull();
  });

  it("applies optimistic star/read updates and archive removal with replacement inside Smart Views", () => {
    useMailSmartViews.setState({
      views: BUILTIN_VIEWS,
      activeSmartViewId: "builtin:reminders",
      threads: [
        { thread: makeThread("t1"), reminder: null },
        { thread: makeThread("t2"), reminder: null },
      ],
    });

    const starPatch = applySmartViewOptimisticPatch(
      "t1",
      { kind: "setFlagged", flagged: true },
      "t1",
      [],
    );
    expect(starPatch?.removed).toBe(false);
    expect(useMailSmartViews.getState().threads[0]?.thread.isFlagged).toBe(true);

    const archivePatch = applySmartViewOptimisticPatch(
      "t1",
      { kind: "archive" },
      "t1",
      [],
    );
    expect(archivePatch?.removed).toBe(true);
    expect(archivePatch?.replacementThreadId).toBe("t2");
    expect(
      useMailSmartViews.getState().threads.map((i) => i.thread.id),
    ).toEqual(["t2"]);
  });

  it("does not install an older Smart View refresh over a newer one", async () => {
    useMail.setState({ activeAccountId: "acc_1" });
    useMailSmartViews.setState({ activeSmartViewId: "builtin:reminders" });
    let resolveFirst!: (items: SmartViewThreadItem[]) => void;
    mocks.mailListSmartViewThreads
      .mockImplementationOnce(() => new Promise<SmartViewThreadItem[]>((resolve) => { resolveFirst = resolve; }))
      .mockResolvedValueOnce([{ thread: { ...makeThread("t1"), isFlagged: true }, reminder: null }]);

    const older = useMailSmartViews.getState().refreshForAccount("acc_1");
    await vi.waitFor(() => expect(mocks.mailListSmartViewThreads).toHaveBeenCalledTimes(1));
    const newer = useMailSmartViews.getState().refreshForAccount("acc_1");
    await newer;
    resolveFirst([{ thread: makeThread("t1"), reminder: null }]);
    await older;

    expect(useMailSmartViews.getState().threads[0]?.thread.isFlagged).toBe(true);
  });
});
