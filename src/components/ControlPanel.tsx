import React, { useState } from "react";
import {
  ArrowLeftRight,
  Brush,
  Eraser,
  Monitor,
  Plus,
  SlidersHorizontal,
  Smartphone,
  Sparkles,
  Trash2,
} from "lucide-react";
import { BUILTIN_PRESETS, MODE_DESCRIPTORS } from "../data/presets";
import type { DisplayPreset, FitMode, RenderParams } from "../types/studio";

interface ControlPanelProps {
  params: RenderParams;
  devicePreset: DisplayPreset;
  customPresets: DisplayPreset[];
  brushActive: boolean;
  brushMode: "paint" | "erase";
  brushSize: number;
  hasMask: boolean;
  onChangeParams: (updater: (prev: RenderParams) => RenderParams, interacting?: boolean) => void;
  onReleaseSlider: () => void;
  onSetTargetSize: (w: number, h: number) => void;
  onSwapOrientation: () => void;
  onSaveCustomPreset: (label: string, w: number, h: number) => void;
  onDeleteCustomPreset: (id: string) => void;
  onSelectMode: (mode: FitMode) => void;
  onRunAutoCrop: () => void;
  onSetBrushActive: (active: boolean) => void;
  onSetBrushMode: (mode: "paint" | "erase") => void;
  onSetBrushSize: (size: number) => void;
  onClearMask: () => void;
}

type MobileTab = "size" | "mode" | "tune" | "brush";

