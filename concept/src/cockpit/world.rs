//! A parked cab. World coordinates are metres, right/up/forward.
use gtk::cairo::{Context, LinearGradient};
use std::f64::consts::TAU;

type Point = [f64; 3];

#[derive(Default, Clone, Copy, PartialEq)]
pub struct View {
    pub yaw: f64,
    pub pitch: f64,
    pub roll: f64,
    pub offset: Point,
}

struct Camera<'a> {
    c: &'a Context,
    eye: Point,
    yaw: (f64, f64),
    pitch: (f64, f64),
    focal: f64,
}

fn ink(c: &Context, hex: u32) {
    let component = |shift: u32| ((hex >> shift) & 255) as f64 / 255.;
    c.set_source_rgb(component(16), component(8), component(0));
}

impl Camera<'_> {
    fn local(&self, [x, y, z]: Point) -> Point {
        let [dx, dy, dz] = self.eye;
        let (s, c) = self.yaw;
        let (sp, cp) = self.pitch;
        let f = (x - dx) * s + (z - dz) * c;
        [
            (x - dx) * c - (z - dz) * s,
            (y - dy) * cp - f * sp,
            f * cp + (y - dy) * sp,
        ]
    }

    // Clip at the near plane before projection so side windows and the wheel
    // stay well behaved when the viewer turns past a corner of the cab.
    fn face(&self, points: &[Point], color: u32) {
        const NEAR: f64 = 0.045;
        let c = self.c;
        let mut first = true;
        let mut plot = |[x, y, z]: Point| {
            let (x, y) = (self.focal * x / z, -self.focal * y / z);
            if first {
                c.move_to(x, y);
                first = false;
            } else {
                c.line_to(x, y);
            }
        };
        let mut a = self.local(*points.last().unwrap());
        for &p in points {
            let b = self.local(p);
            if (a[2] < NEAR) != (b[2] < NEAR) {
                let t = (NEAR - a[2]) / (b[2] - a[2]);
                plot([a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1]), NEAR]);
            }
            if b[2] >= NEAR {
                plot(b);
            }
            a = b;
        }
        if !first {
            c.close_path();
            ink(c, color);
            c.fill().unwrap();
        }
    }
    fn panel(&self, x: f64, y: f64, z: f64, w: f64, h: f64, color: u32) {
        self.face(
            &[
                [x - w, y - h, z],
                [x + w, y - h, z],
                [x + w, y + h, z],
                [x - w, y + h, z],
            ],
            color,
        );
    }
    fn disc(&self, x: f64, y: f64, z: f64, r: f64, color: u32) {
        let ring: [_; 48] = std::array::from_fn(|i| {
            let (s, c) = (i as f64 * TAU / 48.).sin_cos();
            [x + r * c, y + r * s, z]
        });
        self.face(&ring, color);
    }

    fn landscape(&self) {
        let c = self.c;
        let horizon = self.focal * self.pitch.0 / self.pitch.1;
        let sky = LinearGradient::new(0., horizon - self.focal * 0.68, 0., horizon);
        sky.add_color_stop_rgb(0., 0.12, 0.28, 0.43);
        sky.add_color_stop_rgb(0.62, 0.49, 0.70, 0.77);
        sky.add_color_stop_rgb(1., 1., 0.77, 0.51);
        c.set_source(&sky).unwrap();
        c.paint().unwrap();
        self.disc(70., 60., 195., 11., 0xffebad);
        // Wrap several ridgelines around the viewer. Each ridge has a
        // different radius, so leaning reveals parallax at the road edge.
        for (layer, r) in [160., 80., 36.].into_iter().enumerate() {
            let peak = |i: i32| {
                let a = i as f64 * 0.077;
                let h = 0.19
                    + 0.07 * (a * 6. + layer as f64).sin()
                    + 0.035 * (a * 13.).cos()
                    + 0.024 * (i as f64 * 27.3).sin();
                [
                    r * a.sin(),
                    r * (h * (1. - layer as f64 * 0.29) - 0.02),
                    r * a.cos(),
                ]
            };
            for i in -39..39 {
                let a = peak(i);
                let b = peak(i + 1);
                let base = [0x697f92, 0x405e71, 0x254655][layer];
                self.face(&[a, b, [b[0], -8., b[2]], [a[0], -8., a[2]]], base);
                self.face(
                    &[a, b, [a[0], -1., a[2]]],
                    base + if a[1] < b[1] { 0x0a0c0b } else { 0x030403 },
                );
                if layer == 0 && a[1] > 32. {
                    let snow = |v: Point| {
                        [
                            a[0] + (v[0] - a[0]) * 0.47,
                            a[1] + (v[1] - a[1]) * 0.47,
                            a[2] + (v[2] - a[2]) * 0.47,
                        ]
                    };
                    self.face(
                        &[snow(peak(i - 1)), a, snow(b), [a[0], a[1] - 4., a[2]]],
                        0xe9ddd1,
                    );
                }
            }
        }
        self.face(
            &[
                [-100., -1.6, -40.],
                [100., -1.6, -40.],
                [100., -1.6, 150.],
                [-100., -1.6, 150.],
            ],
            0x557268,
        );
        for i in -54..55 {
            let a = i as f64 * 0.054;
            if a.abs() < 0.17 {
                continue;
            }
            let r = 25. + 5. * (i as f64 * 6.9).cos();
            let x = r * a.sin();
            let z = r * a.cos();
            let h = 2.8 + 1.6 * (i as f64 * 32.1).sin();
            let tip = |y: f64, d: f64| [x + d * a.cos(), y, z - d * a.sin()];
            for j in 0..3 {
                let w = (h + 2.) * (0.23 - 0.045 * j as f64);
                let y = -1.6 + (h + 1.6) * j as f64 * 0.23;
                self.face(
                    &[tip(y, -w), tip(y, w), tip(y + 0.54 * (h + 1.6), 0.)],
                    if i % 3 == 0 { 0x193e43 } else { 0x285254 },
                );
            }
        }
        let road = |x: f64, w: f64, z: f64, end: f64, color| {
            self.face(
                &[
                    [x - w, -1.59, z],
                    [x + w, -1.59, z],
                    [x + w, -1.59, end],
                    [x - w, -1.59, end],
                ],
                color,
            )
        };
        road(0., 5., -12., 140., 0x8b8b80);
        road(0., 4.45, -12., 140., 0x454956);
        for side in [-1., 1.] {
            road(side * 4.15, 0.065, -12., 140., 0xf6d796);
            for i in (0..19).rev() {
                let z = i as f64 * 6.;
                road(side * 1.72, 0.07, z, z + 2.9, 0xeff3e9);
                let x = side * 5.2;
                self.panel(x, -1., z + 3., 0.096, 0.6, 0xe8ebde);
                self.panel(x, -0.65, z + 3., 0.1, 0.12, 0x222a37);
                self.panel(x, -0.65, z + 3., 0.055, 0.045, 0xffac55);
            }
            // Distinct check points for left and right glances.
            let x = side * 13.5;
            self.panel(x, -0.4, 5.2, 0.06, 1.2, 0x343d46);
            self.panel(x, 0.62, 5.2, 1.38, 0.67, 0xf5ebca);
            self.panel(
                x,
                0.62,
                5.2,
                1.26,
                0.59,
                if side < 0. { 0x147871 } else { 0xb25530 },
            );
            for n in [-0.52, 0.52] {
                let a = x + n;
                self.face(
                    &[
                        [a - side * 0.39, 0.94, 5.2],
                        [a, 0.94, 5.2],
                        [a + side * 0.51, 0.62, 5.2],
                        [a, 0.30, 5.2],
                        [a - side * 0.39, 0.30, 5.2],
                        [a + side * 0.07, 0.62, 5.2],
                    ],
                    0xfff5df,
                );
            }
        }
        // Distant checkpoint arch on the centre line.
        for x in [-4.6, 4.6] {
            self.panel(x, 0.9, 40., 0.14, 2.5, 0x152d37);
        }
        self.panel(0., 3.4, 40., 4.75, 0.48, 0x172b37);
        self.panel(0., 3., 40., 4.75, 0.06, 0x74efd2);
        for i in -2..=2 {
            self.disc(i as f64 * 0.77, 3.43, 40., 0.18, 0x6ff6cb);
        }
    }
    fn cabin(&self) {
        let dark = 0x101821;
        let trim = 0x344452;
        // Roof liner, windshield posts, door sills and rear window frames.
        self.face(
            &[
                [-1.2, 0.44, -1.],
                [1.2, 0.44, -1.],
                [1.2, 0.44, 1.4],
                [-1.2, 0.44, 1.4],
            ],
            dark,
        );
        // Overhead instrument panel gives upward glances a stable reference.
        let ceiling = |x: f64, z: f64, w: f64, h: f64, color| {
            self.face(
                &[
                    [x - w, 0.435, z - h],
                    [x + w, 0.435, z - h],
                    [x + w, 0.435, z + h],
                    [x - w, 0.435, z + h],
                ],
                color,
            )
        };
        ceiling(0., 0.74, 0.42, 0.33, trim);
        ceiling(0., 0.74, 0.405, 0.315, 0x1b2532);
        ceiling(0., 0.93, 0.36, 0.066, dark);
        for i in -3..=3 {
            let x = i as f64 * 0.1;
            ceiling(x, 0.93, 0.038, 0.048, trim);
            ceiling(
                x,
                0.948,
                0.015,
                0.006,
                if i == 0 { 0x79efd3 } else { 0x93afba },
            );
        }
        for side in [-1., 1.] {
            ceiling(side * 0.22, 0.63, 0.125, 0.135, dark);
            ceiling(side * 0.22, 0.63, 0.11, 0.12, 0xffddb5);
            for j in -2..=2 {
                ceiling(side * 0.22, 0.63 + j as f64 * 0.04, 0.11, 0.004, 0xb68f6d);
            }
            ceiling(side * 0.78, 0.82, 0.22, 0.28, 0x1c2834);
            ceiling(side * 0.78, 1.04, 0.16, 0.009, trim);
        }
        self.panel(0., 0.52, 1.23, 1.14, 0.116, trim);
        self.panel(0., 0.475, 1.22, 1.14, 0.06, 0x1b2532);
        for side in [-1., 1.] {
            let at = |x: f64, y: f64, z: f64| [side * x, y, z];
            self.face(
                &[
                    at(0.94, 0.4, 1.23),
                    at(1.11, 0.54, 1.23),
                    at(1.14, -0.43, 1.23),
                    at(1.02, -0.31, 1.23),
                ],
                dark,
            );
            self.face(
                &[
                    at(0.985, 0.41, 1.23),
                    at(1.02, 0.42, 1.23),
                    at(1.12, -0.35, 1.23),
                    at(1.08, -0.32, 1.23),
                ],
                trim,
            );
            self.face(
                &[
                    at(1.09, -0.26, 1.3),
                    at(1.09, -0.30, -1.),
                    at(1.09, -1.8, -1.),
                    at(1.09, -1.8, 1.3),
                ],
                0x1a232e,
            );
            self.face(
                &[
                    at(1.08, -0.26, 1.3),
                    at(1.08, -0.30, -1.),
                    at(1.08, -0.35, -1.),
                    at(1.08, -0.31, 1.3),
                ],
                trim,
            );
            self.face(
                &[
                    at(1.09, -0.31, -0.28),
                    at(1.09, 0.46, -0.28),
                    at(1.09, 0.46, -0.51),
                    at(1.09, -0.31, -0.51),
                ],
                dark,
            );
            // Side mirrors with a rear road, markings and a coloured vehicle.
            let glass = |x: f64, y: f64| at(1.24 + x * 0.68, y, 0.97 - x * 0.74);
            let strip = |x: f64, y: f64, w: f64, h: f64, color| {
                self.face(
                    &[
                        glass(x - w, y - h),
                        glass(x + w, y - h),
                        glass(x + w, y + h),
                        glass(x - w, y + h),
                    ],
                    color,
                )
            };
            strip(-0.15, -0.19, 0.15, 0.024, dark);
            strip(0., -0.045, 0.20, 0.17, dark);
            strip(0., -0.045, 0.177, 0.149, 0x98bfc8);
            strip(0., -0.106, 0.177, 0.088, 0x4b6a60);
            self.face(
                &[
                    glass(-0.16, -0.194),
                    glass(0.135, -0.194),
                    glass(-0.015, -0.018),
                ],
                0x444c58,
            );
            self.face(
                &[
                    glass(0.084, -0.194),
                    glass(0.099, -0.194),
                    glass(-0.015, -0.018),
                ],
                0xf2e5ad,
            );
            strip(
                -0.026,
                -0.079,
                0.046,
                0.029,
                if side < 0. { 0x50e1bf } else { 0xff985b },
            );
            strip(-0.026, -0.062, 0.035, 0.01, 0x233541);
            for x in [-0.057, 0.005] {
                strip(x, -0.087, 0.009, 0.005, 0xfff6d1);
            }
        }
        // Dashboard and vents.
        self.panel(0., -0.72, 1.1, 1.15, 0.52, 0x101923);
        self.face(
            &[
                [-1.12, -0.2, 1.1],
                [1.12, -0.2, 1.1],
                [1.05, -0.18, 0.79],
                [-1.05, -0.18, 0.79],
            ],
            0x41515d,
        );
        self.panel(0., -0.66, 0.79, 1.06, 0.48, 0x202c38);
        self.panel(0., -0.37, 0.785, 1.04, 0.004, 0x62c2b9);
        for s in [-1., 1.] {
            self.panel(0.55 * s, -0.28, 0.78, 0.16, 0.06, dark);
            for j in -2..=2 {
                self.panel(0.55 * s, -0.28 + j as f64 * 0.018, 0.775, 0.15, 0.003, trim);
            }
        }
        self.face(
            &[
                [-0.37, -0.37, 0.76],
                [-0.29, -0.142, 0.76],
                [0.29, -0.142, 0.76],
                [0.37, -0.37, 0.76],
            ],
            dark,
        );
        for x in [-0.147, 0.147] {
            let y = -0.247;
            self.disc(x, y, 0.75, 0.093, trim);
            self.disc(x, y, 0.75, 0.086, 0x08131d);
            for j in 0..=32 {
                let (s, c) = (2.32 * (j as f64 / 16. - 1.)).sin_cos();
                let p = |r: f64, t: f64| [x + r * s + t * c, y + r * c - t * s, 0.75];
                let r = if j % 4 == 0 { 0.058 } else { 0.069 };
                self.face(
                    &[
                        p(r, -0.0014),
                        p(0.077, -0.0014),
                        p(0.077, 0.0014),
                        p(r, 0.0014),
                    ],
                    if j > 26 { 0xff965a } else { 0x9de8db },
                );
            }
            self.face(
                &[
                    [x - 0.005, y, 0.75],
                    [x + 0.005, y, 0.75],
                    [x - 0.053, y + if x > 0. { 0.026 } else { -0.036 }, 0.75],
                ],
                0xff8250,
            );
            self.disc(x, y, 0.75, 0.012, 0xa9bbc4);
        }
        self.panel(0., -0.23, 0.747, 0.048, 0.061, 0x143438);
        for j in -1..=1 {
            self.panel(0., -0.23 + j as f64 * 0.018, 0.745, 0.031, 0.004, 0x76ebce);
        }
        for side in [-1., 1.] {
            self.panel(0.52 * side, -0.52, 0.77, 0.16, 0.095, dark);
            for i in -1..=1 {
                let x = 0.52 * side + 0.098 * i as f64;
                self.disc(x, -0.52, 0.767, 0.042, trim);
                self.disc(x, -0.52, 0.766, 0.036, 0x0d1720);
                self.panel(x, -0.493, 0.765, 0.003, 0.008, 0xb5e7db);
            }
        }
        for i in 0..64 {
            let p = |j: i32, r: f64| {
                let (s, c) = (j as f64 * TAU / 64.).sin_cos();
                [r * s, -0.29 + r * c, 0.55 + 0.05 * c]
            };
            for (r, rr, color) in [(0.188, 0.216, 0x0b131d), (0.199, 0.21, 0x2d3b46)] {
                self.face(&[p(i, r), p(i, rr), p(i + 1, rr), p(i + 1, r)], color);
            }
        }
        self.panel(0., -0.29, 0.55, 0.20, 0.018, dark);
        self.disc(0., -0.29, 0.54, 0.074, trim);
        self.disc(0., -0.29, 0.54, 0.067, dark);
        self.panel(0., -0.29, 0.54, 0.023, 0.005, 0x6de3c8);
        self.panel(0., -0.087, 0.6, 0.008, 0.014, 0x75edcf);
    }
}

