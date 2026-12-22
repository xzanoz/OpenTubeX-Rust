//! The HCT/CAM16 color math behind `src/materialTheme.js`, ported from
//! `@material/material-color-utilities` 0.4.0 (the version `package.json`
//! pins): `utils/color_utils.js`, `utils/math_utils.js`,
//! `utils/string_utils.js`, `hct/viewing_conditions.js`, `hct/cam16.js`,
//! `hct/hct_solver.js`, `hct/hct.js`, and `palettes/tonal_palette.js`.
//! The wiring that calls this (`materialSeedPalette`,
//! `materialColorScheme`) is already ported in `material_theme`; the
//! scheme/dynamic-color layer (`SchemeTonalSpot`, `DynamicScheme`) is not
//! in this module.
//!
//! Parity: there is no JavaScript unit test of the library in this repo,
//! so the tests below assert reference values produced by running the
//! installed library under Node (hue/chroma/tone, CAM16 dimensions, Lab,
//! XYZ, solver and tonal-palette hex output for fixed inputs). Float
//! comparisons use a 1e-6 tolerance; ARGB and hex results are exact.
//!
//! Caller boundary: none for the math itself, it is pure. Invalid hex
//! input, which the JavaScript throws on, is `None` here. The original
//! library is Apache-2.0 (Google LLC); constants and formulas are
//! transcribed from it.

use std::collections::HashMap;
use std::f64::consts::PI;

// ---------------------------------------------------------------------
// math_utils
// ---------------------------------------------------------------------

pub fn signum(num: f64) -> f64 {
    if num < 0.0 {
        -1.0
    } else if num == 0.0 {
        0.0
    } else {
        1.0
    }
}

pub fn lerp(start: f64, stop: f64, amount: f64) -> f64 {
    (1.0 - amount) * start + amount * stop
}

pub fn clamp_int(min: i64, max: i64, input: i64) -> i64 {
    if input < min {
        min
    } else if input > max {
        max
    } else {
        input
    }
}

pub fn clamp_double(min: f64, max: f64, input: f64) -> f64 {
    if input < min {
        min
    } else if input > max {
        max
    } else {
        input
    }
}

pub fn sanitize_degrees_int(degrees: i64) -> i64 {
    let degrees = degrees % 360;
    if degrees < 0 {
        degrees + 360
    } else {
        degrees
    }
}

pub fn sanitize_degrees_double(degrees: f64) -> f64 {
    let degrees = degrees % 360.0;
    if degrees < 0.0 {
        degrees + 360.0
    } else {
        degrees
    }
}

pub fn rotation_direction(from: f64, to: f64) -> f64 {
    let increasing_difference = sanitize_degrees_double(to - from);
    if increasing_difference <= 180.0 {
        1.0
    } else {
        -1.0
    }
}

pub fn difference_degrees(a: f64, b: f64) -> f64 {
    180.0 - ((a - b).abs() - 180.0).abs()
}

pub fn matrix_multiply(row: [f64; 3], matrix: [[f64; 3]; 3]) -> [f64; 3] {
    [
        row[0] * matrix[0][0] + row[1] * matrix[0][1] + row[2] * matrix[0][2],
        row[0] * matrix[1][0] + row[1] * matrix[1][1] + row[2] * matrix[1][2],
        row[0] * matrix[2][0] + row[1] * matrix[2][1] + row[2] * matrix[2][2],
    ]
}

// ---------------------------------------------------------------------
// color_utils
// ---------------------------------------------------------------------

const SRGB_TO_XYZ: [[f64; 3]; 3] = [
    [0.41233895, 0.35762064, 0.18051042],
    [0.2126, 0.7152, 0.0722],
    [0.01932141, 0.11916382, 0.95034478],
];
const XYZ_TO_SRGB: [[f64; 3]; 3] = [
    [
        3.2413774792388685,
        -1.5376652402851851,
        -0.49885366846268053,
    ],
    [-0.9691452513005321, 1.8758853451067872, 0.04156585616912061],
    [
        0.05562093689691305,
        -0.20395524564742123,
        1.0571799111220335,
    ],
];
const WHITE_POINT_D65: [f64; 3] = [95.047, 100.0, 108.883];

pub fn argb_from_rgb(red: i64, green: i64, blue: i64) -> u32 {
    ((255 << 24) | ((red & 255) << 16) | ((green & 255) << 8) | (blue & 255)) as u32
}

pub fn argb_from_linrgb(linrgb: [f64; 3]) -> u32 {
    argb_from_rgb(
        delinearized(linrgb[0]),
        delinearized(linrgb[1]),
        delinearized(linrgb[2]),
    )
}

pub fn alpha_from_argb(argb: u32) -> u32 {
    (argb >> 24) & 255
}

pub fn red_from_argb(argb: u32) -> u32 {
    (argb >> 16) & 255
}

pub fn green_from_argb(argb: u32) -> u32 {
    (argb >> 8) & 255
}

pub fn blue_from_argb(argb: u32) -> u32 {
    argb & 255
}

pub fn is_opaque(argb: u32) -> bool {
    alpha_from_argb(argb) >= 255
}

pub fn argb_from_xyz(x: f64, y: f64, z: f64) -> u32 {
    let linear_r = XYZ_TO_SRGB[0][0] * x + XYZ_TO_SRGB[0][1] * y + XYZ_TO_SRGB[0][2] * z;
    let linear_g = XYZ_TO_SRGB[1][0] * x + XYZ_TO_SRGB[1][1] * y + XYZ_TO_SRGB[1][2] * z;
    let linear_b = XYZ_TO_SRGB[2][0] * x + XYZ_TO_SRGB[2][1] * y + XYZ_TO_SRGB[2][2] * z;
    argb_from_rgb(
        delinearized(linear_r),
        delinearized(linear_g),
        delinearized(linear_b),
    )
}

pub fn xyz_from_argb(argb: u32) -> [f64; 3] {
    let r = linearized(red_from_argb(argb) as f64);
    let g = linearized(green_from_argb(argb) as f64);
    let b = linearized(blue_from_argb(argb) as f64);
    matrix_multiply([r, g, b], SRGB_TO_XYZ)
}

pub fn argb_from_lab(l: f64, a: f64, b: f64) -> u32 {
    let fy = (l + 16.0) / 116.0;
    let fx = a / 500.0 + fy;
    let fz = fy - b / 200.0;
    argb_from_xyz(
        lab_invf(fx) * WHITE_POINT_D65[0],
        lab_invf(fy) * WHITE_POINT_D65[1],
        lab_invf(fz) * WHITE_POINT_D65[2],
    )
}

