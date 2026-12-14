import { useState, type ReactElement } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import {
  CheckCircle2Icon,
  FolderOpenIcon,
  FolderPlusIcon,
  LayersIcon,
  SparklesIcon,
} from "lucide-react";
import {
  sendPrompt,
  spaceForPath,
  startSession,
  type SpaceCheck,
} from "@/lib/tauri";
import { basenameOfPath } from "@/lib/paths";
import { describeIpcError } from "@/lib/ipcError";
import {
  buildSpaceIntroPrompt,
  DEFAULT_WORKFLOW_DOCUMENT,
} from "@/lib/onboarding";
import { useSessions } from "@/store/sessions";
import { useOnboarding } from "@/store/onboarding";
import { applyWorkflowToSpace, useWorkflows } from "@/store/workflows";
import { useAsyncAction } from "@/hooks/useAsyncAction";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { IpcErrorLine } from "@/components/IpcErrorLine";
import { cn } from "@/components/lib/utils";

interface OnboardingSpaceStepProps {
  onCleanupSkillsSpace: () => Promise<void>;
  onComplete: () => void;
}

export default function OnboardingSpaceStep({
  onCleanupSkillsSpace,
  onComplete,
}: OnboardingSpaceStepProps): ReactElement {
  const existingSpaces = useSessions((s) => s.spaces);
  const addSession = useSessions((s) => s.addSession);
  const addSpace = useSessions((s) => s.addSpace);
  const applyDefaultWorkflow = useOnboarding((s) => s.applyDefaultWorkflow);
  const skillsSessionCwd = useOnboarding((s) => s.skillsSessionCwd);
  const skillsSpaceExistedBefore = useOnboarding(
    (s) => s.skillsSpaceExistedBefore,
  );
  const introducedSpaces = useOnboarding((s) => s.introducedSpaces);
  const markSpaceIntroduced = useOnboarding((s) => s.markSpaceIntroduced);
  const dismiss = useOnboarding((s) => s.dismiss);

  const [cwd, setCwd] = useState("");
  const [check, setCheck] = useState<SpaceCheck | null>(null);
  const [folderError, setFolderError] = useState<string | null>(null);
  const { busy, error, run } = useAsyncAction();

  // Filter out the temporary `~/.agents` space created by Step 4 if it didn't
  // exist before onboarding.
  const selectableExistingSpaces = existingSpaces.filter(
    (space) =>
      skillsSpaceExistedBefore ||
      skillsSessionCwd === null ||
      space.path !== skillsSessionCwd,
  );

  const changeCwd = (next: string) => {
    setCwd(next);
    if (next.trim() === "") {
      setCheck(null);
      setFolderError(null);
      return;
    }
    void (async () => {
      try {
        setCheck(await spaceForPath(next));
        setFolderError(null);
      } catch (e) {
        setCheck(null);
        setFolderError(describeIpcError(e));
      }
    })();
  };

  const pickDirectory = async () => {
    try {
      const selected = await open({ directory: true, multiple: false });
      if (typeof selected === "string") changeCwd(selected);
    } catch {
      // Outside Tauri (unit tests / plain browser) the dialog plugin is unavailable.
    }
  };

  const resolvedPath = check?.canonicalPath ?? cwd.trim();
  const alreadyIntroduced =
    resolvedPath !== "" && introducedSpaces.includes(resolvedPath);

  const openFirstSpace = () => {
    if (cwd.trim() === "" || folderError !== null) return Promise.resolve();
    return run(async () => {
      await onCleanupSkillsSpace();

      const info = await startSession(cwd.trim());
      addSession(info);
      addSpace(info.cwd);

      if (applyDefaultWorkflow) {
        useWorkflows
          .getState()
          .savePreset(
            DEFAULT_WORKFLOW_DOCUMENT.name,
            DEFAULT_WORKFLOW_DOCUMENT,
          );
        try {
          await applyWorkflowToSpace(info.cwd, DEFAULT_WORKFLOW_DOCUMENT);
        } catch (wfErr) {
          console.error("Failed to apply default workflow to space", wfErr);
        }
      }

      // Kick off the one-time Space introduction skill if this Space hasn't run
      // it yet.
      if (!useOnboarding.getState().hasIntroducedSpace(info.cwd)) {
        markSpaceIntroduced(info.cwd);
        const spaceName = basenameOfPath(info.cwd) || info.cwd;
        const prompt = buildSpaceIntroPrompt(spaceName);
        const sessions = useSessions.getState();
        sessions.addUserMessage(info.sessionId, prompt);
        sessions.beginTurn(info.sessionId);
        void sendPrompt(info.sessionId, prompt)
          .then((reason) => {
            useSessions.getState().turnCompleted(info.sessionId, reason);
          })
          .catch((err) => {
            useSessions.getState().turnCompleted(info.sessionId, "end_turn");
            useSessions
              .getState()
              .addSystemLine(info.sessionId, describeIpcError(err));
          });
      }

      dismiss();
      onComplete();
    });
  };

  return (
    <div className="space-y-6" data-testid="onboarding-step-space">
      <div className="space-y-1.5">
        <div className="flex items-center gap-2 text-primary">
          <FolderOpenIcon className="size-4" aria-hidden="true" />
          <span className="text-ui-sm font-medium">Step 5 · Spaces</span>
        </div>
        <h2 className="text-xl font-semibold tracking-tight text-foreground">
          Open your first Space
        </h2>
        <p className="text-ui-base leading-6 text-foreground-subtle">
          A <span className="font-medium text-foreground">Space</span> is a
          project folder in Fulcrum. Each Space gets its own tab along the
          top bar, isolated chat sessions, Task board, Workflow, and
          project-local{" "}
          <span className="font-mono text-foreground">.agents/</span> skills.
        </p>
      </div>

      {/* How spaces work & how to add more */}
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <div className="rounded-xl border border-card-border bg-card p-4">
          <div className="flex items-center gap-2 text-ui-base font-medium text-foreground">
            <LayersIcon className="size-4 text-primary" aria-hidden="true" />
            What a Space does
          </div>
          <p className="mt-1.5 text-ui-sm leading-5 text-foreground-subtle">
            Sessions started inside a Space run with that folder as their
            working directory, share its Task board and Workflow, and stay
            grouped cleanly in the left sidebar.
          </p>
        </div>

        <div className="rounded-xl border border-card-border bg-card p-4">
          <div className="flex items-center gap-2 text-ui-base font-medium text-foreground">
            <FolderPlusIcon
              className="size-4 text-primary"
              aria-hidden="true"
            />
            How to add Spaces anytime
          </div>
          <p className="mt-1.5 text-ui-sm leading-5 text-foreground-subtle">
            Click the <span className="font-mono text-foreground">+</span>{" "}
            button in the top tab strip or press{" "}
            <span className="font-mono text-foreground">⌘O</span> /{" "}
            <span className="font-mono text-foreground">Ctrl+O</span> to open
            another project folder as a Space. Closing a tab hides the Space
            without deleting your chat history.
          </p>
        </div>
      </div>

      {/* Picker card */}
      <div className="space-y-4 rounded-xl border border-card-border bg-card p-5">
        <label className="flex flex-col gap-1.5 text-ui-base font-medium text-foreground">
          Which folder would you like to open first?
          <div className="flex gap-2">
            <Input
              value={cwd}
              onChange={(e) => changeCwd(e.target.value)}
              placeholder="/path/to/your/project"
              aria-label="Space folder path"
              className="flex-1 font-normal"
            />
            <Button
              type="button"
              variant="outline"
              onClick={() => void pickDirectory()}
            >
              Browse…
            </Button>
          </div>
          {folderError && <IpcErrorLine error={folderError} />}
        </label>

        {selectableExistingSpaces.length > 0 && (
          <div className="space-y-1.5">
            <div className="text-ui-sm text-foreground-subtle">
              Or pick an open Space:
            </div>
            <div className="flex flex-wrap gap-1.5">
              {selectableExistingSpaces.map((space) => {
                const selected = cwd.trim() === space.path;
                return (
                  <button
                    key={space.path}
                    type="button"
                    onClick={() => changeCwd(space.path)}
                    className={cn(
                      "rounded-md border px-2.5 py-1 text-ui-sm transition-colors",
                      selected
                        ? "border-primary bg-primary/10 text-foreground"
                        : "border-card-border bg-panel text-foreground-subtle hover:text-foreground",
                    )}
                  >
                    {basenameOfPath(space.path) || space.path}
                  </button>
                );
              })}
            </div>
          </div>
        )}

        {/* What will happen on open */}
        <div className="space-y-1.5 rounded-lg border border-card-border bg-panel px-3.5 py-3 text-ui-sm text-foreground-subtle">
          <div className="flex items-start gap-2">
            {alreadyIntroduced ? (
              <>
                <CheckCircle2Icon
                  className="mt-0.5 size-4 shrink-0 text-primary"
                  aria-hidden="true"
                />
                <span>
                  The one-time Space introduction skill already ran in this
                  folder — opening directly into a fresh session.
                </span>
              </>
            ) : (
              <>
                <SparklesIcon
                  className="mt-0.5 size-4 shrink-0 text-primary"
                  aria-hidden="true"
                />
                <span>
                  On first open in this Space, Fulcrum will automatically
                  launch a one-time{" "}
                  <span className="font-mono text-foreground">
                    $space-onboarding
                  </span>{" "}
                  session that reads the project and helps get it ready.
                </span>
              </>
            )}
          </div>
          {applyDefaultWorkflow && (
            <div className="pl-6 text-foreground-subtle">
              • Also applies the{" "}
              <span className="font-medium text-foreground">Default</span>{" "}
              workflow to this Space&apos;s Task board.
            </div>
          )}
        </div>

        {error && <IpcErrorLine error={error} />}

        <div className="flex flex-wrap items-center justify-between gap-3 pt-1">
          <Button
            type="button"
            disabled={busy || cwd.trim() === "" || folderError !== null}
            onClick={() => void openFirstSpace()}
          >
            <FolderOpenIcon className="size-4" aria-hidden="true" />
            {busy ? "Opening Space…" : "Open Space & get started"}
          </Button>
          <span className="text-ui-sm text-foreground-subtle">
            You can also skip and open a Space later.
          </span>
        </div>
      </div>
    </div>
  );
}
