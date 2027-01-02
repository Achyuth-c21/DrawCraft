//! Shared rectangular table content, incremental layout, and hit testing.

use crate::{Point, Rect, Shape, transform};

/// Text measurement is supplied by the shared layout renderer, keeping the scene UI-independent.
/// Grid edges resize one track. Leading borders adjust the first track with its far edge fixed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Divider {
    Column(usize),
    Row(usize),
    Left,
    Top,
}

/// Separate a manually chosen baseline from the effective size needed by content.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
struct Track {
    base: f64,
    size: f64,
    fixed: bool,
}

/// Cache the natural and wrapped metrics so editing one cell does not reshape the entire grid.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
struct Cell {
    text: String,
    natural: Option<(f64, f64)>,
    wrapped: Option<(f64, f64)>, // (available content width, measured height)
}

/// One table object owns all cells and track geometry in logical canvas points.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Table {
    rows: Vec<Track>,
    columns: Vec<Track>,
    cells: Vec<Cell>,
}

impl Table {
    pub const MAX_DIMENSION: usize = 50;
    pub const DEFAULT_ROWS: usize = 3;
    pub const DEFAULT_COLUMNS: usize = 3;
    /// Insets are shared by measurement, editor, and renderer.
    pub const PADDING: f64 = 4.;
    /// Minimum sizes keep dividers and text usable.
    pub const MIN_COLUMN: f64 = 28.;
    pub const MIN_ROW: f64 = 32.;
    /// A wide logical hit zone is much easier to catch than the two-point painted grid line.
    const DIVIDER_HIT_RADIUS: f64 = 11.;

    /// Validate saved dimensions and cached measurements before using cell indices.
    pub(super) fn valid(&self) -> bool {
        let rows = self.rows.len();
        let cols = self.columns.len();
        if !(1..=Self::MAX_DIMENSION).contains(&rows)
            || !(1..=Self::MAX_DIMENSION).contains(&cols)
            || self.cells.len() != rows * cols
        {
            return false;
        }
        // Saved manual baselines and content-derived sizes must be positive and finite.
        let tracks_valid = |tracks: &[Track], min: f64| {
            tracks.iter().all(|t| {
                t.base.is_finite() && t.size.is_finite() && t.base >= min && t.size >= t.base
            })
        };
        let valid_metrics = |m: Option<(f64, f64)>| {
            m.is_none_or(|(w, h)| w.is_finite() && h.is_finite() && w >= 0. && h >= 0.)
        };
        tracks_valid(&self.rows, Self::MIN_ROW)
            && tracks_valid(&self.columns, Self::MIN_COLUMN)
            && self
                .cells
                .iter()
                .all(|c| valid_metrics(c.natural) && valid_metrics(c.wrapped))
            && self.dimensions().0.is_finite()
            && self.dimensions().1.is_finite()
    }

    /// Build a valid rectangular grid; dimensions are initialized at insertion.
    pub fn new(rows: usize, columns: usize) -> Option<Self> {
        if !(1..=Self::MAX_DIMENSION).contains(&rows)
            || !(1..=Self::MAX_DIMENSION).contains(&columns)
        {
            return None;
        }
        Some(Self {
            rows: vec![
                Track {
                    base: 35.,
                    size: 35.,
                    fixed: false
                };
                rows
            ],
            columns: vec![
                Track {
                    base: 80.,
                    size: 80.,
                    fixed: false
                };
                columns
            ],
            cells: vec![Cell::default(); rows * columns],
        })
    }

    /// Match the initial user-drawn extent without introducing manual width locks.
    pub fn initialize(&mut self, bounds: Rect) {
        let w = (bounds.width() / self.columns() as f64).max(Self::MIN_COLUMN);
        let h = (bounds.height() / self.rows() as f64).max(Self::MIN_ROW);
        self.columns.fill(Track {
            base: w,
            size: w,
            fixed: false,
        });
        self.rows.fill(Track {
            base: h,
            size: h,
            fixed: false,
        });
    }