pub fn lab_from_argb(argb: u32) -> [f64; 3] {
    let linear_r = linearized(red_from_argb(argb) as f64);
    let linear_g = linearized(green_from_argb(argb) as f64);
    let linear_b = linearized(blue_from_argb(argb) as f64);
    let x =
        SRGB_TO_XYZ[0][0] * linear_r + SRGB_TO_XYZ[0][1] * linear_g + SRGB_TO_XYZ[0][2] * linear_b;
    let y =
        SRGB_TO_XYZ[1][0] * linear_r + SRGB_TO_XYZ[1][1] * linear_g + SRGB_TO_XYZ[1][2] * linear_b;
    let z =
        SRGB_TO_XYZ[2][0] * linear_r + SRGB_TO_XYZ[2][1] * linear_g + SRGB_TO_XYZ[2][2] * linear_b;
    let fx = lab_f(x / WHITE_POINT_D65[0]);
    let fy = lab_f(y / WHITE_POINT_D65[1]);
    let fz = lab_f(z / WHITE_POINT_D65[2]);
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

pub fn argb_from_lstar(lstar: f64) -> u32 {
    let component = delinearized(y_from_lstar(lstar));
    argb_from_rgb(component, component, component)
}

pub fn lstar_from_argb(argb: u32) -> f64 {
    116.0 * lab_f(xyz_from_argb(argb)[1] / 100.0) - 16.0
}

pub fn y_from_lstar(lstar: f64) -> f64 {
    100.0 * lab_invf((lstar + 16.0) / 116.0)
}

pub fn lstar_from_y(y: f64) -> f64 {
    lab_f(y / 100.0) * 116.0 - 16.0
}

pub fn linearized(rgb_component: f64) -> f64 {
    let normalized = rgb_component / 255.0;
    if normalized <= 0.040449936 {
        normalized / 12.92 * 100.0
    } else {
        ((normalized + 0.055) / 1.055).powf(2.4) * 100.0
    }
}

pub fn delinearized(rgb_component: f64) -> i64 {
    let normalized = rgb_component / 100.0;
    let value = if normalized <= 0.0031308 {
        normalized * 12.92
    } else {
        1.055 * normalized.powf(1.0 / 2.4) - 0.055
    };
    clamp_int(0, 255, (value * 255.0).round() as i64)
}

pub fn white_point_d65() -> [f64; 3] {
    WHITE_POINT_D65
}

fn lab_f(t: f64) -> f64 {
    let e = 216.0 / 24389.0;
    let kappa = 24389.0 / 27.0;
    if t > e {
        t.powf(1.0 / 3.0)
    } else {
        (kappa * t + 16.0) / 116.0
    }
}

fn lab_invf(ft: f64) -> f64 {
    let e = 216.0 / 24389.0;
    let kappa = 24389.0 / 27.0;
    let ft3 = ft * ft * ft;
    if ft3 > e {
        ft3
    } else {
        (116.0 * ft - 16.0) / kappa
    }
}

// ---------------------------------------------------------------------
// string_utils
// ---------------------------------------------------------------------

pub fn hex_from_argb(argb: u32) -> String {
    format!(
        "#{:02x}{:02x}{:02x}",
        red_from_argb(argb),
        green_from_argb(argb),
        blue_from_argb(argb)
    )
}

/// `None` where the JavaScript throws on a length other than 3, 6, or 8,
/// or on non-hex digits (which `parseInt` would read as `NaN`).
pub fn argb_from_hex(hex: &str) -> Option<u32> {
    let hex = hex.replacen('#', "", 1);
    let parse = |value: &str| i64::from_str_radix(value, 16).ok();
    let (r, g, b) = match hex.len() {
        3 => (
            parse(&hex[0..1].repeat(2))?,
            parse(&hex[1..2].repeat(2))?,
            parse(&hex[2..3].repeat(2))?,
        ),
        6 => (parse(&hex[0..2])?, parse(&hex[2..4])?, parse(&hex[4..6])?),
        8 => (parse(&hex[2..4])?, parse(&hex[4..6])?, parse(&hex[6..8])?),
        _ => return None,
    };
    Some(argb_from_rgb(r, g, b))
}

// ---------------------------------------------------------------------
// viewing_conditions
// ---------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewingConditions {
    pub n: f64,
    pub aw: f64,
    pub nbb: f64,
    pub ncb: f64,
    pub c: f64,
    pub nc: f64,
    pub rgb_d: [f64; 3],
    pub fl: f64,
    pub fl_root: f64,
    pub z: f64,
}

impl ViewingConditions {
    pub fn make(
        white_point: [f64; 3],
        adapting_luminance: f64,
        background_lstar: f64,
        surround: f64,
        discounting_illuminant: bool,
    ) -> Self {
        let xyz = white_point;
        let r_w = xyz[0] * 0.401288 + xyz[1] * 0.650173 + xyz[2] * -0.051461;
        let g_w = xyz[0] * -0.250268 + xyz[1] * 1.204414 + xyz[2] * 0.045854;
        let b_w = xyz[0] * -0.002079 + xyz[1] * 0.048952 + xyz[2] * 0.953127;
        let f = 0.8 + surround / 10.0;
        let c = if f >= 0.9 {
            lerp(0.59, 0.69, (f - 0.9) * 10.0)
        } else {
            lerp(0.525, 0.59, (f - 0.8) * 10.0)
        };
        let mut d = if discounting_illuminant {
            1.0
        } else {
            f * (1.0 - (1.0 / 3.6) * ((-adapting_luminance - 42.0) / 92.0).exp())
        };
        d = d.clamp(0.0, 1.0);
        let nc = f;
        let rgb_d = [
            d * (100.0 / r_w) + 1.0 - d,
            d * (100.0 / g_w) + 1.0 - d,
            d * (100.0 / b_w) + 1.0 - d,
        ];
        let k = 1.0 / (5.0 * adapting_luminance + 1.0);
        let k4 = k * k * k * k;
        let k4_f = 1.0 - k4;
        let fl = k4 * adapting_luminance + 0.1 * k4_f * k4_f * (5.0 * adapting_luminance).cbrt();
        let n = y_from_lstar(background_lstar) / white_point[1];
        let z = 1.48 + n.sqrt();
        let nbb = 0.725 / n.powf(0.2);
        let ncb = nbb;
        let rgb_a_factors = [
            ((fl * rgb_d[0] * r_w) / 100.0).powf(0.42),
            ((fl * rgb_d[1] * g_w) / 100.0).powf(0.42),
            ((fl * rgb_d[2] * b_w) / 100.0).powf(0.42),
        ];
        let rgb_a = [
            (400.0 * rgb_a_factors[0]) / (rgb_a_factors[0] + 27.13),
            (400.0 * rgb_a_factors[1]) / (rgb_a_factors[1] + 27.13),
            (400.0 * rgb_a_factors[2]) / (rgb_a_factors[2] + 27.13),
        ];
        let aw = (2.0 * rgb_a[0] + rgb_a[1] + 0.05 * rgb_a[2]) * nbb;
        ViewingConditions {
            n,
            aw,
            nbb,
            ncb,
            c,
            nc,
            rgb_d,
            fl,
            fl_root: fl.powf(0.25),
            z,
        }
    }

    /// sRGB-like viewing conditions (`ViewingConditions.DEFAULT`).
    pub fn default_conditions() -> Self {
        Self::make(
            white_point_d65(),
            (200.0 / PI) * y_from_lstar(50.0) / 100.0,
            50.0,
            2.0,
            false,
        )
    }
}

