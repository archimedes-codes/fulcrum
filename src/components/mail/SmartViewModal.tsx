import { useEffect, useState, type ReactNode } from "react";
import {
  Bell,
  BellRing,
  Calendar,
  Filter,
  Inbox,
  Newspaper,
  Sparkles,
  Star,
  Tag,
  Trash2,
} from "lucide-react";
import type { SmartView } from "../../lib/tauri";
import { useMailSmartViews } from "../../store/mailSmartViews";
import { cn } from "../lib/utils";
import { MutedCaption } from "../MutedCaption";
import { Button } from "../ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "../ui/dialog";

export interface SmartViewIconOption {
  id: string;
  label: string;
  render: () => ReactNode;
}

export const SMART_VIEW_ICONS: readonly SmartViewIconOption[] = [
  { id: "bell", label: "Bell", render: () => <Bell className="size-4 shrink-0" /> },
  {
    id: "bell-ring",
    label: "Alerts",
    render: () => <BellRing className="size-4 shrink-0" />,
  },
  {
    id: "newspaper",
    label: "Newsletter",
    render: () => <Newspaper className="size-4 shrink-0" />,
  },
  {
    id: "calendar",
    label: "Calendar",
    render: () => <Calendar className="size-4 shrink-0" />,
  },
  {
    id: "sparkles",
    label: "Sparkles",
    render: () => <Sparkles className="size-4 shrink-0" />,
  },
  { id: "star", label: "Star", render: () => <Star className="size-4 shrink-0" /> },
  {
    id: "filter",
    label: "Filter",
    render: () => <Filter className="size-4 shrink-0" />,
  },
  {
    id: "inbox",
    label: "Inbox",
    render: () => <Inbox className="size-4 shrink-0" />,
  },
  { id: "tag", label: "Tag", render: () => <Tag className="size-4 shrink-0" /> },
];

export function renderSmartViewIcon(icon: string): ReactNode {
  const found = SMART_VIEW_ICONS.find((opt) => opt.id === icon);
  return found ? found.render() : <Sparkles className="size-4 shrink-0" />;
}

interface SmartViewModalProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  editingView: SmartView | null;
}

export default function SmartViewModal({
  open,
  onOpenChange,
  editingView,
}: SmartViewModalProps) {
  const saveSmartView = useMailSmartViews((s) => s.saveSmartView);
  const deleteSmartView = useMailSmartViews((s) => s.deleteSmartView);
  const [name, setName] = useState("");
  const [icon, setIcon] = useState("sparkles");
  const [query, setQuery] = useState("");
  const [saving, setSaving] = useState(false);
  const [localError, setLocalError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    if (editingView) {
      setName(editingView.name);
      setIcon(editingView.icon || "sparkles");
      setQuery(editingView.query);
    } else {
      setName("");
      setIcon("sparkles");
      setQuery("in:inbox category:direct");
    }
    setLocalError(null);
  }, [open, editingView]);

  const handleSave = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!name.trim()) {
      setLocalError("Please enter a view name.");
      return;
    }
    if (!query.trim()) {
      setLocalError("Please enter a search query.");
      return;
    }
    setSaving(true);
    setLocalError(null);
    try {
      const saved = await saveSmartView({
        id: editingView?.id ?? null,
        accountId: editingView?.accountId ?? null,
        name: name.trim(),
        icon,
        query: query.trim(),
      });
      if (saved) {
        onOpenChange(false);
      } else {
        setLocalError("Could not save Smart View.");
      }
    } finally {
      setSaving(false);
    }
  };

  const handleDelete = async () => {
    if (!editingView) return;
    setSaving(true);
    try {
      const ok = await deleteSmartView(editingView.id);
      if (ok) onOpenChange(false);
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        data-testid="smart-view-modal"
        className="sm:max-w-md"
      >
        <DialogHeader>
          <DialogTitle>
            {editingView ? "Edit Smart View" : "New Smart View"}
          </DialogTitle>
          <DialogDescription>
            Save a dynamic local query as a sidebar view.
          </DialogDescription>
        </DialogHeader>

        <form onSubmit={(e) => void handleSave(e)} className="flex flex-col gap-3.5">
          <div className="flex flex-col gap-1.5">
            <label
              htmlFor="smart-view-name"
              className="text-ui-xs font-medium text-foreground-subtle"
            >
              Name
            </label>
            <input
              id="smart-view-name"
              data-testid="smart-view-name-input"
              type="text"
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="e.g. Direct Inbox, GitHub Alerts"
              className="h-9 rounded-xl border border-m3-outline-variant bg-m3-surface-low px-3 text-ui-sm text-foreground outline-none focus:border-primary"
              autoFocus
            />
          </div>

          <div className="flex flex-col gap-1.5">
            <span className="text-ui-xs font-medium text-foreground-subtle">
              Icon
            </span>
            <div className="flex flex-wrap gap-1.5">
              {SMART_VIEW_ICONS.map((opt) => (
                <button
                  key={opt.id}
                  type="button"
                  aria-label={opt.label}
                  aria-pressed={icon === opt.id}
                  onClick={() => setIcon(opt.id)}
                  className={cn(
                    "flex size-8 cursor-pointer items-center justify-center rounded-xl border transition-colors",
                    icon === opt.id
                      ? "border-transparent bg-m3-secondary-container text-m3-on-secondary-container"
                      : "border-m3-outline-variant bg-m3-surface-low text-foreground-subtle hover:bg-surface-hover hover:text-foreground",
                  )}
                >
                  {opt.render()}
                </button>
              ))}
            </div>
          </div>

          <div className="flex flex-col gap-1.5">
            <label
              htmlFor="smart-view-query"
              className="text-ui-xs font-medium text-foreground-subtle"
            >
              Query
            </label>
            <input
              id="smart-view-query"
              data-testid="smart-view-query-input"
              type="text"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="in:inbox category:direct"
              className="h-9 rounded-xl border border-m3-outline-variant bg-m3-surface-low px-3 font-mono text-ui-xs text-foreground outline-none focus:border-primary"
            />
            <MutedCaption>
              Operators: <code className="font-mono">in:inbox</code>,{" "}
              <code className="font-mono">category:direct|notifications|newsletters|invitations</code>,{" "}
              <code className="font-mono">needs:action</code>,{" "}
              <code className="font-mono">is:waiting</code>,{" "}
              <code className="font-mono">waiting:2d</code>,{" "}
              <code className="font-mono">domain:example.com</code>,{" "}
              <code className="font-mono">OR</code>
            </MutedCaption>
          </div>

          {localError ? (
            <p className="text-ui-xs text-destructive">{localError}</p>
          ) : null}

          <DialogFooter className="mt-1 flex items-center justify-between gap-2 sm:justify-between">
            {editingView ? (
              <Button
                type="button"
                variant="ghost"
                size="sm"
                data-testid="smart-view-delete-btn"
                disabled={saving}
                onClick={() => void handleDelete()}
                className="text-destructive hover:bg-destructive/10 hover:text-destructive"
              >
                <Trash2 className="size-3.5" />
                {editingView.isBuiltin ? "Hide view" : "Delete"}
              </Button>
            ) : (
              <span />
            )}
            <div className="flex items-center gap-2">
              <Button
                type="button"
                variant="ghost"
                size="sm"
                disabled={saving}
                onClick={() => onOpenChange(false)}
              >
                Cancel
              </Button>
              <Button
                type="submit"
                variant="default"
                size="sm"
                data-testid="smart-view-save-btn"
                disabled={saving}
              >
                Save
              </Button>
            </div>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}