    pub fn rows(&self) -> usize {
        self.rows.len()
    }
    pub fn columns(&self) -> usize {
        self.columns.len()
    }
    /// Resize the grid by appending/removing trailing tracks while preserving retained cell data.
    pub fn set_dimensions(
        &mut self,
        rows: usize,
        columns: usize,
        measure: impl Fn(&str, Option<f64>) -> (f64, f64) + Copy,
    ) -> bool {
        if !(1..=Self::MAX_DIMENSION).contains(&rows)
            || !(1..=Self::MAX_DIMENSION).contains(&columns)
            || (rows == self.rows() && columns == self.columns())
        {
            return false;
        }
        let old_columns = self.columns();
        let old_rows = self.rows();
        let mut cells = vec![Cell::default(); rows * columns];
        for row in 0..rows.min(old_rows) {
            for col in 0..columns.min(old_columns) {
                cells[row * columns + col] = self.cells[row * old_columns + col].clone();
            }
        }
        let row = *self.rows.last().unwrap();
        let col = *self.columns.last().unwrap();
        self.rows.resize(
            rows,
            Track {
                size: row.base,
                ..row
            },
        );
        self.columns.resize(
            columns,
            Track {
                size: col.base,
                ..col
            },
        );
        self.cells = cells;
        for col in 0..columns {
            self.reflow_column(col, measure);
        }
        true
    }

    /// A manually constrained column wraps until new typing needs further horizontal space.
    pub fn column_wraps(&self, col: usize) -> bool {
        self.columns.get(col).is_some_and(|track| track.fixed)
    }
    fn index(&self, row: usize, col: usize) -> Option<usize> {
        (row < self.rows() && col < self.columns()).then_some(row * self.columns() + col)
    }

    /// Borrow Unicode content without copying it.
    pub fn cell(&self, row: usize, col: usize) -> Option<&str> {
        self.cells
            .get(self.index(row, col)?)
            .map(|c| c.text.as_str())
    }

    /// Store changed content and invalidate only that cell's measurements.
    pub fn set_cell(&mut self, row: usize, col: usize, text: String) -> bool {
        let Some(i) = self.index(row, col) else {
            return false;
        };
        if self.cells[i].text == text {
            return false;
        }
        self.cells[i] = Cell {
            text,
            ..Cell::default()
        };
        true
    }

    /// Text edits remeasure the affected column and recompute affected row heights.
    pub fn edit(
        &mut self,
        row: usize,
        col: usize,
        text: String,
        measure: impl Fn(&str, Option<f64>) -> (f64, f64) + Copy,
    ) -> bool {
        let Some(index) = self.index(row, col) else {
            return false;
        };
        if self.cells[index].text == text {
            return false;
        }
        // A manual width is a baseline, not a permanent ban on future typing growth.
        // Only a growing line reopens horizontal expansion; deletion/newlines still reflow at the chosen width.
        let previous = self.cells[index].natural.unwrap_or_else(|| {
            if self.cells[index].text.is_empty() {
                (0., 0.)
            } else {
                measure(&self.cells[index].text, None)
            }
        });
        let natural = if text.is_empty() {
            (0., 0.)
        } else {
            measure(&text, None)
        };
        self.set_cell(row, col, text);
        self.cells[index].natural = Some(natural);
        let track = &mut self.columns[col];
        if track.fixed && natural.0 > previous.0 && natural.0 + Self::PADDING * 2. > track.size {
            track.fixed = false;
        }
        self.reflow_column(col, measure);
        true
    }

    /// Resize one column explicitly; its content wraps to this width.
    pub fn resize_column(
        &mut self,
        col: usize,
        width: f64,
        measure: impl Fn(&str, Option<f64>) -> (f64, f64) + Copy,
    ) -> bool {
        let Some(track) = self.columns.get_mut(col) else {
            return false;
        };
        if !width.is_finite() {
            return false;
        }
        let width = width.max(Self::MIN_COLUMN);
        if track.fixed && track.base == width {
            return false;
        }
        track.base = width;
        track.fixed = true;
        self.reflow_column(col, measure);
        true
    }