// ---------------------------------------------------------------------
// cam16
// ---------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cam16 {
    pub hue: f64,
    pub chroma: f64,
    pub j: f64,
    pub q: f64,
    pub m: f64,
    pub s: f64,
    pub jstar: f64,
    pub astar: f64,
    pub bstar: f64,
}

impl Cam16 {
    pub fn distance(&self, other: &Cam16) -> f64 {
        let d_j = self.jstar - other.jstar;
        let d_a = self.astar - other.astar;
        let d_b = self.bstar - other.bstar;
        let d_e_prime = (d_j * d_j + d_a * d_a + d_b * d_b).sqrt();
        1.41 * d_e_prime.powf(0.63)
    }

    pub fn from_int(argb: u32) -> Self {
        Self::from_int_in_viewing_conditions(argb, &ViewingConditions::default_conditions())
    }

    pub fn from_int_in_viewing_conditions(argb: u32, vc: &ViewingConditions) -> Self {
        let red_l = linearized(red_from_argb(argb) as f64);
        let green_l = linearized(green_from_argb(argb) as f64);
        let blue_l = linearized(blue_from_argb(argb) as f64);
        let x = 0.41233895 * red_l + 0.35762064 * green_l + 0.18051042 * blue_l;
        let y = 0.2126 * red_l + 0.7152 * green_l + 0.0722 * blue_l;
        let z = 0.01932141 * red_l + 0.11916382 * green_l + 0.95034478 * blue_l;
        Self::from_xyz_in_viewing_conditions(x, y, z, vc)
    }

    pub fn from_jch(j: f64, c: f64, h: f64) -> Self {
        Self::from_jch_in_viewing_conditions(j, c, h, &ViewingConditions::default_conditions())
    }

    pub fn from_jch_in_viewing_conditions(j: f64, c: f64, h: f64, vc: &ViewingConditions) -> Self {
        let q = (4.0 / vc.c) * (j / 100.0).sqrt() * (vc.aw + 4.0) * vc.fl_root;
        let m = c * vc.fl_root;
        let alpha = c / (j / 100.0).sqrt();
        let s = 50.0 * ((alpha * vc.c) / (vc.aw + 4.0)).sqrt();
        let hue_radians = (h * PI) / 180.0;
        let jstar = ((1.0 + 100.0 * 0.007) * j) / (1.0 + 0.007 * j);
        let mstar = (1.0 / 0.0228) * (1.0 + 0.0228 * m).ln();
        Cam16 {
            hue: h,
            chroma: c,
            j,
            q,
            m,
            s,
            jstar,
            astar: mstar * hue_radians.cos(),
            bstar: mstar * hue_radians.sin(),
        }
    }

    pub fn from_ucs(jstar: f64, astar: f64, bstar: f64) -> Self {
        Self::from_ucs_in_viewing_conditions(
            jstar,
            astar,
            bstar,
            &ViewingConditions::default_conditions(),
        )
    }

    pub fn from_ucs_in_viewing_conditions(
        jstar: f64,
        astar: f64,
        bstar: f64,
        vc: &ViewingConditions,
    ) -> Self {
        let m = (astar * astar + bstar * bstar).sqrt();
        let big_m = ((m * 0.0228).exp() - 1.0) / 0.0228;
        let c = big_m / vc.fl_root;
        let mut h = bstar.atan2(astar) * (180.0 / PI);
        if h < 0.0 {
            h += 360.0;
        }
        let j = jstar / (1.0 - (jstar - 100.0) * 0.007);
        Self::from_jch_in_viewing_conditions(j, c, h, vc)
    }

    pub fn to_int(&self) -> u32 {
        self.viewed(&ViewingConditions::default_conditions())
    }

    pub fn viewed(&self, vc: &ViewingConditions) -> u32 {
        let [x, y, z] = self.xyz_in_viewing_conditions(vc);
        argb_from_xyz(x, y, z)
    }

    pub fn from_xyz_in_viewing_conditions(x: f64, y: f64, z: f64, vc: &ViewingConditions) -> Self {
        let r_c = 0.401288 * x + 0.650173 * y - 0.051461 * z;
        let g_c = -0.250268 * x + 1.204414 * y + 0.045854 * z;
        let b_c = -0.002079 * x + 0.048952 * y + 0.953127 * z;
        let r_d = vc.rgb_d[0] * r_c;
        let g_d = vc.rgb_d[1] * g_c;
        let b_d = vc.rgb_d[2] * b_c;
        let r_af = ((vc.fl * r_d.abs()) / 100.0).powf(0.42);
        let g_af = ((vc.fl * g_d.abs()) / 100.0).powf(0.42);
        let b_af = ((vc.fl * b_d.abs()) / 100.0).powf(0.42);
        let r_a = (signum(r_d) * 400.0 * r_af) / (r_af + 27.13);
        let g_a = (signum(g_d) * 400.0 * g_af) / (g_af + 27.13);
        let b_a = (signum(b_d) * 400.0 * b_af) / (b_af + 27.13);
        let a = (11.0 * r_a + -12.0 * g_a + b_a) / 11.0;
        let b = (r_a + g_a - 2.0 * b_a) / 9.0;
        let u = (20.0 * r_a + 20.0 * g_a + 21.0 * b_a) / 20.0;
        let p2 = (40.0 * r_a + 20.0 * g_a + b_a) / 20.0;
        let hue = sanitize_degrees_double(b.atan2(a) * 180.0 / PI);
        let hue_radians = (hue * PI) / 180.0;
        let ac = p2 * vc.nbb;
        let j = 100.0 * (ac / vc.aw).powf(vc.c * vc.z);
        let q = (4.0 / vc.c) * (j / 100.0).sqrt() * (vc.aw + 4.0) * vc.fl_root;
        let hue_prime = if hue < 20.14 { hue + 360.0 } else { hue };
        let e_hue = 0.25 * ((hue_prime * PI / 180.0 + 2.0).cos() + 3.8);
        let p1 = (50000.0 / 13.0) * e_hue * vc.nc * vc.ncb;
        let t = (p1 * (a * a + b * b).sqrt()) / (u + 0.305);
        let alpha = t.powf(0.9) * (1.64 - 0.29_f64.powf(vc.n)).powf(0.73);
        let c = alpha * (j / 100.0).sqrt();
        let m = c * vc.fl_root;
        let s = 50.0 * ((alpha * vc.c) / (vc.aw + 4.0)).sqrt();
        let jstar = ((1.0 + 100.0 * 0.007) * j) / (1.0 + 0.007 * j);
        let mstar = (1.0 / 0.0228) * (1.0 + 0.0228 * m).ln();
        Cam16 {
            hue,
            chroma: c,
            j,
            q,
            m,
            s,
            jstar,
            astar: mstar * hue_radians.cos(),
            bstar: mstar * hue_radians.sin(),
        }
    }

