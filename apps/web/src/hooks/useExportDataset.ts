import { useCallback, useEffect, useState } from "react";
import { exportDataset, logClientEvent, type ExportRequest } from "../lib/api";
import { playSound } from "../lib/sound";

const EXPORT_NOTICE_TIMEOUT_MS = 3_000;

export interface ExportNotice {
  tone: "success" | "error";
  message: string;
}

export function useExportDataset() {
  const [pendingCount, setPendingCount] = useState(0);
  const [notice, setNotice] = useState<ExportNotice | null>(null);

  useEffect(() => {
    if (!notice) return;
    const timeoutId = window.setTimeout(() => setNotice(null), EXPORT_NOTICE_TIMEOUT_MS);
    return () => window.clearTimeout(timeoutId);
  }, [notice]);

  const runExport = useCallback(async (request: ExportRequest) => {
    setPendingCount((count) => count + 1);
    try {
      await exportDataset(request);
      playSound("action.success");
      setNotice({
        tone: "success",
        message: request.format === "csv" ? "Exported CSV file." : "Exported JSON file.",
      });
      logClientEvent("export.done", {
        dataset: request.dataset,
        format: request.format,
      });
    } catch (error) {
      playSound("feedback.error");
      setNotice({
        tone: "error",
        message:
          request.format === "csv" ? "Couldn't export CSV file." : "Couldn't export JSON file.",
      });
      logClientEvent("export.error", {
        dataset: request.dataset,
        format: request.format,
        error_name: error instanceof Error ? error.name : "UnknownError",
      });
    } finally {
      setPendingCount((count) => Math.max(0, count - 1));
    }
  }, []);

  return {
    runExport,
    isExporting: pendingCount > 0,
    notice,
  };
}
