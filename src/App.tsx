import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { currentMonitor } from "@tauri-apps/api/window";
import { open } from "@tauri-apps/plugin-dialog";
import {
  Columns2,
  Download,
  Eye,
  FolderOpen,
  ImagePlus,
  LayoutTemplate,
  Sparkles,
} from "lucide-react";
import { ControlPanel } from "./components/ControlPanel";
import { ExportModal } from "./components/ExportModal";
import { StudioCanvas } from "./components/StudioCanvas";
import {
  createDefaultParams,
  loadCustomPresets,
  saveCustomPresets,
} from "./data/presets";
import { useRenderPreview } from "./hooks/useRenderPreview";
import type {
  DisplayPreset,
  FitMode,
  LoadedImageMeta,
  RenderParams,
} from "./types/studio";

function detectBrowserDisplay(): DisplayPreset {
  const dpr = window.devicePixelRatio || 1;
  const w = Math.max(360, Math.round(window.screen.width * dpr));
  const h = Math.max(360, Math.round(window.screen.height * dpr));
  return {
    id: "this-device",
    label: "This Device",
    width: w,
    height: h,
    category: "device",
  };
}

export function App() {
  const fileInputRef = useRef<HTMLInputElement>(null);

  const [devicePreset, setDevicePreset] = useState<DisplayPreset>(detectBrowserDisplay);
  const [customPresets, setCustomPresets] = useState<DisplayPreset[]>(loadCustomPresets);

  const [imageMeta, setImageMeta] = useState<LoadedImageMeta | null>(null);
  const [params, setParams] = useState<RenderParams>(() => {
    const dev = detectBrowserDisplay();
    return createDefaultParams(dev.width, dev.height, "seamlessFade");
  });

  const [isInteracting, setIsInteracting] = useState(false);
  const [brushActive, setBrushActive] = useState(false);
  const [brushMode, setBrushMode] = useState<"paint" | "erase">("paint");
  const [brushSize, setBrushSize] = useState(36);
  const [maskClearSignal, setMaskClearSignal] = useState(0);

  const [compareMode, setCompareMode] = useState(false);
  const [peekOriginal, setPeekOriginal] = useState(false);
  const [showSafeZones, setShowSafeZones] = useState(false);
  const [exportOpen, setExportOpen] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);

  const isAndroid = typeof window.WallFitAndroid !== "undefined";

  // Refine "This Device" display resolution via Tauri Window API on desktop
  useEffect(() => {
    currentMonitor()
      .then((mon) => {
        if (!mon) return;
        const w = mon.size.width;
        const h = mon.size.height;
        if (w >= 320 && h >= 320) {
          setDevicePreset({
            id: "this-device",
            label: "This Device",
            width: w,
            height: h,
            category: "device",
          });
          setParams((prev) =>
            imageMeta ? prev : { ...prev, targetWidth: w, targetHeight: h }
          );
        }
      })
      .catch(() => {
        // Fallback to window.screen already set
      });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const { afterUrl, beforeUrl, isRendering, renderMs, renderError } = useRenderPreview(
    imageMeta?.imageId ?? null,
    params,
    isInteracting
  );

  const applyLoadedMeta = useCallback((meta: LoadedImageMeta) => {
    setImageMeta(meta);
    setLoadError(null);
    setBrushActive(false);
    setParams((prev) => ({
      ...prev,
      offsetX: 0,
      offsetY: 0,
      scale: 1,
      maskPngB64: null,
    }));
  }, []);

  const loadFromPath = useCallback(
    async (path: string) => {
      try {
        setLoadError(null);
        const meta = await invoke<LoadedImageMeta>("load_image_path", { path });
        applyLoadedMeta(meta);
      } catch (err) {
        setLoadError(typeof err === "string" ? err : String(err));
      }
    },
    [applyLoadedMeta]
  );

  const loadFromFile = useCallback(
    async (file: File) => {
      try {
        setLoadError(null);
        const buf = await file.arrayBuffer();
        const bytes = Array.from(new Uint8Array(buf));
        const meta = await invoke<LoadedImageMeta>("load_image_bytes", {
          bytes,
          filename: file.name || "photo.jpg",
        });
        applyLoadedMeta(meta);
      } catch (err) {
        setLoadError(typeof err === "string" ? err : String(err));
      }
    },
    [applyLoadedMeta]
  );

  const handleOpenPicker = useCallback(async () => {
    if (isAndroid) {
      fileInputRef.current?.click();
      return;
    }
    try {
      const selected = await open({
        multiple: false,
        title: "Open Portrait or Landscape Picture",
        filters: [
          {
            name: "Images",
            extensions: ["png", "jpg", "jpeg", "webp", "bmp", "tiff", "tif", "gif"],
          },
        ],
      });
      if (typeof selected === "string") {
        await loadFromPath(selected);
      }
    } catch {
      // Fallback to HTML file input if native dialog isn't supported
      fileInputRef.current?.click();
    }
  }, [isAndroid, loadFromPath]);

  // Desktop drag-and-drop file support via Tauri Webview API
  useEffect(() => {
    let unlisten: (() => void) | null = null;
    let cancelled = false;
    getCurrentWebview()
      .onDragDropEvent((event) => {
        if (event.payload.type === "drop" && event.payload.paths.length > 0) {
          void loadFromPath(event.payload.paths[0]);
        }
      })
      .then((fn) => {
        // The effect may already be cleaned up by the time the listener registers.
        if (cancelled) fn();
        else unlisten = fn;
      })
      .catch(() => {});

    return () => {
      cancelled = true;
      if (unlisten) unlisten();
    };
  }, [loadFromPath]);

  // Keyboard shortcuts
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement | null)?.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || exportOpen) return;
      const modified = e.ctrlKey || e.metaKey || e.altKey;

      if (e.code === "Space" && imageMeta) {
        e.preventDefault();
        setPeekOriginal(true);
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s" && imageMeta) {
        e.preventDefault();
        setExportOpen(true);
      } else if (!modified && e.key.toLowerCase() === "r" && imageMeta) {
        setParams((p) => ({ ...p, offsetX: 0, offsetY: 0, scale: 1 }));
      } else if (!modified && e.key.toLowerCase() === "b" && imageMeta) {
        setBrushActive((b) => !b);
      }
    };
    const onKeyUp = (e: KeyboardEvent) => {
      if (e.code === "Space") {
        setPeekOriginal(false);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("keyup", onKeyUp);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("keyup", onKeyUp);
    };
  }, [imageMeta, exportOpen]);

  const handleChangeParams = useCallback(
    (updater: (prev: RenderParams) => RenderParams, interacting = false) => {
      setIsInteracting(interacting);
      setParams(updater);
    },
    []
  );

  const handleUpdatePlacement = useCallback(
    (offsetX: number, offsetY: number, scale: number, interacting: boolean) => {
      setIsInteracting(interacting);
      setParams((prev) => ({ ...prev, offsetX, offsetY, scale }));
    },
    []
  );

  const handleRunAutoCrop = useCallback(async () => {
    if (!imageMeta) return;
    try {
      const [ox, oy] = await invoke<[number, number]>("get_auto_crop_offset", {
        targetWidth: params.targetWidth,
        targetHeight: params.targetHeight,
        maskPngB64: params.maskPngB64,
      });
      setParams((p) => ({ ...p, offsetX: ox, offsetY: oy, scale: Math.max(1, p.scale) }));
    } catch {
      // Ignore if image not ready
    }
  }, [imageMeta, params.targetWidth, params.targetHeight, params.maskPngB64]);

  const handleSelectMode = useCallback(
    (mode: FitMode) => {
      setIsInteracting(false);
      setParams((prev) => ({
        ...prev,
        mode,
        scale: mode === "smartCrop" ? Math.max(1.0, prev.scale) : prev.scale,
      }));
      if (mode === "smartCrop" && imageMeta) {
        invoke<[number, number]>("get_auto_crop_offset", {
          targetWidth: params.targetWidth,
          targetHeight: params.targetHeight,
          maskPngB64: params.maskPngB64,
        })
          .then(([ox, oy]) => {
            setParams((p) =>
              p.mode === "smartCrop" ? { ...p, offsetX: ox, offsetY: oy } : p
            );
          })
          .catch(() => {});
      }
    },
    [imageMeta, params.targetWidth, params.targetHeight, params.maskPngB64]
  );

  // Smart Crop should auto-focus a newly opened picture, not only on mode switch.
  useEffect(() => {
    if (imageMeta && params.mode === "smartCrop") void handleRunAutoCrop();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [imageMeta?.imageId]);

  const handleSaveCustomPreset = useCallback(
    (label: string, width: number, height: number) => {
      const entry: DisplayPreset = {
        id: `custom-${Date.now()}`,
        label,
        width,
        height,
        category: "custom",
      };
      setCustomPresets((prev) => {
        const next = [entry, ...prev].slice(0, 12);
        saveCustomPresets(next);
        return next;
      });
      setParams((p) => ({ ...p, targetWidth: width, targetHeight: height }));
    },
    []
  );

  const handleDeleteCustomPreset = useCallback((id: string) => {
    setCustomPresets((prev) => {
      const next = prev.filter((item) => item.id !== id);
      saveCustomPresets(next);
      return next;
    });
  }, []);

  return (
    <div className="h-full w-full flex flex-col bg-[#0c0e12] text-zinc-100 overflow-hidden">
      {/* Hidden File Picker Input (used on Android and fallback) */}
      <input
        ref={fileInputRef}
        type="file"
        accept="image/*"
        className="hidden"
        onChange={(e) => {
          const f = e.target.files?.[0];
          if (f) void loadFromFile(f);
          e.target.value = "";
        }}
      />

      {/* Top Studio Header Bar */}
      <header className="h-12 shrink-0 px-3 sm:px-4 bg-[#11141b] border-b border-white/10 flex items-center justify-between gap-2 z-20">
        <div className="flex items-center gap-2.5 min-w-0">
          <div className="w-7 h-7 rounded-lg bg-gradient-to-br from-cyan-400 to-indigo-500 flex items-center justify-center shadow">
            <Sparkles className="w-4 h-4 text-zinc-950" />
          </div>
          <div className="flex items-baseline gap-2 min-w-0">
            <span className="font-semibold text-sm tracking-tight text-white">WallFit</span>
            {imageMeta && (
              <span className="hidden sm:inline text-[11px] text-zinc-400 truncate max-w-[200px]">
                {imageMeta.filename} ({imageMeta.width}×{imageMeta.height})
              </span>
            )}
          </div>
        </div>

        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={() => void handleOpenPicker()}
            className="flex items-center gap-1.5 px-2.5 py-1.5 rounded-lg bg-zinc-800 hover:bg-zinc-700 border border-white/10 text-xs font-medium text-zinc-100 transition"
          >
            <FolderOpen className="w-3.5 h-3.5 text-cyan-400" />
            <span>Open</span>
          </button>

          {imageMeta && (
            <>
              <button
                type="button"
                onClick={() => setCompareMode((c) => !c)}
                className={`flex items-center gap-1 px-2.5 py-1.5 rounded-lg border text-xs font-medium transition ${
                  compareMode
                    ? "bg-cyan-500/20 border-cyan-400/60 text-cyan-200"
                    : "bg-zinc-900 border-white/10 text-zinc-300 hover:bg-zinc-800"
                }`}
                title="Before / After Split Comparison"
              >
                <Columns2 className="w-3.5 h-3.5" />
                <span className="hidden md:inline">Compare</span>
              </button>

              <button
                type="button"
                onPointerDown={() => setPeekOriginal(true)}
                onPointerUp={() => setPeekOriginal(false)}
                onPointerLeave={() => setPeekOriginal(false)}
                className="flex items-center gap-1 px-2.5 py-1.5 rounded-lg bg-zinc-900 hover:bg-zinc-800 border border-white/10 text-xs font-medium text-zinc-300 transition"
                title="Hold to peek original (Space)"
              >
                <Eye className="w-3.5 h-3.5" />
                <span className="hidden lg:inline">Peek</span>
              </button>

              <button
                type="button"
                onClick={() => setShowSafeZones((s) => !s)}
                className={`flex items-center gap-1 px-2.5 py-1.5 rounded-lg border text-xs font-medium transition ${
                  showSafeZones
                    ? "bg-indigo-500/20 border-indigo-400/60 text-indigo-200"
                    : "bg-zinc-900 border-white/10 text-zinc-300 hover:bg-zinc-800"
                }`}
                title="Toggle Windows Taskbar / Phone Lock-Screen Safe Zones"
              >
                <LayoutTemplate className="w-3.5 h-3.5" />
                <span className="hidden md:inline">Safe Zone</span>
              </button>

              <button
                type="button"
                onClick={() => setExportOpen(true)}
                className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-cyan-500 hover:bg-cyan-400 text-zinc-950 font-semibold text-xs shadow transition"
              >
                <Download className="w-3.5 h-3.5" />
                <span>Export</span>
              </button>
            </>
          )}
        </div>
      </header>

      {imageMeta && loadError && (
        <button
          type="button"
          onClick={() => setLoadError(null)}
          title="Dismiss"
          className="shrink-0 px-3 py-1.5 bg-rose-500/15 border-b border-rose-500/30 text-xs text-rose-200 text-left break-all"
        >
          {loadError}
        </button>
      )}

      {/* Main Studio Area */}
      <div className="flex-1 flex flex-col min-[900px]:flex-row min-h-0 overflow-hidden">
        {!imageMeta ? (
          /* Empty Welcome / Drop Zone */
          <div
            className="flex-1 flex items-center justify-center p-6"
            onDragOver={(e) => e.preventDefault()}
            onDrop={(e) => {
              e.preventDefault();
              const f = e.dataTransfer.files?.[0];
              if (f) void loadFromFile(f);
            }}
          >
            <div className="max-w-lg w-full rounded-2xl border border-dashed border-white/20 bg-[#11151e] p-8 text-center space-y-5 shadow-2xl">
              <div className="mx-auto w-14 h-14 rounded-2xl bg-gradient-to-br from-cyan-500/20 to-indigo-500/20 border border-cyan-400/30 flex items-center justify-center">
                <ImagePlus className="w-7 h-7 text-cyan-300" />
              </div>
              <div className="space-y-2">
                <h1 className="text-lg font-semibold text-white">
                  Reframe &amp; Redraw Any Wallpaper Offline
                </h1>
                <p className="text-xs text-zinc-400 leading-relaxed">
                  Turn portrait phone shots into crisp laptop wallpapers — or wide desktop scenes
                  into clean phone wallpapers — with Seamless Fade, Ambient Blur, PatchMatch
                  Texture Extend, Subject-Protected Seam Carving, and Smart Crop.
                </p>
              </div>
              <button
                type="button"
                onClick={() => void handleOpenPicker()}
                className="inline-flex items-center gap-2 px-5 py-2.5 rounded-xl bg-cyan-500 hover:bg-cyan-400 text-zinc-950 font-semibold text-xs shadow-lg transition"
              >
                <FolderOpen className="w-4 h-4" />
                <span>Choose Portrait or Landscape Picture</span>
              </button>
              <p className="text-[11px] text-zinc-500">
                100% offline processing • PNG, JPEG, WebP, BMP, TIFF supported
              </p>
              {loadError && (
                <div className="p-2.5 rounded-lg bg-rose-500/15 border border-rose-500/30 text-xs text-rose-200">
                  {loadError}
                </div>
              )}
            </div>
          </div>
        ) : (
          <>
            <div className="flex-1 flex flex-col min-w-0 min-h-0 relative">
              <StudioCanvas
                imageMeta={imageMeta}
                params={params}
                afterUrl={afterUrl}
                beforeUrl={beforeUrl}
                isRendering={isRendering}
                brushActive={brushActive}
                brushMode={brushMode}
                brushSize={brushSize}
                maskClearSignal={maskClearSignal}
                showSafeZones={showSafeZones}
                compareMode={compareMode}
                peekOriginal={peekOriginal}
                onUpdatePlacement={handleUpdatePlacement}
                onMaskChange={(maskPngB64) =>
                  setParams((prev) => ({ ...prev, maskPngB64 }))
                }
              />

              {/* Subtle status bar on desktop */}
              {(renderError || renderMs !== null) && (
                <div className="hidden min-[900px]:flex h-6 px-3 bg-[#0d1016] border-t border-white/8 items-center justify-between text-[10px] text-zinc-500">
                  <span>
                    {renderError ? (
                      <span className="text-rose-400">{renderError}</span>
                    ) : (
                      `Preview rendered offline in ${renderMs} ms`
                    )}
                  </span>
                  <span>Space: Peek Original • B: Protect Brush • R: Reset • Ctrl+S: Export</span>
                </div>
              )}
            </div>

            <ControlPanel
              params={params}
              devicePreset={devicePreset}
              customPresets={customPresets}
              brushActive={brushActive}
              brushMode={brushMode}
              brushSize={brushSize}
              hasMask={Boolean(params.maskPngB64)}
              onChangeParams={handleChangeParams}
              onReleaseSlider={() => setIsInteracting(false)}
              onSetTargetSize={(w, h) => {
                setIsInteracting(false);
                setParams((p) => ({ ...p, targetWidth: w, targetHeight: h }));
              }}
              onSwapOrientation={() => {
                setIsInteracting(false);
                setParams((p) => ({
                  ...p,
                  targetWidth: p.targetHeight,
                  targetHeight: p.targetWidth,
                }));
              }}
              onSaveCustomPreset={handleSaveCustomPreset}
              onDeleteCustomPreset={handleDeleteCustomPreset}
              onSelectMode={handleSelectMode}
              onRunAutoCrop={() => void handleRunAutoCrop()}
              onSetBrushActive={setBrushActive}
              onSetBrushMode={setBrushMode}
              onSetBrushSize={setBrushSize}
              onClearMask={() => setMaskClearSignal((s) => s + 1)}
            />
          </>
        )}
      </div>

      {exportOpen && imageMeta && (
        <ExportModal
          imageMeta={imageMeta}
          params={params}
          onChangeParams={(u) => handleChangeParams(u, false)}
          onClose={() => setExportOpen(false)}
        />
      )}
    </div>
  );
}

export default App;