    pub fn xyz_in_viewing_conditions(&self, vc: &ViewingConditions) -> [f64; 3] {
        let alpha = if self.chroma == 0.0 || self.j == 0.0 {
            0.0
        } else {
            self.chroma / (self.j / 100.0).sqrt()
        };
        let t = (alpha / (1.64 - 0.29_f64.powf(vc.n)).powf(0.73)).powf(1.0 / 0.9);
        let h_rad = (self.hue * PI) / 180.0;
        let e_hue = 0.25 * ((h_rad + 2.0).cos() + 3.8);
        let ac = vc.aw * (self.j / 100.0).powf(1.0 / vc.c / vc.z);
        let p1 = e_hue * (50000.0 / 13.0) * vc.nc * vc.ncb;
        let p2 = ac / vc.nbb;
        let h_sin = h_rad.sin();
        let h_cos = h_rad.cos();
        let gamma = (23.0 * (p2 + 0.305) * t) / (23.0 * p1 + 11.0 * t * h_cos + 108.0 * t * h_sin);
        let a = gamma * h_cos;
        let b = gamma * h_sin;
        let r_a = (460.0 * p2 + 451.0 * a + 288.0 * b) / 1403.0;
        let g_a = (460.0 * p2 - 891.0 * a - 261.0 * b) / 1403.0;
        let b_a = (460.0 * p2 - 220.0 * a - 6300.0 * b) / 1403.0;
        let inverse = |adapted: f64| {
            let base = (27.13 * adapted.abs() / (400.0 - adapted.abs())).max(0.0);
            signum(adapted) * (100.0 / vc.fl) * base.powf(1.0 / 0.42)
        };
        let r_f = inverse(r_a) / vc.rgb_d[0];
        let g_f = inverse(g_a) / vc.rgb_d[1];
        let b_f = inverse(b_a) / vc.rgb_d[2];
        [
            1.86206786 * r_f - 1.01125463 * g_f + 0.14918677 * b_f,
            0.38752654 * r_f + 0.62144744 * g_f - 0.00897398 * b_f,
            -0.01584150 * r_f - 0.03412294 * g_f + 1.04996444 * b_f,
        ]
    }
}

// ---------------------------------------------------------------------
// hct_solver
// ---------------------------------------------------------------------

const SCALED_DISCOUNT_FROM_LINRGB: [[f64; 3]; 3] = [
    [
        0.001200833568784504,
        0.002389694492170889,
        0.0002795742885861124,
    ],
    [
        0.0005891086651375999,
        0.0029785502573438758,
        0.0003270666104008398,
    ],
    [
        0.00010146692491640572,
        0.0005364214359186694,
        0.0032979401770712076,
    ],
];
const LINRGB_FROM_SCALED_DISCOUNT: [[f64; 3]; 3] = [
    [1373.2198709594231, -1100.4251190754821, -7.278681089101213],
    [-271.815969077903, 559.6580465940733, -32.46047482791194],
    [1.9622899599665666, -57.173814538844006, 308.7233197812385],
];
const Y_FROM_LINRGB: [f64; 3] = [0.2126, 0.7152, 0.0722];
const CRITICAL_PLANES: [f64; 255] = [
    0.015176349177441876,
    0.045529047532325624,
    0.07588174588720938,
    0.10623444424209313,
    0.13658714259697685,
    0.16693984095186062,
    0.19729253930674434,
    0.2276452376616281,
    0.2579979360165119,
    0.28835063437139563,
    0.3188300904430532,
    0.350925934958123,
    0.3848314933096426,
    0.42057480301049466,
    0.458183274052838,
    0.4976837250274023,
    0.5391024159806381,
    0.5824650784040898,
    0.6277969426914107,
    0.6751227633498623,
    0.7244668422128921,
    0.775853049866786,
    0.829304845476233,
    0.8848452951698498,
    0.942497089126609,
    1.0022825574869039,
    1.0642236851973577,
    1.1283421258858297,
    1.1946592148522128,
    1.2631959812511864,
    1.3339731595349034,
    1.407011200216447,
    1.4823302800086415,
    1.5599503113873272,
    1.6398909516233677,
    1.7221716113234105,
    1.8068114625156377,
    1.8938294463134073,
    1.9832442801866852,
    2.075074464868551,
    2.1693382909216234,
    2.2660538449872063,
    2.36523901573795,
    2.4669114995532007,
    2.5710888059345764,
    2.6777882626779785,
    2.7870270208169257,
    2.898822059350997,
    3.0131901897720907,
    3.1301480604002863,
    3.2497121605402226,
    3.3718988244681087,
    3.4967242352587946,
    3.624204428461639,
    3.754355295633311,
    3.887192587735158,
    4.022731918402185,
    4.160988767090289,
    4.301978482107941,
    4.445716283538092,
    4.592217266055746,
    4.741496401646282,
    4.893568542229298,
    5.048448422192488,
    5.20615066083972,
    5.3666897647573375,
    5.5300801301023865,
    5.696336044816294,
    5.865471690767354,
    6.037501145825082,
    6.212438385869475,
    6.390297286737924,
    6.571091626112461,
    6.7548350853498045,
    6.941541251256611,
    7.131223617812143,
    7.323895587840543,
    7.5195704746346665,
    7.7182615035334345,
    7.919981813454504,
    8.124744458384042,
    8.332562408825165,
    8.543448553206703,
    8.757415699253682,
    8.974476575321063,
    9.194643831691977,
    9.417930041841839,
    9.644347703669503,
    9.873909240696694,
    10.106627003236781,
    10.342513269534024,
    10.58158024687427,
    10.8238400726681,
    11.069304815507364,
    11.317986476196008,
    11.569896988756009,
    11.825048221409341,
    12.083451977536606,
    12.345119996613247,
    12.610063955123938,
    12.878295467455942,
    13.149826086772048,
    13.42466730586372,
    13.702830557985108,
    13.984327217668513,
    14.269168601521828,
    14.55736596900856,
    14.848930523210871,
    15.143873411576273,
    15.44220572664832,
    15.743938506781891,
    16.04908273684337,
    16.35764934889634,
    16.66964922287304,
    16.985093187232053,
    17.30399201960269,
    17.62635644741625,
    17.95219714852476,
    18.281524751807332,
    18.614349837764564,
    18.95068293910138,
    19.290534541298456,
    19.633915083172692,
    19.98083495742689,
    20.331304511189067,
    20.685334046541502,
    21.042933821039977,
    21.404114048223256,
    21.76888489811322,
    22.137256497705877,
    22.50923893145328,
    22.884842241736916,
    23.264076429332462,
    23.6469514538663,
    24.033477234264016,
    24.42366364919083,
    24.817520537484558,
    25.21505769858089,
    25.61628489293138,
    26.021211842414342,
    26.429848230738664,
    26.842203703840827,
    27.258287870275353,
    27.678110301598522,
    28.10168053274597,
    28.529008062403893,
    28.96010235337422,
    29.39497283293396,
    29.83362889318845,
    30.276079891419332,
    30.722335150426627,
    31.172403958865512,
    31.62629557157785,
    32.08401920991837,
    32.54558406207592,
    33.010999283389665,
    33.4802739966603,
    33.953417292456834,
    34.430438229418264,
    34.911345834551085,
    35.39614910352207,
    35.88485700094671,
    36.37747846067349,
    36.87402238606382,
    37.37449765026789,
    37.87891309649659,
    38.38727753828926,
    38.89959975977785,
    39.41588851594697,
    39.93615253289054,
    40.460400508064545,
    40.98864111053629,
    41.520882981230194,
    42.05713473317016,
    42.597404951718396,
    43.141702194811224,
    43.6900349931913,
    44.24241185063697,
    44.798841244188324,
    45.35933162437017,
    45.92389141541209,
    46.49252901546552,
    47.065252796817916,
    47.64207110610409,
    48.22299226451468,
    48.808024568002054,
    49.3971762874833,
    49.9904556690408,
    50.587870934119984,
    51.189430279724725,
    51.79514187861014,
    52.40501387947288,
    53.0190544071392,
    53.637271562750364,
    54.259673423945976,
    54.88626804504493,
    55.517063457223934,
    56.15206766869424,
    56.79128866487574,
    57.43473440856916,
    58.08241284012621,
    58.734331877617365,
    59.39049941699807,
    60.05092333227251,
    60.715611475655585,
    61.38457167773311,
    62.057811747619894,
    62.7353394731159,
    63.417162620860914,
    64.10328893648692,
    64.79372614476921,
    65.48848194977529,
    66.18756403501224,
    66.89098006357258,
    67.59873767827808,
    68.31084450182222,
    69.02730813691093,
    69.74813616640164,
    70.47333615344107,
    71.20291564160104,
    71.93688215501312,
    72.67524319850172,
    73.41800625771542,
    74.16517879925733,
    74.9167682708136,
    75.67278210128072,
    76.43322770089146,
    77.1981124613393,
    77.96744375590167,
    78.74122893956174,
    79.51947534912904,
    80.30219030335869,
    81.08938110306934,
    81.88105503125999,
    82.67721935322541,
    83.4778813166706,
    84.28304815182372,
    85.09272707154808,
    85.90692527145302,
    86.72564993000343,
    87.54890820862819,
    88.3767072518277,
    89.2090541872801,
    90.04595612594655,
    90.88742016217518,
    91.73345337380438,
    92.58406282226491,
    93.43925555268066,
    94.29903859396902,
    95.16341895893969,
    96.03240364439274,
    96.9059996312159,
    97.78421388448044,
    98.6670533535366,
    99.55452497210776,
];

