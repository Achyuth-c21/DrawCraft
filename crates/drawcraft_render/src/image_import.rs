//! Local image import, bounded raster decoding and SVG rasterization in the shared renderer.

use drawcraft_scene::{ImageAsset, Shape};
use std::{
    fs::File,
    io::{Cursor, Read},
    path::Path,
};
use tiny_skia::{FilterQuality, Pixmap, PixmapPaint, PixmapRef, Transform};

/// The enabled static raster formats plus SVG. Animated imports show the first frame only.
pub const SUPPORTED_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "webp", "svg", "gif", "bmp", "tif", "tiff", "ico", "pnm", "pbm", "pgm",
    "ppm", "pam", "tga", "qoi", "hdr", "ff", "dds", "exr",
];

const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_DIMENSION: u32 = 8192;
const MAX_PIXELS: u64 = 32 * 1024 * 1024;

/// Decoded pixels and preferred image size in canvas points (SVG may rasterize at higher density).
#[derive(Debug)]
pub struct ImportedImage {
    pub asset: ImageAsset,
    pub logical_width: f64,
    pub logical_height: f64,
}

/// Read only the explicitly chosen local file and enforce a size cap before decoding.
pub fn load_image(path: &Path) -> Result<ImportedImage, String> {
    let file = File::open(path).map_err(|e| format!("Could not open image: {e}"))?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Could not read image: {e}"))?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err("Image file exceeds the 64 MiB import limit".into());
    }
    decode_image(&bytes, path.extension().and_then(|ext| ext.to_str()))
}

/// Detect raster formats from their actual bytes; SVG is dispatched through its extension.
pub fn decode_image(bytes: &[u8], extension: Option<&str>) -> Result<ImportedImage, String> {
    if bytes.is_empty() || bytes.len() as u64 > MAX_FILE_BYTES {
        return Err("Empty image or file exceeds the import limit".into());
    }
    if extension.is_some_and(|ext| ext.eq_ignore_ascii_case("svg")) {
        return decode_svg(bytes);
    }
    let format = image::guess_format(bytes)
        .ok()
        .or_else(|| extension.and_then(image::ImageFormat::from_extension))
        .ok_or_else(|| "Unsupported image format".to_string())?;
    let mut reader = image::ImageReader::with_format(Cursor::new(bytes), format);
    // Reject oversized decoded dimensions/allocations before allocating a raster image.
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_DIMENSION);
    limits.max_image_height = Some(MAX_DIMENSION);
    limits.max_alloc = Some(MAX_PIXELS * 4);
    reader.limits(limits);
    let image = reader
        .decode()
        .map_err(|e| format!("Could not decode image: {e}"))?;
    let (width, height) = (image.width(), image.height());
    if u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err("Image exceeds the 32 megapixel import limit".into());
    }
    let asset = ImageAsset::from_rgba(width, height, image.into_rgba8().into_raw())
        .ok_or_else(|| "Invalid decoded image pixels".to_string())?;
    Ok(ImportedImage {
        asset,
        logical_width: f64::from(width),
        logical_height: f64::from(height),
    })
}

/// Render self-contained static SVG with the already-used Tiny-Skia rasterizer.
fn decode_svg(bytes: &[u8]) -> Result<ImportedImage, String> {
    let mut options = resvg::usvg::Options::default();
    // Do not follow external file or network references embedded inside an SVG.
    options.image_href_resolver.resolve_string = Box::new(|_, _| None);
    options.fontdb_mut().load_system_fonts();
    let tree = resvg::usvg::Tree::from_data(bytes, &options)
        .map_err(|e| format!("Could not parse SVG: {e}"))?;
    let width = tree.size().width();
    let height = tree.size().height();
    // Rasterize SVG at two times its natural size where possible, bounded by memory limits.
    let scale = 2_f32
        .min(MAX_DIMENSION as f32 / width.max(height))
        .min((MAX_PIXELS as f32 / (width * height)).sqrt());
    let w = (width * scale).floor().max(1.) as u32;
    let h = (height * scale).floor().max(1.) as u32;
    let mut pixmap = Pixmap::new(w, h).ok_or_else(|| "SVG dimensions are too large".to_string())?;
    resvg::render(
        &tree,
        Transform::from_scale(w as f32 / width, h as f32 / height),
        &mut pixmap.as_mut(),
    );
    let asset = ImageAsset::from_premultiplied(w, h, pixmap.take())
        .ok_or_else(|| "Invalid SVG raster pixels".to_string())?;
    Ok(ImportedImage {
        asset,
        logical_width: f64::from(width),
        logical_height: f64::from(height),
    })
}

