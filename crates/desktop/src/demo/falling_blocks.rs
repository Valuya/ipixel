//! Falling four-cell blocks, played by a small built-in player. The well lies on its side
//! to suit the wide panel: pieces enter on the right and fall to the left, and a full
//! column clears.

use std::time::Duration;

use image::{Rgb, RgbImage};
use ipixel_protocol::panel::PanelSize;

use super::{SeededRandom, scaled};
use crate::media::AnimationFrame;

const CELL_SIZE: u32 = 2;
const FRAME_DURATION: Duration = Duration::from_millis(35);
/// Pieces stop coming once the animation reaches this length, to keep the upload short.
const FRAME_BUDGET: usize = 480;
const FLASH_FRAMES: usize = 4;
const FINAL_PAUSE_FRAMES: usize = 8;
const BLOCK_CELL_COUNT: usize = 4;

/// The seven four-cell shapes, as (column, line) cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    Bar,
    Square,
    Tee,
    LeftSkew,
    RightSkew,
    LeftHook,
    RightHook,
}

impl Shape {
    const ALL: [Shape; 7] = [
        Shape::Bar,
        Shape::Square,
        Shape::Tee,
        Shape::LeftSkew,
        Shape::RightSkew,
        Shape::LeftHook,
        Shape::RightHook,
    ];

    fn cells(self) -> [(i32, i32); BLOCK_CELL_COUNT] {
        match self {
            Shape::Bar => [(0, 0), (0, 1), (0, 2), (0, 3)],
            Shape::Square => [(0, 0), (1, 0), (0, 1), (1, 1)],
            Shape::Tee => [(0, 0), (0, 1), (0, 2), (1, 1)],
            Shape::LeftSkew => [(0, 0), (0, 1), (1, 1), (1, 2)],
            Shape::RightSkew => [(1, 0), (1, 1), (0, 1), (0, 2)],
            Shape::LeftHook => [(0, 0), (0, 1), (0, 2), (1, 2)],
            Shape::RightHook => [(0, 0), (0, 1), (0, 2), (1, 0)],
        }
    }

    fn color(self) -> Rgb<u8> {
        Rgb(match self {
            Shape::Bar => [0, 230, 255],
            Shape::Square => [255, 220, 0],
            Shape::Tee => [190, 0, 255],
            Shape::LeftSkew => [0, 230, 60],
            Shape::RightSkew => [255, 30, 30],
            Shape::LeftHook => [30, 80, 255],
            Shape::RightHook => [255, 130, 0],
        })
    }

