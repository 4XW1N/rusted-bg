//! Catalogue of the built-in procedural wallpapers and their adjustable parameters.

use serde::{Deserialize, Serialize};

pub type Rgb = [u8; 3];
pub type Palette = [Rgb; 4];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ShaderId {
    NeonHorizon,
    AuroraDrift,
    EmberWaves,
    OceanPulse,
    VioletGrid,
    SolarDust,
}

pub struct ShaderSpec {
    pub id: ShaderId,
    pub slug: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub category: &'static str,
    /// What the density slider controls, when the shader has particles.
    pub density_label: Option<&'static str>,
    /// What each palette entry colours.
    pub color_roles: [&'static str; 4],
    /// Named palettes; the first is the default.
    pub palettes: &'static [(&'static str, Palette)],
}

impl ShaderId {
    pub const ALL: [ShaderId; 6] = [
        Self::NeonHorizon,
        Self::AuroraDrift,
        Self::EmberWaves,
        Self::OceanPulse,
        Self::VioletGrid,
        Self::SolarDust,
    ];

    pub fn spec(self) -> &'static ShaderSpec {
        &SPECS[self as usize]
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        SPECS.iter().find(|s| s.slug == slug).map(|s| s.id)
    }
}

/// Adjustable parameters. Every field has a safe range, enforced by [`ProcParams::sanitized`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProcParams {
    pub palette: Palette,
    pub speed: f32,
    pub brightness: f32,
    pub density: f32,
    pub scale: f32,
    pub offset: [f32; 2],
    /// `None` follows the global FPS limit; the lower of the two always wins.
    pub fps_limit: Option<u32>,
}

impl Default for ProcParams {
    fn default() -> Self {
        Self::for_shader(ShaderId::NeonHorizon)
    }
}

impl ProcParams {
    pub fn for_shader(id: ShaderId) -> Self {
        Self {
            palette: id.spec().palettes[0].1,
            speed: 1.0,
            brightness: 1.0,
            density: 0.5,
            scale: 1.0,
            offset: [0.0, 0.0],
            fps_limit: None,
        }
    }

    pub fn sanitized(mut self) -> Self {
        let clamp = |v: f32, lo: f32, hi: f32, default: f32| {
            if v.is_finite() { v.clamp(lo, hi) } else { default }
        };
        self.speed = clamp(self.speed, 0.0, 3.0, 1.0);
        self.brightness = clamp(self.brightness, 0.3, 1.6, 1.0);
        self.density = clamp(self.density, 0.0, 1.0, 0.5);
        self.scale = clamp(self.scale, 0.5, 2.5, 1.0);
        self.offset = self.offset.map(|v| clamp(v, -0.5, 0.5, 0.0));
        self.fps_limit = self.fps_limit.filter(|f| crate::FPS_CHOICES.contains(f));
        self
    }
}

