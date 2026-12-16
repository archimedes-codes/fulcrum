import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ArrowUp, Bot, Minus, Plus } from "lucide-react";
import { useAutoGrowComposer } from "../../hooks/useAutoGrowComposer";
import { describeIpcError } from "../../lib/ipcError";
import type { Message } from "../../lib/sessionTypes";
import type { UserMessage } from "../../lib/transcriptRewind";
import { rewindTranscriptToUserMessage } from "../../store/transcriptRewind";
import { useAppMode } from "../../store/appMode";
import { useMail } from "../../store/mail";
import { mergeMailTranscript, useMailAi } from "../../store/mailAi";
import { useSessions } from "../../store/sessions";
import { groupConsecutiveFileWrites } from "../../lib/toolGroups";
import { COPLANAR_ASSISTANT_SHEET_CLASS } from "../FloatingAssistantShell";
import { cn } from "../lib/utils";
import { IpcErrorLine } from "../IpcErrorLine";
import { TranscriptUnitList } from "../TranscriptUnitList";
import { MutedCaption } from "../MutedCaption";
import { Button } from "../ui/button";
import { M3LoadingIndicator } from "../ui/M3LoadingIndicator";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "../ui/select";

const EMPTY_MESSAGES: Message[] = [];

function sessionOptionLabel(sessionId: string, createdAtMs: number): string {
  const shortId = sessionId.slice(0, 12);
  const time = new Date(createdAtMs).toLocaleTimeString([], {
    hour: "2-digit",
    minute: "2-digit",
  });
  return `${shortId} (${time})`;
}

export interface MailSessionSidecarProps {
  /** Below `xl:`, brings the overlay sheet above a floating `MailComposer`. */
  raised?: boolean;
  onBringToFront?: () => void;
}

