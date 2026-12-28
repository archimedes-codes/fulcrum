import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";

import SmartViewsRulesSection from "./SmartViewsRulesSection";
import { DEFAULT_MAIL_SETTINGS } from "./AccountsSection";
import { useMail } from "@/store/mail";
import { useMailSmartViews } from "@/store/mailSmartViews";
import type {
  ClassificationRule,
  MailSettings,
  SmartViewWithCount,
} from "@/lib/tauri";

const VIEW_REMINDERS: SmartViewWithCount = {
  id: "builtin:reminders",
  accountId: null,
  name: "Reminders",
  icon: "bell",
  query: "needs:action OR is:waiting",
  sortOrder: 0,
  isBuiltin: true,
  isHidden: false,
  createdAtMs: 1,
  badgeCount: 2,
};

const VIEW_CUSTOM: SmartViewWithCount = {
  id: "sv_github",
  accountId: "acc-1",
  name: "GitHub",
  icon: "sparkles",
  query: "in:inbox domain:github.com",
  sortOrder: 4,
  isBuiltin: false,
  isHidden: false,
  createdAtMs: 2,
  badgeCount: 1,
};

const RULE_USER: ClassificationRule = {
  id: "r_user",
  accountId: "acc-1",
  matchType: "sender_email",
  matchValue: "alerts@bank.example",
  targetCategory: "notifications",
  source: "user",
  reason: "Bank alerts",
  enabled: true,
  createdAtMs: 100,
  lastMatchedAtMs: null,
};

const RULE_APPROVED: ClassificationRule = {
  id: "r_approved",
  accountId: "acc-1",
  matchType: "sender_domain",
  matchValue: "digest.example",
  targetCategory: "newsletters",
  source: "agent_approved",
  reason: "Weekly newsletter",
  enabled: true,
  createdAtMs: 200,
  lastMatchedAtMs: null,
};

const RULE_LEARNED: ClassificationRule = {
  id: "r_learned",
  accountId: "acc-1",
  matchType: "sender_email",
  matchValue: "bot@ci.example",
  targetCategory: "notifications",
  source: "learned_once",
  reason: "Automated CI updates",
  enabled: false,
  createdAtMs: 300,
  lastMatchedAtMs: null,
};

function seedStores(overrides: {
  settings?: MailSettings;
  views?: SmartViewWithCount[];
  rules?: ClassificationRule[];
} = {}) {
  const saveSettings = vi.fn().mockResolvedValue(undefined);
  const loadViews = vi.fn().mockResolvedValue(undefined);
  const loadAllViews = vi.fn().mockResolvedValue(undefined);
  const refreshForAccount = vi.fn().mockResolvedValue(undefined);
  const loadRules = vi.fn().mockResolvedValue(undefined);
  const saveSmartView = vi.fn().mockResolvedValue(null);
  const deleteSmartView = vi.fn().mockResolvedValue(true);
  const toggleRule = vi.fn().mockResolvedValue(true);
  const deleteRule = vi.fn().mockResolvedValue(true);
  const reapplyRules = vi.fn().mockResolvedValue(3);

  useMail.setState({
    ...useMail.getInitialState(),
    loadedOnce: true,
    activeAccountId: "acc-1",
    settings: overrides.settings ?? { ...DEFAULT_MAIL_SETTINGS },
    loadInitial: vi.fn().mockResolvedValue(undefined),
    saveSettings,
  });

  const seededViews = overrides.views ?? [VIEW_REMINDERS, VIEW_CUSTOM];
  useMailSmartViews.setState({
    ...useMailSmartViews.getInitialState(),
    views: seededViews.filter((v) => !v.isHidden),
    allViews: seededViews,
    rules: overrides.rules ?? [RULE_USER, RULE_APPROVED, RULE_LEARNED],
    loadViews,
    loadAllViews,
    refreshForAccount,
    loadRules,
    saveSmartView,
    deleteSmartView,
    toggleRule,
    deleteRule,
    reapplyRules,
  });

  return {
    saveSettings,
    loadViews,
    loadAllViews,
    refreshForAccount,
    loadRules,
    saveSmartView,
    deleteSmartView,
    toggleRule,
    deleteRule,
    reapplyRules,
  };
}

