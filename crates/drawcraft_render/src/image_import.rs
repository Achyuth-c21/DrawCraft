//! Local image import, bounded raster decoding and SVG rasterization in the shared renderer.

use drawcraft_scene::{ImageAsset, Shape};
use std::{
    io::{Cursor, Read},
    path::Path,
};
use tiny_skia::{FilterQuality, Pixmap, PixmapPaint, PixmapRef, Transform};

/// The enabled static raster formats plus SVG. Animated imports show the first frame only.
/// TGA may need its filename suffix; DDS supports the decoder's compressed variants,
/// not every DDS container. HDR/EXR are converted to the existing bounded RGBA8
/// scene representation and all formats remain subject to image import limits.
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
    // A FIFO can block at open, before the worker can decode or report an
    // error. Reject non-regular paths before opening, then check the descriptor.
    if !path
        .metadata()
        .map_err(|e| format!("Could not open image: {e}"))?
        .is_file()
    {
        return Err("Not a regular image file".into());
    }
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK);
    }
    let file = options
        .open(path)
        .map_err(|e| format!("Could not open image: {e}"))?;
    if !file
        .metadata()
        .map_err(|e| format!("Could not inspect image: {e}"))?
        .is_file()
    {
        return Err("Not a regular image file".into());
    }
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Could not read image: {e}"))?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err("Image file exceeds the 64 MiB import limit".into());
    }
    decode_image(&bytes, path.extension().and_then(|ext| ext.to_str()))
}

