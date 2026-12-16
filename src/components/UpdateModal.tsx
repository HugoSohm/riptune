import { ArrowRight, Loader2, Sparkles, X } from "lucide-react";
import { useEffect } from "react";
import { useUIContext, useUpdaterContext } from "../context/AppContext";

interface UpdateDialogProps {
  title: string;
  description: string;
  notice: string;
  confirmLabel: string;
  currentVersion: string;
  newVersion: string;
  status: string;
  progress: number;
  errorMessage: string | null;
  onConfirm: () => void;
  onClose: () => void;
}

function UpdateDialog({
  title,
  description,
  notice,
  confirmLabel,
  currentVersion,
  newVersion,
  status,
  progress,
  errorMessage,
  onConfirm,
  onClose,
}: UpdateDialogProps) {
  const { t } = useUIContext();
  const isBusy = status === "downloading" || status === "installing";

  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [onClose]);

  return (
    // Below the notifications, so the error that triggered it stays readable
    <div className="fixed inset-0 z-[100000] flex items-center justify-center p-4">
      <div
        className="absolute inset-0 bg-black/70 backdrop-blur-md anim-fade-in"
        onClick={onClose}
      />
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="update-modal-title"
        className="relative w-full max-w-md bg-[#161a22] border border-white/10 rounded-[2rem] p-8 md:p-10 shadow-[0_0_100px_rgba(0,0,0,0.5)] flex flex-col items-center text-center anim-fade-up"
      >
        <button
          type="button"
          onClick={onClose}
          aria-label={t.updateModal.close}
          className="absolute top-4 right-4 p-2 rounded-xl text-slate-500 hover:text-white hover:bg-white/5 transition-all"
        >
          <X className="w-5 h-5" />
        </button>

        <div className="w-16 h-16 shrink-0 rounded-full bg-violet-500/10 flex items-center justify-center border border-violet-500/20 mb-6">
          <Sparkles className="w-8 h-8 text-violet-400" />
        </div>

        <h3
          id="update-modal-title"
          className="text-2xl font-black text-white tracking-tight mb-3"
        >
          {title}
        </h3>
        <p className="text-slate-400 text-sm leading-relaxed mb-5 px-2">
          {description}
        </p>

        <div className="flex items-center gap-2.5 text-xs font-bold mb-8">
          <span className="text-slate-500">{currentVersion}</span>
          <ArrowRight className="w-3.5 h-3.5 text-slate-600" />
          <span className="px-3 py-1 rounded-full bg-violet-500/15 border border-violet-500/30 text-violet-300">
            {newVersion}
          </span>
        </div>

        {status === "error" && (
          <p className="w-full text-xs text-red-200/90 bg-red-500/5 border border-red-500/20 rounded-xl px-4 py-3 mb-6 break-words">
            {t.updateModal.installError}
            {errorMessage && `: ${errorMessage}`}
          </p>
        )}

        {isBusy ? (
          <div className="w-full">
            <div className="flex items-center justify-center gap-2 text-sm font-bold text-slate-300 mb-3">
              <Loader2 className="w-4 h-4 animate-spin text-violet-400" />
              <span>
                {status === "installing"
                  ? t.updateModal.installing
                  : t.updateModal.downloading}
                {status === "downloading" && progress > 0 && ` ${progress}%`}
              </span>
            </div>
            <div className="w-full h-1.5 bg-white/5 rounded-full overflow-hidden">
              <div
                className="h-full bg-gradient-to-r from-violet-500 to-indigo-500 transition-all duration-300"
                style={{
                  width: `${status === "installing" ? 100 : progress}%`,
                }}
              />
            </div>
          </div>
        ) : (
          <div className="flex flex-row gap-4 w-full">
            <button
              type="button"
              onClick={onClose}
              className="flex-1 py-3.5 rounded-xl border border-white/10 bg-white/5 text-slate-300 font-bold hover:bg-white/10 transition-all text-sm"
            >
              {t.updateModal.later}
            </button>
            <button
              type="button"
              onClick={onConfirm}
              className="flex-1 py-3.5 rounded-xl bg-violet-500 hover:bg-violet-600 text-white font-bold shadow-lg shadow-violet-500/20 transition-all active:scale-95 text-sm"
            >
              {status === "error" ? t.updateModal.retry : confirmLabel}
            </button>
          </div>
        )}
        <p className="text-[11px] text-slate-500 mt-5">{notice}</p>
      </div>
    </div>
  );
}

export default function UpdateModal() {
  const { t } = useUIContext();
  const {
    update,
    status,
    progress,
    errorMessage,
    promptReason,
    installUpdate,
    closeUpdatePrompt,
    ytDlp,
  } = useUpdaterContext();

  if (update && promptReason) {
    const isFailure = promptReason === "failure";
    return (
      <UpdateDialog
        title={isFailure ? t.updateModal.titleFailure : t.updateModal.title}
        description={
          isFailure
            ? t.updateModal.descriptionFailure
            : t.updateModal.description
        }
        notice={t.updateModal.restartNotice}
        confirmLabel={t.updateModal.updateNow}
        currentVersion={`v${update.currentVersion}`}
        newVersion={`v${update.version}`}
        status={status}
        progress={progress}
        errorMessage={errorMessage}
        onConfirm={installUpdate}
        onClose={closeUpdatePrompt}
      />
    );
  }

  if (ytDlp.update) {
    return (
      <UpdateDialog
        title={t.updateModal.ytDlpTitle}
        description={t.updateModal.ytDlpDescription}
        notice={t.updateModal.ytDlpNotice}
        confirmLabel={t.updateModal.ytDlpConfirm}
        currentVersion={ytDlp.update.currentVersion}
        newVersion={ytDlp.update.version}
        status={ytDlp.status}
        progress={ytDlp.progress}
        errorMessage={ytDlp.errorMessage}
        onConfirm={ytDlp.installYtDlpUpdate}
        onClose={ytDlp.closeYtDlpPrompt}
      />
    );
  }

  return null;
}
