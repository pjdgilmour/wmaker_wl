// SPDX-License-Identifier: LGPL-2.0-or-later
// Flip: Copyright (c) 2014-2021 Window Maker Team
// Rotate: Copyright (c) 2000-2003 Alfredo K. Kojima
//! Out-of-place reflections and clockwise quarter turns of packed RGB/RGBA pixels.
#![forbid(unsafe_code)]

/// Return 1 on success. Invalid dimensions, lengths, channels or modes return
/// 0 without modifying the destination. The height follows from the stride.
/// The caller swaps width and height for 90 and 270 degrees.
pub fn wr_transform(src: &[u8], dst: &mut [u8], width: u32, channels: u32, mode: u32) -> u32 {
    if !(1..=20000).contains(&width) || src.len() != dst.len() {
        return 0;
    }
    match channels {
        3 => transform::<3>(src, dst, width as usize, mode),
        4 => transform::<4>(src, dst, width as usize, mode),
        _ => 0,
    }
}

fn transform<const N: usize>(src: &[u8], dst: &mut [u8], width: usize, mode: u32) -> u32 {
    let stride = width * N;
    let height = src.len() / stride;
    if !(1..=20000).contains(&height) || !src.len().is_multiple_of(stride) {
        return 0;
    }
    let (pixels, _) = src.as_chunks::<N>();
    let (output, _) = dst.as_chunks_mut::<N>();
    match mode {
        1 => {
            for (line, result) in pixels
                .chunks_exact(width)
                .zip(output.chunks_exact_mut(width))
            {
                for (from, to) in line.iter().zip(result.iter_mut().rev()) {
                    *to = *from;
                }
            }
        }
        2 => {
            for (line, result) in src
                .chunks_exact(stride)
                .zip(dst.chunks_exact_mut(stride).rev())
            {
                result.copy_from_slice(line);
            }
        }
        180 => {
            for (from, to) in pixels.iter().zip(output.iter_mut().rev()) {
                *to = *from;
            }
        }
        90 | 270 => {
            for (row, line) in pixels.chunks_exact(width).enumerate() {
                // A source row becomes a column. Reverse destination columns
                // for a clockwise turn and source pixels for the inverse.
                if mode == 90 {
                    let column = output
                        .iter_mut()
                        .skip(height - 1 - row)
                        .step_by(height.max(1));
                    for (from, to) in line.iter().zip(column) {
                        *to = *from;
                    }
                } else {
                    let column = output.iter_mut().skip(row).step_by(height.max(1));
                    for (from, to) in line.iter().rev().zip(column) {
                        *to = *from;
                    }
                }
            }
        }
        _ => return 0,
    }
    1
}

#[cfg(test)]
mod tests {
    use super::wr_transform;

    #[test]
    fn asymmetric_pixels_keep_their_channels() {
        for channels in [3, 4] {
            let fill = |order: &[u8]| {
                order
                    .iter()
                    .flat_map(|id| (0..channels).map(move |component| id * 10 + component as u8))
                    .collect::<Vec<_>>()
            };
            let src = fill(&[1, 2, 3, 4, 5, 6]);
            for (mode, order) in [
                (1, [3, 2, 1, 6, 5, 4]),
                (2, [4, 5, 6, 1, 2, 3]),
                (90, [4, 1, 5, 2, 6, 3]),
                (180, [6, 5, 4, 3, 2, 1]),
                (270, [3, 6, 2, 5, 1, 4]),
            ] {
                let mut dst = vec![0; src.len()];
                assert_eq!(wr_transform(&src, &mut dst, 3, channels, mode), 1);
                assert_eq!(dst, fill(&order));
            }
        }
    }

    #[test]
    fn invalid_input_preserves_destination() {
        let mut dst = [7; 12];
        for (length, width, channels, mode) in [
            (9, 1, 3, 1),
            (12, 0, 3, 2),
            (12, 5, 3, 180),
            (12, 1, 2, 270),
            (12, 1, 4, 0),
            (12, u32::MAX, 4, 90),
        ] {
            assert_eq!(
                wr_transform(&[1; 12][..length], &mut dst, width, channels, mode),
                0
            );
            assert_eq!(dst, [7; 12]);
        }
    }

    #[test]
    fn boundary_axes_and_inverse_turns() {
        let src: Vec<u8> = (0..80000).map(|n| n as u8).collect();
        let mut rotated = vec![0; src.len()];
        let mut restored = rotated.clone();
        assert_eq!(wr_transform(&src, &mut rotated, 1, 4, 90), 1);
        assert_eq!(wr_transform(&rotated, &mut restored, 20000, 4, 270), 1);
        assert_eq!(restored, src);
        assert_eq!(wr_transform(&[1; 80004], &mut [0; 80004], 1, 4, 180), 0);
    }
}