beforeEach(() => {
  seedStores();
});

afterEach(() => {
  cleanup();
});

describe("SmartViewsRulesSection", () => {
  it("renders all indexed data-setting-id anchors and updates waiting window, learn-once switch, and reapply", async () => {
    const { saveSettings, reapplyRules, refreshForAccount, loadAllViews } =
      seedStores();
    render(<SmartViewsRulesSection />);

    expect(loadAllViews).toHaveBeenCalledWith("acc-1");

    for (const id of [
      "smart-views.waiting-days",
      "smart-views.learn-once",
      "smart-views.reapply",
      "smart-views.views",
      "smart-views.rules",
    ]) {
      expect(
        document.querySelector(`[data-setting-id="${id}"]`),
        `expected data-setting-id="${id}"`,
      ).toBeTruthy();
    }

    fireEvent.click(
      screen.getByRole("combobox", { name: "Waiting for reply window" }),
    );
    fireEvent.click(screen.getByRole("option", { name: "5 days" }));
    expect(saveSettings).toHaveBeenCalledWith(
      expect.objectContaining({ waitingReminderDays: 5 }),
    );
    await Promise.resolve();
    expect(refreshForAccount).toHaveBeenCalledWith("acc-1");

    const learnSwitch = screen.getByRole("switch", {
      name: "Learn-once AI classifier",
    });
    expect(learnSwitch.getAttribute("aria-checked")).toBe("false");
    fireEvent.click(learnSwitch);
    expect(saveSettings).toHaveBeenLastCalledWith(
      expect.objectContaining({ learnOnceAiClassifier: true }),
    );

    fireEvent.click(screen.getByRole("button", { name: "Re-apply rules" }));
    expect(reapplyRules).toHaveBeenCalledWith("acc-1");
  });

  it("renders Smart Views (hiding Delete on built-ins and showing hidden built-ins) and grouped Learned Rules", () => {
    const hiddenBuiltin: SmartViewWithCount = {
      ...VIEW_REMINDERS,
      id: "builtin:invitations",
      name: "Invitations",
      isHidden: true,
    };
    const { deleteSmartView, toggleRule, deleteRule } = seedStores({
      views: [VIEW_REMINDERS, hiddenBuiltin, VIEW_CUSTOM],
    });
    render(<SmartViewsRulesSection />);

    expect(screen.getByText("Reminders")).toBeTruthy();
    expect(screen.getByText("Invitations")).toBeTruthy();
    expect(
      screen.getByRole("switch", { name: "Show Invitations" }).getAttribute("aria-checked"),
    ).toBe("false");
    expect(screen.queryByRole("button", { name: "Delete Reminders" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Delete Invitations" })).toBeNull();
    expect(screen.getByText("GitHub")).toBeTruthy();
    expect(screen.getByText("Your rules (1)")).toBeTruthy();
    expect(screen.getByText("AI-approved (1)")).toBeTruthy();
    expect(screen.getByText("AI-learned (1)")).toBeTruthy();
    expect(screen.getByText("*@digest.example")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Delete GitHub" }));
    expect(deleteSmartView).toHaveBeenCalledWith("sv_github");

    fireEvent.click(
      screen.getByRole("switch", { name: "Enable rule alerts@bank.example" }),
    );
    expect(toggleRule).toHaveBeenCalledWith(RULE_USER, false);

    fireEvent.click(
      screen.getByRole("button", { name: "Delete rule *@digest.example" }),
    );
    expect(deleteRule).toHaveBeenCalledWith("r_approved");
  });
});
