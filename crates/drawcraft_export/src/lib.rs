//! Native image export with the shared scene renderer and atomic file replacement.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use drawcraft_render::{RenderViewport, export_bounds, render_scene_view, render_svg_elements};
use drawcraft_scene::{Point, Rect, Scene};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
use tiny_skia::{Color, Pixmap, PixmapPaint, Transform};

/// Formats offered by the approved Export Image dialog. PDF is deferred.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Png,
    Svg,
}
impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Svg => "svg",
        }
    }
}

/// Export-only appearance and metadata, independent of the canvas theme and document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub background: bool,
    pub dark: bool,
    pub embed_scene: bool,
    pub scale: u32,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            background: true,
            dark: false,
            embed_scene: false,
            scale: 1,
        }
    }
}
impl Options {
    fn ink(self) -> [u8; 4] {
        if self.dark {
            [236, 238, 242, 255]
        } else {
            [32, 33, 36, 255]
        }
    }
    fn surface(self) -> [u8; 4] {
        if self.dark {
            [23, 24, 27, 255]
        } else {
            [255, 255, 255, 255]
        }
    }
}
fn bounds(scene: &Scene) -> Result<Rect, String> {
    export_bounds(scene).ok_or_else(|| "Draw something before exporting".into())
}
fn size(rect: Rect, density: f32) -> Result<(u32, u32), String> {
    let w = (rect.width() * f64::from(density)).ceil();
    let h = (rect.height() * f64::from(density)).ceil();
    if !w.is_finite()
        || !h.is_finite()
        || w < 1.
        || h < 1.
        || w * h > 32. * 1024. * 1024.
        || w > 16384.
        || h > 16384.
    {
        return Err("Export is too large. Reduce the scale or drawing extent.".into());
    }
    Ok((w as u32, h as u32))
}
fn raster(scene: &Scene, rect: Rect, density: f32, opts: Options) -> Result<Pixmap, String> {
    let (width, height) = size(rect, density)?;
    let ink = render_scene_view(
        scene,
        None,
        None,
        RenderViewport {
            width,
            height,
            pixels_per_point: density,
            origin: Point::new(rect.x0, rect.y0),
        },
        opts.ink(),
    )
    .ok_or("Unable to render drawing")?;
    if !opts.background {
        return Ok(ink);
    }
    let mut pix = Pixmap::new(width, height).ok_or("Unable to allocate export image")?;
    let [r, g, b, a] = opts.surface();
    pix.fill(Color::from_rgba8(r, g, b, a));
    pix.draw_pixmap(
        0,
        0,
        ink.as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        None,
    );
    Ok(pix)
}

/// Preview fits within the dialog, while file exports retain the selected actual scale.
pub fn preview(
    scene: &Scene,
    opts: Options,
    max_width: u32,
    max_height: u32,
) -> Result<Pixmap, String> {
    let r = bounds(scene)?;
    let wanted = (f64::from(max_width) / r.width())
        .min(f64::from(max_height) / r.height())
        .min(2.);
    let mut density = wanted as f32;
    // The preview's ceil-to-pixels conversion must not exceed the supplied
    // limit because rounding the density to f32 rounded upward.
    if f64::from(density) > wanted {
        density = density.next_down();
    }
    raster(scene, r, density, opts)
}

/// Normalize the exported extension without ever changing the native drawing file.
pub fn export_path(path: &Path, format: Format) -> PathBuf {
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(format.extension()))
    {
        path.with_extension(format.extension())
    } else {
        let mut name = path.as_os_str().to_owned();
        name.push(".");
        name.push(format.extension());
        PathBuf::from(name)
    }
}