fn sanitize_radians(angle: f64) -> f64 {
    (angle + PI * 8.0) % (PI * 2.0)
}

fn true_delinearized(rgb_component: f64) -> f64 {
    let normalized = rgb_component / 100.0;
    let value = if normalized <= 0.0031308 {
        normalized * 12.92
    } else {
        1.055 * normalized.powf(1.0 / 2.4) - 0.055
    };
    value * 255.0
}

fn chromatic_adaptation(component: f64) -> f64 {
    let af = component.abs().powf(0.42);
    signum(component) * 400.0 * af / (af + 27.13)
}

fn hue_of(linrgb: [f64; 3]) -> f64 {
    let scaled = matrix_multiply(linrgb, SCALED_DISCOUNT_FROM_LINRGB);
    let r_a = chromatic_adaptation(scaled[0]);
    let g_a = chromatic_adaptation(scaled[1]);
    let b_a = chromatic_adaptation(scaled[2]);
    let a = (11.0 * r_a + -12.0 * g_a + b_a) / 11.0;
    let b = (r_a + g_a - 2.0 * b_a) / 9.0;
    b.atan2(a)
}

fn are_in_cyclic_order(a: f64, b: f64, c: f64) -> bool {
    sanitize_radians(b - a) < sanitize_radians(c - a)
}

fn intercept(source: f64, mid: f64, target: f64) -> f64 {
    (mid - source) / (target - source)
}

fn lerp_point(source: [f64; 3], t: f64, target: [f64; 3]) -> [f64; 3] {
    [
        source[0] + (target[0] - source[0]) * t,
        source[1] + (target[1] - source[1]) * t,
        source[2] + (target[2] - source[2]) * t,
    ]
}

fn set_coordinate(source: [f64; 3], coordinate: f64, target: [f64; 3], axis: usize) -> [f64; 3] {
    lerp_point(
        source,
        intercept(source[axis], coordinate, target[axis]),
        target,
    )
}

fn is_bounded(x: f64) -> bool {
    (0.0..=100.0).contains(&x)
}

fn nth_vertex(y: f64, n: usize) -> [f64; 3] {
    let coord_a = if n % 4 <= 1 { 0.0 } else { 100.0 };
    let coord_b = if n % 2 == 0 { 0.0 } else { 100.0 };
    if n < 4 {
        let (g, b) = (coord_a, coord_b);
        let r = (y - g * Y_FROM_LINRGB[1] - b * Y_FROM_LINRGB[2]) / Y_FROM_LINRGB[0];
        if is_bounded(r) {
            [r, g, b]
        } else {
            [-1.0, -1.0, -1.0]
        }
    } else if n < 8 {
        let (b, r) = (coord_a, coord_b);
        let g = (y - r * Y_FROM_LINRGB[0] - b * Y_FROM_LINRGB[2]) / Y_FROM_LINRGB[1];
        if is_bounded(g) {
            [r, g, b]
        } else {
            [-1.0, -1.0, -1.0]
        }
    } else {
        let (r, g) = (coord_a, coord_b);
        let b = (y - r * Y_FROM_LINRGB[0] - g * Y_FROM_LINRGB[1]) / Y_FROM_LINRGB[2];
        if is_bounded(b) {
            [r, g, b]
        } else {
            [-1.0, -1.0, -1.0]
        }
    }
}

fn bisect_to_segment(y: f64, target_hue: f64) -> [[f64; 3]; 2] {
    let mut left = [-1.0, -1.0, -1.0];
    let mut right = left;
    let mut left_hue = 0.0;
    let mut right_hue = 0.0;
    let mut initialized = false;
    let mut uncut = true;
    for n in 0..12 {
        let mid = nth_vertex(y, n);
        if mid[0] < 0.0 {
            continue;
        }
        let mid_hue = hue_of(mid);
        if !initialized {
            left = mid;
            right = mid;
            left_hue = mid_hue;
            right_hue = mid_hue;
            initialized = true;
            continue;
        }
        if uncut || are_in_cyclic_order(left_hue, mid_hue, right_hue) {
            uncut = false;
            if are_in_cyclic_order(left_hue, target_hue, mid_hue) {
                right = mid;
                right_hue = mid_hue;
            } else {
                left = mid;
                left_hue = mid_hue;
            }
        }
    }
    [left, right]
}

fn midpoint(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        (a[0] + b[0]) / 2.0,
        (a[1] + b[1]) / 2.0,
        (a[2] + b[2]) / 2.0,
    ]
}

fn critical_plane_below(x: f64) -> i64 {
    (x - 0.5).floor() as i64
}

fn critical_plane_above(x: f64) -> i64 {
    (x - 0.5).ceil() as i64
}

