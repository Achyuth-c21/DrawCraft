//! Decoded image pixels owned by the scene, independent of desktop file selection.

/// A validated premultiplied RGBA image that can be borrowed by the shared renderer.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ImageAsset {
    width: u32,
    height: u32,
    // Undo snapshots share decoded pixels rather than copying full images.
    #[serde(with = "hex_pixels")]
    pixels: std::sync::Arc<Vec<u8>>,
}

impl ImageAsset {
    /// Verify the serialized payload agrees exactly with its declared dimensions.
    pub(super) fn valid(&self) -> bool {
        self.width > 0
            && self.height > 0
            && self.width <= 8192
            && self.height <= 8192
            && u64::from(self.width) * u64::from(self.height) <= 32 * 1024 * 1024
            && u64::from(self.width) * u64::from(self.height) * 4 == self.pixels.len() as u64
            && self
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| p[..3].iter().all(|c| *c <= p[3]))
    }

    /// Accept a decoded premultiplied image only when dimensions and storage agree.
    pub fn from_premultiplied(width: u32, height: u32, pixels: Vec<u8>) -> Option<Self> {
        let count = (width as usize)
            .checked_mul(height as usize)?
            .checked_mul(4)?;
        if width == 0 || height == 0 || pixels.len() != count {
            return None;
        }
        Some(Self {
            width,
            height,
            pixels: std::sync::Arc::new(pixels),
        })
    }

    /// Convert straight-alpha decoded raster pixels once, not on every render or transform.
    pub fn from_rgba(width: u32, height: u32, mut pixels: Vec<u8>) -> Option<Self> {
        // Each four-byte channel array is one pixel; length validation occurs in the constructor.
        for pixel in pixels.as_chunks_mut::<4>().0 {
            let a = u16::from(pixel[3]);
            for channel in &mut pixel[..3] {
                *channel = ((u16::from(*channel) * a + 127) / 255) as u8;
            }
        }
        Self::from_premultiplied(width, height, pixels)
    }

    /// Pixel dimensions are independent of the shape's transformable canvas bounds.
    pub fn width(&self) -> u32 {
        self.width
    }
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Borrow pixel storage directly, avoiding a copy on each canvas redraw.
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Validate dimensions and premultiply transparent pixels before shared rendering.
    #[test]
    fn validates_and_premultiplies_pixels() {
        assert!(ImageAsset::from_rgba(0, 1, vec![]).is_none());
        assert!(ImageAsset::from_rgba(2, 2, vec![0; 4]).is_none());
        let asset = ImageAsset::from_rgba(1, 1, vec![200, 100, 50, 128]).unwrap();
        assert_eq!(asset.pixels(), &[100, 50, 25, 128]);
    }
}

/// Lossless packed hex is more compact than a JSON array of decimal byte values.
/// Keep the existing lossless pixel representation independent of the native document codec.
mod hex_pixels {
    use serde::{Deserialize, Deserializer, Serializer, de::Error};
    use std::sync::Arc;

    pub(super) fn serialize<S: Serializer>(pixels: &Arc<Vec<u8>>, s: S) -> Result<S::Ok, S::Error> {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut out = String::with_capacity(pixels.len() * 2);
        for &byte in pixels.iter() {
            out.push(HEX[(byte >> 4) as usize] as char);
            out.push(HEX[(byte & 15) as usize] as char);
        }
        s.serialize_str(&out)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Arc<Vec<u8>>, D::Error> {
        let text = String::deserialize(d)?;
        // Reject odd lengths and oversized input without allocating decoded bytes.
        if text.len() % 2 != 0 || text.len() > 32 * 1024 * 1024 * 8 {
            return Err(D::Error::custom("invalid image payload length"));
        }
        let nibble = |b: u8| match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            _ => None,
        };
        let mut pixels = Vec::with_capacity(text.len() / 2);
        for p in text.as_bytes().as_chunks::<2>().0 {
            let a = nibble(p[0]).ok_or_else(|| D::Error::custom("invalid image hex"))?;
            let b = nibble(p[1]).ok_or_else(|| D::Error::custom("invalid image hex"))?;
            pixels.push(a * 16 + b);
        }
        Ok(Arc::new(pixels))
    }
}
