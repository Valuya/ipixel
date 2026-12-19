//! Three lit cubes tumbling in front of a drifting star field.

use std::f32::consts::TAU;
use std::time::Duration;

use image::{Rgb, RgbImage};
use ipixel_protocol::panel::PanelSize;

use super::{SeededRandom, scaled};
use crate::media::AnimationFrame;
use crate::sine_scroller::rainbow;

const FRAME_COUNT: u32 = 128;
const FRAME_DURATION: Duration = Duration::from_millis(40);
const CUBE_COUNT: u32 = 3;
const CAMERA_DISTANCE: f32 = 4.0;
/// Chosen so a cube's widest silhouette (its long diagonal) just fits 16 rows.
const FOCAL_LENGTH_PER_ROW: f32 = 0.6;
/// Samples per pixel side: smooth edges on a coarse panel.
const SUPERSAMPLING: u32 = 4;
const AMBIENT_LIGHT: f32 = 0.22;
const STAR_COUNT: u32 = 18;

#[derive(Debug, Clone, Copy)]
struct Vector {
    x: f32,
    y: f32,
    z: f32,
}

impl Vector {
    const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    fn dot(self, other: Vector) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    fn normalized(self) -> Vector {
        let length = self.dot(self).sqrt();
        Vector::new(self.x / length, self.y / length, self.z / length)
    }

    /// Turned by `pitch` around the x axis, then by `yaw` around the y axis.
    fn rotated(self, pitch: f32, yaw: f32) -> Vector {
        let (pitch_sine, pitch_cosine) = pitch.sin_cos();
        let pitched = Vector::new(
            self.x,
            self.y * pitch_cosine - self.z * pitch_sine,
            self.y * pitch_sine + self.z * pitch_cosine,
        );
        let (yaw_sine, yaw_cosine) = yaw.sin_cos();
        Vector::new(
            pitched.x * yaw_cosine + pitched.z * yaw_sine,
            pitched.y,
            -pitched.x * yaw_sine + pitched.z * yaw_cosine,
        )
    }
}

/// One square face: its outward normal and its corners, in order around it.
struct Face {
    normal: Vector,
    corners: [Vector; 4],
}

fn cube_faces() -> [Face; 6] {
    let face = |normal: Vector, first_axis: Vector, second_axis: Vector| {
        let corner = |first: f32, second: f32| {
            Vector::new(
                normal.x + first * first_axis.x + second * second_axis.x,
                normal.y + first * first_axis.y + second * second_axis.y,
                normal.z + first * first_axis.z + second * second_axis.z,
            )
        };
        Face {
            normal,
            corners: [
                corner(-1.0, -1.0),
                corner(1.0, -1.0),
                corner(1.0, 1.0),
                corner(-1.0, 1.0),
            ],
        }
    };
    let x_axis = Vector::new(1.0, 0.0, 0.0);
    let y_axis = Vector::new(0.0, 1.0, 0.0);
    let z_axis = Vector::new(0.0, 0.0, 1.0);
    let negative = |vector: Vector| Vector::new(-vector.x, -vector.y, -vector.z);
    [
        face(x_axis, y_axis, z_axis),
        face(negative(x_axis), y_axis, z_axis),
        face(y_axis, x_axis, z_axis),
        face(negative(y_axis), x_axis, z_axis),
        face(z_axis, x_axis, y_axis),
        face(negative(z_axis), x_axis, y_axis),
    ]
}

/// A face as seen on the panel: its corners in panel pixels and its shade.
struct ScreenFace {
    corners: [(f32, f32); 4],
    color: Rgb<u8>,
}

impl ScreenFace {
    /// Whether the point lies inside this convex quadrilateral.
    fn contains(&self, x: f32, y: f32) -> bool {
        let mut sign = 0.0f32;
        for index in 0..self.corners.len() {
            let (start_x, start_y) = self.corners[index];
            let (end_x, end_y) = self.corners[(index + 1) % self.corners.len()];
            let cross = (end_x - start_x) * (y - start_y) - (end_y - start_y) * (x - start_x);
            if cross != 0.0 {
                if sign != 0.0 && cross.signum() != sign {
                    return false;
                }
                sign = cross.signum();
            }
        }
        true
    }
}

struct Star {
    column: f32,
    row: u32,
    /// Columns per frame; whole loops of the panel over the animation, so it repeats.
    speed: f32,
    brightness: u8,
}

