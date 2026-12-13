use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FitMode {
    SeamlessFade,
    AmbientBlur,
    PatchExtend,
    SeamCarve,
    SmartCrop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EdgeStyle {
    SoftFeather,
    ElevatedCard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExportFormat {
    Png,
    Jpeg,
    Webp,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeamlessParams {
    pub feather: f32,
    pub sample_depth: f32,
    pub softness: f32,
    pub vignette: f32,
}

impl Default for SeamlessParams {
    fn default() -> Self {
        Self {
            feather: 0.14,
            sample_depth: 0.08,
            softness: 0.55,
            vignette: 0.18,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlurParams {
    pub blur_radius: f32,
    pub brightness: f32,
    pub saturation: f32,
    pub vignette: f32,
    pub grain: f32,
    pub edge_style: EdgeStyle,
    pub feather: f32,
    pub corner_radius: f32,
    pub shadow: f32,
    pub border: bool,
}

impl Default for BlurParams {
    fn default() -> Self {
        Self {
            blur_radius: 48.0,
            brightness: -0.18,
            saturation: 1.15,
            vignette: 0.30,
            grain: 0.02,
            edge_style: EdgeStyle::SoftFeather,
            feather: 0.10,
            corner_radius: 24.0,
            shadow: 0.65,
            border: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchParams {
    pub detail_strength: f32,
    pub patch_size: u32,
    pub border_reach: f32,
    pub seam_blend: f32,
}

impl Default for PatchParams {
    fn default() -> Self {
        Self {
            detail_strength: 0.80,
            patch_size: 7,
            border_reach: 0.24,
            seam_blend: 0.08,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeamParams {
    pub max_stretch: f32,
    pub auto_protect: bool,
    pub saliency_weight: f32,
    pub hybrid_fade: bool,
    pub feather: f32,
}

impl Default for SeamParams {
    fn default() -> Self {
        Self {
            max_stretch: 1.70,
            auto_protect: true,
            saliency_weight: 0.65,
            hybrid_fade: true,
            feather: 0.08,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CropParams {
    pub auto_focus: bool,
}

impl Default for CropParams {
    fn default() -> Self {
        Self { auto_focus: true }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderParams {
    pub target_width: u32,
    pub target_height: u32,
    pub mode: FitMode,
    pub offset_x: f32,
    pub offset_y: f32,
    pub scale: f32,
    pub mask_png_b64: Option<String>,
    pub seamless: SeamlessParams,
    pub blur: BlurParams,
    pub patch: PatchParams,
    pub seam: SeamParams,
    pub crop: CropParams,
    pub dither: bool,
    pub sharpen: f32,
}

impl RenderParams {
    pub fn with_mode(target_width: u32, target_height: u32, mode: FitMode) -> Self {
        Self {
            target_width,
            target_height,
            mode,
            offset_x: 0.0,
            offset_y: 0.0,
            scale: 1.0,
            mask_png_b64: None,
            seamless: SeamlessParams::default(),
            blur: BlurParams::default(),
            patch: PatchParams::default(),
            seam: SeamParams::default(),
            crop: CropParams::default(),
            dither: true,
            sharpen: 0.15,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PlacedRect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}
