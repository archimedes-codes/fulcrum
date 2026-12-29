import { useEffect, useMemo, useState, type ReactElement } from "react";
import {
  PencilIcon,
  PlusIcon,
  RefreshCwIcon,
  SparklesIcon,
  Trash2Icon,
} from "lucide-react";

import type {
  ClassificationRule,
  SmartCategory,
  SmartView,
} from "@/lib/tauri";
import { useMail } from "@/store/mail";
import { useMailSmartViews } from "@/store/mailSmartViews";
import { cn } from "@/components/lib/utils";
import { MutedCaption } from "@/components/MutedCaption";
import { Button } from "@/components/ui/button";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import RuleAuditModal from "@/components/mail/RuleAuditModal";
import SmartViewModal, {
  renderSmartViewIcon,
} from "@/components/mail/SmartViewModal";
import {
  SettingsBadge,
  SettingsDataRow,
  SettingsGroupCard,
  SettingsRow,
  closedSelectValue,
} from "./primitives";
import { mergeMailSettings } from "./AccountsSection";

const WAITING_DAY_OPTIONS: readonly { value: string; label: string }[] = [
  { value: "1", label: "1 day" },
  { value: "2", label: "2 days" },
  { value: "3", label: "3 days" },
  { value: "5", label: "5 days" },
  { value: "7", label: "7 days" },
];

const WAITING_DAY_VALUES = WAITING_DAY_OPTIONS.map((o) => o.value);

const CATEGORY_LABELS: Record<SmartCategory, string> = {
  people: "Direct",
  notifications: "Notifications",
  newsletters: "Newsletters",
  invitations: "Invitations",
};

interface RuleGroup {
  key: string;
  label: string;
  rules: ClassificationRule[];
}

