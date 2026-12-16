import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef, useState } from "react";

interface YtDlpUpdate {
  currentVersion: string;
  version: string;
}

// Offers to update yt-dlp after a failed download. Nothing is ever downloaded
// without the user accepting it.
export function useYtDlpUpdate() {
  const [update, setUpdate] = useState<YtDlpUpdate | null>(null);
  const [isOpen, setIsOpen] = useState(false);
  const [status, setStatus] = useState<"available" | "downloading" | "error">(
    "available",
  );
  const [progress, setProgress] = useState(0);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const isBusyRef = useRef(false);
  // Failed downloads to start again once yt-dlp is up to date
  const retriesRef = useRef<(() => void)[]>([]);

  useEffect(() => {
    const unlisten = listen<number>("yt-dlp-update-progress", (event) =>
      setProgress(event.payload),
    );
    return () => {
      unlisten.then((f) => f());
    };
  }, []);

  const suggestYtDlpUpdate = async (retry: () => void) => {
    retriesRef.current.push(retry);
    if (isBusyRef.current) return;
    isBusyRef.current = true;
    try {
      const found = await invoke<YtDlpUpdate | null>("check_yt_dlp_update");
      if (found) {
        setUpdate(found);
        setStatus("available");
        setErrorMessage(null);
        setIsOpen(true);
      } else {
        retriesRef.current = [];
      }
    } catch (error) {
      // Stay silent: the original error is already displayed to the user
      console.error("Failed to check for yt-dlp updates", error);
      retriesRef.current = [];
    } finally {
      isBusyRef.current = false;
    }
  };

  const installYtDlpUpdate = async () => {
    if (isBusyRef.current) return;
    isBusyRef.current = true;
    setStatus("downloading");
    setProgress(0);
    setErrorMessage(null);
    try {
      await invoke("install_yt_dlp_update");
      setIsOpen(false);
      const retries = retriesRef.current;
      retriesRef.current = [];
      for (const retry of retries) retry();
    } catch (error) {
      console.error("Failed to update yt-dlp", error);
      setErrorMessage(error?.toString() || null);
      setStatus("error");
      setIsOpen(true);
    } finally {
      isBusyRef.current = false;
    }
  };

  const closeYtDlpPrompt = () => {
    setIsOpen(false);
    // Closing during the installation only hides it: downloads still restart after
    if (!isBusyRef.current) retriesRef.current = [];
  };

  return {
    update: isOpen ? update : null,
    status,
    progress,
    errorMessage,
    suggestYtDlpUpdate,
    installYtDlpUpdate,
    closeYtDlpPrompt,
  };
}
