import { useCallback, useEffect, useRef, useState } from "react";
import { Check, X } from "lucide-react";
import { useMail } from "../../store/mail";
import { useMailUndo } from "../../store/mailUndo";

const AUTO_DISMISS_MS = 6000;
const HOVER_LEAVE_GRACE_MS = 4000;

export default function MailActionToast() {
  const notice = useMail((s) => s.actionNotice);
  const clearActionNotice = useMail((s) => s.clearActionNotice);
  const pendingUndo = useMailUndo((s) => s.pending);
  const runUndo = useMailUndo((s) => s.runUndo);

  const [hovered, setHovered] = useState(false);
  const hasHoveredRef = useRef(false);

  const dismiss = useCallback(() => {
    const curNotice = useMail.getState().actionNotice;
    if (curNotice && useMailUndo.getState().pending?.noticeId === curNotice.id) {
      useMailUndo.getState().clear();
    }
    clearActionNotice();
  }, [clearActionNotice]);

  useEffect(() => {
    hasHoveredRef.current = false;
    setHovered(false);
  }, [notice?.id]);

  useEffect(() => {
    if (!notice || hovered) return;
    const delay = hasHoveredRef.current ? HOVER_LEAVE_GRACE_MS : AUTO_DISMISS_MS;
    const timer = window.setTimeout(() => {
      if (useMail.getState().actionNotice?.id === notice.id) {
        dismiss();
      }
    }, delay);
    return () => window.clearTimeout(timer);
  }, [notice, hovered, dismiss]);

  if (!notice) return null;

  const canUndo = pendingUndo !== null && pendingUndo.noticeId === notice.id;

  return (
    <div
      role="status"
      data-testid="mail-action-toast"
      onMouseEnter={() => {
        hasHoveredRef.current = true;
        setHovered(true);
      }}
      onMouseLeave={() => setHovered(false)}
      className="fixed bottom-4 left-1/2 z-40 flex -translate-x-1/2 items-center gap-2.5 rounded-2xl bg-m3-inverse-surface px-4 py-2.5 text-ui-sm font-medium text-m3-inverse-on-surface shadow-xl"
    >
      <Check className="size-3.5 shrink-0 text-m3-inverse-primary" />
      <span>{notice.message}</span>
      {canUndo ? (
        <button
          type="button"
          data-testid="mail-action-toast-undo"
          onClick={() => void runUndo()}
          className="ml-1 cursor-pointer rounded-full px-2 py-0.5 text-ui-sm font-semibold text-m3-inverse-primary transition-colors hover:bg-m3-inverse-on-surface/10"
        >
          Undo
        </button>
      ) : null}
      <button
        type="button"
        aria-label="Dismiss notification"
        onClick={dismiss}
        className="ml-1 flex size-6 items-center justify-center rounded-full opacity-75 transition-opacity hover:bg-m3-inverse-on-surface/10 hover:opacity-100"
      >
        <X className="size-3.5" />
      </button>
    </div>
  );
}
