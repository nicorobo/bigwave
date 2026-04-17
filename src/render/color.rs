#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ColorMap {
    Viridis,
    Magma,
    Inferno,
    Plasma,
    Grayscale,
}

impl ColorMap {
    /// Map a value in [0, 1] to an RGBA tuple (each channel 0–255).
    pub fn map(self, t: f32) -> [u8; 4] {
        let t = t.clamp(0.0, 1.0);
        match self {
            Self::Grayscale => {
                let v = (t * 255.0) as u8;
                [v, v, v, 255]
            }
            Self::Viridis => sample_lut(VIRIDIS_LUT, t),
            Self::Magma => sample_lut(MAGMA_LUT, t),
            Self::Inferno => sample_lut(INFERNO_LUT, t),
            Self::Plasma => sample_lut(PLASMA_LUT, t),
        }
    }
}

fn sample_lut(lut: &[[u8; 3]], t: f32) -> [u8; 4] {
    let max_idx = (lut.len() - 1) as f32;
    let pos = t * max_idx;
    let lo = pos.floor() as usize;
    let hi = (lo + 1).min(lut.len() - 1);
    let frac = pos - lo as f32;
    let r = lerp_u8(lut[lo][0], lut[hi][0], frac);
    let g = lerp_u8(lut[lo][1], lut[hi][1], frac);
    let b = lerp_u8(lut[lo][2], lut[hi][2], frac);
    [r, g, b, 255]
}

fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t) as u8
}

// Sampled Viridis LUT (16 control points — interpolated at render time)
const VIRIDIS_LUT: &[[u8; 3]] = &[
    [68, 1, 84],    [72, 20, 103],  [67, 44, 122],  [56, 66, 135],
    [45, 88, 142],  [36, 110, 142], [28, 130, 141],  [21, 150, 137],
    [20, 170, 127], [41, 189, 109], [74, 206, 87],   [117, 220, 60],
    [163, 231, 33], [209, 238, 23], [248, 243, 45],  [253, 231, 37],
];

const MAGMA_LUT: &[[u8; 3]] = &[
    [0, 0, 4],      [10, 8, 31],    [28, 16, 68],   [56, 15, 106],
    [90, 14, 125],  [122, 21, 129], [155, 35, 127], [186, 55, 117],
    [211, 80, 102], [231, 109, 84], [246, 139, 67], [254, 171, 57],
    [254, 203, 63], [251, 235, 97], [253, 252, 191],[252, 253, 191],
];

const INFERNO_LUT: &[[u8; 3]] = &[
    [0, 0, 4],      [12, 7, 35],    [35, 10, 77],   [65, 10, 107],
    [97, 16, 118],  [128, 28, 121], [158, 46, 112], [186, 68, 97],
    [209, 91, 76],  [226, 118, 57], [238, 148, 42], [243, 179, 36],
    [244, 209, 50], [241, 239, 80], [248, 250, 135],[252, 255, 164],
];

const PLASMA_LUT: &[[u8; 3]] = &[
    [13, 8, 135],   [59, 5, 162],   [98, 0, 168],   [130, 11, 162],
    [158, 32, 149], [182, 55, 131], [203, 78, 112],  [220, 102, 92],
    [234, 126, 73], [244, 151, 55], [250, 177, 41],  [252, 204, 37],
    [250, 230, 50], [245, 253, 80], [240, 249, 33],  [240, 249, 33],
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grayscale_endpoints() {
        assert_eq!(ColorMap::Grayscale.map(0.0), [0, 0, 0, 255]);
        assert_eq!(ColorMap::Grayscale.map(1.0), [255, 255, 255, 255]);
    }

    #[test]
    fn all_maps_opaque() {
        for map in [ColorMap::Viridis, ColorMap::Magma, ColorMap::Inferno, ColorMap::Plasma] {
            assert_eq!(map.map(0.5)[3], 255);
        }
    }

    #[test]
    fn clamps_out_of_range() {
        let a = ColorMap::Viridis.map(-0.5);
        let b = ColorMap::Viridis.map(0.0);
        assert_eq!(a, b);
    }
}
