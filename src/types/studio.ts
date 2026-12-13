export type FitMode =
  | "seamlessFade"
  | "ambientBlur"
  | "patchExtend"
  | "seamCarve"
  | "smartCrop";

export type EdgeStyle = "softFeather" | "elevatedCard";
export type ExportFormat = "png" | "jpeg" | "webp";

export interface SeamlessParams {
  feather: number;
  sampleDepth: number;
  softness: number;
  vignette: number;
}

export interface BlurParams {
  blurRadius: number;
  brightness: number;
  saturation: number;
  vignette: number;
  grain: number;
  edgeStyle: EdgeStyle;
  feather: number;
  cornerRadius: number;
  shadow: number;
  border: boolean;
}

export interface PatchParams {
  detailStrength: number;
  patchSize: 5 | 7 | 9;
  borderReach: number;
  seamBlend: number;
}

export interface SeamParams {
  maxStretch: number;
  autoProtect: boolean;
  saliencyWeight: number;
  hybridFade: boolean;
  feather: number;
}

export interface CropParams {
  autoFocus: boolean;
}

export interface RenderParams {
  targetWidth: number;
  targetHeight: number;
  mode: FitMode;
  offsetX: number;
  offsetY: number;
  scale: number;
  maskPngB64: string | null;
  seamless: SeamlessParams;
  blur: BlurParams;
  patch: PatchParams;
  seam: SeamParams;
  crop: CropParams;
  dither: boolean;
  sharpen: number;
}

export interface LoadedImageMeta {
  imageId: number;
  filename: string;
  width: number;
  height: number;
  orientation: number;
}

export interface ExportResult {
  path: string;
  bytesWritten: number;
  width: number;
  height: number;
}

export interface DisplayPreset {
  id: string;
  label: string;
  width: number;
  height: number;
  category: "device" | "desktop" | "mobile" | "custom";
}

export interface ModeDescriptor {
  id: FitMode;
  name: string;
  shortDesc: string;
  supportsBrush: boolean;
}

declare global {
  interface Window {
    WallFitAndroid?: {
      saveToGallery: (cacheFilePath: string, displayName: string, mimeType: string) => string;
      shareFile: (cacheFilePath: string, mimeType: string) => string;
    };
  }
}
