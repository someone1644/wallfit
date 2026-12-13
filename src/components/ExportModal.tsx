import React, { useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { save } from "@tauri-apps/plugin-dialog";
import { CheckCircle2, Download, Loader2, Share2, X } from "lucide-react";
import type { ExportFormat, ExportResult, LoadedImageMeta, RenderParams } from "../types/studio";

interface ExportModalProps {
  imageMeta: LoadedImageMeta;
  params: RenderParams;
  onChangeParams: (updater: (prev: RenderParams) => RenderParams) => void;
  onClose: () => void;
}

export const ExportModal: React.FC<ExportModalProps> = ({
  imageMeta,
  params,
  onChangeParams,
  onClose,
}) => {
  const [format, setFormat] = useState<ExportFormat>("png");
  const [quality, setQuality] = useState(92);
  const [exporting, setExporting] = useState(false);
  const [statusMsg, setStatusMsg] = useState<string | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  const isAndroidBridge = typeof window.WallFitAndroid !== "undefined";

  const suggestedFilename = useMemo(() => {
    const stem = imageMeta.filename.replace(/\.[^.]+$/, "") || "wallpaper";
    const ext = format === "png" ? "png" : format === "jpeg" ? "jpg" : "webp";
    return `${stem}_wallfit_${params.targetWidth}x${params.targetHeight}.${ext}`;
  }, [imageMeta.filename, format, params.targetWidth, params.targetHeight]);

  const mimeType =
    format === "png" ? "image/png" : format === "jpeg" ? "image/jpeg" : "image/webp";

  const handleDesktopSave = async () => {
    setExporting(true);
    setStatusMsg(null);
    setErrorMsg(null);
    try {
      const defaultDir = await invoke<string | null>("get_default_export_dir").catch(() => null);
      const defaultPath = defaultDir ? `${defaultDir}\\${suggestedFilename}` : suggestedFilename;
      const ext = format === "png" ? "png" : format === "jpeg" ? "jpg" : "webp";
      const chosen = await save({
        title: "Export Wallpaper",
        defaultPath,
        filters: [{ name: `${format.toUpperCase()} Image`, extensions: [ext] }],
      });
      if (!chosen) {
        setExporting(false);
        return;
      }
      const res = await invoke<ExportResult>("export_image_to_path", {
        params,
        format,
        quality,
        path: chosen,
      });
      const kb = Math.round(res.bytesWritten / 1024);
      setStatusMsg(`Saved ${res.width}×${res.height} (${kb} KB) to ${res.path}`);
    } catch (err) {
      setErrorMsg(typeof err === "string" ? err : String(err));
    } finally {
      setExporting(false);
    }
  };

  const handleAndroidAction = async (mode: "gallery" | "share") => {
    setExporting(true);
    setStatusMsg(null);
    setErrorMsg(null);
    try {
      const res = await invoke<ExportResult>("export_image_to_cache", {
        params,
        format,
        quality,
        filename: suggestedFilename,
      });
      if (!window.WallFitAndroid) {
        setErrorMsg("Android export bridge unavailable.");
        return;
      }
      const rawReply =
        mode === "gallery"
          ? window.WallFitAndroid.saveToGallery(res.path, suggestedFilename, mimeType)
          : window.WallFitAndroid.shareFile(res.path, mimeType);
      const parsed = JSON.parse(rawReply) as { ok: boolean; location?: string; error?: string };
      if (!parsed.ok) {
        setErrorMsg(parsed.error || "Export failed on Android.");
      } else {
        setStatusMsg(
          mode === "gallery"
            ? `Saved ${res.width}×${res.height} to Pictures/WallFit`
            : "Opened Android share sheet"
        );
      }
    } catch (err) {
      setErrorMsg(typeof err === "string" ? err : String(err));
    } finally {
      setExporting(false);
    }
  };

  return (
    <div className="fixed inset-0 z-50 bg-black/75 backdrop-blur-sm flex items-center justify-center p-4">
      <div className="w-full max-w-md rounded-2xl bg-[#131720] border border-white/15 shadow-2xl overflow-hidden">
        <div className="flex items-center justify-between px-5 py-3.5 border-b border-white/10">
          <div>
            <h2 className="text-sm font-semibold text-zinc-100">Export Full-Resolution Wallpaper</h2>
            <p className="text-[11px] text-zinc-400 font-mono">
              {params.targetWidth}×{params.targetHeight} px • {suggestedFilename}
            </p>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="p-1.5 rounded-lg text-zinc-400 hover:text-white hover:bg-white/10 transition"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="p-5 space-y-4">
          {/* Format Picker */}
          <div className="space-y-1.5">
            <label className="text-xs font-medium text-zinc-300">File Format</label>
            <div className="grid grid-cols-3 gap-2">
              {(
                [
                  { id: "png", label: "PNG", sub: "Lossless" },
                  { id: "jpeg", label: "JPEG", sub: "Compact" },
                  { id: "webp", label: "WebP", sub: "Lossless" },
                ] as const
              ).map((f) => (
                <button
                  key={f.id}
                  type="button"
                  onClick={() => setFormat(f.id)}
                  className={`px-3 py-2 rounded-xl border text-left transition ${
                    format === f.id
                      ? "bg-cyan-500/20 border-cyan-400/60 text-cyan-100"
                      : "bg-zinc-900/70 border-white/10 text-zinc-300 hover:bg-zinc-800"
                  }`}
                >
                  <div className="text-xs font-semibold">{f.label}</div>
                  <div className="text-[10px] text-zinc-400">{f.sub}</div>
                </button>
              ))}
            </div>
          </div>

          {format === "jpeg" && (
            <div className="space-y-1">
              <div className="flex justify-between text-xs">
                <span className="text-zinc-300">JPEG Quality</span>
                <span className="font-mono text-cyan-300">{quality}%</span>
              </div>
              <input
                type="range"
                min={60}
                max={100}
                step={1}
                value={quality}
                onChange={(e) => setQuality(parseInt(e.target.value, 10))}
                className="studio-slider w-full"
              />
            </div>
          )}

          {/* Output Enhancement */}
          <div className="space-y-2.5 pt-1 border-t border-white/8">
            <div className="space-y-1">
              <div className="flex justify-between text-xs">
                <span className="text-zinc-300">Crispness Sharpen</span>
                <span className="font-mono text-cyan-300">{Math.round(params.sharpen * 100)}%</span>
              </div>
              <input
                type="range"
                min={0}
                max={0.6}
                step={0.05}
                value={params.sharpen}
                onChange={(e) =>
                  onChangeParams((p) => ({ ...p, sharpen: parseFloat(e.target.value) }))
                }
                className="studio-slider w-full"
              />
            </div>
            <label className="flex items-center justify-between text-xs text-zinc-300">
              <span>Anti-Banding Gradient Dither</span>
              <input
                type="checkbox"
                checked={params.dither}
                onChange={(e) => onChangeParams((p) => ({ ...p, dither: e.target.checked }))}
                className="accent-cyan-400"
              />
            </label>
          </div>

          {statusMsg && (
            <div className="flex items-start gap-2 p-2.5 rounded-lg bg-emerald-500/15 border border-emerald-500/30 text-xs text-emerald-200">
              <CheckCircle2 className="w-4 h-4 shrink-0 mt-0.5" />
              <span className="break-all">{statusMsg}</span>
            </div>
          )}

          {errorMsg && (
            <div className="p-2.5 rounded-lg bg-rose-500/15 border border-rose-500/30 text-xs text-rose-200 break-all">
              {errorMsg}
            </div>
          )}

          <div className="flex items-center gap-2 pt-1">
            {isAndroidBridge ? (
              <>
                <button
                  type="button"
                  disabled={exporting}
                  onClick={() => handleAndroidAction("gallery")}
                  className="flex-1 flex items-center justify-center gap-2 px-4 py-2.5 rounded-xl bg-cyan-500 hover:bg-cyan-400 text-zinc-950 font-semibold text-xs disabled:opacity-60 transition"
                >
                  {exporting ? (
                    <Loader2 className="w-4 h-4 animate-spin" />
                  ) : (
                    <Download className="w-4 h-4" />
                  )}
                  <span>Save to Gallery</span>
                </button>
                <button
                  type="button"
                  disabled={exporting}
                  onClick={() => handleAndroidAction("share")}
                  className="flex items-center justify-center gap-1.5 px-4 py-2.5 rounded-xl bg-zinc-800 hover:bg-zinc-700 border border-white/10 text-zinc-100 font-medium text-xs disabled:opacity-60 transition"
                >
                  <Share2 className="w-4 h-4" />
                  <span>Share</span>
                </button>
              </>
            ) : (
              <button
                type="button"
                disabled={exporting}
                onClick={handleDesktopSave}
                className="flex-1 flex items-center justify-center gap-2 px-4 py-2.5 rounded-xl bg-cyan-500 hover:bg-cyan-400 text-zinc-950 font-semibold text-xs disabled:opacity-60 transition"
              >
                {exporting ? (
                  <Loader2 className="w-4 h-4 animate-spin" />
                ) : (
                  <Download className="w-4 h-4" />
                )}
                <span>{exporting ? "Rendering Full Resolution..." : "Save Image..."}</span>
              </button>
            )}
          </div>
        </div>
      </div>
    </div>
  );
};