fn bisect_to_limit(y: f64, target_hue: f64) -> [f64; 3] {
    let segment = bisect_to_segment(y, target_hue);
    let mut left = segment[0];
    let mut left_hue = hue_of(left);
    let mut right = segment[1];
    for axis in 0..3 {
        if left[axis] != right[axis] {
            let (mut l_plane, mut r_plane) = if left[axis] < right[axis] {
                (
                    critical_plane_below(true_delinearized(left[axis])),
                    critical_plane_above(true_delinearized(right[axis])),
                )
            } else {
                (
                    critical_plane_above(true_delinearized(left[axis])),
                    critical_plane_below(true_delinearized(right[axis])),
                )
            };
            for _ in 0..8 {
                if (r_plane - l_plane).abs() <= 1 {
                    break;
                }
                let m_plane = ((l_plane + r_plane) as f64 / 2.0).floor() as i64;
                let mid = set_coordinate(left, CRITICAL_PLANES[m_plane as usize], right, axis);
                let mid_hue = hue_of(mid);
                if are_in_cyclic_order(left_hue, target_hue, mid_hue) {
                    right = mid;
                    r_plane = m_plane;
                } else {
                    left = mid;
                    left_hue = mid_hue;
                    l_plane = m_plane;
                }
            }
        }
    }
    midpoint(left, right)
}

fn inverse_chromatic_adaptation(adapted: f64) -> f64 {
    let adapted_abs = adapted.abs();
    let base = (27.13 * adapted_abs / (400.0 - adapted_abs)).max(0.0);
    signum(adapted) * base.powf(1.0 / 0.42)
}

fn find_result_by_j(hue_radians: f64, chroma: f64, y: f64) -> u32 {
    let mut j = y.sqrt() * 11.0;
    let vc = ViewingConditions::default_conditions();
    let t_inner_coeff = 1.0 / (1.64 - 0.29_f64.powf(vc.n)).powf(0.73);
    let e_hue = 0.25 * ((hue_radians + 2.0).cos() + 3.8);
    let p1 = e_hue * (50000.0 / 13.0) * vc.nc * vc.ncb;
    let h_sin = hue_radians.sin();
    let h_cos = hue_radians.cos();
    for iteration_round in 0..5 {
        let j_normalized = j / 100.0;
        let alpha = if chroma == 0.0 || j == 0.0 {
            0.0
        } else {
            chroma / j_normalized.sqrt()
        };
        let t = (alpha * t_inner_coeff).powf(1.0 / 0.9);
        let ac = vc.aw * j_normalized.powf(1.0 / vc.c / vc.z);
        let p2 = ac / vc.nbb;
        let gamma = 23.0 * (p2 + 0.305) * t / (23.0 * p1 + 11.0 * t * h_cos + 108.0 * t * h_sin);
        let a = gamma * h_cos;
        let b = gamma * h_sin;
        let r_a = (460.0 * p2 + 451.0 * a + 288.0 * b) / 1403.0;
        let g_a = (460.0 * p2 - 891.0 * a - 261.0 * b) / 1403.0;
        let b_a = (460.0 * p2 - 220.0 * a - 6300.0 * b) / 1403.0;
        let linrgb = matrix_multiply(
            [
                inverse_chromatic_adaptation(r_a),
                inverse_chromatic_adaptation(g_a),
                inverse_chromatic_adaptation(b_a),
            ],
            LINRGB_FROM_SCALED_DISCOUNT,
        );
        if linrgb[0] < 0.0 || linrgb[1] < 0.0 || linrgb[2] < 0.0 {
            return 0;
        }
        let fnj = Y_FROM_LINRGB[0] * linrgb[0]
            + Y_FROM_LINRGB[1] * linrgb[1]
            + Y_FROM_LINRGB[2] * linrgb[2];
        if fnj <= 0.0 {
            return 0;
        }
        if iteration_round == 4 || (fnj - y).abs() < 0.002 {
            if linrgb[0] > 100.01 || linrgb[1] > 100.01 || linrgb[2] > 100.01 {
                return 0;
            }
            return argb_from_linrgb(linrgb);
        }
        j -= (fnj - y) * j / (2.0 * fnj);
    }
    0
}

/// `HctSolver.solveToInt`.
pub fn solve_hct_to_int(hue_degrees: f64, chroma: f64, lstar: f64) -> u32 {
    if chroma < 0.0001 || !(0.0001..=99.9999).contains(&lstar) && !lstar.is_nan() {
        return argb_from_lstar(lstar);
    }
    let hue_radians = sanitize_degrees_double(hue_degrees) / 180.0 * PI;
    let y = y_from_lstar(lstar);
    let exact = find_result_by_j(hue_radians, chroma, y);
    if exact != 0 {
        return exact;
    }
    argb_from_linrgb(bisect_to_limit(y, hue_radians))
}

/// `HctSolver.solveToCam`.
pub fn solve_hct_to_cam(hue_degrees: f64, chroma: f64, lstar: f64) -> Cam16 {
    Cam16::from_int(solve_hct_to_int(hue_degrees, chroma, lstar))
}

// ---------------------------------------------------------------------
// hct
// ---------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hct {
    argb: u32,
    pub hue: f64,
    pub chroma: f64,
    pub tone: f64,
}

impl Hct {
    pub fn from_hue_chroma_tone(hue: f64, chroma: f64, tone: f64) -> Self {
        Self::from_int(solve_hct_to_int(hue, chroma, tone))
    }

    pub fn from_int(argb: u32) -> Self {
        let cam = Cam16::from_int(argb);
        Hct {
            argb,
            hue: cam.hue,
            chroma: cam.chroma,
            tone: lstar_from_argb(argb),
        }
    }

    pub fn to_int(&self) -> u32 {
        self.argb
    }

    pub fn set_hue(&mut self, hue: f64) {
        *self = Self::from_int(solve_hct_to_int(hue, self.chroma, self.tone));
    }

    pub fn set_chroma(&mut self, chroma: f64) {
        *self = Self::from_int(solve_hct_to_int(self.hue, chroma, self.tone));
    }

    pub fn set_tone(&mut self, tone: f64) {
        *self = Self::from_int(solve_hct_to_int(self.hue, self.chroma, tone));
    }

    pub fn is_blue(hue: f64) -> bool {
        (250.0..270.0).contains(&hue)
    }

    pub fn is_yellow(hue: f64) -> bool {
        (105.0..125.0).contains(&hue)
    }

    pub fn is_cyan(hue: f64) -> bool {
        (170.0..207.0).contains(&hue)
    }

    pub fn in_viewing_conditions(&self, vc: &ViewingConditions) -> Self {
        let viewed = Cam16::from_int(self.to_int()).xyz_in_viewing_conditions(vc);
        let recast = Cam16::from_xyz_in_viewing_conditions(
            viewed[0],
            viewed[1],
            viewed[2],
            &ViewingConditions::default_conditions(),
        );
        Self::from_hue_chroma_tone(recast.hue, recast.chroma, lstar_from_y(viewed[1]))
    }
}

