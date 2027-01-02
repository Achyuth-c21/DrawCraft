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
    /// Apply the existing per-image resource/length invariant before conversion
    /// or scene insertion, not just on document validation.
    fn dimensions_match(width: u32, height: u32, len: usize) -> bool {
        (1..=8192).contains(&width)
            && (1..=8192).contains(&height)
            && u64::from(width) * u64::from(height) <= 32 * 1024 * 1024
            && u64::from(width) * u64::from(height) * 4 == len as u64
    }

    /// Verify serialized dimensions and actual premultiplied channel invariants.
    pub(super) fn valid(&self) -> bool {
        Self::dimensions_match(self.width, self.height, self.pixels.len())
            && self
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| p[..3].iter().all(|c| *c <= p[3]))
    }

    /// Accept a decoded premultiplied image only when dimensions and storage agree.
    pub fn from_premultiplied(width: u32, height: u32, pixels: Vec<u8>) -> Option<Self> {
        // Public decoded input must obey the same rules as a loaded scene.
        // Invalid premultiplied pixels could otherwise reach the renderer.
        let asset = Self {
            width,
            height,
            pixels: std::sync::Arc::new(pixels),
        };
        asset.valid().then_some(asset)
    }

    /// Convert straight-alpha decoded raster pixels once, not on every render or transform.
    pub fn from_rgba(width: u32, height: u32, mut pixels: Vec<u8>) -> Option<Self> {
        // Reject impossible image sizes and lengths before scanning pixels.
        if !Self::dimensions_match(width, height, pixels.len()) {
            return None;
        }
        for pixel in pixels.as_chunks_mut::<4>().0 {
            let a = u16::from(pixel[3]);
            for channel in &mut pixel[..3] {
                *channel = ((u16::from(*channel) * a + 127) / 255) as u8;
            }
        }
        // Conversion guarantees every color channel is at most alpha, so
        // no redundant full image scan through the premultiplied constructor.
        Some(Self {
            width,
            height,
            pixels: std::sync::Arc::new(pixels),
        })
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

#[cfg(test)]
mod stability_image_validation_tests {
    use super::*;

    /// Premultiplied channels must never exceed alpha; direct constructors
    /// enforce the same image-specific size and pixel invariants as scene validation.
    #[test]
    fn image_constructors_reject_invalid_payloads() {
        assert!(ImageAsset::from_premultiplied(1, 1, vec![255, 0, 0, 1]).is_none());
        assert!(ImageAsset::from_premultiplied(8193, 1, vec![255; 8193 * 4]).is_none());
        assert!(ImageAsset::from_rgba(8193, 1, vec![255; 8193 * 4]).is_none());
        assert!(ImageAsset::from_rgba(1, 1, vec![200, 100, 50, 128]).is_some());
    }

    /// The existing string format decodes exact bytes in place, including a
    /// realistic large payload, and still rejects malformed input.
    #[test]
    fn large_image_hex_decodes_exactly_and_rejects_invalid_pairs() {
        use serde::de::value::{Error, StringDeserializer};
        let hex = "123456fF".repeat(512 * 512);
        let decoded = hex_pixels::deserialize(StringDeserializer::<Error>::new(hex)).unwrap();
        let image =
            ImageAsset::from_premultiplied(512, 512, std::sync::Arc::unwrap_or_clone(decoded))
                .unwrap();
        assert!(
            image
                .pixels()
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| *p == [0x12, 0x34, 0x56, 0xff])
        );
        for invalid in ["0", "xx", "é"] {
            assert!(
                hex_pixels::deserialize(StringDeserializer::<Error>::new(invalid.to_owned()))
                    .is_err()
            );
        }
    }

    #[test]
    fn image_hex_accepts_uppercase_without_changing_bytes() {
        use serde::de::value::{Error, StrDeserializer};
        let decoded = hex_pixels::deserialize(StrDeserializer::<Error>::new("FF0000Ff")).unwrap();
        assert_eq!(decoded.as_slice(), &[255, 0, 0, 255]);
    }
}

