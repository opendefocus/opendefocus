//! Bands of a gather that has to stop soon. They are sized by the pixels that they gather instead of by their rows,
//! because rows without any are free, and a band that grew over those would then meet the others all at once.
use super::{
    SKIPPED_QUADRANTS_SHIFT, SPARSE_TILE, TILE, completion::GROUP_SIDE, validation::GatherGeometry,
};
use glam::IVec4;
use std::time::Duration;

/// Time a band should take. Shorter ones left the GPU idle for a larger share: with 20 ms a bloom in Accurate quality
/// took 50% longer than without short stops, with 30 ms 20%.
const BAND_TIME: Duration = Duration::from_millis(30);
/// Fewest pixels to aim for. A band waits for its slowest pixels, up to 80 ms with coma: bands of 7000 pixels took as
/// long, and a Unified render a third longer.
const MIN_PIXELS: u32 = 49_152;
/// Pixels of the first band of a sampled gather, whose pixels all take about as long.
const FIRST_SAMPLED_PIXELS: u32 = 262_144;
/// Largest growth from one band to the next, since the pixels that follow may take longer than those before.
const GROWTH: f32 = 2.0;

/// Chooses the bands of one gather.
pub(super) struct ShortBands {
    /// Pixels to gather in every group of [`GROUP_SIDE`] rows.
    pixels: Vec<u32>,
    /// Pixels that the next band should gather at most.
    aim: u32,
}

impl ShortBands {
    /// Plans the gather of `pixels` per group of rows, `exact` or sampled.
    pub(super) fn new(pixels: Vec<u32>, exact: bool) -> Self {
        let aim = if exact {
            MIN_PIXELS
        } else {
            FIRST_SAMPLED_PIXELS
        };
        Self { pixels, aim }
    }

    /// Returns the rows of the band that starts at `first_row`: at least one group, and as many as gather
    /// no more than the band should, with the rows without pixels after them.
    pub(super) fn rows(&self, first_row: u32) -> u32 {
        let mut total = 0;
        let groups = self
            .pixels
            .iter()
            .skip((first_row / GROUP_SIDE) as usize)
            .enumerate()
            .take_while(|&(index, &pixels)| {
                total += pixels;
                index == 0 || pixels == 0 || total <= self.aim
            })
            .count();
        groups as u32 * GROUP_SIDE
    }

    /// Notes that the band of `rows` rows from `first_row` took `elapsed`.
    pub(super) fn note(&mut self, first_row: u32, rows: u32, elapsed: Duration) {
        let groups =
            (first_row / GROUP_SIDE) as usize..(first_row + rows).div_ceil(GROUP_SIDE) as usize;
        let gathered: u32 = self.pixels.iter().take(groups.end).skip(groups.start).sum();
        if gathered == 0 {
            return;
        }
        let factor = BAND_TIME.as_secs_f32() / elapsed.as_secs_f32().max(f32::EPSILON);
        self.aim = (gathered as f32 * factor)
            .min(self.aim as f32 * GROWTH)
            .max(MIN_PIXELS as f32) as u32;
    }
}

/// Returns how many pixels the gather of the frame of `geometry` writes in every group of [`GROUP_SIDE`] rows, where its
/// tiles have `classes` and it leaves out what lies outside `process`, in pixels of the frame. Pixels are counted per
/// cell of a workgroup, by the pixel in its middle.
pub(super) fn gathered_per_group(
    classes: &[u32],
    geometry: &GatherGeometry,
    process: Option<IVec4>,
) -> Vec<u32> {
    let centers = |side: u32| {
        (0..side)
            .step_by(GROUP_SIDE as usize)
            .map(move |start| (start + GROUP_SIDE / 2).min(side - 1))
    };
    let half = TILE / 2;
    centers(geometry.height)
        .map(|y| {
            centers(geometry.width)
                .filter(|&x| {
                    process.is_none_or(|process| {
                        let reach = GROUP_SIDE as i32 / 2;
                        let (x, y) = (x as i32, y as i32);
                        x + reach > process.x
                            && x - reach < process.z
                            && y + reach > process.y
                            && y - reach < process.w
                    })
                })
                .map(|x| {
                    let column = (x + geometry.tile_origin.x) as usize;
                    let row = (y + geometry.tile_origin.y) as usize;
                    let tile = row / TILE * geometry.tiles_x as usize + column / TILE;
                    let mask = classes
                        .get(tile)
                        .map_or(0, |class| class >> SKIPPED_QUADRANTS_SHIFT);
                    let quadrant = row % TILE / half * 2 + column % TILE / half;
                    match mask {
                        mask if mask & (1 << quadrant) != 0 => 0,
                        mask if mask & SPARSE_TILE != 0 => GROUP_SIDE * GROUP_SIDE / 4,
                        _ => GROUP_SIDE * GROUP_SIDE,
                    }
                })
                .sum()
        })
        .collect()
}

/// Tests of the bands.
#[cfg(test)]
mod tests {
    use super::*;

    /// Verifies that the bands follow the pixels: rows without any come along, and a full group is a band of its own.
    #[test]
    fn test_bands_hold_a_bounded_number_of_pixels() {
        let half = MIN_PIXELS / 2;
        let bands = ShortBands::new(vec![0, 0, half, half, 0, 1, MIN_PIXELS * 9, 0], true);
        let mut starts = vec![0];
        while starts[starts.len() - 1] < 8 * GROUP_SIDE {
            let start = starts[starts.len() - 1];
            starts.push(start + bands.rows(start));
        }
        assert_eq!(starts, [0, 5, 6, 8].map(|group| group * GROUP_SIDE));
    }

    /// Verifies that bands aim for the wanted time, grow slowly, never get too small and ignore rows without pixels.
    #[test]
    fn test_bands_follow_the_time_of_the_last_one() {
        let mut bands = ShortBands::new(vec![0, FIRST_SAMPLED_PIXELS, 1000], false);
        bands.note(GROUP_SIDE, GROUP_SIDE, BAND_TIME * 2);
        assert_eq!(bands.aim, FIRST_SAMPLED_PIXELS / 2);
        bands.note(0, GROUP_SIDE, Duration::ZERO);
        assert_eq!(bands.aim, FIRST_SAMPLED_PIXELS / 2);
        bands.note(GROUP_SIDE, GROUP_SIDE, Duration::ZERO);
        assert_eq!(bands.aim, FIRST_SAMPLED_PIXELS);
        bands.note(GROUP_SIDE, GROUP_SIDE, BAND_TIME * 100);
        assert_eq!(bands.aim, MIN_PIXELS);
    }

    /// Verifies that skipped quadrants, sparse tiles and pixels outside the wanted region do not count.
    #[test]
    fn test_only_gathered_pixels_count() {
        let geometry = GatherGeometry {
            width: 32,
            height: 16,
            tiles_x: 2,
            tiles_y: 1,
            tile_origin: glam::UVec2::ZERO,
            output_size: 0,
            max_storage: 0,
        };
        let classes = [
            0b0010 << SKIPPED_QUADRANTS_SHIFT,
            SPARSE_TILE << SKIPPED_QUADRANTS_SHIFT,
        ];
        let count = |process| gathered_per_group(&classes, &geometry, process);
        assert_eq!(count(None), [64 + 32, 128 + 32]);
        assert_eq!(count(Some(IVec4::new(0, 9, 5, 16))), [0, 64]);
    }
}
