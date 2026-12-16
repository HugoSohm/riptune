import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { useCallback, useEffect, useRef, useState } from "react";

const DISMISSED_VERSION_KEY = "riptune_dismissed_update";

type UpdateStatus =
  | "idle"
  | "checking"
  | "available"
  | "downloading"
  | "installing"
  | "error";

// Why the update modal is open: found by itself, or suggested after a failure
export type UpdatePromptReason = "available" | "failure";

export function useUpdater() {
  const [update, setUpdate] = useState<Update | null>(null);
  const [status, setStatus] = useState<UpdateStatus>("idle");
  const [progress, setProgress] = useState(0);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const [promptReason, setPromptReason] = useState<UpdatePromptReason | null>(
    null,
  );
  const updateRef = useRef<Update | null>(null);
  const isInstallingRef = useRef(false);
  const suggestionRef = useRef<Promise<boolean> | null>(null);

  const storeUpdate = useCallback((found: Update) => {
    updateRef.current = found;
    setUpdate(found);
    setErrorMessage(null);
    setStatus("available");
  }, []);

  const checkForUpdate = useCallback(async () => {
    setStatus("checking");
    setErrorMessage(null);
    try {
      const found = await check();
      if (isInstallingRef.current) return;
      if (found) {
        storeUpdate(found);
        // Each version only prompts by itself until the user dismisses it
        if (localStorage.getItem(DISMISSED_VERSION_KEY) !== found.version) {
          setPromptReason((prev) => prev ?? "available");
        }
      } else {
        setStatus("idle");
      }
    } catch (error) {
      console.error("Failed to check for updates", error);
      // A concurrent check may already have found an update
      if (updateRef.current) return;
      setErrorMessage(error?.toString() || "Unknown error");
      setStatus("error");
    }
  }, [storeUpdate]);

  // After a failed operation, offer the update if a newer version exists.
  // Checks again since the app may have been open since before the release.
  // Resolves to true if there is one. Simultaneous failures share the same check.
  const suggestUpdateAfterFailure = useCallback((): Promise<boolean> => {
    const suggest = async () => {
      if (isInstallingRef.current) return true;
      try {
        if (!updateRef.current) {
          const found = await check({ timeout: 10000 });
          if (isInstallingRef.current) return true;
          if (!found) return false;
          storeUpdate(found);
        }
        setPromptReason("failure");
        return true;
      } catch (error) {
        // Stay silent: the original error is already displayed to the user
        console.error("Failed to check for updates after a failure", error);
        return false;
      }
    };
    suggestionRef.current ??= suggest().finally(() => {
      suggestionRef.current = null;
    });
    return suggestionRef.current;
  }, [storeUpdate]);

  const openUpdatePrompt = () => setPromptReason("available");

  const closeUpdatePrompt = useCallback(() => {
    if (updateRef.current) {
      localStorage.setItem(DISMISSED_VERSION_KEY, updateRef.current.version);
    }
    setPromptReason(null);
  }, []);

  const installUpdate = async () => {
    if (!update || isInstallingRef.current) return;

    isInstallingRef.current = true;
    setStatus("downloading");
    setProgress(0);
    setErrorMessage(null);

    try {
      let downloaded = 0;
      let total = 0;

      await update.downloadAndInstall((event) => {
        switch (event.event) {
          case "Started":
            total = event.data.contentLength || 0;
            setStatus("downloading");
            break;
          case "Progress":
            downloaded += event.data.chunkLength;
            if (total > 0) {
              const p = Math.round((downloaded / total) * 100);
              setProgress(p);
            }
            break;
          case "Finished":
            setStatus("installing");
            break;
        }
      });

      // Stay in 'installing' or similar state until relaunch
      await relaunch();
    } catch (error) {
      console.error("Failed to install update:", error);
      isInstallingRef.current = false;
      setErrorMessage(
        error?.toString() || "Installation failed. Please try again.",
      );
      setStatus("error");
    }
  };

  useEffect(() => {
    checkForUpdate();
  }, [checkForUpdate]);

  return {
    update,
    status,
    progress,
    errorMessage,
    promptReason,
    checkForUpdate,
    installUpdate,
    suggestUpdateAfterFailure,
    openUpdatePrompt,
    closeUpdatePrompt,
  };
}
