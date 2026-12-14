import { useState, type ReactElement } from "react";
import {
  ArrowRightIcon,
  BookmarkCheckIcon,
  BookmarkPlusIcon,
  CheckSquareIcon,
  GitBranchIcon,
  SparklesIcon,
  TerminalIcon,
  ZapIcon,
} from "lucide-react";
import { DEFAULT_WORKFLOW_DOCUMENT } from "@/lib/onboarding";
import { useWorkflows } from "@/store/workflows";
import { useOnboarding } from "@/store/onboarding";
import { Button } from "@/components/ui/button";
import { Badge } from "@/components/ui/badge";
import { cn } from "@/components/lib/utils";

export default function OnboardingWorkflowsStep(): ReactElement {
  const applyDefaultWorkflow = useOnboarding((s) => s.applyDefaultWorkflow);
  const setApplyDefaultWorkflow = useOnboarding(
    (s) => s.setApplyDefaultWorkflow,
  );
  const presets = useWorkflows((s) => s.presets);
  const savePreset = useWorkflows((s) => s.savePreset);

  const [selectedNodeId, setSelectedNodeId] = useState<string>("research");

  const alreadySaved = presets.some(
    (p) => p.name.toLowerCase() === DEFAULT_WORKFLOW_DOCUMENT.name.toLowerCase(),
  );

  const selectedNode =
    DEFAULT_WORKFLOW_DOCUMENT.nodes.find((n) => n.id === selectedNodeId) ??
    DEFAULT_WORKFLOW_DOCUMENT.nodes[0]!;
  const outgoingEdges = DEFAULT_WORKFLOW_DOCUMENT.edges.filter(
    (e) => e.from === selectedNode.id,
  );
  const outgoingLabels = outgoingEdges
    .map(
      (edge) =>
        DEFAULT_WORKFLOW_DOCUMENT.nodes.find((n) => n.id === edge.to)?.label ??
        edge.to,
    )
    .filter(Boolean);

  return (
    <div className="space-y-6" data-testid="onboarding-step-workflows">
      <div className="space-y-1.5">
        <div className="flex items-center gap-2 text-primary">
          <GitBranchIcon className="size-4" aria-hidden="true" />
          <span className="text-ui-sm font-medium">
            Step 3 · Tasks & Workflows
          </span>
        </div>
        <h2 className="text-xl font-semibold tracking-tight text-foreground">
          How Tasks and Workflows fit together
        </h2>
        <p className="text-ui-base leading-6 text-foreground-subtle">
          Fulcrum turns coding work into repeatable stages instead of
          one-off prompts.
        </p>
      </div>

      {/* Two-card concept overview */}
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <div className="rounded-xl border border-card-border bg-card p-4">
          <div className="flex items-center gap-2 text-ui-base font-medium text-foreground">
            <CheckSquareIcon
              className="size-4 text-primary"
              aria-hidden="true"
            />
            Tasks
          </div>
          <p className="mt-1.5 text-ui-sm leading-5 text-foreground-subtle">
            Every Space has a Kanban board of Task cards. Each card holds the
            goal, its linked chat sessions, and durable artifacts (research
            notes, specs, and plans) so context never gets lost between turns.
          </p>
        </div>

        <div className="rounded-xl border border-card-border bg-card p-4">
          <div className="flex items-center gap-2 text-ui-base font-medium text-foreground">
            <GitBranchIcon
              className="size-4 text-primary"
              aria-hidden="true"
            />
            Workflows
          </div>
          <p className="mt-1.5 text-ui-sm leading-5 text-foreground-subtle">
            The Workflow canvas defines your board&apos;s columns, which{" "}
            <span className="font-mono text-foreground">$skill</span> starts
            when a card enters a stage, and whether finished cards auto-advance
            to the next stage. You can also save, export, and import workflows
            across Spaces.
          </p>
        </div>
      </div>

      {/* Default workflow interactive preview */}
      <div className="rounded-xl border border-card-border bg-card p-4 space-y-4">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div>
            <div className="flex items-center gap-2">
              <h3 className="text-ui-base font-semibold text-foreground">
                Default workflow
              </h3>
              <Badge variant="outline">
                {DEFAULT_WORKFLOW_DOCUMENT.nodes.length} stages ·{" "}
                {DEFAULT_WORKFLOW_DOCUMENT.edges.length} edges
              </Badge>
            </div>
            <p className="mt-1 text-ui-sm text-foreground-subtle">
              {DEFAULT_WORKFLOW_DOCUMENT.description}
            </p>
          </div>
          <Button
            type="button"
            variant="outline"
            size="sm"
            onClick={() =>
              savePreset(
                DEFAULT_WORKFLOW_DOCUMENT.name,
                DEFAULT_WORKFLOW_DOCUMENT,
              )
            }
          >
            {alreadySaved ? (
              <>
                <BookmarkCheckIcon className="size-3.5 text-primary" />
                Saved in library
              </>
            ) : (
              <>
                <BookmarkPlusIcon className="size-3.5" />
                Save to library
              </>
            )}
          </Button>
        </div>

        {/* Visual pipeline */}
        <div
          className="flex flex-wrap items-center gap-2 rounded-lg border border-card-border bg-panel p-3"
          role="listbox"
          aria-label="Default workflow stages"
        >
          {DEFAULT_WORKFLOW_DOCUMENT.nodes.map((node, idx) => {
            const isSelected = node.id === selectedNode.id;
            return (
              <div key={node.id} className="flex items-center gap-2">
                <button
                  type="button"
                  role="option"
                  aria-selected={isSelected}
                  onClick={() => setSelectedNodeId(node.id)}
                  className={cn(
                    "flex flex-col gap-1.5 rounded-lg border px-3 py-2 text-left transition-colors",
                    isSelected
                      ? "border-primary bg-primary/10 text-foreground"
                      : "border-card-border bg-card text-foreground hover:bg-hover",
                  )}
                >
                  <span className="text-ui-sm font-medium">{node.label}</span>
                  <div className="flex flex-wrap items-center gap-1">
                    {node.auto && (
                      <span className="inline-flex items-center gap-0.5 rounded bg-panel px-1.5 py-0.5 text-[11px] text-foreground-subtle">
                        <ZapIcon className="size-3 text-primary" />
                        Auto
                      </span>
                    )}
                    {node.skill && (
                      <span className="inline-flex items-center gap-0.5 rounded bg-panel px-1.5 py-0.5 font-mono text-[11px] text-foreground-subtle">
                        <SparklesIcon className="size-3 text-primary" />$
                        {node.skill}
                      </span>
                    )}
                    {node.promptPrefix && (
                      <span className="inline-flex items-center gap-0.5 rounded bg-panel px-1.5 py-0.5 text-[11px] text-foreground-subtle">
                        <TerminalIcon className="size-3" />
                        Prompt
                      </span>
                    )}
                  </div>
                </button>
                {idx < DEFAULT_WORKFLOW_DOCUMENT.nodes.length - 1 && (
                  <ArrowRightIcon
                    className="size-3.5 shrink-0 text-foreground-subtle"
                    aria-hidden="true"
                  />
                )}
              </div>
            );
          })}
        </div>

        {/* Selected stage inspector */}
        <div
          className="rounded-lg border border-card-border bg-panel/60 px-3.5 py-3 text-ui-sm"
          data-testid="default-workflow-stage-detail"
        >
          <div className="flex flex-wrap items-center gap-2 font-medium text-foreground">
            <span>{selectedNode.label}</span>
            <span className="font-mono text-foreground-subtle">
              ({selectedNode.id})
            </span>
            {outgoingLabels.length > 0 && (
              <span className="text-foreground-subtle">
                → {outgoingLabels.join(", ")}
              </span>
            )}
          </div>
          <div className="mt-1.5 flex flex-wrap gap-x-4 gap-y-1 text-foreground-subtle">
            <span>
              Skill:{" "}
              <span className="font-mono text-foreground">
                {selectedNode.skill ? `$${selectedNode.skill}` : "None"}
              </span>
            </span>
            <span>
              Auto-advance:{" "}
              <span className="text-foreground">
                {selectedNode.auto ? "On" : "Off"}
              </span>
            </span>
            {selectedNode.promptPrefix && (
              <span>
                Extra prompt:{" "}
                <span className="font-mono text-foreground">
                  {selectedNode.promptPrefix}
                </span>
              </span>
            )}
          </div>
        </div>

        {/* Apply-to-first-space opt-in */}
        <label className="flex cursor-pointer items-center gap-2.5 text-ui-base text-foreground">
          <input
            type="checkbox"
            checked={applyDefaultWorkflow}
            onChange={(e) => setApplyDefaultWorkflow(e.target.checked)}
            className="size-4 accent-primary"
          />
          <span>
            Apply the <span className="font-medium">Default</span> workflow when
            I open my first Space in Step 5
          </span>
        </label>
      </div>
    </div>
  );
}
