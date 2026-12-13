import type { DisplayPreset, FitMode, ModeDescriptor, RenderParams } from "../types/studio";

export const BUILTIN_PRESETS: DisplayPreset[] = [
  { id: "fhd", label: "Laptop FHD", width: 1920, height: 1080, category: "desktop" },
  { id: "qhd", label: "QHD 16:9", width: 2560, height: 1440, category: "desktop" },
  { id: "laptop1610", label: "Laptop 16:10", width: 2560, height: 1600, category: "desktop" },
  { id: "uhd4k", label: "4K UHD", width: 3840, height: 2160, category: "desktop" },
  { id: "ultrawide", label: "Ultrawide 21:9", width: 3440, height: 1440, category: "desktop" },
  { id: "dualfhd", label: "Dual 32:9", width: 3840, height: 1080, category: "desktop" },
  { id: "android209", label: "Android 20:9", width: 1080, height: 2400, category: "mobile" },
  { id: "androidqhd", label: "Android QHD+", width: 1440, height: 3120, category: "mobile" },
  { id: "phone195", label: "Phone 19.5:9", width: 1179, height: 2556, category: "mobile" },
  { id: "tablet", label: "Tablet 16:10", width: 2560, height: 1600, category: "mobile" },
];

export const MODE_DESCRIPTORS: ModeDescriptor[] = [
  {
    id: "seamlessFade",
    name: "Seamless Fade",
    shortDesc: "Extrapolates border colors & feathers edges cleanly into margins",
    supportsBrush: false,
  },
  {
    id: "ambientBlur",
    name: "Ambient Blur",
    shortDesc: "Fast-blurred color-graded backdrop with Feather or Elevated Card",
    supportsBrush: false,
  },
  {
    id: "patchExtend",
    name: "Texture Extend",
    shortDesc: "Offline PatchMatch texture synthesis from unmasked border regions",
    supportsBrush: true,
  },
  {
    id: "seamCarve",
    name: "Seam Carve",
    shortDesc: "Subject-protected forward-energy retargeting + seamless handoff",
    supportsBrush: true,
  },
  {
    id: "smartCrop",
    name: "Smart Crop",
    shortDesc: "Saliency-guided cover crop with crisp Lanczos3 framing",
    supportsBrush: true,
  },
];

export function createDefaultParams(targetWidth = 1920, targetHeight = 1080, mode: FitMode = "seamlessFade"): RenderParams {
  return {
    targetWidth,
    targetHeight,
    mode,
    offsetX: 0,
    offsetY: 0,
    scale: 1,
    maskPngB64: null,
    seamless: {
      feather: 0.14,
      sampleDepth: 0.08,
      softness: 0.55,
      vignette: 0.18,
    },
    blur: {
      blurRadius: 48,
      brightness: -0.18,
      saturation: 1.15,
      vignette: 0.3,
      grain: 0.02,
      edgeStyle: "softFeather",
      feather: 0.1,
      cornerRadius: 24,
      shadow: 0.65,
      border: true,
    },
    patch: {
      detailStrength: 0.8,
      patchSize: 7,
      borderReach: 0.24,
      seamBlend: 0.08,
    },
    seam: {
      maxStretch: 1.7,
      autoProtect: true,
      saliencyWeight: 0.65,
      hybridFade: true,
      feather: 0.08,
    },
    crop: {
      autoFocus: true,
    },
    dither: true,
    sharpen: 0.15,
  };
}

const CUSTOM_SIZES_KEY = "wallfit_custom_sizes_v1";

export function loadCustomPresets(): DisplayPreset[] {
  try {
    const raw = localStorage.getItem(CUSTOM_SIZES_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed.filter(
      (p) =>
        p &&
        typeof p.id === "string" &&
        typeof p.label === "string" &&
        typeof p.width === "number" &&
        typeof p.height === "number"
    );
  } catch {
    return [];
  }
}

export function saveCustomPresets(presets: DisplayPreset[]): void {
  try {
    localStorage.setItem(CUSTOM_SIZES_KEY, JSON.stringify(presets));
  } catch {
    // Ignore storage quota errors
  }
}

export function computePlacedRectNormalized(
  srcW: number,
  srcH: number,
  targetW: number,
  targetH: number,
  offsetX: number,
  offsetY: number,
  scale: number,
  mode: FitMode
) {
  const sw = Math.max(1, srcW);
  const sh = Math.max(1, srcH);
  const tw = Math.max(1, targetW);
  const th = Math.max(1, targetH);
  if (mode === "smartCrop") {
    const coverScale = Math.max(tw / sw, th / sh) * Math.min(4, Math.max(1, scale));
    const cw = sw * coverScale;
    const ch = sh * coverScale;
    const tx = 0.5 - Math.min(1, Math.max(-1, offsetX)) * 0.5;
    const ty = 0.5 - Math.min(1, Math.max(-1, offsetY)) * 0.5;
    return {
      xFrac: (-(cw - tw) * tx) / tw,
      yFrac: (-(ch - th) * ty) / th,
      wFrac: cw / tw,
      hFrac: ch / th,
    };
  }
  const baseScale = Math.min(tw / sw, th / sh);
  const clampedScale = Math.min(4.0, Math.max(0.2, scale));
  const w = Math.max(1, sw * baseScale * clampedScale);
  const h = Math.max(1, sh * baseScale * clampedScale);
  const cx = tw * 0.5 + Math.min(1.5, Math.max(-1.5, offsetX)) * tw * 0.5;
  const cy = th * 0.5 + Math.min(1.5, Math.max(-1.5, offsetY)) * th * 0.5;
  return {
    xFrac: (cx - w * 0.5) / tw,
    yFrac: (cy - h * 0.5) / th,
    wFrac: w / tw,
    hFrac: h / th,
  };
}
