import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Loader2, Eye, Layers, Move, ZoomIn, ZoomOut } from "lucide-react";
import { computePlacedRectNormalized } from "../data/presets";
import type { LoadedImageMeta, RenderParams } from "../types/studio";

interface StudioCanvasProps {
  imageMeta: LoadedImageMeta;
  params: RenderParams;
  afterUrl: string | null;
  beforeUrl: string | null;
  isRendering: boolean;
  brushActive: boolean;
  brushMode: "paint" | "erase";
  brushSize: number;
  maskClearSignal: number;
  showSafeZones: boolean;
  compareMode: boolean;
  peekOriginal: boolean;
  onUpdatePlacement: (offsetX: number, offsetY: number, scale: number, interacting: boolean) => void;
  onMaskChange: (maskPngB64: string | null) => void;
}

export const StudioCanvas: React.FC<StudioCanvasProps> = ({
  imageMeta,
  params,
  afterUrl,
  beforeUrl,
  isRendering,
  brushActive,
  brushMode,
  brushSize,
  maskClearSignal,
  showSafeZones,
  compareMode,
  peekOriginal,
  onUpdatePlacement,
  onMaskChange,
}) => {
  const containerRef = useRef<HTMLDivElement>(null);
  const frameRef = useRef<HTMLDivElement>(null);
  const maskCanvasRef = useRef<HTMLCanvasElement>(null);

  const [containerSize, setContainerSize] = useState({ w: 800, h: 600 });
  const [splitPos, setSplitPos] = useState(0.5);
  const [draggingSplit, setDraggingSplit] = useState(false);

  // Pointer tracking for pan / pinch-zoom / brush stroke
  const activePointers = useRef<Map<number, { x: number; y: number }>>(new Map());
  const panStart = useRef<{
    x: number;
    y: number;
    ox: number;
    oy: number;
    scale: number;
    pinchDist: number | null;
  } | null>(null);
  const isPainting = useRef(false);
  const lastBrushPt = useRef<{ x: number; y: number } | null>(null);

  // Observe available viewport space to compute exact aspect-fitted frame size
  useEffect(() => {
    const el = containerRef.current;
    if (!el) return;
    const ro = new ResizeObserver((entries) => {
      for (const entry of entries) {
        setContainerSize({
          w: Math.max(120, entry.contentRect.width - 24),
          h: Math.max(120, entry.contentRect.height - 24),
        });
      }
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const frameSize = useMemo(() => {
    const aspect = Math.max(1, params.targetWidth) / Math.max(1, params.targetHeight);
    let fw = containerSize.w;
    let fh = fw / aspect;
    if (fh > containerSize.h) {
      fh = containerSize.h;
      fw = fh * aspect;
    }
    return { width: Math.round(fw), height: Math.round(fh) };
  }, [containerSize, params.targetWidth, params.targetHeight]);

  // Keep internal mask canvas proportional to source image (max 256px)
  const maskDims = useMemo(() => {
    const maxDim = 256;
    const ratio = Math.min(1, maxDim / Math.max(imageMeta.width, imageMeta.height));
    return {
      w: Math.max(16, Math.round(imageMeta.width * ratio)),
      h: Math.max(16, Math.round(imageMeta.height * ratio)),
    };
  }, [imageMeta.width, imageMeta.height]);

  // Clear mask when new image loaded or Clear signal increments
  useEffect(() => {
    const cvs = maskCanvasRef.current;
    if (!cvs) return;
    const ctx = cvs.getContext("2d");
    if (!ctx) return;
    ctx.clearRect(0, 0, cvs.width, cvs.height);
    onMaskChange(null);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [imageMeta.imageId, maskClearSignal]);

  // Seam carving moves pixels around, so paint on the untouched framing instead.
  const paintOnOriginal = brushActive && params.mode === "seamCarve";

  const placedNorm = useMemo(
    () =>
      computePlacedRectNormalized(
        imageMeta.width,
        imageMeta.height,
        params.targetWidth,
        params.targetHeight,
        paintOnOriginal ? 0 : params.offsetX,
        paintOnOriginal ? 0 : params.offsetY,
        paintOnOriginal ? 1 : params.scale,
        params.mode
      ),
    [
      imageMeta.width,
      imageMeta.height,
      params.targetWidth,
      params.targetHeight,
      params.offsetX,
      params.offsetY,
      params.scale,
      params.mode,
      paintOnOriginal,
    ]
  );

  const exportMaskB64 = useCallback(() => {
    const cvs = maskCanvasRef.current;
    if (!cvs) return;
    const ctx = cvs.getContext("2d");
    if (!ctx) return;
    const data = ctx.getImageData(0, 0, cvs.width, cvs.height).data;
    let hasPixels = false;
    for (let i = 3; i < data.length; i += 4) {
      if (data[i] > 16) {
        hasPixels = true;
        break;
      }
    }
    onMaskChange(hasPixels ? cvs.toDataURL("image/png") : null);
  }, [onMaskChange]);

  const paintBrushAt = useCallback(
    (clientX: number, clientY: number, isStart: boolean) => {
      const cvs = maskCanvasRef.current;
      if (!cvs) return;
      const rect = cvs.getBoundingClientRect();
      if (rect.width <= 0 || rect.height <= 0) return;

      const mx = ((clientX - rect.left) / rect.width) * cvs.width;
      const my = ((clientY - rect.top) / rect.height) * cvs.height;

      const ctx = cvs.getContext("2d");
      if (!ctx) return;

      const radius = Math.max(2, (brushSize / rect.width) * cvs.width * 0.5);
      ctx.save();
      ctx.globalCompositeOperation = brushMode === "paint" ? "source-over" : "destination-out";
      ctx.strokeStyle = "rgba(34, 211, 238, 0.92)";
      ctx.fillStyle = "rgba(34, 211, 238, 0.92)";
      ctx.lineWidth = radius * 2;
      ctx.lineCap = "round";
      ctx.lineJoin = "round";

      if (isStart || !lastBrushPt.current) {
        ctx.beginPath();
        ctx.arc(mx, my, radius, 0, Math.PI * 2);
        ctx.fill();
      } else {
        ctx.beginPath();
        ctx.moveTo(lastBrushPt.current.x, lastBrushPt.current.y);
        ctx.lineTo(mx, my);
        ctx.stroke();
      }
      ctx.restore();
      lastBrushPt.current = { x: mx, y: my };
    },
    [brushMode, brushSize]
  );

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (draggingSplit) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    activePointers.current.set(e.pointerId, { x: e.clientX, y: e.clientY });

    if (brushActive && activePointers.current.size === 1) {
      isPainting.current = true;
      paintBrushAt(e.clientX, e.clientY, true);
      return;
    }

    if (activePointers.current.size === 1) {
      panStart.current = {
        x: e.clientX,
        y: e.clientY,
        ox: params.offsetX,
        oy: params.offsetY,
        scale: params.scale,
        pinchDist: null,
      };
    } else if (activePointers.current.size === 2) {
      if (isPainting.current) {
        isPainting.current = false;
        lastBrushPt.current = null;
        exportMaskB64();
      }
      const pts = Array.from(activePointers.current.values());
      const dist = Math.hypot(pts[1].x - pts[0].x, pts[1].y - pts[0].y);
      panStart.current = {
        x: (pts[0].x + pts[1].x) * 0.5,
        y: (pts[0].y + pts[1].y) * 0.5,
        ox: params.offsetX,
        oy: params.offsetY,
        scale: params.scale,
        pinchDist: dist,
      };
    }
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (draggingSplit && frameRef.current) {
      const rect = frameRef.current.getBoundingClientRect();
      const next = Math.min(0.98, Math.max(0.02, (e.clientX - rect.left) / rect.width));
      setSplitPos(next);
      return;
    }

    if (!activePointers.current.has(e.pointerId)) return;
    activePointers.current.set(e.pointerId, { x: e.clientX, y: e.clientY });

    if (brushActive && isPainting.current && activePointers.current.size === 1) {
      paintBrushAt(e.clientX, e.clientY, false);
      return;
    }

    if (!panStart.current || !frameRef.current) return;

    if (activePointers.current.size === 2 && panStart.current.pinchDist) {
      const pts = Array.from(activePointers.current.values());
      const dist = Math.hypot(pts[1].x - pts[0].x, pts[1].y - pts[0].y);
      const ratio = dist / Math.max(10, panStart.current.pinchDist);
      const minScale = params.mode === "smartCrop" ? 1.0 : 0.35;
      const nextScale = Math.min(3.5, Math.max(minScale, panStart.current.scale * ratio));
      onUpdatePlacement(params.offsetX, params.offsetY, nextScale, true);
    } else if (activePointers.current.size === 1 && !brushActive) {
      const crop = params.mode === "smartCrop";
      const spanX = crop ? placedNorm.wFrac - 1 : 1;
      const spanY = crop ? placedNorm.hFrac - 1 : 1;
      const limit = crop ? 1 : 1.2;
      const dx =
        spanX > 0.001 ? (e.clientX - panStart.current.x) / (frameSize.width * 0.5 * spanX) : 0;
      const dy =
        spanY > 0.001 ? (e.clientY - panStart.current.y) / (frameSize.height * 0.5 * spanY) : 0;
      const nextOx = Math.min(limit, Math.max(-limit, panStart.current.ox + dx));
      const nextOy = Math.min(limit, Math.max(-limit, panStart.current.oy + dy));
      onUpdatePlacement(nextOx, nextOy, params.scale, true);
    }
  };

  const handlePointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    if (draggingSplit) {
      setDraggingSplit(false);
      return;
    }
    activePointers.current.delete(e.pointerId);

    if (isPainting.current) {
      isPainting.current = false;
      lastBrushPt.current = null;
      exportMaskB64();
    } else if (panStart.current && activePointers.current.size === 1) {
      const [rest] = activePointers.current.values();
      panStart.current = {
        x: rest.x,
        y: rest.y,
        ox: params.offsetX,
        oy: params.offsetY,
        scale: params.scale,
        pinchDist: null,
      };
    } else if (panStart.current && activePointers.current.size === 0) {
      panStart.current = null;
      onUpdatePlacement(params.offsetX, params.offsetY, params.scale, false);
    }
  };

  const handleWheel = (e: React.WheelEvent<HTMLDivElement>) => {
    if (brushActive) return;
    const factor = e.deltaY < 0 ? 1.07 : 0.93;
    const minScale = params.mode === "smartCrop" ? 1.0 : 0.35;
    const nextScale = Math.min(3.5, Math.max(minScale, params.scale * factor));
    onUpdatePlacement(params.offsetX, params.offsetY, nextScale, false);
  };

  const isLandscape = params.targetWidth >= params.targetHeight;

  return (
    <div
      ref={containerRef}
      className="relative flex-1 flex items-center justify-center bg-[#090b0f] overflow-hidden select-none p-3"
      onWheel={handleWheel}
    >
      {/* Subtle studio dot grid backdrop */}
      <div
        className="pointer-events-none absolute inset-0 opacity-25"
        style={{
          backgroundImage: "radial-gradient(#2c3344 1px, transparent 1px)",
          backgroundSize: "20px 20px",
        }}
      />

      {/* Target Display Aspect Viewport */}
      <div
        ref={frameRef}
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={handlePointerUp}
        onPointerCancel={handlePointerUp}
        style={{ width: frameSize.width, height: frameSize.height }}
        className={`relative rounded-xl overflow-hidden shadow-2xl ring-1 ring-white/15 bg-[#0c0e12] touch-none ${
          brushActive ? "cursor-crosshair" : "cursor-grab active:cursor-grabbing"
        }`}
      >
        {/* After (Redrawn) Image */}
        {afterUrl && !peekOriginal && !paintOnOriginal && (
          <img
            src={afterUrl}
            alt="WallFit preview"
            draggable={false}
            className="w-full h-full object-fill pointer-events-none select-none"
          />
        )}

        {/* Peek Original or Full Before Fallback */}
        {(peekOriginal || paintOnOriginal || !afterUrl) && beforeUrl && (
          <img
            src={beforeUrl}
            alt="Original framing"
            draggable={false}
            className="w-full h-full object-fill pointer-events-none select-none"
          />
        )}

        {/* Before / After Split Overlay */}
        {compareMode && !peekOriginal && !paintOnOriginal && beforeUrl && afterUrl && (
          <>
            <div
              className="absolute inset-0 pointer-events-none overflow-hidden"
              style={{ clipPath: `inset(0 ${(1 - splitPos) * 100}% 0 0)` }}
            >
              <img
                src={beforeUrl}
                alt="Before original"
                draggable={false}
                className="w-full h-full object-fill select-none"
              />
            </div>
            {/* Divider handle */}
            <div
              onPointerDown={(e) => {
                e.stopPropagation();
                e.currentTarget.setPointerCapture(e.pointerId);
                setDraggingSplit(true);
              }}
              style={{ left: `${splitPos * 100}%` }}
              className="absolute top-0 bottom-0 w-0.5 bg-cyan-400 shadow-[0_0_12px_rgba(34,211,238,0.8)] cursor-ew-resize z-20"
            >
              <div className="absolute top-1/2 -translate-x-1/2 -translate-y-1/2 w-7 h-7 rounded-full bg-zinc-950/90 border border-cyan-400 flex items-center justify-center text-[10px] font-bold text-cyan-300 shadow-lg">
                ↔
              </div>
              <span className="absolute top-2.5 right-2 px-1.5 py-0.5 rounded bg-black/70 text-[10px] font-medium text-zinc-200 whitespace-nowrap">
                Before
              </span>
              <span className="absolute top-2.5 left-2 px-1.5 py-0.5 rounded bg-cyan-950/85 border border-cyan-500/30 text-[10px] font-medium text-cyan-200 whitespace-nowrap">
                After
              </span>
            </div>
          </>
        )}

        {/* Protect Subject Brush Mask Canvas aligned to placed foreground photo */}
        <canvas
          ref={maskCanvasRef}
          width={maskDims.w}
          height={maskDims.h}
          style={{
            left: `${placedNorm.xFrac * 100}%`,
            top: `${placedNorm.yFrac * 100}%`,
            width: `${placedNorm.wFrac * 100}%`,
            height: `${placedNorm.hFrac * 100}%`,
            opacity: brushActive ? 0.55 : 0.0,
          }}
          className="absolute pointer-events-none transition-opacity duration-150 z-10"
        />

        {/* Safe-Zone Guides Overlay */}
        {showSafeZones && (
          <div className="pointer-events-none absolute inset-0 z-10">
            {isLandscape ? (
              <>
                {/* Windows 11 Taskbar & Desktop Icon margin */}
                <div className="absolute top-3 left-3 bottom-12 w-[14%] border border-dashed border-white/25 rounded-lg flex items-start justify-center pt-2">
                  <span className="text-[9px] uppercase tracking-wider text-white/45 bg-black/40 px-1.5 py-0.5 rounded">
                    Icons
                  </span>
                </div>
                <div className="absolute left-0 right-0 bottom-0 h-[6.5%] min-h-[18px] bg-black/45 backdrop-blur-sm border-t border-white/20 flex items-center justify-center">
                  <div className="flex items-center gap-1.5">
                    <span className="w-2.5 h-2.5 rounded-sm bg-sky-400/70" />
                    <span className="w-2.5 h-2.5 rounded-full bg-white/45" />
                    <span className="w-2.5 h-2.5 rounded-full bg-white/45" />
                    <span className="w-2.5 h-2.5 rounded-full bg-white/45" />
                    <span className="ml-2 text-[9px] text-white/60 font-medium">Taskbar Safe Zone</span>
                  </div>
                </div>
              </>
            ) : (
              <>
                {/* Android Status bar + Lock-screen clock + bottom shortcuts */}
                <div className="absolute top-0 left-0 right-0 h-[4%] bg-black/35 flex items-center justify-between px-3 text-[9px] text-white/65">
                  <span>12:30</span>
                  <span>5G 100%</span>
                </div>
                <div className="absolute top-[11%] left-1/2 -translate-x-1/2 text-center px-4 py-2 rounded-xl border border-dashed border-white/25 bg-black/20">
                  <div className="text-2xl font-light tracking-tight text-white/75 leading-none">
                    12:30
                  </div>
                  <div className="text-[9px] text-white/55 mt-1">Lock Screen Clock</div>
                </div>
                <div className="absolute bottom-[4%] left-4 right-4 flex items-center justify-between">
                  <div className="w-7 h-7 rounded-full bg-black/40 border border-white/25" />
                  <div className="w-20 h-1 rounded-full bg-white/45" />
                  <div className="w-7 h-7 rounded-full bg-black/40 border border-white/25" />
                </div>
              </>
            )}
          </div>
        )}

        {/* Rendering indicator badge */}
        {isRendering && (
          <div className="pointer-events-none absolute top-2.5 left-2.5 z-30 flex items-center gap-1.5 px-2.5 py-1 rounded-full bg-zinc-950/85 border border-white/10 text-[11px] text-cyan-300 shadow">
            <Loader2 className="w-3 h-3 animate-spin" />
            <span>Rendering</span>
          </div>
        )}

        {/* Peek badge */}
        {peekOriginal && (
          <div className="pointer-events-none absolute top-2.5 right-2.5 z-30 flex items-center gap-1 px-2.5 py-1 rounded-full bg-amber-500/20 border border-amber-400/40 text-[11px] text-amber-200">
            <Eye className="w-3 h-3" />
            <span>Original</span>
          </div>
        )}
      </div>

      {/* Bottom Floating Framing Bar */}
      <div className="absolute bottom-3 left-1/2 -translate-x-1/2 flex items-center gap-1.5 px-2.5 py-1.5 rounded-full bg-zinc-900/90 backdrop-blur border border-white/10 shadow-xl text-xs text-zinc-300 z-20">
        <span className="hidden sm:flex items-center gap-1 text-zinc-400 pl-1 pr-1.5 border-r border-white/10">
          <Move className="w-3.5 h-3.5" />
          <span>{Math.round(params.scale * 100)}%</span>
        </span>
        <button
          type="button"
          onClick={() =>
            onUpdatePlacement(
              params.offsetX,
              params.offsetY,
              Math.max(params.mode === "smartCrop" ? 1.0 : 0.35, params.scale - 0.12),
              false
            )
          }
          className="p-1 rounded-full hover:bg-white/10 transition"
          title="Zoom out"
        >
          <ZoomOut className="w-3.5 h-3.5" />
        </button>
        <button
          type="button"
          onClick={() =>
            onUpdatePlacement(
              params.offsetX,
              params.offsetY,
              Math.min(3.5, params.scale + 0.12),
              false
            )
          }
          className="p-1 rounded-full hover:bg-white/10 transition"
          title="Zoom in"
        >
          <ZoomIn className="w-3.5 h-3.5" />
        </button>
        <button
          type="button"
          onClick={() => onUpdatePlacement(0, 0, 1, false)}
          className="px-2 py-0.5 rounded-full hover:bg-white/10 text-[11px] text-zinc-300 transition"
          title="Reset pan & zoom (R)"
        >
          Reset
        </button>
        <span className="hidden md:flex items-center gap-1 pl-1.5 border-l border-white/10 text-[11px] text-zinc-400">
          <Layers className="w-3 h-3" />
          {params.targetWidth}×{params.targetHeight}
        </span>
      </div>
    </div>
  );
};