/// Frames of three cubes tumbling side by side, each in its own colour, over drifting stars.
pub fn spinning_cubes(panel: PanelSize) -> Vec<AnimationFrame> {
    let panel_width = u32::from(panel.width);
    let panel_height = u32::from(panel.height);
    let focal_length = FOCAL_LENGTH_PER_ROW * panel_height as f32;
    let light = Vector::new(-0.5, 0.7, -0.8).normalized();
    let faces = cube_faces();
    let mut random = SeededRandom::new(2026);
    let stars: Vec<Star> = (0..STAR_COUNT)
        .map(|star_index| {
            let laps = if star_index % 3 == 0 { 2.0 } else { 1.0 };
            Star {
                column: random.unit() * panel_width as f32,
                row: random.below(panel_height),
                speed: laps * panel_width as f32 / FRAME_COUNT as f32,
                brightness: if laps > 1.0 { 150 } else { 70 },
            }
        })
        .collect();

    (0..FRAME_COUNT)
        .map(|frame_index| {
            let time = frame_index as f32 / FRAME_COUNT as f32;
            let mut picture = RgbImage::new(panel_width, panel_height);
            for star in &stars {
                let column = (star.column - star.speed * frame_index as f32)
                    .rem_euclid(panel_width as f32) as u32;
                let gray = star.brightness;
                picture.put_pixel(column, star.row, Rgb([gray, gray, gray]));
            }
            for cube_index in 0..CUBE_COUNT {
                let phase = cube_index as f32 / CUBE_COUNT as f32;
                let center_x = panel_width as f32 * (2.0 * cube_index as f32 + 1.0)
                    / (2.0 * CUBE_COUNT as f32);
                // Whole turns over the loop, so the last frame leads back into the first.
                let pitch = TAU * (time + phase);
                let yaw = TAU * (2.0 * time + phase) * if cube_index == 1 { -1.0 } else { 1.0 };
                let base_color = rainbow((phase + time).rem_euclid(1.0));
                let screen_faces: Vec<ScreenFace> = faces
                    .iter()
                    .filter_map(|face| {
                        let normal = face.normal.rotated(pitch, yaw);
                        let corners = face.corners.map(|corner| corner.rotated(pitch, yaw));
                        let toward_camera = Vector::new(
                            -corners[0].x,
                            -corners[0].y,
                            -CAMERA_DISTANCE - corners[0].z,
                        );
                        if normal.dot(toward_camera) <= 0.0 {
                            return None;
                        }
                        let lighting =
                            AMBIENT_LIGHT + (1.0 - AMBIENT_LIGHT) * normal.dot(light).max(0.0);
                        Some(ScreenFace {
                            corners: corners.map(|corner| {
                                let depth = corner.z + CAMERA_DISTANCE;
                                (
                                    center_x + focal_length * corner.x / depth,
                                    panel_height as f32 / 2.0 - focal_length * corner.y / depth,
                                )
                            }),
                            color: scaled(base_color, lighting),
                        })
                    })
                    .collect();
                paint_faces(&mut picture, &screen_faces);
            }
            AnimationFrame {
                picture,
                duration: FRAME_DURATION,
            }
        })
        .collect()
}

/// Paints the visible faces, averaging several samples per pixel.
fn paint_faces(picture: &mut RgbImage, faces: &[ScreenFace]) {
    let Some((minimum_x, maximum_x)) = faces
        .iter()
        .flat_map(|face| face.corners.iter().map(|corner| corner.0))
        .fold(None, |range: Option<(f32, f32)>, x| {
            Some(range.map_or((x, x), |(low, high)| (low.min(x), high.max(x))))
        })
    else {
        return;
    };
    let first_column = minimum_x.floor().max(0.0) as u32;
    let last_column = (maximum_x.ceil() as u32).min(picture.width());
    let samples_per_pixel = (SUPERSAMPLING * SUPERSAMPLING) as f32;
    for column in first_column..last_column {
        for row in 0..picture.height() {
            let mut totals = [0.0f32; 3];
            let mut covered = 0u32;
            for sample_row in 0..SUPERSAMPLING {
                for sample_column in 0..SUPERSAMPLING {
                    let x = column as f32 + (sample_column as f32 + 0.5) / SUPERSAMPLING as f32;
                    let y = row as f32 + (sample_row as f32 + 0.5) / SUPERSAMPLING as f32;
                    // A convex body's front faces never overlap: the first hit is the one.
                    if let Some(face) = faces.iter().find(|face| face.contains(x, y)) {
                        covered += 1;
                        for (total, channel) in totals.iter_mut().zip(face.color.0) {
                            *total += f32::from(channel);
                        }
                    }
                }
            }
            if covered == 0 {
                continue;
            }
            let coverage = covered as f32 / samples_per_pixel;
            let behind = *picture.get_pixel(column, row);
            let mut mixed = [0u8; 3];
            for (channel, value) in mixed.iter_mut().enumerate() {
                let front = totals[channel] / samples_per_pixel;
                *value = (front + f32::from(behind.0[channel]) * (1.0 - coverage)).round() as u8;
            }
            picture.put_pixel(column, row, Rgb(mixed));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_cubes_loop_and_light_the_panel() {
        let panel = PanelSize {
            width: 64,
            height: 16,
        };
        let frames = spinning_cubes(panel);
        assert_eq!(frames.len(), FRAME_COUNT as usize);
        let lit = frames[0]
            .picture
            .pixels()
            .filter(|pixel| pixel.0.iter().any(|channel| *channel > 100))
            .count();
        assert!(lit > 100, "only {lit} bright pixels");
    }
}