/// Lossless packed hex is more compact than a JSON array of decimal byte values.
/// Binary codecs store the original lossless bytes. Human-readable serializers and legacy hex inputs retain their existing compatible representation.
mod hex_pixels {
    use serde::{
        Deserializer, Serializer,
        de::{Error, Visitor},
    };
    use std::sync::Arc;

    pub(super) fn serialize<S: Serializer>(pixels: &Arc<Vec<u8>>, s: S) -> Result<S::Ok, S::Error> {
        if !s.is_human_readable() {
            return s.serialize_bytes(pixels);
        }
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let capacity = pixels
            .len()
            .checked_mul(2)
            .ok_or_else(|| serde::ser::Error::custom("image hex length overflow"))?;
        let mut out = String::new();
        out.try_reserve_exact(capacity)
            .map_err(serde::ser::Error::custom)?;
        for &byte in pixels.iter() {
            out.push(HEX[(byte >> 4) as usize] as char);
            out.push(HEX[(byte & 15) as usize] as char);
        }
        s.serialize_str(&out)
    }

    const MAX_BYTES: usize = 32 * 1024 * 1024 * 4;
    pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Arc<Vec<u8>>, D::Error> {
        struct Pixels;
        impl<'de> Visitor<'de> for Pixels {
            type Value = Arc<Vec<u8>>;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("native image bytes or legacy hexadecimal pixels")
            }
            fn visit_byte_buf<E: Error>(self, pixels: Vec<u8>) -> Result<Self::Value, E> {
                if pixels.len() > MAX_BYTES {
                    return Err(E::custom("invalid image payload length"));
                }
                Ok(Arc::new(pixels))
            }
            fn visit_bytes<E: Error>(self, bytes: &[u8]) -> Result<Self::Value, E> {
                if bytes.len() > MAX_BYTES {
                    return Err(E::custom("invalid image payload length"));
                }
                let mut pixels = Vec::new();
                pixels.try_reserve_exact(bytes.len()).map_err(E::custom)?;
                pixels.extend_from_slice(bytes);
                Ok(Arc::new(pixels))
            }
            fn visit_string<E: Error>(self, hex: String) -> Result<Self::Value, E> {
                decode_hex(hex.into_bytes())
            }
            fn visit_str<E: Error>(self, hex: &str) -> Result<Self::Value, E> {
                if hex.len() > MAX_BYTES * 2 {
                    return Err(E::custom("invalid image payload length"));
                }
                let mut bytes = Vec::new();
                bytes.try_reserve_exact(hex.len()).map_err(E::custom)?;
                bytes.extend_from_slice(hex.as_bytes());
                decode_hex(bytes)
            }
        }
        d.deserialize_any(Pixels)
    }
    fn decode_hex<E: Error>(mut pixels: Vec<u8>) -> Result<Arc<Vec<u8>>, E> {
        // Reuse the deserializer's owned string allocation for legacy v1.
        // Reject odd lengths and oversized input before decoding.
        if !pixels.len().is_multiple_of(2) || pixels.len() > MAX_BYTES * 2 {
            return Err(E::custom("invalid image payload length"));
        }
        let nibble = |b: u8| match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            // Hexadecimal case does not change the stored byte value.
            b'A'..=b'F' => Some(b - b'A' + 10),
            _ => None,
        };
        let decoded_len = pixels.len() / 2;
        for i in 0..decoded_len {
            // Reading two input bytes before writing one earlier byte cannot
            // overwrite any unread pair, including when i == 0.
            let a = nibble(pixels[2 * i]).ok_or_else(|| E::custom("invalid image hex"))?;
            let b = nibble(pixels[2 * i + 1]).ok_or_else(|| E::custom("invalid image hex"))?;
            pixels[i] = a * 16 + b;
        }
        pixels.truncate(decoded_len);
        // Do not keep the larger hexadecimal capacity alive with decoded pixels.
        pixels.shrink_to_fit();
        Ok(Arc::new(pixels))
    }
}