pub fn draw(c: &Context, w: i32, h: i32, v: View) {
    let (w, h) = (w as f64, h as f64);
    c.save().unwrap();
    c.translate(w / 2., h / 2.);
    c.rotate(-v.roll.to_radians());
    let camera = Camera {
        c,
        eye: v.offset,
        yaw: v.yaw.to_radians().sin_cos(),
        pitch: v.pitch.to_radians().sin_cos(),
        focal: (w * 0.54).min(h * 1.10),
    };
    camera.landscape();
    camera.cabin();
    c.restore().unwrap();
}

#[test]
fn render_cockpit() {
    use gtk::cairo::{Format, ImageSurface};
    let mut previous = Vec::new();
    for (i, (yaw, pitch)) in [(0., 0.), (48., 0.), (-70., -10.), (0., -23.), (0., 25.)]
        .into_iter()
        .enumerate()
    {
        let mut s = ImageSurface::create(Format::Rgb24, 960, 540).unwrap();
        draw(
            &Context::new(&s).unwrap(),
            960,
            540,
            View {
                yaw,
                pitch,
                ..Default::default()
            },
        );
        let pixels = s.data().unwrap();
        assert_ne!(&previous[..], pixels.as_ref(), "identical view {i}");
        previous = pixels.to_vec();
        if let Some(dir) = std::env::var_os("HEADWAY_RENDER_DIR") {
            std::fs::write(
                std::path::PathBuf::from(dir).join(format!("headway-cab-{i}.rgb")),
                pixels.as_ref(),
            )
            .unwrap();
        }
    }
}

#[test]
#[ignore = "time software scene drawing at desktop resolutions"]
fn cockpit_render_cost() {
    use gtk::cairo::{Format, ImageSurface};
    use std::time::Instant;
    for (width, height) in [(5120, 2160), (8192, 3456), (1920, 810), (1600, 675)] {
        let mut times = Vec::new();
        for i in 0..32 {
            let at = Instant::now();
            let surface = ImageSurface::create(Format::ARgb32, width, height).unwrap();
            let view = View {
                yaw: 55. * (i as f64 * 0.2).sin(),
                pitch: 9. * (i as f64 * 0.35).cos(),
                ..Default::default()
            };
            draw(&Context::new(&surface).unwrap(), width, height, view);
            surface.flush();
            times.push(at.elapsed());
        }
        times.sort();
        println!(
            "{width}x{height} median {:?} p95 {:?}",
            times[16], times[30]
        );
    }
}