export default function MailSessionSidecar({
  raised = false,
  onBringToFront,
}: MailSessionSidecarProps = {}) {
  const setMailSidecarOpen = useAppMode((s) => s.setMailSidecarOpen);
  const activeAccountId = useMail((s) => s.activeAccountId);
  const activeThreadId = useMail((s) => s.activeThreadId);

  const activeMailSessionId = useMailAi((s) => s.activeMailSessionId);
  const mailSessions = useMailAi((s) => s.mailSessions);
  const historyMessages = useMailAi((s) =>
    activeMailSessionId ? s.resumedHistory[activeMailSessionId] : undefined,
  );
  const aiError = useMailAi((s) => s.aiError);
  const loadMailSessions = useMailAi((s) => s.loadMailSessions);
  const startMailSession = useMailAi((s) => s.startMailSession);
  const resumeMailSession = useMailAi((s) => s.resumeMailSession);
  const sendMailPrompt = useMailAi((s) => s.sendMailPrompt);

  const liveMessages = useSessions((s) =>
    activeMailSessionId ? s.messages[activeMailSessionId] : undefined,
  );
  const isInTurn = useSessions((s) =>
    activeMailSessionId ? Boolean(s.inTurn[activeMailSessionId]) : false,
  );

  const [draft, setDraft] = useState("");
  const [rewinding, setRewinding] = useState(false);
  const [rewindError, setRewindError] = useState<string | null>(null);
  const textareaRef = useRef<HTMLTextAreaElement>(null);
  const scrollEndRef = useRef<HTMLDivElement>(null);
  useAutoGrowComposer(textareaRef, draft);

  useEffect(() => {
    void loadMailSessions();
  }, [loadMailSessions]);

  const messages = useMemo(
    () =>
      mergeMailTranscript(
        historyMessages ?? EMPTY_MESSAGES,
        liveMessages ?? EMPTY_MESSAGES,
      ),
    [historyMessages, liveMessages],
  );
  const units = useMemo(() => groupConsecutiveFileWrites(messages), [messages]);

  // THE PICKER IS FILTERED, THE STORE IS NOT. `list_mail_sessions` returns both
  // `mail_sidecar` and `space_handoff` records, but `resume_mail_session` refuses
  // everything except an id in `mail_sidecar_session_ids()` or a row whose cwd is
  // the mail workspace — and a `space_handoff` row's cwd is the user's Space
  // directory. So every handoff row in this `<select>` was a guaranteed error
  // toast. The store keeps both kinds on purpose (the handoff rows back the "open
  // in Spaces" handoff, and `startMailSession`'s refresh deliberately lists all),
  // so the filter belongs HERE, at the one surface that offers a resume.
  const resumableSessions = useMemo(
    () => mailSessions.filter((sess) => sess.kind === "mail_sidecar"),
    [mailSessions],
  );

  useEffect(() => {
    scrollEndRef.current?.scrollIntoView?.({ block: "end" });
  }, [messages.length]);

  const submit = () => {
    const trimmed = draft.trim();
    // `rewinding` joins the guard: a send during a rewind would hit a session whose
    // live worker is being restarted (Greptile #255 P1: sending overlaps the rewind).
    if (!trimmed || isInTurn || rewinding) return;
    setDraft("");
    void sendMailPrompt(trimmed, {
      accountId: activeAccountId,
      threadId: activeThreadId,
    });
  };

  const handleEditUserMessage = useCallback(
    async (msg: UserMessage) => {
      if (!activeMailSessionId || isInTurn || rewinding) return;
      // Captured BEFORE the await; the guard below compares the live selection to it.
      const targetSessionId = activeMailSessionId;
      setRewinding(true);
      setRewindError(null);
      try {
        const res = await rewindTranscriptToUserMessage(targetSessionId, messages, msg);
        if (!res) return;
        // The user moved to another session during the rewind: this session's prose
        // must not land in the composer that now belongs to the one on screen.
        if (useMailAi.getState().activeMailSessionId !== targetSessionId) return;
        setDraft(res.editableText);
        requestAnimationFrame(() => textareaRef.current?.focus());
      } catch (e) {
        setRewindError(describeIpcError(e));
      } finally {
        setRewinding(false);
      }
    },
    [activeMailSessionId, isInTurn, rewinding, messages],
  );

  const handleResendUserMessage = useCallback(
    async (msg: UserMessage) => {
      if (!activeMailSessionId || isInTurn || rewinding) return;
      const targetSessionId = activeMailSessionId;
      setRewinding(true);
      setRewindError(null);
      try {
        const res = await rewindTranscriptToUserMessage(targetSessionId, messages, msg);
        if (!res) return;
        // `sendMailPrompt` sends to the LIVE active session, so the guard must hold
        // or the prompt lands in the session the user switched to.
        if (useMailAi.getState().activeMailSessionId !== targetSessionId) return;
        await sendMailPrompt(res.resendText, {
          accountId: activeAccountId,
          threadId: activeThreadId,
        });
      } catch (e) {
        setRewindError(describeIpcError(e));
      } finally {
        setRewinding(false);
      }
    },
    [activeMailSessionId, isInTurn, rewinding, messages, sendMailPrompt, activeAccountId, activeThreadId],
  );

  return (
    <aside
      data-testid="mail-session-sidecar"
      aria-label="Mail Assistant"
      onPointerDown={onBringToFront}
      onFocusCapture={onBringToFront}
      className={cn(COPLANAR_ASSISTANT_SHEET_CLASS, raised && "z-40")}
    >
      <header className="flex shrink-0 items-center gap-2 border-b border-m3-outline-variant/70 px-3.5 py-2.5">
        <span className="flex size-7 shrink-0 items-center justify-center rounded-full bg-m3-tertiary-container text-m3-on-tertiary-container">
          <Bot className="size-4" />
        </span>
        <span className="m3-title-small-emph text-foreground">
          Mail Assistant
        </span>
        <Select
          value={activeMailSessionId ?? ""}
          disabled={resumableSessions.length === 0}
          onValueChange={(value) => {
            if (value) {
              void resumeMailSession(value);
            }
          }}
        >
          <SelectTrigger
            variant="ghost"
            size="sm"
            aria-label="Mail sessions"
            className="ml-auto max-w-32 text-ui-xs"
          >
            <SelectValue
              placeholder={
                resumableSessions.length === 0
                  ? "No sessions"
                  : "Past sessions…"
              }
            />
          </SelectTrigger>
          <SelectContent position="popper" align="end">
            {resumableSessions.map((sess) => (
              <SelectItem key={sess.sessionId} value={sess.sessionId}>
                {sessionOptionLabel(sess.sessionId, sess.createdAtMs)}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        <Button
          type="button"
          variant="tonal"
          size="xs"
          onClick={() =>
            void startMailSession(activeAccountId, activeThreadId)
          }
        >
          <Plus className="size-3" />
          New Session
        </Button>
        <Button
          type="button"
          variant="ghost"
          size="icon-xs"
          aria-label="Minimize Mail Assistant"
          title="Minimize (⌘J)"
          onClick={() => setMailSidecarOpen(false)}
        >
          <Minus className="size-3.5" />
        </Button>
      </header>

      <div className="flex min-h-0 flex-1 flex-col overflow-y-auto px-3.5 py-3.5">
        {messages.length === 0 ? (
          <div className="flex flex-1 flex-col items-center justify-center gap-2 px-4 text-center">
            <div className="flex size-12 items-center justify-center rounded-[16px] bg-m3-tertiary-container text-m3-on-tertiary-container">
              <Bot className="size-6" />
            </div>
            <p className="m3-title-small-emph text-foreground">
              How can I help with mail?
            </p>
            <MutedCaption as="p">
              Ask about this thread, search mail, or draft a reply.
            </MutedCaption>
          </div>
        ) : (
          <div className="flex flex-col gap-3">
            <TranscriptUnitList
              units={units}
              inTurn={isInTurn}
              sessionId={activeMailSessionId ?? undefined}
              onResendUserMessage={handleResendUserMessage}
              onEditUserMessage={handleEditUserMessage}
              userActionsDisabled={isInTurn || rewinding}
            />
            <div ref={scrollEndRef} />
          </div>
        )}
      </div>

      {/* Optically nested composer well: 20px sheet - 8px margin -> 16px inner radius */}
      <div
        data-testid="mail-sidecar-composer"
        className="relative m-2 shrink-0 rounded-2xl border border-m3-outline-variant/80 bg-composer p-3"
      >
        {aiError || rewindError ? (
          <IpcErrorLine error={aiError ?? rewindError} className="mb-2" />
        ) : null}
        <textarea
          ref={textareaRef}
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              submit();
            }
          }}
          placeholder="Ask Mail Assistant…"
          rows={2}
          className="block max-h-32 w-full resize-none overflow-y-auto bg-transparent whitespace-pre-wrap [overflow-wrap:anywhere] text-ui-base text-foreground caret-foreground outline-none selection:bg-primary/25 placeholder:text-foreground-subtlest"
        />
        <div className="mt-1.5 flex items-center gap-2">
          <div className="flex min-w-0 flex-1 items-center gap-1.5">
            {isInTurn ? (
              <M3LoadingIndicator size="sm" tone="tertiary" label="Working" />
            ) : null}
            <MutedCaption className="min-w-0 flex-1 truncate">
              {isInTurn ? "Working…" : "⌘J to toggle · Enter to send"}
            </MutedCaption>
          </div>
          <Button
            type="button"
            size="icon-md"
            aria-label="Send message"
            disabled={isInTurn || rewinding || draft.trim() === ""}
            onClick={submit}
            className="bg-primary text-primary-foreground shadow-xs"
          >
            <ArrowUp className="size-4" />
          </Button>
        </div>
      </div>
    </aside>
  );
}