/// Detect actual raster bytes first, then known raster suffixes or the SVG parser.
pub fn decode_image(bytes: &[u8], extension: Option<&str>) -> Result<ImportedImage, String> {
    if bytes.is_empty() || bytes.len() as u64 > MAX_FILE_BYTES {
        return Err("Empty image or file exceeds the import limit".into());
    }
    // Recognized raster signatures win even when the file is named .svg.
    // Actual SVG has no raster format and falls through to its bounded parser.
    let Some(format) = image::guess_format(bytes)
        .ok()
        .or_else(|| extension.and_then(image::ImageFormat::from_extension))
    else {
        // SVG has no fixed raster magic bytes. Let the existing bounded parser
        // validate it even without a suffix; malformed or unsupported data still fails.
        return decode_svg(bytes);
    };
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
    // A self-contained SVG can share the same immutable font catalog. Keep
    // the existing resolver restrictions and parsing policy for every import.
    static FONT_DB: std::sync::OnceLock<std::sync::Arc<resvg::usvg::fontdb::Database>> =
        std::sync::OnceLock::new();
    options.fontdb = FONT_DB
        .get_or_init(|| {
            let mut fonts = resvg::usvg::fontdb::Database::new();
            fonts.load_system_fonts();
            std::sync::Arc::new(fonts)
        })
        .clone();
    let tree = resvg::usvg::Tree::from_data(bytes, &options)
        .map_err(|e| format!("Could not parse SVG: {e}"))?;
    // SVG accepts very large finite f32 dimensions. Widen before multiplying;
    // f32 area overflow previously reduced otherwise valid vector art to 1×1.
    let width = f64::from(tree.size().width());
    let height = f64::from(tree.size().height());
    let scale = 2_f64
        .min(f64::from(MAX_DIMENSION) / width.max(height))
        .min((MAX_PIXELS as f64 / (width * height)).sqrt());
    let scaled = (width * scale, height * scale);
    if scaled.0 < 1. || scaled.1 < 1. {
        // No uniform scale fits at least one pixel on both axes within the
        // allocation budget. Reject rather than stretching the narrow axis.
        return Err("SVG aspect ratio cannot fit the raster import limits".into());
    }
    let w = scaled.0.floor() as u32;
    let h = scaled.1.floor() as u32;
    // Rounding the dimensions must not introduce different x/y scales.
    let scale = (f64::from(w) / width).min(f64::from(h) / height) as f32;
    let mut pixmap = Pixmap::new(w, h).ok_or_else(|| "SVG dimensions are too large".to_string())?;
    resvg::render(
        &tree,
        Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    let asset = ImageAsset::from_premultiplied(w, h, pixmap.take())
        .ok_or_else(|| "Invalid SVG raster pixels".to_string())?;
    Ok(ImportedImage {
        asset,
        logical_width: width,
        logical_height: height,
    })
}

/// Rasterize a display-only copy of an image to fit a graphics backend.
/// The original scene asset and its logical drawing bounds are never changed.
pub fn image_preview(asset: &ImageAsset, max_side: u32) -> Option<Pixmap> {
    let source = PixmapRef::from_bytes(asset.pixels(), asset.width(), asset.height())?;
    let max_side = max_side.max(1);
    let scale = (f64::from(max_side) / f64::from(asset.width().max(asset.height()))).min(1.);
    let w = ((f64::from(asset.width()) * scale).floor() as u32).clamp(1, max_side);
    let h = ((f64::from(asset.height()) * scale).floor() as u32).clamp(1, max_side);
    let mut preview = Pixmap::new(w, h)?;
    // Match the existing premultiplied bilinear composition; the preview
    // will be projected onto the original image's exact world-space bounds.
    let paint = PixmapPaint {
        quality: FilterQuality::Bilinear,
        ..Default::default()
    };
    preview.draw_pixmap(
        0,
        0,
        source,
        &paint,
        Transform::from_scale(
            w as f32 / asset.width() as f32,
            h as f32 / asset.height() as f32,
        ),
        None,
    );
    Some(preview)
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

    /// A user-selected FIFO must fail before the worker blocks opening it.
    #[cfg(unix)]
    #[test]
    fn image_import_rejects_named_pipe() {
        let path =
            std::env::temp_dir().join(format!("drawcraft-image-pipe-{}.png", std::process::id()));
        assert!(
            std::process::Command::new("mkfifo")
                .arg(&path)
                .status()
                .unwrap()
                .success()
        );
        let worker_path = path.clone();
        let (send, receive) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = send.send(load_image(&worker_path));
        });
        let result = receive.recv_timeout(std::time::Duration::from_secs(2));
        // Remove only the test-created pipe, including after a timeout.
        std::fs::remove_file(path).unwrap();
        let error = result
            .expect("image import blocked opening a named pipe")
            .unwrap_err();
        assert!(error.contains("Not a regular image file"), "{error}");
    }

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

    /// Exercise the less common advertised decoders with actual encoded data.
    #[test]
    fn decodes_additional_static_formats() {
        for (format, extension) in [
            (ImageFormat::Tga, "tga"),
            (ImageFormat::Pnm, "pnm"),
            (ImageFormat::Hdr, "hdr"),
            (ImageFormat::Farbfeld, "ff"),
            (ImageFormat::OpenExr, "exr"),
        ] {
            let image = DynamicImage::ImageRgba8(RgbaImage::from_pixel(
                16,
                8,
                image::Rgba([200, 100, 20, 255]),
            ));
            let image = match format {
                ImageFormat::Pnm => DynamicImage::ImageRgb8(image.to_rgb8()),
                ImageFormat::Hdr => DynamicImage::ImageRgb32F(image.to_rgb32f()),
                ImageFormat::OpenExr => DynamicImage::ImageRgba32F(image.to_rgba32f()),
                ImageFormat::Farbfeld => DynamicImage::ImageRgba16(image.to_rgba16()),
                _ => image,
            };
            let mut buffer = Cursor::new(Vec::new());
            image
                .write_to(&mut buffer, format)
                .unwrap_or_else(|e| panic!("{extension} fixture: {e}"));
            let decoded = decode_image(buffer.get_ref(), Some(extension))
                .unwrap_or_else(|e| panic!("{extension}: {e}"));
            assert_eq!((decoded.asset.width(), decoded.asset.height()), (16, 8));
            assert!(decoded.asset.pixels()[0] > 100, "{extension} color");
        }
    }

    /// A minimal valid DDS DXT1/BC1 block has no external source asset or encoder.
    #[test]
    fn decodes_supported_dds_compressed_variant() {
        let mut bytes = b"DDS ".to_vec();
        let mut header = [0_u32; 31];
        header[0] = 124; // DDS_HEADER size
        header[1] = 0x81007; // required dimensions, pixel format, linear size
        header[2] = 4;
        header[3] = 4;
        header[4] = 8; // one compressed 4x4 block
        header[18] = 32; // DDS_PIXELFORMAT size
        header[19] = 4; // FOURCC
        header[20] = u32::from_le_bytes(*b"DXT1");
        header[26] = 0x1000; // texture
        for word in header {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        // First RGB565 color is red; all two-bit pixel indices select it.
        bytes.extend_from_slice(&[0x00, 0xf8, 0, 0, 0, 0, 0, 0]);
        let image = decode_image(&bytes, Some("dds")).unwrap();
        assert_eq!((image.asset.width(), image.asset.height()), (4, 4));
        assert!(
            image
                .asset
                .pixels()
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| *p == [255, 0, 0, 255])
        );
    }

    /// A supported raster signature must take priority over a misleading suffix,
    /// including the special SVG filename path.
    #[test]
    fn raster_signature_takes_priority_over_svg_suffix() {
        let image = DynamicImage::ImageRgba8(RgbaImage::from_pixel(
            3,
            2,
            image::Rgba([200, 100, 20, 255]),
        ));
        let mut buffer = Cursor::new(Vec::new());
        image.write_to(&mut buffer, ImageFormat::Png).unwrap();
        let expected = decode_image(buffer.get_ref(), Some("png")).unwrap();
        let imported = decode_image(buffer.get_ref(), Some("svg")).unwrap();
        assert_eq!(imported.asset, expected.asset);
        assert_eq!((imported.logical_width, imported.logical_height), (3., 2.));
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

    /// The allocation limit must not overflow for a huge vector canvas.
    #[test]
    fn huge_svg_keeps_bounded_aspect() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="100000000000000000000" height="10000000000000000000"/>"#;
        let imported = decode_image(svg, Some("svg")).unwrap();
        assert!(
            imported.asset.width() > 1000,
            "finite vector extent must not collapse to one pixel"
        );
        assert!(
            (f64::from(imported.asset.width()) / f64::from(imported.asset.height()) - 10.).abs()
                < 0.03
        );
        assert!(
            u64::from(imported.asset.width()) * u64::from(imported.asset.height()) <= MAX_PIXELS
        );
    }

    /// An extreme aspect ratio cannot be represented at the raster size limit.
    #[test]
    fn unrepresentable_svg_is_rejected_instead_of_stretched() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16384" height="1"/>"#;
        assert!(decode_image(svg, Some("svg")).is_err());
    }

    /// SVG content remains importable without relying on a filename suffix.
    #[test]
    fn extensionless_svg_imports() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="60" height="40"><rect width="60" height="40" fill="red"/></svg>"#;
        assert!(decode_image(svg, None).is_ok());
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
