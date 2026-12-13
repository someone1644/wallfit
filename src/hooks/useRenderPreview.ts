import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { RenderParams } from "../types/studio";

export function useRenderPreview(
  imageId: number | null,
  params: RenderParams,
  isInteracting: boolean
) {
  const [afterUrl, setAfterUrl] = useState<string | null>(null);
  const [beforeUrl, setBeforeUrl] = useState<string | null>(null);
  const [isRendering, setIsRendering] = useState(false);
  const [renderMs, setRenderMs] = useState<number | null>(null);
  const [renderError, setRenderError] = useState<string | null>(null);

  const afterReqId = useRef(0);
  const beforeReqId = useRef(0);
  const afterUrlRef = useRef<string | null>(null);
  const beforeUrlRef = useRef<string | null>(null);

  // Cleanup object URLs on unmount
  useEffect(() => {
    return () => {
      if (afterUrlRef.current) URL.revokeObjectURL(afterUrlRef.current);
      if (beforeUrlRef.current) URL.revokeObjectURL(beforeUrlRef.current);
    };
  }, []);

  // Render Before (standard un-redrawn letterboxed view) whenever image or target aspect changes
  useEffect(() => {
    if (!imageId) {
      if (beforeUrlRef.current) {
        URL.revokeObjectURL(beforeUrlRef.current);
        beforeUrlRef.current = null;
      }
      setBeforeUrl(null);
      return;
    }

    const req = ++beforeReqId.current;
    invoke<ArrayBuffer>("render_before_preview", {
      targetWidth: params.targetWidth,
      targetHeight: params.targetHeight,
      maxDim: 760,
    })
      .then((buf) => {
        if (req !== beforeReqId.current) return;
        const blob = new Blob([buf], { type: "image/jpeg" });
        const url = URL.createObjectURL(blob);
        if (beforeUrlRef.current) URL.revokeObjectURL(beforeUrlRef.current);
        beforeUrlRef.current = url;
        setBeforeUrl(url);
      })
      .catch(() => {
        // Ignore stale or minor compare preview errors
      });
  }, [imageId, params.targetWidth, params.targetHeight]);

  // Render After (redrawn preview) with fast draft resolution while dragging/scrubbing
  useEffect(() => {
    if (!imageId) {
      if (afterUrlRef.current) {
        URL.revokeObjectURL(afterUrlRef.current);
        afterUrlRef.current = null;
      }
      setAfterUrl(null);
      return;
    }

    const req = ++afterReqId.current;
    const maxDim = isInteracting ? 420 : 840;
    const delay = isInteracting ? 45 : 70;

    const timer = window.setTimeout(() => {
      setIsRendering(true);
      setRenderError(null);
      const t0 = performance.now();

      invoke<ArrayBuffer>("render_preview", { params, maxDim })
        .then((buf) => {
          if (req !== afterReqId.current) return;
          const elapsed = Math.round(performance.now() - t0);
          const blob = new Blob([buf], { type: "image/jpeg" });
          const url = URL.createObjectURL(blob);
          if (afterUrlRef.current) URL.revokeObjectURL(afterUrlRef.current);
          afterUrlRef.current = url;
          setAfterUrl(url);
          setRenderMs(elapsed);
        })
        .catch((err) => {
          if (req !== afterReqId.current) return;
          setRenderError(typeof err === "string" ? err : String(err));
        })
        .finally(() => {
          if (req === afterReqId.current) {
            setIsRendering(false);
          }
        });
    }, delay);

    return () => {
      window.clearTimeout(timer);
    };
  }, [imageId, params, isInteracting]);

  return { afterUrl, beforeUrl, isRendering, renderMs, renderError };
}