impl std::fmt::Display for Hct {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "HCT({:.0}, {:.0}, {:.0})",
            self.hue, self.chroma, self.tone
        )
    }
}

// ---------------------------------------------------------------------
// tonal_palette
// ---------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct TonalPalette {
    pub hue: f64,
    pub chroma: f64,
    pub key_color: Hct,
    cache: HashMap<u64, u32>,
}

impl TonalPalette {
    pub fn from_int(argb: u32) -> Self {
        Self::from_hct(Hct::from_int(argb))
    }

    pub fn from_hct(hct: Hct) -> Self {
        TonalPalette {
            hue: hct.hue,
            chroma: hct.chroma,
            key_color: hct,
            cache: HashMap::new(),
        }
    }

    pub fn from_hue_and_chroma(hue: f64, chroma: f64) -> Self {
        let key_color = KeyColor::new(hue, chroma).create();
        TonalPalette {
            hue,
            chroma,
            key_color,
            cache: HashMap::new(),
        }
    }

    pub fn tone(&mut self, tone: f64) -> u32 {
        if let Some(argb) = self.cache.get(&tone.to_bits()) {
            return *argb;
        }
        let argb = if tone == 99.0 && Hct::is_yellow(self.hue) {
            average_argb(self.tone(98.0), self.tone(100.0))
        } else {
            Hct::from_hue_chroma_tone(self.hue, self.chroma, tone).to_int()
        };
        self.cache.insert(tone.to_bits(), argb);
        argb
    }

    pub fn get_hct(&mut self, tone: f64) -> Hct {
        Hct::from_int(self.tone(tone))
    }
}

fn average_argb(argb1: u32, argb2: u32) -> u32 {
    let average = |a: u32, b: u32| ((a as f64 + b as f64) / 2.0).round() as i64;
    argb_from_rgb(
        average(red_from_argb(argb1), red_from_argb(argb2)),
        average(green_from_argb(argb1), green_from_argb(argb2)),
        average(blue_from_argb(argb1), blue_from_argb(argb2)),
    )
}

struct KeyColor {
    hue: f64,
    requested_chroma: f64,
    chroma_cache: HashMap<i64, f64>,
}

impl KeyColor {
    fn new(hue: f64, requested_chroma: f64) -> Self {
        KeyColor {
            hue,
            requested_chroma,
            chroma_cache: HashMap::new(),
        }
    }

    fn create(&mut self) -> Hct {
        let pivot_tone = 50_i64;
        let epsilon = 0.01;
        let mut lower_tone = 0_i64;
        let mut upper_tone = 100_i64;
        while lower_tone < upper_tone {
            let mid_tone = (lower_tone + upper_tone) / 2;
            let is_ascending = self.max_chroma(mid_tone) < self.max_chroma(mid_tone + 1);
            let sufficient = self.max_chroma(mid_tone) >= self.requested_chroma - epsilon;
            if sufficient {
                if (lower_tone - pivot_tone).abs() < (upper_tone - pivot_tone).abs() {
                    upper_tone = mid_tone;
                } else {
                    if lower_tone == mid_tone {
                        return Hct::from_hue_chroma_tone(
                            self.hue,
                            self.requested_chroma,
                            lower_tone as f64,
                        );
                    }
                    lower_tone = mid_tone;
                }
            } else if is_ascending {
                lower_tone = mid_tone + 1;
            } else {
                upper_tone = mid_tone;
            }
        }
        Hct::from_hue_chroma_tone(self.hue, self.requested_chroma, lower_tone as f64)
    }