/// Encode real PNG or vector SVG; optional embedded metadata contains the full native scene.
pub fn encode(scene: &Scene, format: Format, opts: Options) -> Result<Vec<u8>, String> {
    scene.validate()?;
    if !matches!(opts.scale, 1..=3) {
        return Err("Choose scale 1x, 2x, or 3x".into());
    }
    let r = bounds(scene)?;
    let density = opts.scale as f32;
    let metadata = if opts.embed_scene {
        Some(STANDARD.encode(drawcraft_storage::encode(scene)?))
    } else {
        None
    };
    match format {
        Format::Png => {
            // Only raster export needs the pixel allocation bound.
            let (w, h) = size(r, density)?;
            let pix = raster(scene, r, density, opts)?;
            let rgba = pix
                .pixels()
                .iter()
                .flat_map(|c| {
                    let c = c.demultiply();
                    [c.red(), c.green(), c.blue(), c.alpha()]
                })
                .collect::<Vec<_>>();
            let mut bytes = Vec::new();
            {
                let mut encoder = png::Encoder::new(&mut bytes, w, h);
                encoder.set_color(png::ColorType::Rgba);
                encoder.set_depth(png::BitDepth::Eight);
                if let Some(data) = metadata {
                    encoder
                        .add_text_chunk("DrawCraft".into(), data)
                        .map_err(|e| e.to_string())?;
                }
                let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
                writer.write_image_data(&rgba).map_err(|e| e.to_string())?;
            }
            Ok(bytes)
        }
        Format::Svg => {
            // Vector output writes paths, not a viewport-sized pixel buffer.
            // Reject invalid dimensions but do not impose PNG allocation caps.
            let w = (r.width() * f64::from(density)).ceil();
            let h = (r.height() * f64::from(density)).ceil();
            if !w.is_finite() || !h.is_finite() || w < 1. || h < 1. {
                return Err("Invalid SVG extent".into());
            }
            let mut xml = format!(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{w}\" height=\"{h}\" viewBox=\"{} {} {} {}\">",
                r.x0,
                r.y0,
                r.width(),
                r.height()
            );
            if let Some(data) = metadata {
                xml.push_str(&format!(
                    "<metadata id=\"drawcraft-scene\">{data}</metadata>"
                ));
            }
            if opts.background {
                let [r8, g8, b8, _] = opts.surface();
                xml.push_str(&format!("<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"#{r8:02x}{g8:02x}{b8:02x}\"/>",r.x0,r.y0,r.width(),r.height()));
            }
            xml.push_str(&render_svg_elements(scene, opts.ink())?);
            xml.push_str("</svg>");
            Ok(xml.into_bytes())
        }
    }
}

static TEMP_ID: AtomicU64 = AtomicU64::new(0);
/// Complete the encode before atomically replacing the requested output file.
pub fn save(path: &Path, scene: &Scene, format: Format, opts: Options) -> Result<(), String> {
    // Preserve the desktop exporter's existing overwrite behavior.
    save_image(path, scene, format, opts, true)
}

/// Publish a new image without replacing existing files, even if another process writes first.
pub fn save_new(path: &Path, scene: &Scene, format: Format, opts: Options) -> Result<(), String> {
    // New CLI exports must not overwrite a destination created during image encoding.
    save_image(path, scene, format, opts, false)
}

/// Preserve the existing image encoder and atomic write path for both output policies.
fn save_image(
    path: &Path,
    scene: &Scene,
    format: Format,
    opts: Options,
    replace: bool,
) -> Result<(), String> {
    if path.extension().is_none_or(|e| e != format.extension()) {
        return Err(format!("Choose a .{} file", format.extension()));
    }
    let bytes = encode(scene, format, opts)?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let (temp, mut file) = loop {
        let temp = parent.join(format!(
            ".drawcraft-export-{}-{}.tmp",
            std::process::id(),
            TEMP_ID.fetch_add(1, Ordering::Relaxed)
        ));
        match fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temp)
        {
            Ok(file) => break (temp, file),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    };
    let result = (|| {
        file.write_all(&bytes).map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
        drop(file);
        // Apply the shared publication policy after the encoded image is complete, not before rendering.
        drawcraft_storage::publish_atomic(&temp, path, replace)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use drawcraft_scene::ShapeKind;
    #[test]
    fn png_svg_scale_transparency_and_embedded_scene() {
        let mut scene = Scene::default();
        scene
            .add_shape(ShapeKind::Circle, Rect::new(-20., -10., 60., 40.))
            .unwrap();
        scene
            .add_text(r"Math $\frac{a}{b}$".into(), Rect::new(80., 10., 200., 50.))
            .unwrap();
        let opts = Options {
            background: false,
            scale: 2,
            embed_scene: true,
            ..Default::default()
        };
        let png = encode(&scene, Format::Png, opts).unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(png))
            .read_info()
            .unwrap();
        let mut buf = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut buf).unwrap();
        assert_eq!(buf[3], 0);
        assert!(info.width > 400);
        assert_eq!(
            reader.info().uncompressed_latin1_text[0].keyword,
            "DrawCraft"
        );
        // Embedded export metadata must contain exactly the new native binary document,
        // not merely a named text chunk with obsolete JSON data.
        let native_bytes = drawcraft_storage::encode(&scene).unwrap();
        assert!(native_bytes.starts_with(b"DRAWCB2\0"));
        assert_eq!(
            STANDARD
                .decode(&reader.info().uncompressed_latin1_text[0].text)
                .unwrap(),
            native_bytes
        );
        let xml = String::from_utf8(encode(&scene, Format::Svg, opts).unwrap()).unwrap();
        let metadata = xml
            .split_once("<metadata id=\"drawcraft-scene\">")
            .unwrap()
            .1
            .split_once("</metadata>")
            .unwrap()
            .0;
        // SVG's base64 wrapper preserves the same binary document as PNG.
        assert_eq!(STANDARD.decode(metadata).unwrap(), native_bytes);
        assert!(
            xml.contains("<path") && xml.contains("drawcraft-scene") && !xml.contains("<image")
        );
        assert!(xml.contains("<svg"));
        // Open the resulting vector file with the same independent SVG importer.
        let imported = drawcraft_render::decode_image(xml.as_bytes(), Some("svg")).unwrap();
        // SVG import intentionally supersamples; compare its logical document size.
        assert_eq!(imported.logical_width, f64::from(info.width));
        assert_eq!(imported.logical_height, f64::from(info.height));
        assert!(
            imported
                .asset
                .pixels()
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[3] > 0)
        );

        assert!(encode(&Scene::default(), Format::Png, opts).is_err());
    }
}

#[cfg(test)]
mod stability_export_tests {
    use super::*;
    use drawcraft_scene::{ObjectStyle, ShapeKind};

    /// The exact thick triangle that historically lost 224 top-edge ink pixels
    /// must be fully contained in the computed PNG and shared SVG view bounds.
    #[test]
    fn export_keeps_thick_miter_ink() {
        let mut scene = Scene::default();
        let triangle = scene
            .add_shape(ShapeKind::Triangle, Rect::new(0., 0., 100., 175.))
            .unwrap();
        assert!(scene.set_style(
            triangle.id,
            ObjectStyle {
                width: 32.,
                ..Default::default()
            }
        ));
        let opts = Options {
            background: false,
            ..Default::default()
        };
        for density in [1., 2., 3.] {
            let r = bounds(&scene).unwrap();
            let exported = raster(&scene, r, density, opts).unwrap();
            let expanded = raster(&scene, r.inflate(80., 80.), density, opts).unwrap();
            let nontransparent =
                |pix: &Pixmap| pix.pixels().iter().filter(|p| p.alpha() > 0).count();
            assert_eq!(
                nontransparent(&exported),
                nontransparent(&expanded),
                "density {density}"
            );
        }
    }

    /// A forced desktop overwrite must never rename an output over a symlink.
    #[cfg(unix)]
    #[test]
    fn export_preserves_existing_symbolic_link() {
        let dir = std::env::temp_dir().join(format!(
            "drawcraft-export-link-test-{}-{}",
            std::process::id(),
            TEMP_ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        let target = dir.join("target.png");
        let link = dir.join("out.png");
        fs::write(&target, b"keep").unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let mut scene = Scene::default();
        scene
            .add_shape(ShapeKind::Rectangle, Rect::new(0., 0., 100., 100.))
            .unwrap();
        let result = save(&link, &scene, Format::Png, Options::default());
        let linked = fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink();
        let target_kept = fs::read(&target).unwrap() == b"keep";
        fs::remove_dir_all(dir).unwrap();
        assert!(result.is_err() && linked && target_kept);
    }
}

#[cfg(test)]
mod stability_vector_limits_tests {
    use super::*;

    /// A wide vector-only document does not allocate a pixel buffer. The PNG
    /// resource limit remains, but it should not be imposed on SVG.
    #[test]
    fn wide_vector_export_does_not_inherit_raster_limit() {
        let mut scene = Scene::default();
        scene
            .add_shape(
                drawcraft_scene::ShapeKind::Rectangle,
                Rect::new(0., 0., 20000., 20.),
            )
            .unwrap();
        let opts = Options::default();
        assert!(encode(&scene, Format::Png, opts).is_err());
        let svg = String::from_utf8(encode(&scene, Format::Svg, opts).unwrap()).unwrap();
        assert!(svg.starts_with("<svg") && svg.contains("<path"));
    }
}