const SPECS: [ShaderSpec; 6] = [
    ShaderSpec {
        id: ShaderId::NeonHorizon,
        slug: "neon-horizon",
        name: "Neon Horizon",
        description: "A cinematic synthwave sunset behind layered mountains, mirrored in still water.",
        category: "Cinematic",
        density_label: Some("Star density"),
        color_roles: ["Night sky", "Horizon glow", "Sun", "Mountains"],
        palettes: &[
            ("Sunset", [[22, 12, 48], [226, 62, 112], [255, 170, 84], [48, 18, 74]]),
            ("Miami", [[10, 16, 58], [240, 70, 170], [255, 214, 120], [26, 30, 92]]),
            ("Ember", [[24, 10, 16], [220, 74, 34], [255, 196, 96], [58, 18, 22]]),
            ("Arctic", [[6, 18, 40], [70, 150, 200], [226, 244, 255], [16, 44, 78]]),
        ],
    },
    ShaderSpec {
        id: ShaderId::AuroraDrift,
        slug: "aurora-drift",
        name: "Aurora Drift",
        description: "Curtains of green and teal northern lights drifting over a quiet treeline.",
        category: "Nature",
        density_label: Some("Star density"),
        color_roles: ["Night sky", "Lower curtain", "Upper curtain", "Crown"],
        palettes: &[
            ("Boreal", [[5, 11, 26], [64, 236, 152], [30, 176, 190], [78, 74, 190]]),
            ("Rose", [[14, 8, 28], [255, 112, 150], [168, 84, 214], [70, 70, 200]]),
            ("Glacier", [[4, 14, 30], [140, 236, 255], [60, 140, 240], [70, 80, 200]]),
            ("Solar", [[16, 10, 16], [255, 190, 92], [240, 100, 70], [150, 50, 110]]),
        ],
    },
    ShaderSpec {
        id: ShaderId::EmberWaves,
        slug: "ember-waves",
        name: "Ember Waves",
        description: "Smooth folds of molten orange light rolling slowly through the dark.",
        category: "Abstract",
        density_label: Some("Spark density"),
        color_roles: ["Shadow", "Body", "Glow", "Highlight"],
        palettes: &[
            ("Ember", [[16, 9, 11], [150, 36, 18], [250, 120, 66], [255, 208, 150]]),
            ("Copper", [[14, 12, 12], [110, 58, 38], [214, 140, 96], [255, 226, 200]]),
            ("Lagoon", [[6, 14, 20], [10, 84, 104], [50, 190, 190], [200, 255, 240]]),
            ("Orchid", [[14, 8, 22], [96, 28, 120], [222, 92, 190], [255, 206, 240]]),
        ],
    },
    ShaderSpec {
        id: ShaderId::OceanPulse,
        slug: "ocean-pulse",
        name: "Ocean Pulse",
        description: "Moonlight breaking across a deep blue swell that never quite repeats.",
        category: "Nature",
        density_label: None,
        color_roles: ["Deep water", "Swell", "Sky", "Moonlight"],
        palettes: &[
            ("Midnight", [[3, 14, 34], [14, 84, 140], [22, 56, 104], [214, 234, 255]]),
            ("Tropic", [[2, 30, 44], [10, 140, 150], [40, 110, 140], [255, 244, 214]]),
            ("Dusk", [[18, 14, 40], [96, 60, 130], [160, 84, 110], [255, 206, 160]]),
            ("Slate", [[12, 15, 20], [60, 74, 90], [70, 80, 94], [236, 240, 244]]),
        ],
    },
    ShaderSpec {
        id: ShaderId::VioletGrid,
        slug: "violet-grid",
        name: "Violet Grid",
        description: "An endless perspective grid gliding toward a glowing purple horizon.",
        category: "Technology",
        density_label: Some("Star density"),
        color_roles: ["Night sky", "Horizon", "Grid lines", "Planet"],
        palettes: &[
            ("Violet", [[9, 6, 24], [140, 60, 230], [190, 110, 255], [96, 60, 190]]),
            ("Tron", [[3, 9, 18], [20, 130, 210], [90, 220, 255], [30, 80, 140]]),
            ("Heat", [[16, 6, 10], [230, 70, 50], [255, 150, 90], [150, 40, 50]]),
            ("Matrix", [[3, 12, 9], [20, 150, 90], [110, 255, 170], [20, 90, 70]]),
        ],
    },
    ShaderSpec {
        id: ShaderId::SolarDust,
        slug: "solar-dust",
        name: "Solar Dust",
        description: "Warm light falling through slow, floating dust.",
        category: "Minimal",
        density_label: Some("Particle density"),
        color_roles: ["Shadow", "Warm haze", "Light", "Dust"],
        palettes: &[
            ("Amber", [[18, 12, 13], [122, 54, 28], [255, 178, 98], [255, 222, 176]]),
            ("Rosewood", [[18, 11, 16], [120, 40, 60], [255, 150, 140], [255, 214, 206]]),
            ("Daylight", [[14, 18, 26], [60, 90, 126], [220, 234, 250], [255, 255, 255]]),
            ("Moss", [[10, 15, 12], [54, 88, 50], [204, 226, 130], [240, 250, 206]]),
        ],
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specs_line_up_with_ids() {
        for id in ShaderId::ALL {
            assert_eq!(id.spec().id, id);
            assert_eq!(ShaderId::from_slug(id.spec().slug), Some(id));
            assert_eq!(serde_json::to_string(&id).unwrap(), format!("\"{}\"", id.spec().slug));
        }
    }

    #[test]
    fn bad_parameters_are_repaired() {
        let bad = ProcParams {
            speed: f32::NAN,
            brightness: 99.0,
            scale: 0.0,
            offset: [f32::INFINITY, -9.0],
            fps_limit: Some(7),
            ..Default::default()
        };
        let ok = bad.sanitized();
        assert_eq!((ok.speed, ok.brightness, ok.scale), (1.0, 1.6, 0.5));
        assert_eq!(ok.offset, [0.0, -0.5]);
        assert_eq!(ok.fps_limit, None);
    }
}