    fn max_chroma(&mut self, tone: i64) -> f64 {
        if let Some(chroma) = self.chroma_cache.get(&tone) {
            return *chroma;
        }
        let chroma = Hct::from_hue_chroma_tone(self.hue, 200.0, tone as f64).chroma;
        self.chroma_cache.insert(tone, chroma);
        chroma
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(actual: f64, expected: f64) {
        assert!((actual - expected).abs() < 1e-6, "{actual} != {expected}");
    }

    #[test]
    fn hex_round_trip_and_lengths() {
        assert_eq!(argb_from_hex("#6750a4"), Some(0xff6750a4));
        assert_eq!(argb_from_hex("#abc"), Some(0xffaabbcc));
        assert_eq!(argb_from_hex("80123456"), Some(0xff123456));
        assert_eq!(argb_from_hex("#12345"), None);
        assert_eq!(argb_from_hex("#zzzzzz"), None);
        assert_eq!(hex_from_argb(0xff6750a4), "#6750a4");
        assert_eq!(hex_from_argb(0xff000102), "#000102");
        assert!(is_opaque(0xff000000));
        assert!(!is_opaque(0x7f000000));
    }

    #[test]
    fn color_utils_reference_values() {
        close(linearized(128.0), 21.586050011389926);
        assert_eq!(delinearized(50.0), 188);
        close(y_from_lstar(50.0), 18.418651851244416);
        close(lstar_from_y(18.418), 49.99922139271251);
        assert_eq!(argb_from_lstar(50.0), 0xff777777);
        assert_eq!(argb_from_lab(50.0, 20.0, -30.0), 0xff7f6daa);
        let lab = lab_from_argb(0xff6750a4);
        close(lab[0], 40.08324408746242);
        close(lab[1], 29.436972453249417);
        close(lab[2], -42.236382414152786);
        let xyz = xyz_from_argb(0xff6750a4);
        close(xyz[0], 15.1627437838791);
        close(xyz[1], 11.301222190383804);
        close(xyz[2], 36.498371917823455);
        close(lstar_from_argb(0xff808080), 53.585013452169036);
    }

    #[test]
    fn math_utils_branches() {
        assert_eq!(signum(-2.0), -1.0);
        assert_eq!(signum(0.0), 0.0);
        assert_eq!(signum(2.0), 1.0);
        close(lerp(10.0, 20.0, 0.25), 12.5);
        assert_eq!(clamp_int(0, 255, 300), 255);
        assert_eq!(clamp_double(0.0, 1.0, -1.0), 0.0);
        assert_eq!(sanitize_degrees_int(-10), 350);
        close(sanitize_degrees_double(370.0), 10.0);
        assert_eq!(rotation_direction(350.0, 10.0), 1.0);
        assert_eq!(rotation_direction(10.0, 350.0), -1.0);
        close(difference_degrees(350.0, 10.0), 20.0);
    }

    #[test]
    fn viewing_conditions_default_reference() {
        let vc = ViewingConditions::default_conditions();
        close(vc.n, 0.18418651851244416);
        close(vc.aw, 29.980997194447333);
        close(vc.nbb, 1.0169191804458755);
        close(vc.c, 0.69);
        close(vc.nc, 1.0);
        close(vc.rgb_d[0], 1.02117770275752);
        close(vc.rgb_d[1], 0.9863077294280124);
        close(vc.rgb_d[2], 0.9339605082802299);
        close(vc.fl, 0.3884814537800353);
        close(vc.fl_root, 0.7894826179304937);
        close(vc.z, 1.909169568483652);
    }

    #[test]
    fn cam16_from_int_reference_values() {
        let cam = Cam16::from_int(0xff6750a4);
        close(cam.hue, 298.980997210704);
        close(cam.chroma, 47.8565263749703);
        close(cam.j, 31.399821301403925);
        close(cam.q, 87.147148387271);
        close(cam.m, 37.781895727571275);
        close(cam.s, 65.84385989877794);
        close(cam.jstar, 43.761068169107055);
        close(cam.astar, 13.204081597723237);
        close(cam.bstar, -23.83943696462412);
        let white = Cam16::from_int(0xffffffff);
        close(white.hue, 209.49195947383808);
        close(white.chroma, 2.8690352036773996);
        close(white.j, 100.00000009898527);
        let black = Cam16::from_int(0xff000000);
        assert_eq!(black.j, 0.0);
        assert_eq!(black.chroma, 0.0);
    }

    #[test]
    fn cam16_constructors_and_distance() {
        let cam = Cam16::from_jch(50.0, 40.0, 120.0);
        close(cam.q, 109.97009360092096);
        close(cam.m, 31.57930471721975);
        close(cam.s, 53.58756022399439);
        close(cam.jstar, 62.96296296296297);
        close(cam.astar, -11.89318043340645);
        close(cam.bstar, 20.599592774244023);
        let ucs = Cam16::from_ucs(50.0, 10.0, -20.0);
        close(ucs.hue, 296.565051177078);
        close(ucs.chroma, 36.94387611396404);
        close(ucs.j, 37.03703703703704);
        close(ucs.astar, 10.0);
        close(ucs.bstar, -20.0);
        close(
            Cam16::from_int(0xffff0000).distance(&Cam16::from_int(0xff0000ff)),
            21.415483005495712,
        );
        assert_eq!(Cam16::from_int(0xff123456).to_int(), 0xff123456);
    }

    #[test]
    fn hct_from_int_reference_values() {
        for (argb, hue, chroma, tone) in [
            (
                0xff6750a4,
                298.980997210704,
                47.8565263749703,
                40.08324408746242,
            ),
            (
                0xffff0000,
                27.408225137158738,
                113.35788739379781,
                53.23288178584245,
            ),
            (
                0xff00ff00,
                142.13989350764564,
                108.41006052028888,
                87.73703347354422,
            ),
            (
                0xff0000ff,
                282.78817956187277,
                87.23069368032536,
                32.302586667249486,
            ),
            (
                0xff808080,
                209.49382556955806,
                1.8960216149953353,
                53.585013452169036,
            ),
            (
                0xfffedcba,
                68.22626688044684,
                17.039884463710898,
                89.76751688020168,
            ),
        ] {
            let hct = Hct::from_int(argb);
            close(hct.hue, hue);
            close(hct.chroma, chroma);
            close(hct.tone, tone);
            assert_eq!(hct.to_int(), argb);
        }
    }

    #[test]
    fn hct_solver_reference_hex() {
        for (hue, chroma, tone, hex) in [
            (298.98, 47.86, 40.08, "#6750a4"),
            (0.0, 100.0, 50.0, "#e7007d"),
            (120.0, 60.0, 70.0, "#9fb526"),
            (270.0, 80.0, 30.0, "#0040a0"),
            (105.0, 80.0, 99.0, "#fffbff"),
            (250.0, 50.0, 20.0, "#003355"),
            (10.0, 0.0, 50.0, "#777777"),
            (10.0, 50.0, 0.0, "#000000"),
            (10.0, 50.0, 100.0, "#ffffff"),
            (360.0, 40.0, 40.0, "#904760"),
            (-10.0, 40.0, 40.0, "#8c486c"),
        ] {
            assert_eq!(
                hex_from_argb(Hct::from_hue_chroma_tone(hue, chroma, tone).to_int()),
                hex,
                "{hue} {chroma} {tone}"
            );
        }
    }

    #[test]
    fn hct_setters_and_hue_families() {
        let mut hct = Hct::from_int(0xff6750a4);
        assert_eq!(hct.to_string(), "HCT(299, 48, 40)");
        hct.set_tone(50.0);
        close(hct.tone, 50.04211421037381);
        assert_eq!(hex_from_argb(hct.to_int()), "#8069bf");
        hct.set_chroma(10.0);
        close(hct.chroma, 10.035493351169864);
        hct.set_hue(120.0);
        close(hct.hue, 120.5133505520219);
        assert!(Hct::is_blue(260.0) && !Hct::is_blue(270.0));
        assert!(Hct::is_yellow(105.0) && !Hct::is_yellow(125.0));
        assert!(Hct::is_cyan(200.0) && !Hct::is_cyan(207.0));
    }

    #[test]
    fn hct_in_other_viewing_conditions() {
        let vc = ViewingConditions::make(white_point_d65(), 11.72, 50.0, 1.0, false);
        let hct = Hct::from_int(0xff6750a4).in_viewing_conditions(&vc);
        close(hct.hue, 299.7547340855792);
        close(hct.chroma, 47.44815069329152);
        close(hct.tone, 33.59844426657423);
        assert_eq!(hex_from_argb(hct.to_int()), "#584092");
    }

    #[test]
    fn tonal_palette_reference_tones() {
        let mut palette = TonalPalette::from_hue_and_chroma(298.98, 36.0);
        assert_eq!(hex_from_argb(palette.key_color.to_int()), "#7e6ea9");
        close(palette.key_color.tone, 50.03987199166242);
        let tones: Vec<String> = [0.0, 10.0, 40.0, 50.0, 90.0, 98.0, 99.0, 100.0]
            .iter()
            .map(|tone| hex_from_argb(palette.tone(*tone)))
            .collect();
        assert_eq!(
            tones,
            [
                "#000000", "#201047", "#65558f", "#7e6ea9", "#e9ddff", "#fdf7ff", "#fffbff",
                "#ffffff"
            ]
        );
        // Cached tone returns the same color.
        assert_eq!(hex_from_argb(palette.tone(40.0)), "#65558f");
    }

    #[test]
    fn tonal_palette_yellow_99_and_key_colors() {
        let mut yellow = TonalPalette::from_hue_and_chroma(105.0, 80.0);
        assert_eq!(hex_from_argb(yellow.key_color.to_int()), "#feeb00");
        close(yellow.key_color.chroma, 69.64578435810002);
        assert_eq!(hex_from_argb(yellow.tone(98.0)), "#fff9e6");
        assert_eq!(hex_from_argb(yellow.tone(99.0)), "#fffcf3");
        assert_eq!(hex_from_argb(yellow.tone(100.0)), "#ffffff");
        let mut gray = TonalPalette::from_hue_and_chroma(0.0, 0.0);
        assert_eq!(hex_from_argb(gray.key_color.to_int()), "#777777");
        assert_eq!(hex_from_argb(gray.tone(50.0)), "#777777");
        let from_int = TonalPalette::from_int(0xff6750a4);
        close(from_int.hue, 298.980997210704);
        close(from_int.chroma, 47.8565263749703);
    }
}