    /// Adjust the row's minimum height. Content can still grow beyond it.
    pub fn resize_row(&mut self, row: usize, height: f64) -> bool {
        let Some(track) = self.rows.get_mut(row) else {
            return false;
        };
        if !height.is_finite() {
            return false;
        }
        let height = height.max(Self::MIN_ROW);
        if track.base == height {
            return false;
        }
        track.base = height;
        self.reflow_row(row);
        true
    }

    /// Recompute width only from this column's cells; never let a short edit erase another cell's required width.
    fn reflow_column(
        &mut self,
        col: usize,
        measure: impl Fn(&str, Option<f64>) -> (f64, f64) + Copy,
    ) {
        let stride = self.columns();
        let padding = Self::PADDING * 2.;
        let mut natural_width = self.columns[col].base;
        for cell in self.cells.iter_mut().skip(col).step_by(stride) {
            let natural = *cell.natural.get_or_insert_with(|| {
                if cell.text.is_empty() {
                    (0., 0.)
                } else {
                    measure(&cell.text, None)
                }
            });
            natural_width = natural_width.max(natural.0 + padding);
        }
        let track = &mut self.columns[col];
        track.size = if track.fixed {
            track.base
        } else {
            natural_width
        };
        let available = (track.size - padding).max(1.);
        for cell in self.cells.iter_mut().skip(col).step_by(stride) {
            if cell.wrapped.is_some_and(|(width, _)| width == available) {
                continue;
            }
            let (natural, height) = cell.natural.unwrap_or_default();
            let height = if natural <= available || cell.text.is_empty() {
                height
            } else {
                measure(&cell.text, Some(available)).1
            };
            cell.wrapped = Some((available, height));
        }
        // Every row uses its tallest cell, not the height left by the previous edit.
        for row in 0..self.rows() {
            self.reflow_row(row);
        }
    }

    fn reflow_row(&mut self, row: usize) {
        let stride = self.columns();
        let height = self.cells[row * stride..(row + 1) * stride]
            .iter()
            .filter_map(|c| c.wrapped.map(|(_, h)| h + Self::PADDING * 2.))
            .fold(self.rows[row].base, f64::max);
        self.rows[row].size = height;
    }

    /// Set a new outer extent using the original track sizes captured at drag start.
    /// Width changes explicitly constrain columns; height changes set the minimum row sizes.
    pub fn fit_extent(
        &mut self,
        original: &Self,
        width: f64,
        height: f64,
        measure: impl Fn(&str, Option<f64>) -> (f64, f64) + Copy,
    ) {
        let (ow, oh) = original.dimensions();
        if (width - ow).abs() > 0.001 {
            for col in 0..self.columns() {
                let source = original.columns[col];
                let new_width = (source.size * width / ow).max(Self::MIN_COLUMN);
                // Enlarging the outer table should not silently force untouched columns to wrap.
                if source.fixed || width < ow {
                    self.resize_column(col, new_width, measure);
                } else {
                    let track = &mut self.columns[col];
                    if track.base != new_width || track.fixed {
                        track.base = new_width;
                        track.fixed = false;
                        self.reflow_column(col, measure);
                    }
                }
            }
        } else {
            for col in 0..self.columns() {
                let old = original.columns[col];
                if self.columns[col].base != old.base || self.columns[col].fixed != old.fixed {
                    self.columns[col] = old;
                    self.reflow_column(col, measure);
                }
            }
        }
        for row in 0..self.rows() {
            let base = if (height - oh).abs() > 0.001 {
                original.rows[row].size * height / oh
            } else {
                original.rows[row].base
            };
            self.resize_row(row, base);
        }
    }

    /// Effective logical table extent, not a second independent geometry calculation.
    pub fn dimensions(&self) -> (f64, f64) {
        (
            self.columns.iter().map(|t| t.size).sum(),
            self.rows.iter().map(|t| t.size).sum(),
        )
    }
    pub fn divider_size(&self, d: Divider) -> f64 {
        match d {
            Divider::Column(i) => self.columns[i].size,
            Divider::Row(i) => self.rows[i].size,
            Divider::Left => self.columns[0].size,
            Divider::Top => self.rows[0].size,
        }
    }

