//! Pages as drawing instructions, for a host that draws them itself.
//!
//! Lengths and positions are PostScript big points measured from the page's
//! top left, with y growing downward. Matrices act on column vectors the way
//! PDF's do: `x' = a*x + c*y + e` and `y' = b*x + d*y + f`.

use serde::{Deserialize, Serialize};

use crate::session::{Destination, Link};

/// A font in the session's font table, stable for the life of the session.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Deserialize, Serialize)]
#[serde(transparent)]
pub struct FontId(u32);

impl FontId {
    /// The id with this table position.
    pub const fn new(index: u32) -> Self {
        Self(index)
    }

    /// The table position.
    pub const fn get(self) -> u32 {
        self.0
    }
}

/// An entry of a page's own list of source files.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Deserialize, Serialize)]
#[serde(transparent)]
pub struct SourceFileId(u32);

impl SourceFileId {
    /// The id with this list position.
    pub const fn new(index: u32) -> Self {
        Self(index)
    }

    /// The list position.
    pub const fn get(self) -> u32 {
        self.0
    }
}

/// A colour with components from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
pub struct Rgba {
    /// Red.
    pub red: f32,
    /// Green.
    pub green: f32,
    /// Blue.
    pub blue: f32,
    /// Opacity.
    pub alpha: f32,
}

/// A rectangle with edges in page coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
pub struct Rect {
    /// Left edge.
    pub left: f32,
    /// Top edge.
    pub top: f32,
    /// Right edge.
    pub right: f32,
    /// Bottom edge.
    pub bottom: f32,
}

/// The rotation, scale and shear of a placement, without its translation.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
pub struct LinearMap {
    /// Horizontal scale.
    pub a: f32,
    /// Vertical shear.
    pub b: f32,
    /// Horizontal shear.
    pub c: f32,
    /// Vertical scale.
    pub d: f32,
}

impl LinearMap {
    /// Glyph space has y up and the page has y down, so unrotated text maps with `d = -1`.
    pub const UPRIGHT: Self = Self {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: -1.0,
    };
}

/// A full placement.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
pub struct Affine {
    /// Horizontal scale.
    pub a: f32,
    /// Vertical shear.
    pub b: f32,
    /// Horizontal shear.
    pub c: f32,
    /// Vertical scale.
    pub d: f32,
    /// Horizontal translation.
    pub e: f32,
    /// Vertical translation.
    pub f: f32,
}

/// What a font file holds.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FontFormat {
    /// An OpenType font with CFF outlines.
    OpenType,
    /// A TrueType font, or an OpenType one with TrueType outlines.
    TrueType,
    /// A Type 1 program.
    Type1,
    /// Neither, or not recognised.
    Unknown,
}

/// One font a page draws with.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FontEntry {
    /// What runs call it.
    pub id: FontId,
    /// The file as the engine opened it. A bare name is one of the engine's support files,
    /// which `FontData` requests hand over.
    pub file: String,
    /// The face within a font collection, zero otherwise.
    pub face_index: u32,
    /// What the file holds.
    pub format: FontFormat,
    /// The PostScript name, when the file states one.
    pub postscript_name: Option<String>,
    /// The family name, when the file states one.
    pub family: Option<String>,
    /// For a TeX font, the glyph name of each of the 256 character codes its runs use.
    /// Absent for a font whose runs name glyph indices.
    pub glyph_names: Option<Vec<String>>,
    /// The TeX metrics file a TeX font was typeset with.
    pub metrics: Option<String>,
}

/// One glyph of a run, serialized as `[id, x, y]`.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(from = "(u32, f32, f32)", into = "(u32, f32, f32)")]
pub struct PlacedGlyph {
    /// The glyph index in the font, or the character code for a font with `glyph_names`.
    pub id: u32,
    /// Horizontal position of the glyph's origin.
    pub x: f32,
    /// Vertical position of the glyph's origin, on its baseline.
    pub y: f32,
}

impl From<(u32, f32, f32)> for PlacedGlyph {
    fn from((id, x, y): (u32, f32, f32)) -> Self {
        Self { id, x, y }
    }
}

impl From<PlacedGlyph> for (u32, f32, f32) {
    fn from(glyph: PlacedGlyph) -> Self {
        (glyph.id, glyph.x, glyph.y)
    }
}