export const ControlPanel: React.FC<ControlPanelProps> = ({
  params,
  devicePreset,
  customPresets,
  brushActive,
  brushMode,
  brushSize,
  hasMask,
  onChangeParams,
  onReleaseSlider,
  onSetTargetSize,
  onSwapOrientation,
  onSaveCustomPreset,
  onDeleteCustomPreset,
  onSelectMode,
  onRunAutoCrop,
  onSetBrushActive,
  onSetBrushMode,
  onSetBrushSize,
  onClearMask,
}) => {
  const [mobileTab, setMobileTab] = useState<MobileTab>("mode");
  const [mobileDrawerOpen, setMobileDrawerOpen] = useState(true);
  const [customW, setCustomW] = useState(String(params.targetWidth));
  const [customH, setCustomH] = useState(String(params.targetHeight));
  const [customLabel, setCustomLabel] = useState("");

  // Sync numeric inputs when presets change
  React.useEffect(() => {
    setCustomW(String(params.targetWidth));
    setCustomH(String(params.targetHeight));
  }, [params.targetWidth, params.targetHeight]);

  const activeModeDesc = MODE_DESCRIPTORS.find((m) => m.id === params.mode)!;

  const applyCustomDimensions = () => {
    const w = Math.min(8192, Math.max(128, parseInt(customW, 10) || params.targetWidth));
    const h = Math.min(8192, Math.max(128, parseInt(customH, 10) || params.targetHeight));
    onSetTargetSize(w, h);
  };

  const handleSavePreset = () => {
    const w = Math.min(8192, Math.max(128, parseInt(customW, 10) || params.targetWidth));
    const h = Math.min(8192, Math.max(128, parseInt(customH, 10) || params.targetHeight));
    const label = customLabel.trim() || `${w}×${h}`;
    onSaveCustomPreset(label, w, h);
    setCustomLabel("");
  };

  const renderSizeSection = () => (
    <div className="space-y-3">
      <div className="flex items-center justify-between">
        <span className="text-[11px] font-semibold uppercase tracking-wider text-zinc-400">
          Target Display
        </span>
        <button
          type="button"
          onClick={onSwapOrientation}
          className="flex items-center gap-1 px-2 py-1 rounded-md bg-zinc-800/80 hover:bg-zinc-700/80 text-[11px] text-cyan-300 border border-white/10 transition"
          title="Swap Width & Height (Portrait ↔ Landscape)"
        >
          <ArrowLeftRight className="w-3 h-3" />
          <span>Swap W↔H</span>
        </button>
      </div>

      {/* This Device + Saved Custom + Built-in Presets */}
      <div className="space-y-2">
        <button
          type="button"
          onClick={() => onSetTargetSize(devicePreset.width, devicePreset.height)}
          className={`w-full flex items-center justify-between px-2.5 py-2 rounded-lg border text-xs transition ${
            params.targetWidth === devicePreset.width && params.targetHeight === devicePreset.height
              ? "bg-cyan-500/15 border-cyan-400/50 text-cyan-200"
              : "bg-zinc-900/80 border-white/10 text-zinc-300 hover:border-white/25"
          }`}
        >
          <span className="flex items-center gap-1.5 font-medium">
            {devicePreset.width >= devicePreset.height ? (
              <Monitor className="w-3.5 h-3.5 text-cyan-400" />
            ) : (
              <Smartphone className="w-3.5 h-3.5 text-cyan-400" />
            )}
            {devicePreset.label}
          </span>
          <span className="text-[11px] text-zinc-400 font-mono">
            {devicePreset.width}×{devicePreset.height}
          </span>
        </button>

        <div className="grid grid-cols-2 gap-1.5">
          {BUILTIN_PRESETS.map((p) => {
            const active = params.targetWidth === p.width && params.targetHeight === p.height;
            return (
              <button
                key={p.id}
                type="button"
                onClick={() => onSetTargetSize(p.width, p.height)}
                className={`flex flex-col items-start px-2.5 py-1.5 rounded-lg border text-left transition ${
                  active
                    ? "bg-cyan-500/15 border-cyan-400/50 text-cyan-100"
                    : "bg-zinc-900/60 border-white/8 text-zinc-300 hover:bg-zinc-800/80"
                }`}
              >
                <span className="text-[11px] font-medium truncate w-full">{p.label}</span>
                <span className="text-[10px] text-zinc-400 font-mono">
                  {p.width}×{p.height}
                </span>
              </button>
            );
          })}
        </div>

        {customPresets.length > 0 && (
          <div className="space-y-1 pt-1">
            <div className="text-[10px] uppercase tracking-wider text-zinc-500">Saved Custom</div>
            <div className="grid grid-cols-2 gap-1.5">
              {customPresets.map((p) => {
                const active = params.targetWidth === p.width && params.targetHeight === p.height;
                return (
                  <div
                    key={p.id}
                    className={`group flex items-center justify-between px-2 py-1.5 rounded-lg border ${
                      active
                        ? "bg-cyan-500/15 border-cyan-400/50 text-cyan-100"
                        : "bg-zinc-900/60 border-white/8 text-zinc-300"
                    }`}
                  >
                    <button
                      type="button"
                      onClick={() => onSetTargetSize(p.width, p.height)}
                      className="flex flex-col items-start text-left min-w-0 flex-1"
                    >
                      <span className="text-[11px] font-medium truncate w-full">{p.label}</span>
                      <span className="text-[10px] text-zinc-400 font-mono">
                        {p.width}×{p.height}
                      </span>
                    </button>
                    <button
                      type="button"
                      onClick={() => onDeleteCustomPreset(p.id)}
                      className="p-1 text-zinc-500 hover:text-rose-400 transition"
                      title="Delete saved size"
                    >
                      <Trash2 className="w-3 h-3" />
                    </button>
                  </div>
                );
              })}
            </div>
          </div>
        )}
      </div>

      {/* Custom W x H + Save */}
      <div className="p-2.5 rounded-lg bg-zinc-900/70 border border-white/8 space-y-2">
        <div className="flex items-center gap-1.5">
          <input
            type="number"
            min={128}
            max={8192}
            value={customW}
            onChange={(e) => setCustomW(e.target.value)}
            onBlur={applyCustomDimensions}
            onKeyDown={(e) => e.key === "Enter" && applyCustomDimensions()}
            className="w-full px-2 py-1 rounded bg-zinc-950 border border-white/10 text-xs font-mono text-zinc-100 focus:border-cyan-400 outline-none"
            aria-label="Target width"
          />
          <span className="text-zinc-500 text-xs">×</span>
          <input
            type="number"
            min={128}
            max={8192}
            value={customH}
            onChange={(e) => setCustomH(e.target.value)}
            onBlur={applyCustomDimensions}
            onKeyDown={(e) => e.key === "Enter" && applyCustomDimensions()}
            className="w-full px-2 py-1 rounded bg-zinc-950 border border-white/10 text-xs font-mono text-zinc-100 focus:border-cyan-400 outline-none"
            aria-label="Target height"
          />
          <button
            type="button"
            onClick={applyCustomDimensions}
            className="px-2.5 py-1 rounded bg-cyan-500/20 hover:bg-cyan-500/30 text-cyan-200 text-xs font-medium border border-cyan-500/30 transition"
          >
            Set
          </button>
        </div>
        <div className="flex items-center gap-1.5">
          <input
            type="text"
            placeholder="Preset name (e.g. My Laptop)"
            value={customLabel}
            onChange={(e) => setCustomLabel(e.target.value)}
            className="flex-1 px-2 py-1 rounded bg-zinc-950 border border-white/10 text-xs text-zinc-200 placeholder:text-zinc-600 focus:border-cyan-400 outline-none"
          />
          <button
            type="button"
            onClick={handleSavePreset}
            className="flex items-center gap-1 px-2 py-1 rounded bg-zinc-800 hover:bg-zinc-700 text-xs text-zinc-200 border border-white/10 transition"
          >
            <Plus className="w-3 h-3" />
            <span>Save</span>
          </button>
        </div>
      </div>
    </div>
  );

  const renderModeSection = () => (
    <div className="space-y-2">
      <div className="text-[11px] font-semibold uppercase tracking-wider text-zinc-400">
        Redraw Mode
      </div>
      <div className="space-y-1.5">
        {MODE_DESCRIPTORS.map((m) => {
          const active = params.mode === m.id;
          return (
            <button
              key={m.id}
              type="button"
              onClick={() => onSelectMode(m.id)}
              className={`w-full text-left px-3 py-2 rounded-lg border transition ${
                active
                  ? "bg-cyan-500/15 border-cyan-400/50 text-zinc-100 shadow-sm"
                  : "bg-zinc-900/60 border-white/8 text-zinc-300 hover:bg-zinc-800/80"
              }`}
            >
              <div className="flex items-center justify-between">
                <span className="text-xs font-semibold">{m.name}</span>
                {m.supportsBrush && (
                  <span className="text-[9px] px-1.5 py-0.5 rounded bg-indigo-500/20 text-indigo-300 border border-indigo-400/25">
                    Brush Ready
                  </span>
                )}
              </div>
              <p className="text-[11px] text-zinc-400 leading-snug mt-0.5">{m.shortDesc}</p>
            </button>
          );
        })}
      </div>
    </div>
  );

  const renderTuneSection = () => (
    <div className="space-y-3">
      <div className="flex items-center justify-between">
        <span className="text-[11px] font-semibold uppercase tracking-wider text-zinc-400">
          {activeModeDesc.name} Tuning
        </span>
      </div>

      {params.mode === "seamlessFade" && (
        <div className="space-y-2.5">
          <SliderRow
            label="Edge Feather"
            value={params.seamless.feather}
            min={0}
            max={0.35}
            step={0.01}
            display={`${Math.round(params.seamless.feather * 100)}%`}
            onChange={(v) =>
              onChangeParams((p) => ({ ...p, seamless: { ...p.seamless, feather: v } }), true)
            }
            onRelease={onReleaseSlider}
          />
          <SliderRow
            label="Sample Depth"
            value={params.seamless.sampleDepth}
            min={0.03}
            max={0.2}
            step={0.01}
            display={`${Math.round(params.seamless.sampleDepth * 100)}%`}
            onChange={(v) =>
              onChangeParams((p) => ({ ...p, seamless: { ...p.seamless, sampleDepth: v } }), true)
            }
            onRelease={onReleaseSlider}
          />
          <SliderRow
            label="Softness"
            value={params.seamless.softness}
            min={0}
            max={1}
            step={0.02}
            display={`${Math.round(params.seamless.softness * 100)}%`}
            onChange={(v) =>
              onChangeParams((p) => ({ ...p, seamless: { ...p.seamless, softness: v } }), true)
            }
            onRelease={onReleaseSlider}
          />
          <SliderRow
            label="Vignette"
            value={params.seamless.vignette}
            min={0}
            max={0.8}
            step={0.02}
            display={`${Math.round(params.seamless.vignette * 100)}%`}
            onChange={(v) =>
              onChangeParams((p) => ({ ...p, seamless: { ...p.seamless, vignette: v } }), true)
            }
            onRelease={onReleaseSlider}
          />
        </div>
      )}

      {params.mode === "ambientBlur" && (
        <div className="space-y-2.5">
          <div className="grid grid-cols-2 gap-1.5">
            {(["softFeather", "elevatedCard"] as const).map((style) => (
              <button
                key={style}
                type="button"
                onClick={() =>
                  onChangeParams((p) => ({ ...p, blur: { ...p.blur, edgeStyle: style } }), false)
                }
                className={`px-2.5 py-1.5 rounded-lg border text-xs font-medium transition ${
                  params.blur.edgeStyle === style
                    ? "bg-cyan-500/15 border-cyan-400/50 text-cyan-200"
                    : "bg-zinc-900 border-white/10 text-zinc-400 hover:text-zinc-200"
                }`}
              >
                {style === "softFeather" ? "Soft Feather" : "Elevated Card"}
              </button>
            ))}
          </div>
          <SliderRow
            label="Backdrop Blur"
            value={params.blur.blurRadius}
            min={8}
            max={120}
            step={2}
            display={`${Math.round(params.blur.blurRadius)}px`}
            onChange={(v) =>
              onChangeParams((p) => ({ ...p, blur: { ...p.blur, blurRadius: v } }), true)
            }
            onRelease={onReleaseSlider}
          />
          <SliderRow
            label="Backdrop Brightness"
            value={params.blur.brightness}
            min={-0.6}
            max={0.25}
            step={0.02}
            display={`${params.blur.brightness >= 0 ? "+" : ""}${Math.round(params.blur.brightness * 100)}%`}
            onChange={(v) =>
              onChangeParams((p) => ({ ...p, blur: { ...p.blur, brightness: v } }), true)
            }
            onRelease={onReleaseSlider}
          />
          <SliderRow
            label="Saturation"
            value={params.blur.saturation}
            min={0.2}
            max={1.8}
            step={0.05}
            display={`${Math.round(params.blur.saturation * 100)}%`}
            onChange={(v) =>
              onChangeParams((p) => ({ ...p, blur: { ...p.blur, saturation: v } }), true)
            }
            onRelease={onReleaseSlider}
          />
          {params.blur.edgeStyle === "softFeather" ? (
            <SliderRow
              label="Edge Feather"
              value={params.blur.feather}
              min={0}
              max={0.3}
              step={0.01}
              display={`${Math.round(params.blur.feather * 100)}%`}
              onChange={(v) =>
                onChangeParams((p) => ({ ...p, blur: { ...p.blur, feather: v } }), true)
              }
              onRelease={onReleaseSlider}
            />
          ) : (
            <>
              <SliderRow
                label="Card Corners"
                value={params.blur.cornerRadius}
                min={0}
                max={64}
                step={2}
                display={`${Math.round(params.blur.cornerRadius)}px`}
                onChange={(v) =>
                  onChangeParams((p) => ({ ...p, blur: { ...p.blur, cornerRadius: v } }), true)
                }
                onRelease={onReleaseSlider}
              />
              <SliderRow
                label="Drop Shadow"
                value={params.blur.shadow}
                min={0}
                max={1}
                step={0.05}
                display={`${Math.round(params.blur.shadow * 100)}%`}
                onChange={(v) =>
                  onChangeParams((p) => ({ ...p, blur: { ...p.blur, shadow: v } }), true)
                }
                onRelease={onReleaseSlider}
              />
              <label className="flex items-center justify-between text-xs text-zinc-300 pt-0.5">
                <span>Hairline Rim Border</span>
                <input
                  type="checkbox"
                  checked={params.blur.border}
                  onChange={(e) =>
                    onChangeParams(
                      (p) => ({ ...p, blur: { ...p.blur, border: e.target.checked } }),
                      false
                    )
                  }
                  className="accent-cyan-400"
                />
              </label>
            </>
          )}
        </div>
      )}

      {params.mode === "patchExtend" && (
        <div className="space-y-2.5">
          <SliderRow
            label="Texture Detail"
            value={params.patch.detailStrength}
            min={0.1}
            max={1}
            step={0.05}
            display={`${Math.round(params.patch.detailStrength * 100)}%`}
            onChange={(v) =>
              onChangeParams((p) => ({ ...p, patch: { ...p.patch, detailStrength: v } }), true)
            }
            onRelease={onReleaseSlider}
          />
          <div className="flex items-center justify-between text-xs">
            <span className="text-zinc-300">Patch Size</span>
            <div className="flex gap-1">
              {([5, 7, 9] as const).map((sz) => (
                <button
                  key={sz}
                  type="button"
                  onClick={() =>
                    onChangeParams((p) => ({ ...p, patch: { ...p.patch, patchSize: sz } }), false)
                  }
                  className={`px-2 py-0.5 rounded border text-[11px] font-mono ${
                    params.patch.patchSize === sz
                      ? "bg-cyan-500/20 border-cyan-400/50 text-cyan-200"
                      : "bg-zinc-900 border-white/10 text-zinc-400"
                  }`}
                >
                  {sz}×{sz}
                </button>
              ))}
            </div>
          </div>
          <SliderRow
            label="Border Reach"
            value={params.patch.borderReach}
            min={0.08}
            max={0.45}
            step={0.02}
            display={`${Math.round(params.patch.borderReach * 100)}%`}
            onChange={(v) =>
              onChangeParams((p) => ({ ...p, patch: { ...p.patch, borderReach: v } }), true)
            }
            onRelease={onReleaseSlider}
          />
          <SliderRow
            label="Seam Blend"
            value={params.patch.seamBlend}
            min={0}
            max={0.22}
            step={0.01}
            display={`${Math.round(params.patch.seamBlend * 100)}%`}
            onChange={(v) =>
              onChangeParams((p) => ({ ...p, patch: { ...p.patch, seamBlend: v } }), true)
            }
            onRelease={onReleaseSlider}
          />
        </div>
      )}

      {params.mode === "seamCarve" && (
        <div className="space-y-2.5">
          <SliderRow
            label="Max Seam Stretch"
            value={params.seam.maxStretch}
            min={1.1}
            max={2.6}
            step={0.05}
            display={`${params.seam.maxStretch.toFixed(2)}×`}
            onChange={(v) =>
              onChangeParams((p) => ({ ...p, seam: { ...p.seam, maxStretch: v } }), true)
            }
            onRelease={onReleaseSlider}
          />
          <SliderRow
            label="Subject Saliency Lock"
            value={params.seam.saliencyWeight}
            min={0}
            max={1}
            step={0.05}
            display={`${Math.round(params.seam.saliencyWeight * 100)}%`}
            onChange={(v) =>
              onChangeParams((p) => ({ ...p, seam: { ...p.seam, saliencyWeight: v } }), true)
            }
            onRelease={onReleaseSlider}
          />
          <label className="flex items-center justify-between text-xs text-zinc-300">
            <span>Auto-Protect Salient Subject</span>
            <input
              type="checkbox"
              checked={params.seam.autoProtect}
              onChange={(e) =>
                onChangeParams(
                  (p) => ({ ...p, seam: { ...p.seam, autoProtect: e.target.checked } }),
                  false
                )
              }
              className="accent-cyan-400"
            />
          </label>
          <label className="flex items-center justify-between text-xs text-zinc-300">
            <span>Hybrid Edge Fade Handoff</span>
            <input
              type="checkbox"
              checked={params.seam.hybridFade}
              onChange={(e) =>
                onChangeParams(
                  (p) => ({ ...p, seam: { ...p.seam, hybridFade: e.target.checked } }),
                  false
                )
              }
              className="accent-cyan-400"
            />
          </label>
        </div>
      )}

      {params.mode === "smartCrop" && (
        <div className="space-y-2.5">
          <p className="text-[11px] text-zinc-400">
            Drag the photo directly on the canvas or auto-center around the main subject.
          </p>
          <button
            type="button"
            onClick={onRunAutoCrop}
            className="w-full flex items-center justify-center gap-1.5 px-3 py-2 rounded-lg bg-cyan-500/20 hover:bg-cyan-500/30 border border-cyan-400/40 text-xs font-medium text-cyan-100 transition"
          >
            <Sparkles className="w-3.5 h-3.5" />
            <span>Auto-Focus Subject</span>
          </button>
        </div>
      )}
    </div>
  );

  const renderBrushSection = () => (
    <div className="space-y-2.5">
      <div className="flex items-center justify-between">
        <span className="text-[11px] font-semibold uppercase tracking-wider text-zinc-400">
          Protect Subject Brush
        </span>
        {hasMask && (
          <span className="text-[10px] px-1.5 py-0.5 rounded bg-cyan-500/20 text-cyan-300">
            Mask Active
          </span>
        )}
      </div>
      <p className="text-[11px] text-zinc-400 leading-snug">
        Paint over people or objects to lock them during Seam Carving, Texture Extend, or Auto-Focus Crop.
      </p>
      <div className="grid grid-cols-3 gap-1.5">
        <button
          type="button"
          onClick={() => {
            onSetBrushMode("paint");
            onSetBrushActive(!brushActive || brushMode !== "paint");
          }}
          className={`flex items-center justify-center gap-1 px-2 py-1.5 rounded-lg border text-xs font-medium transition ${
            brushActive && brushMode === "paint"
              ? "bg-cyan-500/25 border-cyan-400 text-cyan-100"
              : "bg-zinc-900 border-white/10 text-zinc-300 hover:bg-zinc-800"
          }`}
        >
          <Brush className="w-3.5 h-3.5" />
          <span>Paint</span>
        </button>
        <button
          type="button"
          onClick={() => {
            onSetBrushMode("erase");
            onSetBrushActive(!brushActive || brushMode !== "erase");
          }}
          className={`flex items-center justify-center gap-1 px-2 py-1.5 rounded-lg border text-xs font-medium transition ${
            brushActive && brushMode === "erase"
              ? "bg-rose-500/25 border-rose-400 text-rose-100"
              : "bg-zinc-900 border-white/10 text-zinc-300 hover:bg-zinc-800"
          }`}
        >
          <Eraser className="w-3.5 h-3.5" />
          <span>Erase</span>
        </button>
        <button
          type="button"
          onClick={onClearMask}
          disabled={!hasMask}
          className="px-2 py-1.5 rounded-lg border border-white/10 bg-zinc-900 text-xs text-zinc-300 hover:bg-zinc-800 disabled:opacity-40 transition"
        >
          Clear
        </button>
      </div>
      <SliderRow
        label="Brush Size"
        value={brushSize}
        min={12}
        max={96}
        step={4}
        display={`${brushSize}px`}
        onChange={(v) => onSetBrushSize(v)}
        onRelease={() => {}}
      />
    </div>
  );

  return (
    <>
      {/* Desktop Studio Sidebar (>= 900px) */}
      <aside className="hidden min-[900px]:flex w-[340px] shrink-0 flex-col bg-[#11141b] border-l border-white/10 overflow-y-auto p-4 space-y-5">
        {renderSizeSection()}
        <hr className="border-white/8" />
        {renderModeSection()}
        <hr className="border-white/8" />
        {renderTuneSection()}
        <hr className="border-white/8" />
        {renderBrushSection()}
      </aside>

      {/* Mobile Bottom Sheet (< 900px) */}
      <div className="min-[900px]:hidden flex flex-col bg-[#11141b] border-t border-white/10 shrink-0 z-30">
        {mobileDrawerOpen && (
          <div className="max-h-[42vh] overflow-y-auto p-3.5 border-b border-white/10">
            {mobileTab === "size" && renderSizeSection()}
            {mobileTab === "mode" && renderModeSection()}
            {mobileTab === "tune" && renderTuneSection()}
            {mobileTab === "brush" && renderBrushSection()}
          </div>
        )}
        <div className="grid grid-cols-4 gap-1 p-1.5 bg-[#0d1016]">
          {(
            [
              { id: "size", label: "Size", icon: Monitor },
              { id: "mode", label: "Mode", icon: Sparkles },
              { id: "tune", label: "Tune", icon: SlidersHorizontal },
              { id: "brush", label: "Brush", icon: Brush },
            ] as const
          ).map((t) => {
            const Icon = t.icon;
            const selected = mobileDrawerOpen && mobileTab === t.id;
            return (
              <button
                key={t.id}
                type="button"
                onClick={() => {
                  if (mobileTab === t.id) {
                    setMobileDrawerOpen((o) => !o);
                  } else {
                    setMobileTab(t.id);
                    setMobileDrawerOpen(true);
                  }
                }}
                className={`flex flex-col items-center justify-center py-1.5 rounded-lg text-[11px] font-medium transition ${
                  selected
                    ? "bg-cyan-500/20 text-cyan-300"
                    : "text-zinc-400 hover:text-zinc-200"
                }`}
              >
                <Icon className="w-4 h-4 mb-0.5" />
                <span>{t.label}</span>
              </button>
            );
          })}
        </div>
      </div>
    </>
  );
};

interface SliderRowProps {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  display: string;
  onChange: (value: number) => void;
  onRelease: () => void;
}

const SliderRow: React.FC<SliderRowProps> = ({
  label,
  value,
  min,
  max,
  step,
  display,
  onChange,
  onRelease,
}) => (
  <div className="space-y-1">
    <div className="flex items-center justify-between text-xs">
      <span className="text-zinc-300">{label}</span>
      <span className="font-mono text-[11px] text-cyan-300">{display}</span>
    </div>
    <input
      type="range"
      min={min}
      max={max}
      step={step}
      value={value}
      onChange={(e) => onChange(parseFloat(e.target.value))}
      onPointerUp={onRelease}
      onKeyUp={onRelease}
      className="studio-slider w-full"
    />
  </div>
);
