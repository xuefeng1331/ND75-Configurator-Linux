//! The 135×240 screen: RGB565 frames in 4096-byte chunks behind a 256-byte header.

pub const W: usize = 135;
pub const H: usize = 240;
pub const CHUNK: usize = 4096;

/// RGBA pixels to RGB565, low byte first.
pub fn rgb565(rgba: &[u8]) -> Vec<u8> {
    rgba.as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| {
            let v = (p[0] as u16 >> 3) << 11 | (p[1] as u16 >> 2) << 5 | p[2] as u16 >> 3;
            v.to_le_bytes()
        })
        .collect()
}

/// Header (frame count, then one delay byte per frame, rest 0xFF), then the frames; padded with 0xFF.
pub fn screen_chunks(frames: &[Vec<u8>], delays: &[u8]) -> Vec<Box<[u8; CHUNK]>> {
    let mut data = vec![0xFFu8; 256];
    data[0] = frames.len() as u8;
    data[1..=delays.len()].copy_from_slice(delays);
    for f in frames {
        data.extend(rgb565(f));
    }
    data.resize(data.len().next_multiple_of(CHUNK), 0xFF);
    data.chunks(CHUNK).map(|c| Box::new(c.try_into().unwrap())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb565_le() {
        assert_eq!(rgb565(&[255, 0, 0, 255]), [0x00, 0xF8]);
        assert_eq!(rgb565(&[255, 255, 255, 255]), [0xFF, 0xFF]);
        assert_eq!(rgb565(&[8, 4, 8, 255]), [0x21, 0x08]);
        assert_eq!(rgb565(&[0, 0, 0, 255, 255, 0, 0, 255]), [0, 0, 0x00, 0xF8]);
    }

    #[test]
    fn screen_chunking() {
        let black = vec![0u8; W * H * 4].iter().enumerate().map(|(i, _)| if i % 4 == 3 { 255 } else { 0 }).collect::<Vec<u8>>();
        let chunks = screen_chunks(std::slice::from_ref(&black), &[0]);
        assert_eq!(chunks.len(), (64800usize + 256).div_ceil(4096));
        assert_eq!(chunks.len(), 16);
        assert_eq!(chunks[0][0], 1);
        assert_eq!(chunks[0][1], 0);
        assert!(chunks[0][2..256].iter().all(|&b| b == 0xFF));
        assert!(chunks[0][256..].iter().all(|&b| b == 0));
        let data_end = (64800 + 256) % 4096;
        assert!(chunks[15][..data_end].iter().all(|&b| b == 0));
        assert!(chunks[15][data_end..].iter().all(|&b| b == 0xFF));

        let three = screen_chunks(&[black.clone(), black.clone(), black], &[50, 50, 50]);
        assert_eq!(three[0][..4], [3, 50, 50, 50]);
        assert_eq!(three[0][4], 0xFF);
    }
}