export default function SmartViewsRulesSection({ viewsOnly = false, allowAI = true }: { viewsOnly?: boolean; allowAI?: boolean }): ReactElement {
  const settings = useMail((s) => s.settings);
  const loadedOnce = useMail((s) => s.loadedOnce);
  const loadInitial = useMail((s) => s.loadInitial);
  const saveSettings = useMail((s) => s.saveSettings);
  const activeAccountId = useMail((s) => s.activeAccountId);

  const views = useMailSmartViews((s) => s.allViews);
  const rules = useMailSmartViews((s) => s.rules);
  const loadAllViews = useMailSmartViews((s) => s.loadAllViews);
  const loadRules = useMailSmartViews((s) => s.loadRules);
  const saveSmartView = useMailSmartViews((s) => s.saveSmartView);
  const deleteSmartView = useMailSmartViews((s) => s.deleteSmartView);
  const toggleRule = useMailSmartViews((s) => s.toggleRule);
  const deleteRule = useMailSmartViews((s) => s.deleteRule);
  const reapplyRules = useMailSmartViews((s) => s.reapplyRules);

  const [reapplying, setReapplying] = useState(false);
  const [viewModalOpen, setViewModalOpen] = useState(false);
  const [editingView, setEditingView] = useState<SmartView | null>(null);
  const [auditModalOpen, setAuditModalOpen] = useState(false);

  useEffect(() => {
    if (!loadedOnce) {
      void loadInitial();
    }
  }, [loadedOnce, loadInitial]);

  useEffect(() => {
    if (activeAccountId) {
      void loadAllViews(activeAccountId);
    }
    if (!viewsOnly) void loadRules(activeAccountId);
  }, [activeAccountId, loadAllViews, loadRules, viewsOnly]);

  const effectiveSettings = mergeMailSettings(settings);

  const ruleGroups = useMemo<RuleGroup[]>(() => {
    const user: ClassificationRule[] = [];
    const approved: ClassificationRule[] = [];
    const learned: ClassificationRule[] = [];
    for (const rule of rules) {
      if (rule.source === "agent_approved") approved.push(rule);
      else if (rule.source === "learned_once") learned.push(rule);
      else user.push(rule);
    }
    return [
      { key: "user", label: "Your rules", rules: user },
      { key: "agent_approved", label: "AI-approved", rules: approved },
      { key: "learned_once", label: "AI-learned", rules: learned },
    ];
  }, [rules]);

  const handleWaitingDaysChange = async (val: string) => {
    const parsed = Number.parseInt(val, 10);
    if (!Number.isFinite(parsed)) return;
    await saveSettings({
      ...effectiveSettings,
      waitingReminderDays: Math.min(30, Math.max(1, parsed)),
    });
    if (activeAccountId) {
      void useMailSmartViews.getState().refreshForAccount(activeAccountId);
    }
  };

  const handleLearnOnceChange = (checked: boolean) => {
    void saveSettings({
      ...effectiveSettings,
      learnOnceAiClassifier: checked,
    });
  };

  const handleReapply = async () => {
    if (!activeAccountId || reapplying) return;
    setReapplying(true);
    try {
      await reapplyRules(activeAccountId);
    } finally {
      setReapplying(false);
    }
  };

  const handleToggleViewVisibility = (view: SmartView) => {
    void saveSmartView({
      id: view.id,
      accountId: view.accountId,
      name: view.name,
      icon: view.icon,
      query: view.query,
      sortOrder: view.sortOrder,
      isHidden: !view.isHidden,
    });
  };

  return (
    <div className="flex flex-col gap-4">
      {!viewsOnly && <SettingsGroupCard>
        <SettingsRow
          settingId="smart-views.waiting-days"
          label="Waiting for reply window"
          description="How many days after you send a reply before an unanswered thread appears in Reminders."
          control={
            <Select
              value={closedSelectValue(
                String(effectiveSettings.waitingReminderDays),
                WAITING_DAY_VALUES,
                "3",
              )}
              onValueChange={(val) => void handleWaitingDaysChange(val)}
            >
              <SelectTrigger aria-label="Waiting for reply window" className="w-40">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {WAITING_DAY_OPTIONS.map((opt) => (
                  <SelectItem key={opt.value} value={opt.value}>
                    {opt.label}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          }
        />

        <SettingsRow
          settingId="smart-views.learn-once"
          label="Learn-once AI classifier"
          description="Automatically classify unknown incoming senders once using your Mail AI model and save a local rule so the same sender is never sent to an LLM twice."
          control={
            <Switch
              aria-label="Learn-once AI classifier"
              checked={effectiveSettings.learnOnceAiClassifier}
              onCheckedChange={handleLearnOnceChange}
            />
          }
        />

        <SettingsRow
          settingId="smart-views.reapply"
          label="Re-apply classification rules"
          description="Re-evaluate locally cached emails against your current rules and built-in heuristics without refetching from your mail server."
          control={
            <Button
              type="button"
              variant="secondary"
              size="sm"
              disabled={!activeAccountId || reapplying}
              onClick={() => void handleReapply()}
            >
              <RefreshCwIcon
                className={cn("size-3.5", reapplying && "animate-spin")}
              />
              Re-apply rules
            </Button>
          }
        />
      </SettingsGroupCard>}

      <SettingsGroupCard>
        <SettingsDataRow settingId="smart-views.views">
          <div className="flex items-center justify-between gap-2">
            <div>
              <div className="m3-title-small-emph text-foreground">
                Smart Views
              </div>
              <MutedCaption as="p" className="mt-0.5">
                Dynamic sidebar views powered by local search queries.
              </MutedCaption>
            </div>
            <Button
              type="button"
              variant="secondary"
              size="sm"
              onClick={() => {
                setEditingView(null);
                setViewModalOpen(true);
              }}
            >
              <PlusIcon className="size-3.5" />
              New View
            </Button>
          </div>
        </SettingsDataRow>

        {views.length === 0 ? (
          <SettingsDataRow>
            <MutedCaption as="p">
              Connect a mail account to view and customize Smart Views.
            </MutedCaption>
          </SettingsDataRow>
        ) : (
          views.map((view) => (
            <SettingsDataRow
              key={view.id}
              className="flex items-center justify-between gap-3"
            >
              <div className="flex min-w-0 flex-1 items-center gap-2.5">
                <span className="text-foreground-subtle">
                  {renderSmartViewIcon(view.icon)}
                </span>
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-2">
                    <span className="truncate text-ui-sm font-medium text-foreground">
                      {view.name}
                    </span>
                    {view.isBuiltin ? (
                      <SettingsBadge>Built-in</SettingsBadge>
                    ) : null}
                  </div>
                  <div className="truncate font-mono text-[11px] text-foreground-subtlest">
                    {view.query}
                  </div>
                </div>
              </div>
              <div className="flex shrink-0 items-center gap-1.5">
                <Switch
                  aria-label={`Show ${view.name}`}
                  checked={!view.isHidden}
                  onCheckedChange={() => handleToggleViewVisibility(view)}
                />
                <Button
                  type="button"
                  variant="ghost"
                  size="icon-xs"
                  aria-label={`Edit ${view.name}`}
                  onClick={() => {
                    setEditingView(view);
                    setViewModalOpen(true);
                  }}
                >
                  <PencilIcon className="size-3.5" />
                </Button>
                {!view.isBuiltin ? (
                  <Button
                    type="button"
                    variant="ghost"
                    size="icon-xs"
                    aria-label={`Delete ${view.name}`}
                    onClick={() => void deleteSmartView(view.id)}
                    className="text-destructive hover:text-destructive"
                  >
                    <Trash2Icon className="size-3.5" />
                  </Button>
                ) : null}
              </div>
            </SettingsDataRow>
          ))
        )}
      </SettingsGroupCard>

      {!viewsOnly && <SettingsGroupCard>
        <SettingsDataRow settingId="smart-views.rules">
          <div className="flex items-center justify-between gap-2">
            <div>
              <div className="m3-title-small-emph text-foreground">
                Learned Rules
              </div>
              <MutedCaption as="p" className="mt-0.5">
                Deterministic local rules evaluated before built-in heuristics.
              </MutedCaption>
            </div>
            <Button
              type="button"
              variant="secondary"
              size="sm"
              disabled={!activeAccountId}
              onClick={() => setAuditModalOpen(true)}
            >
              <SparklesIcon className="size-3.5" />
              Audit Inbox &amp; Suggest Rules
            </Button>
          </div>
        </SettingsDataRow>

        {rules.length === 0 ? (
          <SettingsDataRow>
            <MutedCaption as="p">
              No learned rules yet. Reclassify a sender or run “Audit Inbox &amp; Suggest Rules” to create rules.
            </MutedCaption>
          </SettingsDataRow>
        ) : (
          ruleGroups.map((group) =>
            group.rules.length === 0 ? null : (
              <div key={group.key} className="border-t border-border">
                <div className="bg-m3-surface-low/50 px-4 py-1.5 text-[11px] font-semibold uppercase tracking-wider text-foreground-subtlest">
                  {group.label} ({group.rules.length})
                </div>
                {group.rules.map((rule) => {
                  const matchDisplay =
                    rule.matchType === "sender_domain"
                      ? `*@${rule.matchValue}`
                      : rule.matchValue;
                  return (
                    <SettingsDataRow
                      key={rule.id}
                      className="flex items-center justify-between gap-3"
                    >
                      <div className="min-w-0 flex-1">
                        <div className="flex flex-wrap items-center gap-2">
                          <span className="truncate font-mono text-ui-xs font-medium text-foreground">
                            {matchDisplay}
                          </span>
                          <SettingsBadge>
                            {CATEGORY_LABELS[rule.targetCategory]}
                          </SettingsBadge>
                        </div>
                        {rule.reason ? (
                          <MutedCaption as="p" className="mt-0.5 truncate">
                            {rule.reason}
                          </MutedCaption>
                        ) : null}
                      </div>
                      <div className="flex shrink-0 items-center gap-1.5">
                        <Switch
                          aria-label={`Enable rule ${matchDisplay}`}
                          checked={rule.enabled}
                          onCheckedChange={(checked) =>
                            void toggleRule(rule, checked)
                          }
                        />
                        <Button
                          type="button"
                          variant="ghost"
                          size="icon-xs"
                          aria-label={`Delete rule ${matchDisplay}`}
                          onClick={() => void deleteRule(rule.id)}
                          className="text-destructive hover:text-destructive"
                        >
                          <Trash2Icon className="size-3.5" />
                        </Button>
                      </div>
                    </SettingsDataRow>
                  );
                })}
              </div>
            ),
          )
        )}
      </SettingsGroupCard>}

      <SmartViewModal
        allowAI={allowAI}
        open={viewModalOpen}
        onOpenChange={setViewModalOpen}
        editingView={editingView}
      />
      <RuleAuditModal
        open={auditModalOpen}
        onOpenChange={setAuditModalOpen}
      />
    </div>
  );
}
