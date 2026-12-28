//! Decoded image pixels owned by the scene, independent of desktop file selection.

/// A validated premultiplied RGBA image that can be borrowed by the shared renderer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageAsset {
    width: u32,
    height: u32,
    // Undo snapshots share decoded pixels rather than copying full images.
    pixels: std::sync::Arc<Vec<u8>>,
}

impl ImageAsset {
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