    fn span(tracks: &[Track], index: usize, origin: f64, extent: f64) -> (f64, f64) {
        let sum = tracks.iter().map(|t| t.size).sum::<f64>();
        let before = tracks[..index].iter().map(|t| t.size).sum::<f64>();
        (
            origin + before * extent / sum,
            origin + (before + tracks[index].size) * extent / sum,
        )
    }

    /// Compute the exact same cell rectangle for hit testing, editing, and rasterization.
    pub fn cell_bounds(&self, bounds: Rect, row: usize, col: usize) -> Option<Rect> {
        self.index(row, col)?;
        let (x0, x1) = Self::span(&self.columns, col, bounds.x0, bounds.width());
        let (y0, y1) = Self::span(&self.rows, row, bounds.y0, bounds.height());
        Some(Rect::new(x0, y0, x1, y1))
    }

    /// Resolve a point in the rotated table into the row and column.
    pub fn cell_at(&self, shape: Shape, point: Point) -> Option<(usize, usize)> {
        let p = transform::rotate_point(point, shape.bounds.center(), -shape.angle);
        if !p.is_finite() || !shape.bounds.contains(p) {
            return None;
        }
        let col = (0..self.columns()).find(|&c| {
            self.cell_bounds(shape.bounds, 0, c)
                .is_some_and(|b| p.x <= b.x1)
        })?;
        let row = (0..self.rows()).find(|&r| {
            self.cell_bounds(shape.bounds, r, 0)
                .is_some_and(|b| p.y <= b.y1)
        })?;
        Some((row, col))
    }

    /// Endpoints for the hovered divider, transformed into the world coordinate system.
    pub fn divider_segment(&self, shape: Shape, divider: Divider) -> Option<[Point; 2]> {
        let b = shape.bounds;
        let (a, z) = match divider {
            Divider::Left => (Point::new(b.x0, b.y0), Point::new(b.x0, b.y1)),
            Divider::Top => (Point::new(b.x0, b.y0), Point::new(b.x1, b.y0)),
            Divider::Column(col) => {
                let x = self.cell_bounds(b, 0, col)?.x1;
                (Point::new(x, b.y0), Point::new(x, b.y1))
            }
            Divider::Row(row) => {
                let y = self.cell_bounds(b, row, 0)?.y1;
                (Point::new(b.x0, y), Point::new(b.x1, y))
            }
        };
        Some([a, z].map(|p| transform::rotate_point(p, b.center(), shape.angle)))
    }

    /// Hit both inner and outer grid lines; the thin outside margin also covers the selection outline.
    pub fn divider_at(
        &self,
        shape: Shape,
        point: Point,
        metrics: transform::SelectionMetrics,
    ) -> Option<Divider> {
        let b = shape.bounds;
        let p = transform::rotate_point(point, b.center(), -shape.angle);
        // Convert both padding and divider radius from logical screen points.
        // A fixed world radius swallowed cell/blank-space clicks at high zoom.
        let padding = metrics.world_size(5.);
        if !b.inflate(padding, padding).contains(p) {
            return None;
        }
        let mut nearest = None;
        let mut tolerance = metrics.world_size(Self::DIVIDER_HIT_RADIUS);
        let mut consider = |d: Divider, distance: f64| {
            if distance < tolerance {
                tolerance = distance;
                nearest = Some(d);
            }
        };
        // Outer left/top affect the first track. Right/bottom use the last trailing divider.
        consider(Divider::Left, (p.x - b.x0).abs());
        for col in 0..self.columns() {
            consider(
                Divider::Column(col),
                (p.x - self.cell_bounds(b, 0, col)?.x1).abs(),
            );
        }
        consider(Divider::Top, (p.y - b.y0).abs());
        for row in 0..self.rows() {
            consider(
                Divider::Row(row),
                (p.y - self.cell_bounds(b, row, 0)?.y1).abs(),
            );
        }
        nearest
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Scene, ShapeKind};

