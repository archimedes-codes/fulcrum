import { useState, type ReactElement } from "react";
import {
  ExternalLinkIcon,
  MessageSquarePlusIcon,
  SparklesIcon,
  WandSparklesIcon,
} from "lucide-react";
import {
  ensureAgentsDir,
  externalOpen,
  sendPrompt,
  startSession,
} from "@/lib/tauri";
import {
  buildSkillsWalkthroughPrompt,
  DEFAULT_SKILLS_REPO_URL,
} from "@/lib/onboarding";
import { describeIpcError } from "@/lib/ipcError";
import { useSessions } from "@/store/sessions";
import { useOnboarding } from "@/store/onboarding";
import ChatStream from "@/components/ChatStream";
import { IpcErrorLine } from "@/components/IpcErrorLine";
import { Button } from "@/components/ui/button";

interface OnboardingSkillsStepProps {
  hasProvider: boolean;
  onGoToProviders: () => void;
}

export default function OnboardingSkillsStep({
  hasProvider,
  onGoToProviders,
}: OnboardingSkillsStepProps): ReactElement {
  const skillsSessionId = useOnboarding((s) => s.skillsSessionId);
  const setSkillsSession = useOnboarding((s) => s.setSkillsSession);
  const activeSessionId = useSessions((s) => s.activeSessionId);
  const [starting, setStarting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const launchWalkthrough = async () => {
    if (starting) return;
    setStarting(true);
    setError(null);
    try {
      const agentsDir = await ensureAgentsDir();
      const existedBefore = useSessions
        .getState()
        .spaces.some((space) => space.path === agentsDir);
      const info = await startSession(agentsDir);
      const sessions = useSessions.getState();
      sessions.addSession(info);
      sessions.addSpace(info.cwd);
      setSkillsSession(info.sessionId, info.cwd, existedBefore);

      const prompt = buildSkillsWalkthroughPrompt();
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
    } catch (err) {
      setError(describeIpcError(err));
    } finally {
      setStarting(false);
    }
  };

  const showingLiveChat =
    skillsSessionId !== null && activeSessionId === skillsSessionId;

  return (
    <div
      className="flex min-h-0 flex-1 flex-col gap-4"
      data-testid="onboarding-step-skills"
    >
      <div className="shrink-0 space-y-1.5">
        <div className="flex items-center gap-2 text-primary">
          <WandSparklesIcon className="size-4" aria-hidden="true" />
          <span className="text-ui-sm font-medium">
            Step 4 · Skills & Agents
          </span>
        </div>
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h2 className="text-xl font-semibold tracking-tight text-foreground">
            Get the default skills & agents
          </h2>
          <a
            href={DEFAULT_SKILLS_REPO_URL}
            onClick={(e) => {
              e.preventDefault();
              void externalOpen(DEFAULT_SKILLS_REPO_URL);
            }}
            className="inline-flex items-center gap-1.5 text-ui-sm text-foreground-subtle hover:text-foreground hover:underline"
          >
            github.com/archimedes-codes/skills
            <ExternalLinkIcon className="size-3.5" aria-hidden="true" />
          </a>
        </div>
        <p className="text-ui-base leading-6 text-foreground-subtle">
          Start a guided chat with the built-in setup skill. The agent will
          fetch the starter kit of{" "}
          <span className="font-mono text-foreground">$skills</span> and{" "}
          <span className="font-mono text-foreground">@agents</span> into{" "}
          <span className="font-mono text-foreground">~/.agents</span> and walk
          you through what each one does.
        </p>
      </div>

      {showingLiveChat ? (
        <div
          className="flex min-h-[380px] flex-1 flex-col overflow-hidden rounded-xl border border-card-border bg-chat"
          data-testid="onboarding-skills-chat"
        >
          <ChatStream />
        </div>
      ) : (
        <div className="flex flex-1 flex-col items-start justify-center gap-4 rounded-xl border border-card-border bg-card p-6">
          <div className="flex items-start gap-3">
            <div className="flex size-10 shrink-0 items-center justify-center rounded-xl border border-primary/30 bg-primary/10 text-primary">
              <SparklesIcon className="size-5" aria-hidden="true" />
            </div>
            <div className="space-y-1">
              <div className="text-ui-base font-medium text-foreground">
                Fulcrum starter kit
              </div>
              <p className="text-ui-sm leading-5 text-foreground-subtle">
                Includes the workflow skills (
                <span className="font-mono text-foreground">$research</span>,{" "}
                <span className="font-mono text-foreground">$specify</span>,{" "}
                <span className="font-mono text-foreground">$implement</span>,{" "}
                <span className="font-mono text-foreground">
                  $trees-and-branches
                </span>
                , <span className="font-mono text-foreground">$review</span>,{" "}
                <span className="font-mono text-foreground">$finish</span>) and
                specialized subagents that power the Default workflow.
              </p>
            </div>
          </div>

          {!hasProvider && (
            <div className="flex w-full flex-wrap items-center justify-between gap-2 rounded-lg border border-card-border bg-panel px-3.5 py-2.5 text-ui-sm text-foreground-subtle">
              <span>
                Add a model provider in Step 1 first so the agent can run the
                walkthrough.
              </span>
              <Button
                type="button"
                variant="outline"
                size="sm"
                onClick={onGoToProviders}
              >
                Back to Step 1
              </Button>
            </div>
          )}

          {error && <IpcErrorLine error={error} />}

          <div className="flex flex-wrap items-center gap-2.5">
            <Button
              type="button"
              disabled={starting || !hasProvider}
              onClick={() => void launchWalkthrough()}
            >
              <MessageSquarePlusIcon className="size-4" aria-hidden="true" />
              {starting
                ? "Starting walkthrough…"
                : "Start skills & agents walkthrough"}
            </Button>
            <span className="text-ui-sm text-foreground-subtle">
              Or continue to Step 5 and install them anytime later.
            </span>
          </div>
        </div>
      )}
    </div>
  );
}
