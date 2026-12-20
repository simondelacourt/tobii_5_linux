use gtk::cairo::{Context, RadialGradient};
use head_motion::{MAX_PITCH, MAX_YAW, Pose};
use std::f64::consts::TAU;

fn line(c: &Context, x: f64, y: f64, xx: f64, yy: f64) {
    c.move_to(x, y);
    c.line_to(xx, yy);
    c.stroke().unwrap();
}

pub fn draw(
    c: &Context,
    w: i32,
    h: i32,
    Pose { yaw, pitch }: Pose,
    extra: Option<(f32, [f32; 3])>,
) {
    let scale = (h as f64 / 288.).min(w as f64 / 560.).min(1.);
    c.translate(w as f64 / 2., h as f64 / 2.);
    c.scale(scale, scale);
    let w = w as f64 / scale;
    let bg = RadialGradient::new(0., 0., 12., 0., 0., w * 0.55);
    bg.add_color_stop_rgb(0., 0.105, 0.205, 0.24);
    bg.add_color_stop_rgb(1., 0.055, 0.081, 0.11);
    c.set_source(&bg).unwrap();
    c.paint().unwrap();
    c.set_source_rgba(0.65, 0.88, 0.93, 0.13);
    for j in -5..=5 {
        for i in -28..=28 {
            c.arc(i as f64 * 28., j as f64 * 28., 0.95, 0., TAU);
            c.fill().unwrap();
        }
    }
    for (side, label, val) in [(-1., "Yaw", yaw), (1., "Pitch", pitch)] {
        let px = side * w * 0.34;
        for (name, size, baseline) in [
            (label.to_string(), 15., -15.),
            (
                format!("{:.0}°", if val.abs() < 0.5 { 0. } else { val }),
                31.,
                24.,
            ),
        ] {
            c.set_font_size(size);
            if size < 20. {
                c.set_source_rgb(0.68, 0.76, 0.8);
            } else {
                c.set_source_rgb(0.9, 0.96, 1.);
            }
            let ext = c.text_extents(&name).unwrap();
            c.move_to(px - ext.width() / 2. - ext.x_bearing(), baseline);
            c.show_text(&name).unwrap();
        }
        for k in -7i32..=7 {
            let a = k as f64 * 7.;
            c.set_source_rgb(0.27, 0.4, 0.45);
            c.set_line_width(1.);
            line(c, px + a, 46., px + a, if k % 7 == 0 { 55. } else { 51. });
        }
        c.set_source_rgb(0.47, 0.92, 0.81);
        c.set_line_width(3.);
        let t = px + val * 49. / if side < 0. { MAX_YAW } else { MAX_PITCH };
        line(c, t, 43., t, 56.);
    }
    for i in 0..96 {
        let a = i as f64 * TAU / 96.;
        let r = if i % 12 == 0 { 108. } else { 116. };
        c.set_line_width(if i % 12 == 0 { 2. } else { 1. });
        c.set_source_rgba(0.54, 0.82, 0.83, 0.55);
        line(c, r * a.sin(), r * a.cos(), 121. * a.sin(), 121. * a.cos());
    }
    // Scale each axis by its travel so diagonal motion reads consistently.
    // Cairo's y axis points down. Fade near neutral where direction is noisy.
    let x = yaw / MAX_YAW;
    let y = -pitch / MAX_PITCH;
    let opacity = ((x.hypot(y) - 0.01) / 0.08).clamp(0., 1.);
    if opacity > 0. {
        let angle = y.atan2(x);
        c.set_line_width(3.);
        c.set_source_rgba(0.43, 0.94, 0.8, opacity);
        c.arc(0., 0., 126., angle - 0.09, angle + 0.09);
        c.stroke().unwrap();
    }
    // Revolve a head profile, rotating each surface point before projection.
    let (sy, cy) = yaw.to_radians().sin_cos();
    let (sp, cp) = pitch.to_radians().sin_cos();
    let (roll, [x, y, z]) = extra.unwrap_or_default();
    let (sr, cr) = f64::from(roll).to_radians().sin_cos();
    let zoom = (600. / (600. + f64::from(z))).clamp(0.8, 1.14);
    let tx = (f64::from(x) * 0.35).clamp(-24., 24.);
    let ty = (-f64::from(y) * 0.35).clamp(-24., 24.);
    let project = |a: f64, r: f64, b: f64| {
        let u = a.sin() * r;
        let z = a.cos() * r * 1.1;
        let depth = z * cy - u * sy;
        let px = u * cy + z * sy;
        let py = b * cp - depth * sp;
        (
            tx + zoom * (px * cr - py * sr),
            ty + zoom * (px * sr + py * cr),
            depth * cp + b * sp,
        )
    };
    let rings = [
        (-87., 0.),
        (-84., 22.),
        (-79., 35.),
        (-70., 49.),
        (-57., 60.),
        (-42., 66.),
        (-25., 68.),
        (-20., 68.),
        (-6., 69.),
        (12., 69.),
        (22., 67.),
        (26., 66.),
        (43., 62.),
        (57., 55.),
        (71., 40.),
        (76., 23.),
        (77., 0.),
    ];
    let mut faces = Vec::new();
    for (j, pair) in rings.windows(2).enumerate() {
        let [(b, r), (d, t)] = [pair[0], pair[1]];
        for i in -32..32 {
            let a = i as f64 * TAU / 64.;
            let n = a + TAU / 64.;
            let points = [
                project(a, r, b),
                project(n, r, b),
                project(n, t, d),
                project(a, t, d),
            ];
            let depth = points.iter().map(|p| p.2).sum::<f64>() / 4.;
            let light =
                (0.44 + 0.28 * (a + yaw.to_radians() + 0.7).cos() + 0.15 * (t - r) / (d - b))
                    .clamp(0., 1.);
            let visor = (6..11).contains(&j) && (-13..13).contains(&i);
            let eye = (7..10).contains(&j) && matches!(i,-6..=-5|4..=5);
            let tint = if eye {
                (0.42, 1., 0.88)
            } else if visor {
                (
                    0.035 + 0.04 * light,
                    0.08 + 0.09 * light,
                    0.115 + 0.105 * light,
                )
            } else {
                (
                    0.19 + light * 0.76,
                    0.32 + light * 0.65,
                    0.39 + light * 0.58,
                )
            };
            faces.push((depth, points, tint));
        }
    }
    faces.sort_by(|a, b| a.0.total_cmp(&b.0));
    c.set_line_width(0.9);
    for (_, points, (r, g, b)) in faces {
        for (x, y, _) in points {
            c.line_to(x, y);
        }
        c.close_path();
        c.set_source_rgb(r, g, b);
        c.fill_preserve().unwrap();
        c.stroke().unwrap();
    }
}

#[test]
fn ring_tracks_both_axes_and_has_no_neutral_direction() {
    use gtk::cairo::{Format, ImageSurface};
    let render = |yaw, pitch| {
        let mut surface = ImageSurface::create(Format::ARgb32, 560, 288).unwrap();
        draw(
            &Context::new(&surface).unwrap(),
            560,
            288,
            Pose { yaw, pitch },
            None,
        );
        let stride = surface.stride() as usize;
        let pixels = surface.data().unwrap();
        // Inspect the green channel at the four compass points and lower right.
        [(280, 18), (406, 144), (280, 270), (154, 144), (369, 233)].map(|(x, y)| {
            let start = y * stride + x * 4;
            (u32::from_ne_bytes(pixels[start..start + 4].try_into().unwrap()) >> 8) & 255 > 210
        })
    };
    assert_eq!(render(0., 0.), [false; 5]);
    for (i, (yaw, pitch)) in [
        (0., 10.),
        (20., 0.),
        (0., -10.),
        (-20., 0.),
        (MAX_YAW, -MAX_PITCH),
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(render(yaw, pitch), std::array::from_fn(|j| i == j));
    }
}