    /// Deterministic metrics make it possible to check layout independently of fonts or UI.
    fn measure(text: &str, width: Option<f64>) -> (f64, f64) {
        let natural = text
            .lines()
            .map(|line| line.chars().count() as f64 * 10.)
            .fold(0., f64::max);
        let height = text
            .split('\n')
            .map(|line| {
                width.map_or(1., |w| {
                    (line.chars().count() as f64 * 10. / w).ceil().max(1.)
                }) * 20.
            })
            .sum();
        (width.map_or(natural, |w| natural.min(w)), height)
    }

    #[test]
    fn content_grows_and_shrinks_and_manual_column_wraps() {
        let mut t = Table::new(2, 2).unwrap();
        t.initialize(Rect::new(0., 0., 160., 64.));
        let original = t.dimensions();
        assert!(t.edit(0, 0, "abcdefghijklmnop".into(), measure));
        let grown = t.dimensions();
        assert!(grown.0 > original.0);
        assert!(t.edit(1, 0, "abcdefghijklmnopqrst".into(), measure));
        let both = t.dimensions();
        assert!(both.0 > grown.0);
        t.edit(0, 0, "a".into(), measure);
        assert_eq!(t.dimensions(), both);
        t.edit(1, 0, "b".into(), measure);
        assert_eq!(t.dimensions(), original);
        t.edit(0, 0, "a\nb\nc".into(), measure);
        assert!(t.dimensions().1 > original.1);
        t.edit(0, 0, "abcdefghijklmnop".into(), measure);
        assert_eq!(t.dimensions().1, original.1);
        t.resize_column(0, 40., measure);
        assert_eq!(t.dimensions().0, 120.);
        assert!(t.dimensions().1 > original.1);
        t.resize_column(0, 200., measure);
        assert_eq!(t.dimensions().1, original.1);
        t.resize_row(0, 70.);
        assert!(t.dimensions().1 > original.1);
        t.edit(0, 0, "a".into(), measure);
        assert_eq!(t.dimensions().1, 102.);
    }

    /// A manually narrowed column must be allowed to expand on new horizontal typing.
    #[test]
    fn typing_reopens_growth_after_manual_resize() {
        let mut t = Table::new(2, 2).unwrap();
        t.initialize(Rect::new(0., 0., 160., 64.));
        t.resize_column(0, 50., measure);
        t.edit(0, 0, "abcdefghijklmnop".into(), measure);
        assert_eq!(t.dimensions(), (248., 64.));
        assert!(!t.column_wraps(0));
        t.resize_column(0, 40., measure);
        let wrapped = t.dimensions();
        assert!(wrapped.1 > 64.);
        assert!(t.column_wraps(0));
        t.edit(0, 0, "abcdefghijklmno".into(), measure);
        assert_eq!(t.dimensions().0, 120.);
        // Typing more now triggers horizontal growth again, using 40 as its minimum.
        t.edit(0, 0, "abcdefghijklmnopq".into(), measure);
        assert_eq!(t.dimensions(), (258., 64.));
        t.edit(0, 0, "a".into(), measure);
        assert_eq!(t.dimensions(), (120., 64.));
    }

    #[test]
    fn cell_content_is_independent_and_hit_testing_respects_rotation() {
        let mut scene = Scene::default();
        let shape = scene
            .add_table(Table::new(2, 3).unwrap(), Rect::new(0., 0., 180., 80.))
            .unwrap();
        assert_eq!(shape.kind, ShapeKind::Table);
        assert!(scene.set_cell(shape.id, 1, 2, "తెలుగు".into()));
        let table = scene.table(shape.id).unwrap();
        assert_eq!(table.cell(1, 2), Some("తెలుగు"));
        assert_eq!(table.cell(0, 2), Some(""));
        assert_eq!(table.cell_at(shape, Point::new(150., 60.)), Some((1, 2)));
        let rotated = Shape {
            angle: std::f64::consts::FRAC_PI_2,
            ..shape
        };
        let point =
            transform::rotate_point(Point::new(150., 60.), shape.bounds.center(), rotated.angle);
        assert_eq!(table.cell_at(rotated, point), Some((1, 2)));
        assert!(Table::new(0, 2).is_none());
    }
}