/// XeTeX's synthetic changes to a native font, left out when there are none.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GlyphEffects {
    /// Horizontal stretch, one when absent.
    pub extend: f32,
    /// Horizontal shear.
    pub slant: f32,
    /// Extra weight, in fractions of the font size.
    pub embolden: f32,
    /// Whether the font is set vertically.
    pub vertical: bool,
}

/// Glyphs of one font, size and colour.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GlyphRun {
    /// The font.
    pub font: FontId,
    /// The font size.
    pub size_bp: f32,
    /// The fill colour.
    pub color: Rgba,
    /// How glyph space maps to the page, upright when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matrix: Option<LinearMap>,
    /// Synthetic styling, none when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effects: Option<GlyphEffects>,
    /// The glyphs in drawing order.
    pub glyphs: Vec<PlacedGlyph>,
}

/// A filled rectangle with its lower left corner at `x`, `y`.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleDraw {
    /// Horizontal position of the lower left corner.
    pub x: f32,
    /// Vertical position of the lower left corner.
    pub y: f32,
    /// Extent to the right of the corner.
    pub width_bp: f32,
    /// Extent above the corner.
    pub height_bp: f32,
    /// How the extents map to the page, upright when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matrix: Option<LinearMap>,
    /// The fill colour.
    pub color: Rgba,
}

/// What an image file holds.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ImageKind {
    /// A PNG, JPEG or other bitmap.
    Raster,
    /// A page of a PDF.
    Pdf,
}

/// A picture.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageDraw {
    /// The file as the document named it.
    pub file: String,
    /// What the file holds.
    pub kind: ImageKind,
    /// Zero-based page of a PDF, zero for a bitmap.
    pub page: u32,
    /// Maps the picture's natural rectangle, a bitmap's pixels as big points or a PDF page's
    /// box, with its lower left corner at the origin and y up, to the page.
    pub matrix: Affine,
    /// The page rectangle the picture covers. Absent when its natural size is not known here.
    pub frame: Option<Rect>,
}

/// One step of a path, in the path's own space.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(tag = "step", rename_all = "camelCase")]
pub enum PathStep {
    /// Begin a subpath.
    Move {
        /// Horizontal position.
        x: f32,
        /// Vertical position.
        y: f32,
    },
    /// A straight segment.
    Line {
        /// Horizontal position.
        x: f32,
        /// Vertical position.
        y: f32,
    },
    /// A cubic Bezier segment.
    Curve {
        /// First control point, horizontal.
        x1: f32,
        /// First control point, vertical.
        y1: f32,
        /// Second control point, horizontal.
        x2: f32,
        /// Second control point, vertical.
        y2: f32,
        /// End point, horizontal.
        x: f32,
        /// End point, vertical.
        y: f32,
    },
    /// A rectangle.
    Rect {
        /// First corner, horizontal.
        x0: f32,
        /// First corner, vertical.
        y0: f32,
        /// Opposite corner, horizontal.
        x1: f32,
        /// Opposite corner, vertical.
        y1: f32,
    },
    /// Close the subpath.
    Close,
}

/// Which side of a self-crossing path is inside.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FillRule {
    /// The nonzero winding rule.
    NonZero,
    /// The even-odd rule.
    EvenOdd,
}

/// How a stroke ends.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LineCap {
    /// Flat at the end point.
    Butt,
    /// Round past the end point.
    Round,
    /// Square past the end point.
    Square,
}

/// How a stroke turns a corner.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LineJoin {
    /// Pointed.
    Miter,
    /// Rounded.
    Round,
    /// Cut off.
    Bevel,
}

/// How a path is stroked.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StrokeStyle {
    /// Width in the path's own space.
    pub width: f32,
    /// How ends look.
    pub cap: LineCap,
    /// How corners look.
    pub join: LineJoin,
    /// Longest miter relative to the width.
    pub miter_limit: f32,
    /// Alternating dash and gap lengths, solid when empty.
    pub dash: Vec<f32>,
    /// Where in the dash pattern the stroke starts.
    pub dash_phase: f32,
}

/// A path with the placement of its space.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PathDraw {
    /// The steps.
    pub steps: Vec<PathStep>,
    /// Maps the path's space to the page.
    pub matrix: Affine,
    /// Which side is inside, for a fill or a clip.
    pub rule: FillRule,
}