/// Composite image pixels using the exact shared bounds, rotation and DPI; transparency survives.
pub(super) fn paint(
    pixmap: &mut Pixmap,
    asset: &ImageAsset,
    shape: Shape,
    density: f32,
    opacity: f32,
) {
    let Some(source) = PixmapRef::from_bytes(asset.pixels(), asset.width(), asset.height()) else {
        return;
    };
    let bounds = shape.bounds;
    let center = bounds.center();
    let transform = Transform::from_scale(
        bounds.width() as f32 / asset.width() as f32,
        bounds.height() as f32 / asset.height() as f32,
    )
    .post_translate(bounds.x0 as f32, bounds.y0 as f32)
    .post_concat(Transform::from_rotate_at(
        shape.angle.to_degrees() as f32,
        center.x as f32,
        center.y as f32,
    ))
    .post_scale(density, density);
    let paint = PixmapPaint {
        quality: FilterQuality::Bilinear,
        // Match vector objects when the eraser marks an image.
        opacity,
        ..Default::default()
    };
    pixmap.draw_pixmap(0, 0, source, &paint, transform, None);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render_shapes;
    use drawcraft_scene::{Point, Rect, Scene};
    use image::{DynamicImage, ImageFormat, RgbaImage};

    /// All common requested raster decoders must interpret real encoded files, not just extensions.
    #[test]
    fn decodes_common_raster_formats() {
        for (format, ext) in [
            (ImageFormat::Png, "png"),
            (ImageFormat::Jpeg, "jpg"),
            (ImageFormat::WebP, "webp"),
            (ImageFormat::Gif, "gif"),
            (ImageFormat::Bmp, "bmp"),
            (ImageFormat::Tiff, "tiff"),
            (ImageFormat::Ico, "ico"),
            (ImageFormat::Qoi, "qoi"),
        ] {
            let image = DynamicImage::ImageRgba8(RgbaImage::from_pixel(
                24,
                16,
                image::Rgba([200, 100, 20, 255]),
            ));
            let mut bytes = Cursor::new(Vec::new());
            // Encode a real in-memory fixture so the test exercises the actual format decoder.
            let image = if format == ImageFormat::Jpeg {
                DynamicImage::ImageRgb8(image.to_rgb8())
            } else {
                image
            };
            image.write_to(&mut bytes, format).unwrap();
            let imported = decode_image(bytes.get_ref(), Some(ext)).unwrap();
            assert_eq!((imported.asset.width(), imported.asset.height()), (24, 16));
            assert_eq!(
                (imported.logical_width, imported.logical_height),
                (24., 16.)
            );
            assert!(imported.asset.pixels()[0] > 160);
        }
        assert!(decode_image(b"not an image", Some("jpg")).is_err());
    }

    /// Static SVG is rendered into transparent color pixels at increased source resolution.
    #[test]
    fn svg_import_and_transparent_canvas_composition() {
        let svg=br##"<svg xmlns="http://www.w3.org/2000/svg" width="60" height="40"><rect x="10" y="10" width="30" height="20" fill="#ff0000"/></svg>"##;
        let imported = decode_image(svg, Some("svg")).unwrap();
        assert_eq!(
            (imported.logical_width, imported.logical_height),
            (60., 40.)
        );
        assert_eq!((imported.asset.width(), imported.asset.height()), (120, 80));
        let mut scene = Scene::default();
        let shape = scene
            .add_image(imported.asset, Rect::new(20., 20., 80., 60.))
            .unwrap();
        let image = render_shapes(&scene, None, None, 120, 100, 1., [32, 33, 36, 255]).unwrap();
        assert_eq!(image.pixel(25, 25).unwrap().alpha(), 0);
        assert!(image.pixel(45, 40).unwrap().red() > 200);
        assert_eq!(image.pixel(45, 40).unwrap().alpha(), 255);
        assert!(scene.shape_at(Point::new(45., 40.)).is_some());
        // Move and rotate the image without changing source data or its scene-local ID.
        scene.set_shape_bounds(shape.id, Rect::new(30., 30., 90., 70.));
        scene.set_shape_angle(shape.id, std::f64::consts::FRAC_PI_2);
        let rotated = render_shapes(
            &scene,
            None,
            Some(shape.id),
            120,
            120,
            1.,
            [32, 33, 36, 255],
        )
        .unwrap();
        assert!(rotated.pixel(60, 45).unwrap().red() > 200);
        assert_eq!(scene.image(shape.id).unwrap().width(), 120);
    }

    /// Invalid or impossible image input does not create a scene object.
    #[test]
    fn rejects_invalid_svg_and_raster() {
        assert!(decode_image(b"<not-svg/>", Some("svg")).is_err());
        assert!(decode_image(&[], None).is_err());
        assert!(decode_image(b"invalid", Some("png")).is_err());
    }
}

#[cfg(test)]
mod image_layer_tests {
    use super::*;
    use crate::{Preview, render_scene};
    use drawcraft_scene::{Rect, Scene, ShapeKind};

    /// Separate cached layers omit the selected image but retain objects on their original sides.
    #[test]
    fn cached_image_layers_preserve_stacking_order() {
        let mut scene = Scene::default();
        scene
            .add_shape(ShapeKind::Rectangle, Rect::new(10., 10., 30., 30.))
            .unwrap();
        let image = scene
            .add_image(
                ImageAsset::from_rgba(1, 1, vec![255, 0, 0, 255]).unwrap(),
                Rect::new(20., 20., 60., 60.),
            )
            .unwrap();
        scene
            .add_shape(ShapeKind::Rectangle, Rect::new(40., 40., 80., 80.))
            .unwrap();
        let color = [32, 33, 36, 255];
        let below = render_scene(
            &scene,
            Some(Preview::InteractionLayer {
                id: image.id,
                above: false,
            }),
            None,
            100,
            100,
            1.,
            color,
        )
        .unwrap();
        let above = render_scene(
            &scene,
            Some(Preview::InteractionLayer {
                id: image.id,
                above: true,
            }),
            None,
            100,
            100,
            1.,
            color,
        )
        .unwrap();
        assert!(below.pixel(10, 20).unwrap().alpha() > 0);
        assert_eq!(below.pixel(40, 50).unwrap().alpha(), 0);
        assert!(above.pixel(40, 50).unwrap().alpha() > 0);
        assert_eq!(above.pixel(10, 20).unwrap().alpha(), 0);
        assert_eq!(below.pixel(35, 35).unwrap().alpha(), 0);
        assert_eq!(above.pixel(35, 35).unwrap().alpha(), 0);
    }
}
