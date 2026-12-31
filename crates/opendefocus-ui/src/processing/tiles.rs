//! Cuts a region into tiles, so that a render at full size stops soon and shows its first parts early.

use opendefocus::datamodel::{IVector4, render::Quality};

/// Longest side of a tile in Unified, on the way to Accurate. A frame of 1920x1080 is one tile: it stops within about
/// 30 ms as a whole, and every cut renders the surroundings of a tile twice.
const UNIFIED_SIDE: i32 = 1920;
/// Longest side of a tile in Accurate, whose gather is slower.
const ACCURATE_SIDE: i32 = 640;
/// Grid of the renderer that the cuts follow, in pixels.
const GRID: i32 = 16;

/// Returns the tiles of `region`, nearest to the pixel `from` first.
///
/// Every tile also reads `padding` pixels around it, so tiles are at least twice that long: smaller ones would mostly
/// render their surroundings.
pub(super) fn tiles(
    region: &IVector4,
    quality: Quality,
    padding: i32,
    from: [i32; 2],
) -> Vec<IVector4> {
    let side = match quality {
        Quality::Unified => UNIFIED_SIDE,
        Quality::Accurate => ACCURATE_SIDE,
    }
    .max(padding.saturating_mul(2));
    let rows = cuts(region.y, region.w, side);
    let columns = cuts(region.x, region.z, side);
    let mut tiles: Vec<IVector4> = rows
        .windows(2)
        .flat_map(|row| {
            columns.windows(2).map(|column| IVector4 {
                x: column[0],
                y: row[0],
                z: column[1],
                w: row[1],
            })
        })
        .collect();
    tiles.sort_by_key(|tile| {
        let x = i64::from(i32::midpoint(tile.x, tile.z) - from[0]);
        let y = i64::from(i32::midpoint(tile.y, tile.w) - from[1]);
        x * x + y * y
    });
    tiles
}

/// Returns where `start..end` is cut into even parts of about `side` at most, with both ends. Cuts lie on [`GRID`].
fn cuts(start: i32, end: i32, side: i32) -> Vec<i32> {
    let length = end - start;
    let parts = (length + side - 1) / side;
    let mut cuts = vec![start];
    for part in 1..parts {
        let cut = start + (i64::from(length) * i64::from(part) / i64::from(parts)) as i32;
        cuts.push(cut / GRID * GRID);
    }
    cuts.push(end);
    cuts.dedup();
    cuts
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Region of a whole frame.
    fn frame(width: i32, height: i32) -> IVector4 {
        IVector4 {
            x: 0,
            y: 0,
            z: width,
            w: height,
        }
    }

    /// Checks that the tiles cover every pixel of a region once, also one that starts off the grid.
    #[test]
    fn tiles_cover_the_region_once() {
        let region = IVector4 {
            x: 13,
            y: 7,
            z: 1931,
            w: 1100,
        };
        let tiles = tiles(&region, Quality::Accurate, 56, [900, 500]);
        assert!(tiles.len() > 1);
        let mut covered = ndarray::Array2::<u8>::zeros((1100, 1931));
        for tile in tiles {
            assert!(tile.x < tile.z && tile.y < tile.w, "{tile:?}");
            covered
                .slice_mut(ndarray::s![tile.y..tile.w, tile.x..tile.z])
                .mapv_inplace(|count| count + 1);
        }
        assert_eq!(
            covered.iter().map(|&count| usize::from(count)).max(),
            Some(1)
        );
        let inside = covered
            .iter()
            .map(|&count| usize::from(count))
            .sum::<usize>();
        assert_eq!(inside, (1931 - 13) * (1100 - 7));
    }

    /// Checks that the tile under the given pixel comes first and the farthest one last.
    #[test]
    fn tiles_start_at_the_given_pixel() {
        let tiles = tiles(&frame(3840, 2160), Quality::Accurate, 56, [3000, 300]);
        let (first, last) = (tiles[0], tiles[tiles.len() - 1]);
        assert!(first.x <= 3000 && first.z > 3000 && first.y <= 300 && first.w > 300);
        assert_eq!((last.x, last.w), (0, 2160));
    }

    /// Checks that Unified renders 1080p as a whole and 4K in four, and that a wide padding gives larger tiles.
    #[test]
    fn tiles_stay_large_enough_to_be_worth_it() {
        let count = |width, height, quality, padding| {
            tiles(&frame(width, height), quality, padding, [0, 0]).len()
        };
        assert_eq!(count(1920, 1080, Quality::Unified, 184), 1);
        assert_eq!(count(3840, 2160, Quality::Unified, 184), 4);
        assert_eq!(count(1920, 1080, Quality::Accurate, 56), 6);
        // Astigmatism reads the whole frame.
        assert_eq!(count(1920, 1080, Quality::Accurate, 1920), 1);
    }
}