/// One drawing instruction. Later instructions draw over earlier ones.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum DrawOp {
    /// Text.
    Glyphs(GlyphRun),
    /// A filled rectangle.
    Rule(RuleDraw),
    /// A picture.
    Image(ImageDraw),
    /// A filled path.
    #[serde(rename_all = "camelCase")]
    Fill {
        /// The path.
        #[serde(flatten)]
        path: PathDraw,
        /// The fill colour.
        color: Rgba,
    },
    /// A stroked path.
    #[serde(rename_all = "camelCase")]
    Stroke {
        /// The path.
        #[serde(flatten)]
        path: PathDraw,
        /// The line style.
        style: StrokeStyle,
        /// The line colour.
        color: Rgba,
    },
    /// Restrict later drawing to a path, until the matching `popClip`.
    Clip(PathDraw),
    /// End the innermost clip.
    PopClip,
}

/// What produced a source box.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SourceBoxKind {
    /// A vertical box, such as a page body or a column.
    VBox,
    /// A horizontal box, such as a line of a paragraph. Its line is the mean of what it holds.
    HBox,
    /// Glue, such as an inter-word space.
    Glue,
    /// A kern.
    Kern,
    /// A math switch.
    Math,
    /// A rule.
    Rule,
}

/// A region of the page and the source line that made it.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceBox {
    /// The region.
    pub rect: Rect,
    /// The file, as an entry of the page's `sourceFiles`.
    pub file: SourceFileId,
    /// One-based line.
    pub line: u32,
    /// What produced it.
    pub kind: SourceBoxKind,
}

/// One page, as the instructions that draw it.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageDrawing {
    /// Zero-based page index.
    pub index: usize,
    /// Page width.
    pub width_bp: f32,
    /// Page height.
    pub height_bp: f32,
    /// The instructions, in drawing order.
    pub ops: Vec<DrawOp>,
    /// Clickable regions.
    pub links: Vec<Link>,
    /// Named link targets.
    pub destinations: Vec<Destination>,
    /// The files `sources` refer to, relative to the document root.
    pub source_files: Vec<String>,
    /// Where each box of the page came from, outermost boxes first.
    pub sources: Vec<SourceBox>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_placed_glyph_is_a_three_element_array() {
        let glyph = PlacedGlyph {
            id: 7,
            x: 1.5,
            y: -2.0,
        };
        assert_eq!(serde_json::to_string(&glyph).unwrap(), "[7,1.5,-2.0]");
        assert_eq!(
            serde_json::from_str::<PlacedGlyph>("[7,1.5,-2.0]").unwrap(),
            glyph
        );
    }

    #[test]
    fn instructions_are_tagged_by_op() {
        let rule = DrawOp::Rule(RuleDraw {
            x: 1.0,
            y: 2.0,
            width_bp: 3.0,
            height_bp: 4.0,
            matrix: None,
            color: Rgba {
                red: 1.0,
                green: 0.0,
                blue: 0.0,
                alpha: 1.0,
            },
        });
        let json = serde_json::to_value(&rule).unwrap();
        assert_eq!(json["op"], "rule");
        assert_eq!(json["widthBp"], 3.0);
        assert!(json.get("matrix").is_none());
        assert_eq!(serde_json::from_value::<DrawOp>(json).unwrap(), rule);
        assert_eq!(
            serde_json::to_string(&DrawOp::PopClip).unwrap(),
            r#"{"op":"popClip"}"#
        );
    }

    #[test]
    fn a_filled_path_flattens_its_geometry_beside_its_colour() {
        let fill = DrawOp::Fill {
            path: PathDraw {
                steps: vec![PathStep::Move { x: 0.0, y: 0.0 }, PathStep::Close],
                matrix: Affine {
                    a: 1.0,
                    b: 0.0,
                    c: 0.0,
                    d: -1.0,
                    e: 72.0,
                    f: 72.0,
                },
                rule: FillRule::EvenOdd,
            },
            color: Rgba {
                red: 0.0,
                green: 0.0,
                blue: 1.0,
                alpha: 1.0,
            },
        };
        let json = serde_json::to_value(&fill).unwrap();
        assert_eq!(json["op"], "fill");
        assert_eq!(json["rule"], "evenOdd");
        assert_eq!(json["steps"][0]["step"], "move");
        assert_eq!(serde_json::from_value::<DrawOp>(json).unwrap(), fill);
    }
}
