//! All studies use the same 1200 × 700 stage, clock and real cover slots.
use super::{Pose, TAU, card_start, in_out, lerp, out_cubic, pose, span, wing};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Layout {
    Wings,
    Orbit,
    Wave,
    Mosaic,
    Vault,
    Constellation,
    Columns,
    Panorama,
    Film,
    Deck,
}
use Layout::*;

pub(crate) const STUDIES: [(Layout, &str); 9] = [
    (Orbit, "Yörünge"),
    (Wave, "Dalga"),
    (Mosaic, "Mozaik"),
    (Vault, "Kemer"),
    (Constellation, "Takımyıldız"),
    (Columns, "Asansör"),
    (Panorama, "Panorama"),
    (Film, "Film Şeridi"),
    (Deck, "Deste"),
];

impl Layout {
    pub(super) fn centre(self, w: f32, h: f32, t: f32) -> (f32, f32) {
        let u = unit(w, h);
        let settle = in_out(span(t, 0.3, 0.94));
        let (dx, dy) = match self {
            Wave => (0., -130.),
            Mosaic => (-326., 0.),
            Vault => (0., 95.),
            Deck => (298., 0.),
            _ => (0., 0.),
        };
        (w * 0.5 + dx * u * settle, h * 0.5 - 20. + dy * u * settle)
    }

    pub(super) fn departure(self, i: usize, n: usize) -> f32 {
        let (_, rank) = wing(i, n);
        let index = match self {
            Vault | Wave => rank * 2.,
            Mosaic | Columns => (i % 4 * 2 + i / 4) as f32,
            Film | Deck => (n - 1 - i) as f32,
            Orbit | Constellation => ((i * 3) % 8) as f32,
            _ => i as f32,
        };
        index * 0.035
    }