    /// The cells after `turns` quarter turns, moved back to start at (0, 0).
    fn turned_cells(self, turns: u32) -> [(i32, i32); BLOCK_CELL_COUNT] {
        let mut cells = self.cells();
        for _ in 0..turns % 4 {
            cells = cells.map(|(column, line)| (line, -column));
        }
        let first_column = cells.iter().map(|cell| cell.0).min().unwrap_or(0);
        let first_line = cells.iter().map(|cell| cell.1).min().unwrap_or(0);
        cells.map(|(column, line)| (column - first_column, line - first_line))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Piece {
    shape: Shape,
    turns: u32,
    column: i32,
    line: i32,
}

impl Piece {
    fn cells(self) -> impl Iterator<Item = (i32, i32)> {
        self.shape
            .turned_cells(self.turns)
            .into_iter()
            .map(move |(column, line)| (column + self.column, line + self.line))
    }
}

/// The well: `columns[column][line]`, column 0 being the floor on the left.
#[derive(Debug, Clone)]
struct Well {
    columns: Vec<Vec<Option<Rgb<u8>>>>,
    line_count: i32,
}

impl Well {
    fn new(column_count: usize, line_count: usize) -> Self {
        Self {
            columns: vec![vec![None; line_count]; column_count],
            line_count: line_count as i32,
        }
    }

    fn column_count(&self) -> i32 {
        self.columns.len() as i32
    }

    fn cell(&self, column: i32, line: i32) -> Option<Rgb<u8>> {
        usize::try_from(column)
            .ok()
            .and_then(|column| self.columns.get(column))
            .zip(usize::try_from(line).ok())
            .and_then(|(cells, line)| cells.get(line).copied().flatten())
    }

    /// Whether the piece sits on free cells; past the right edge counts as free sky.
    fn fits(&self, piece: Piece) -> bool {
        piece.cells().all(|(column, line)| {
            column >= 0
                && (0..self.line_count).contains(&line)
                && (column >= self.column_count() || self.cell(column, line).is_none())
        })
    }

    /// Fixes the piece in place; false when part of it is still outside (the well is full).
    fn lock(&mut self, piece: Piece) -> bool {
        let mut inside = true;
        for (column, line) in piece.cells() {
            match self.columns.get_mut(column as usize) {
                Some(cells) => cells[line as usize] = Some(piece.shape.color()),
                None => inside = false,
            }
        }
        inside
    }

    fn full_columns(&self) -> Vec<usize> {
        (0..self.columns.len())
            .filter(|column| self.columns[*column].iter().all(Option::is_some))
            .collect()
    }

    fn remove_columns(&mut self, columns: &[usize]) {
        let line_count = self.line_count as usize;
        for column in columns.iter().rev() {
            self.columns.remove(*column);
            self.columns.push(vec![None; line_count]);
        }
    }

    /// Where `piece` comes to rest falling straight left from where it is.
    fn landing(&self, mut piece: Piece) -> Piece {
        while self.fits(Piece {
            column: piece.column - 1,
            ..piece
        }) {
            piece.column -= 1;
        }
        piece
    }

    /// The usual hand-tuned score: low stack, few holes, flat surface, cleared lines.
    fn score_after(&self, piece: Piece) -> f32 {
        let mut trial = self.clone();
        if !trial.lock(piece) {
            return f32::NEG_INFINITY;
        }
        let cleared = trial.full_columns();
        trial.remove_columns(&cleared);
        let heights: Vec<i32> = (0..trial.line_count)
            .map(|line| {
                (0..trial.column_count())
                    .rev()
                    .find(|column| trial.cell(*column, line).is_some())
                    .map_or(0, |column| column + 1)
            })
            .collect();
        let holes: i32 = (0..trial.line_count)
            .map(|line| {
                (0..heights[line as usize])
                    .filter(|column| trial.cell(*column, line).is_none())
                    .count() as i32
            })
            .sum();
        let bumpiness: i32 = heights
            .windows(2)
            .map(|pair| (pair[0] - pair[1]).abs())
            .sum();
        let total_height: i32 = heights.iter().sum();
        -0.51 * total_height as f32 + 0.76 * cleared.len() as f32
            - 0.36 * holes as f32
            - 0.18 * bumpiness as f32
    }

    /// The best resting place for `shape`, entering from the right.
    fn best_target(&self, shape: Shape) -> Option<Piece> {
        let mut best: Option<(f32, Piece)> = None;
        for turns in 0..4 {
            for line in 0..self.line_count {
                let entering = Piece {
                    shape,
                    turns,
                    column: self.column_count(),
                    line,
                };
                if !self.fits(entering) {
                    continue;
                }
                let resting = self.landing(entering);
                let score = self.score_after(resting);
                if best.is_none_or(|(best_score, _)| score > best_score) {
                    best = Some((score, resting));
                }
            }
        }
        best.map(|(_, piece)| piece)
    }
}

/// Deals the seven shapes in shuffled rounds, so none is missing for long.
struct ShapeBag {
    random: SeededRandom,
    waiting: Vec<Shape>,
}

impl ShapeBag {
    fn next_shape(&mut self) -> Shape {
        if self.waiting.is_empty() {
            self.waiting = Shape::ALL.to_vec();
            for index in (1..self.waiting.len()).rev() {
                let other = self.random.below(index as u32 + 1) as usize;
                self.waiting.swap(index, other);
            }
        }
        self.waiting.pop().unwrap_or(Shape::Bar)
    }
}

/// Frames of a game of falling blocks that ends on an empty well, so the GIF loops.
pub fn falling_blocks(panel: PanelSize) -> Vec<AnimationFrame> {
    let column_count = (u32::from(panel.width) / CELL_SIZE) as usize;
    let line_count = (u32::from(panel.height) / CELL_SIZE) as usize;
    let mut well = Well::new(column_count, line_count);
    let mut bag = ShapeBag {
        random: SeededRandom::new(1985),
        waiting: Vec::new(),
    };
    let mut recording = Recording {
        panel,
        frames: Vec::new(),
    };
    recording.record(&well, None, &[]);

    while recording.frames.len() < FRAME_BUDGET {
        let shape = bag.next_shape();
        let Some(target) = well.best_target(shape) else {
            break;
        };
        let mut piece = Piece {
            shape,
            turns: 0,
            column: well.column_count(),
            line: (well.line_count - 2) / 2,
        };
        if !well.fits(piece) {
            piece.line = target.line;
            piece.turns = target.turns;
        }
        loop {
            // Steer one step at a time, the way a player would, then fall one cell.
            let steered = if piece.turns != target.turns {
                Piece {
                    turns: piece.turns + 1,
                    ..piece
                }
            } else {
                Piece {
                    line: piece.line + (target.line - piece.line).signum(),
                    ..piece
                }
            };
            if steered != piece && well.fits(steered) {
                piece = steered;
            }
            let fallen = Piece {
                column: piece.column - 1,
                ..piece
            };
            if !well.fits(fallen) {
                break;
            }
            piece = fallen;
            recording.record(&well, Some(piece), &[]);
        }
        if !well.lock(piece) {
            break;
        }
        let full = well.full_columns();
        if !full.is_empty() {
            for flash in 0..FLASH_FRAMES {
                let flashing: &[usize] = if flash % 2 == 0 { &full } else { &[] };
                recording.record(&well, None, flashing);
            }
            well.remove_columns(&full);
        }
        recording.record(&well, None, &[]);
    }

    // Sweep the stack away from the top down, so the loop starts again on an empty well.
    for column in (0..column_count).rev() {
        if well.columns[column].iter().all(Option::is_none) {
            continue;
        }
        recording.record(&well, None, &[column]);
        well.columns[column] = vec![None; line_count];
    }
    for _ in 0..FINAL_PAUSE_FRAMES {
        recording.record(&well, None, &[]);
    }
    recording.frames
}

/// The frames drawn so far.
struct Recording {
    panel: PanelSize,
    frames: Vec<AnimationFrame>,
}

impl Recording {
    fn record(&mut self, well: &Well, piece: Option<Piece>, flashing: &[usize]) {
        self.frames.push(AnimationFrame {
            picture: draw(self.panel, well, piece, flashing),
            duration: FRAME_DURATION,
        });
    }
}

fn draw(panel: PanelSize, well: &Well, piece: Option<Piece>, flashing: &[usize]) -> RgbImage {
    let mut picture = RgbImage::new(u32::from(panel.width), u32::from(panel.height));
    let mut paint = |column: i32, line: i32, color: Rgb<u8>| {
        let left = column as u32 * CELL_SIZE;
        let top = line as u32 * CELL_SIZE;
        for row_offset in 0..CELL_SIZE {
            for column_offset in 0..CELL_SIZE {
                // A lit top-left corner and a shaded bottom-right one read as a raised block.
                let shade = match (column_offset, row_offset) {
                    (0, 0) => 1.0,
                    (1, 1) => 0.5,
                    _ => 0.78,
                };
                let (x, y) = (left + column_offset, top + row_offset);
                if x < picture.width() && y < picture.height() {
                    picture.put_pixel(x, y, scaled(color, shade));
                }
            }
        }
    };
    for column in 0..well.column_count() {
        for line in 0..well.line_count {
            let flashed = flashing.contains(&(column as usize));
            if let Some(color) = well.cell(column, line) {
                paint(
                    column,
                    line,
                    if flashed { Rgb([255, 255, 255]) } else { color },
                );
            }
        }
    }
    if let Some(piece) = piece {
        for (column, line) in piece.cells() {
            if column < well.column_count() {
                paint(column, line, piece.shape.color());
            }
        }
    }
    picture
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_turn_keeps_four_cells_from_the_origin() {
        for shape in Shape::ALL {
            for turns in 0..4 {
                let cells = shape.turned_cells(turns);
                assert_eq!(cells.iter().map(|cell| cell.0).min(), Some(0));
                assert_eq!(cells.iter().map(|cell| cell.1).min(), Some(0));
            }
        }
    }

    #[test]
    fn the_game_clears_lines_and_ends_on_an_empty_well() {
        let panel = PanelSize {
            width: 64,
            height: 16,
        };
        let frames = falling_blocks(panel);
        assert!(frames.len() > 200, "only {} frames", frames.len());
        let flashes = frames
            .iter()
            .filter(|frame| {
                frame
                    .picture
                    .pixels()
                    .any(|pixel| pixel.0 == [255, 255, 255])
            })
            .count();
        assert!(flashes > 0, "no line was ever cleared");
        let last = &frames.last().expect("frames").picture;
        assert!(last.pixels().all(|pixel| pixel.0 == [0, 0, 0]));
    }
}
