//! Préréglages de qualité et budget de résolution interne.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum QualityPreset {
    Performance,
    Equilibre,
    Ultra,
}

impl QualityPreset {
    pub const ALL: [QualityPreset; 3] = [QualityPreset::Performance, QualityPreset::Equilibre, QualityPreset::Ultra];

    pub fn next(self) -> Self {
        match self {
            QualityPreset::Performance => QualityPreset::Equilibre,
            QualityPreset::Equilibre => QualityPreset::Ultra,
            QualityPreset::Ultra => QualityPreset::Performance,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            QualityPreset::Performance => "PERFORMANCE",
            QualityPreset::Equilibre => "ÉQUILIBRÉ",
            QualityPreset::Ultra => "ULTRA",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "perf" | "performance" | "low" => Some(QualityPreset::Performance),
            "equilibre" | "équilibré" | "balanced" | "medium" | "auto" => Some(QualityPreset::Equilibre),
            "ultra" | "high" => Some(QualityPreset::Ultra),
            _ => None,
        }
    }

    pub fn params(self, output_pixels: f32, scale_override: Option<f32>) -> QualitySettings {
        let (scale, point_shadows, ao_samples, bloom_quarter) = match self {
            QualityPreset::Performance => ((1.80e6 / output_pixels).sqrt().clamp(0.34, 0.67), 0u8, 0u8, 0.65f32),
            QualityPreset::Equilibre => ((3.10e6 / output_pixels).sqrt().clamp(0.50, 1.0), 2u8, 1u8, 0.70f32),
            QualityPreset::Ultra => ((5.40e6 / output_pixels).sqrt().clamp(0.55, 1.50), 4u8, 2u8, 0.75f32),
        };
        let scale = scale_override.unwrap_or(scale).clamp(0.25, 1.50);
        QualitySettings {
            scale,
            point_shadows,
            ao_samples,
            bloom_quarter,
            fxaa: true,
            bloom: true,
            reflections: true,
            preset: self,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct QualitySettings {
    pub scale: f32,
    pub point_shadows: u8,
    pub ao_samples: u8,
    pub bloom_quarter: f32,
    pub fxaa: bool,
    pub bloom: bool,
    pub reflections: bool,
    pub preset: QualityPreset,
}

impl QualitySettings {
    pub fn render_size(&self, output_w: u32, output_h: u32) -> (u32, u32) {
        let w = ((output_w as f32 * self.scale).round() as u32).max(16);
        let h = ((output_h as f32 * self.scale).round() as u32).max(16);
        (w, h)
    }
}
