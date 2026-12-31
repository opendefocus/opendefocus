//! Reads the depth channel of an EXR file that also holds the picture. The `image` library reads only the colour.

use anyhow::{Context, Result};
use exr::{
    block::{UncompressedBlock, reader::ChunksReader},
    meta::{MetaData, attribute::SampleType, header::Header},
    prelude::{Vec2, f16},
};
use ndarray::{Array2, s};
use std::io::{BufRead, Seek};

/// Names of the channels that hold depth, the first choice first.
const DEPTH_CHANNELS: [&str; 2] = ["Z", "depth.Z"];
/// Channels that make `Z` the third axis of a vector, such as a position or a normal, and not a depth.
const VECTOR_CHANNELS: [&str; 2] = ["X", "Y"];
/// Channels of the part that the `image` library reads as the picture.
const COLOR_CHANNELS: [&str; 3] = ["R", "G", "B"];

/// The depth that a picture has in its own file.
pub(super) struct ExrDepth {
    /// Name of the channel.
    pub(super) channel: String,
    /// Values of the channel as height x width, unchanged. The size is that of the picture.
    pub(super) values: Array2<f32>,
}

/// A depth channel in a file.
#[derive(Clone, Copy)]
struct Place {
    /// Index of the part of the file.
    part: usize,
    /// Index of the channel in that part.
    channel: usize,
}

/// Returns the index of the channel `name` in `part`.
fn channel_index(part: &Header, name: &str) -> Option<usize> {
    part.channels
        .list
        .iter()
        .position(|channel| channel.name == *name)
}

/// Returns the index of the channel with the depth in `part`.
fn depth_channel(part: &Header) -> Option<usize> {
    if part.deep {
        return None;
    }
    let vector = VECTOR_CHANNELS
        .iter()
        .all(|name| channel_index(part, name).is_some());
    DEPTH_CHANNELS
        .iter()
        .filter(|name| !(vector && **name == DEPTH_CHANNELS[0]))
        .filter_map(|name| channel_index(part, name))
        .find(|&index| part.channels.list[index].sampling == Vec2(1, 1))
}

/// Finds the depth that belongs to the picture: in the same part of the file, or else in another part of the same view.
fn find(parts: &[Header]) -> Option<Place> {
    let picture = parts.iter().position(|part| {
        !part.deep
            && COLOR_CHANNELS
                .iter()
                .all(|name| channel_index(part, name).is_some())
    })?;
    let view = &parts[picture].own_attributes.view_name;
    std::iter::once(picture)
        .chain((0..parts.len()).filter(|&part| part != picture))
        .filter(|&part| parts[part].own_attributes.view_name == *view)
        .find_map(|part| depth_channel(&parts[part]).map(|channel| Place { part, channel }))
}

/// Copies the depth in `block` to `values`, which covers the frame. Pixels outside the frame are skipped.
///
/// # Errors
///
/// Returns an error if the block has fewer samples than its size says.
fn copy_block(
    meta: &MetaData,
    block: &UncompressedBlock,
    place: Place,
    values: &mut Array2<f32>,
) -> exr::error::UnitResult {
    let part = &meta.headers[place.part];
    let frame = part.shared_attributes.display_window.position;
    let stored = part.own_attributes.layer_position;
    let offset = [
        i64::from(stored.x()) - i64::from(frame.x()),
        i64::from(stored.y()) - i64::from(frame.y()),
    ];
    let (height, width) = values.dim();
    for line in block.lines(&part.channels) {
        if line.location.channel != place.channel {
            continue;
        }
        let Vec2(x, y) = line.location.position;
        let Ok(y) = usize::try_from(y as i64 + offset[1]) else {
            continue;
        };
        if y >= height {
            continue;
        }
        let samples: Vec<f32> = match part.channels.list[place.channel].sample_type {
            SampleType::F16 => line
                .read_samples::<f16>()
                .map(|value| value.map(f16::to_f32))
                .collect::<exr::error::Result<_>>()?,
            SampleType::F32 => line
                .read_samples::<f32>()
                .collect::<exr::error::Result<_>>()?,
            SampleType::U32 => line
                .read_samples::<u32>()
                .map(|value| value.map(|value| value as f32))
                .collect::<exr::error::Result<_>>()?,
        };
        let start = x as i64 + offset[0];
        let first = start.clamp(0, width as i64);
        let last = (start + samples.len() as i64).clamp(0, width as i64);
        if first < last {
            values
                .slice_mut(s![y, first as usize..last as usize])
                .iter_mut()
                .zip(&samples[(first - start) as usize..])
                .for_each(|(value, sample)| *value = *sample);
        }
    }
    Ok(())
}

/// Reads the depth from `file`, or returns `None` when it has no channel named `Z` or `depth.Z`.
///
/// Where the file stores nothing the depth is 0, as the colour is there.
///
/// # Errors
///
/// Returns an error if the file is broken or its compression is not supported.
pub(super) fn read(file: impl BufRead + Seek) -> Result<Option<ExrDepth>> {
    let reader = exr::block::read(file, false).context("Could not read the EXR file")?;
    let Some(place) = find(reader.headers()) else {
        return Ok(None);
    };
    let part = &reader.headers()[place.part];
    let channel = part.channels.list[place.channel].name.to_string();
    let size = part.shared_attributes.display_window.size;
    let mut values = Array2::zeros((size.height(), size.width()));
    reader
        .filter_chunks(false, |_, tile, block| {
            block.layer == place.part && tile.is_largest_resolution_level()
        })
        .and_then(|chunks| {
            chunks.decompress_sequential(false, |meta, block| {
                copy_block(meta, &block, place, &mut values)
            })
        })
        .with_context(|| format!("Could not read the channel {channel}"))?;
    Ok(Some(ExrDepth { channel, values }))
}