    pub(super) fn card(self, i: usize, n: usize, t: f32, w: f32, h: f32) -> (Pose, f32) {
        let (side, rank) = wing(i, n);
        if self == Wings {
            return (
                pose(i, n, t, w, h),
                out_cubic(span(t, card_start(rank), 0.54)),
            );
        }
        let u = unit(w, h);
        let j = i as f32;
        let mid = j - (n - 1) as f32 * 0.5;
        let col = (i % 4) as f32;
        let row = (i / 4) as f32;
        let delay = match self {
            Mosaic => 0.055 * (col + row * 2.),
            Wave => 0.08 * j,
            Deck => 0.08 * (n - 1 - i) as f32,
            Columns | Vault => 0.105 * rank,
            Film => 0.09 * col,
            _ => 0.045 * j,
        };
        let age = t - 0.32 - delay;
        let entry = out_cubic(span(age, 0., 1.17));
        let travel = in_out(span(age, 0., 1.12));
        let drift = (t * 1.75 + j * 0.95).sin();
        let fade = out_cubic(span(age, 0., 0.45));
        let (x, y, height, depth) = match self {
            Orbit => {
                // An ellipse projected into the screen. The near side moves
                // farther than the back and briefly overtakes the wordmark.
                let a = TAU * j / n as f32 + 2.55 * entry + 0.38 * t;
                let z = a.sin();
                let radius = 0.38 + 0.62 * entry;
                (
                    425. * a.cos() * radius,
                    176. * z * radius + 16. * a.cos(),
                    (148. + 44. * z) * entry,
                    z * 0.85,
                )
            }
            Wave => {
                let ripple = (age * 4.3).sin() * (-1.4 * age.max(0.)).exp();
                (
                    mid * 140.,
                    121. + 360. * (1. - entry) - 120. * ripple,
                    192. + 8. * drift,
                    0.68 + 0.2 * drift,
                )
            }
            Mosaic => {
                let col_count = n.min(4) as f32;
                let x = 149. + (col - (col_count - 1.) * 0.5) * 168.;
                let y = if n > 4 { (row - 0.5) * 249. } else { 0. };
                (
                    x + 640. * (1. - travel),
                    y + (1. - entry) * 95.,
                    232. * (0.48 + 0.52 * entry),
                    0.85,
                )
            }
            Vault => {
                let angle = mid * 0.385;
                let radius = 1. + 0.58 * (1. - entry);
                (
                    503. * angle.sin() * radius,
                    219. - 405. * angle.cos() * radius,
                    189. - rank * 9.,
                    0.86 - rank * 0.25,
                )
            }
            Constellation => {
                // Unequal radii keep the open space around the mark asymmetric.
                let (x, y, z) = [
                    (-385., -76., 0.87),
                    (278., 105., 0.95),
                    (-127., -185., -0.47),
                    (423., -126., 0.12),
                    (-236., 148., 0.2),
                    (154., -162., -0.06),
                    (470., 130., -0.68),
                    (-48., 194., -0.55),
                ][i];
                let (s, c) = (1.38 * (1. - entry)).sin_cos();
                let radius = 1. + 0.7 * (1. - entry);
                (
                    (x * c - y * s) * radius + drift * 8.,
                    (x * s + y * c) * radius + 12. * (t * 1.3 + j).cos(),
                    172. + z * 84.,
                    z,
                )
            }
            Columns => {
                let outer = rank >= 2.;
                let dir = if outer { -side } else { side };
                let y = if rank % 2. == 0. { -1. } else { 1. };
                (
                    side * if outer { 437. } else { 253. },
                    y * if outer { 112. } else { 134. } + dir * (1. - travel) * 650. + drift * 4.,
                    if outer { 208. } else { 250. },
                    if outer { 0.05 } else { 0.87 },
                )
            }
            Panorama => {
                // An intentionally full-bleed wall with a dark centre for the title.
                let scale = 1. + 0.32 * (1. - entry) + 0.028 * t;
                let x = (col - 1.5) * 312.;
                let y = (row - 0.5) * 471.;
                (
                    x * scale,
                    y * scale + side * (1. - travel) * 420.,
                    455. * scale,
                    -0.87,
                )
            }
            Film => {
                let dir = if row == 0. { 1. } else { -1. };
                let x = (col - 1.5) * 201.;
                (
                    x + dir * (780. * (1. - entry) + 95. - 32. * t),
                    -dir * 193.,
                    155.,
                    0.58,
                )
            }
            Deck => {
                let depth = j;
                let flip = span(age, 0., 0.86);
                let shift = 1. - out_cubic(flip);
                (
                    -349. + depth * 61. + shift * 650.,
                    -49. + depth * 14. - shift * 245.,
                    (346. - depth * 15.) * (1. + 0.38 * shift),
                    0.96 - depth * 0.245,
                )
            }
            Wings => unreachable!(),
        };
        let height = height.max(1.) * u;
        (
            Pose {
                x: w * 0.5 + x * u,
                y: h * 0.5 + y * u,
                h: height,
                w: height / 1.5,
                depth: lerp(-1., depth, entry),
            },
            fade,
        )
    }
}
fn unit(w: f32, h: f32) -> f32 {
    (w / 1200.).min(h / 700.).min(1.65)
}

#[cfg(test)]
mod tests {
    use super::super::{MAX_CARDS, REVEAL, STAGE};
    use super::*;

    #[test]
    fn every_study_can_finish_with_partial_libraries() {
        for (layout, _) in STUDIES {
            for (w, h) in [(1000., 640.), (1200., 740.), (2560., 1080.), (1440., 1600.)] {
                let (cx, cy) = layout.centre(w, h, STAGE);
                assert!((80.0..w - 80.).contains(&cx) && (95.0..h - 95.).contains(&cy));
                for n in 1..=MAX_CARDS {
                    for i in 0..n {
                        assert!(layout.departure(i, n) + 0.94 <= REVEAL);
                        for t in [0., 0.62, 1.3, STAGE, 6.] {
                            let (p, opacity) = layout.card(i, n, t, w, h);
                            assert!(p.w > 0. && p.h > 0. && p.x.is_finite() && p.y.is_finite());
                            assert!((0.0..=1.).contains(&opacity));
                            if t == STAGE {
                                assert_eq!(opacity, 1.);
                                assert!(p.x + p.w / 2. > 0. && p.x - p.w / 2. < w);
                                assert!(p.y + p.h / 2. > 0. && p.y - p.h / 2. < h);
                            }
                        }
                    }
                }
            }
        }
    }
}
