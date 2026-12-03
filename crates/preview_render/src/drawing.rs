//! Page plans as the drawing instructions of the preview protocol.
//!
//! The same plans the SVG and pixel paths draw from, so a host that draws
//! them itself shows exactly what those would.

use std::collections::BTreeMap;
use std::sync::Arc;

use qassatex_preview_protocol::{
    drawing::{
        Affine, DrawOp, FillRule, FontEntry, FontFormat, FontId, GlyphEffects, GlyphRun, ImageDraw,
        ImageKind as WireImageKind, LineCap, LineJoin, LinearMap, PageDrawing, PathDraw, PathStep,
        PlacedGlyph, Rect, Rgba, RuleDraw, StrokeStyle as WireStrokeStyle,
    },
    session,
};

use crate::backend::{Matrix, Path, PathCommand, StrokeStyle};
use crate::encoding::parse_encoding;
use crate::fontinfo::inspect;
use crate::imagesize::pixel_size;
use crate::render::{ClassicNames, DrawOperation, ImageKind, PagePlan, Resources};
use crate::resource::{Resource, ResourceIdentity};
use crate::units::{FIXED_ONE, SP_TO_BP, fixed_16_16, sp_to_bp};
use crate::{Color, Destination, Link, LinkAction, RenderError};

/// Every font a session's drawings have used, with ids that never change.
///
/// Entries are never dropped, so a page a host kept still names a font that exists.
#[derive(Default)]
pub struct DrawingFonts {
    entries: Vec<FontEntry>,
    bytes: Vec<Arc<[u8]>>,
    native: BTreeMap<(ResourceIdentity, u32), FontId>,
    classic: BTreeMap<(ResourceIdentity, ResourceIdentity), FontId>,
}

impl DrawingFonts {
    /// The table, in id order.
    pub fn entries(&self) -> &[FontEntry] {
        &self.entries
    }

    /// The file a table entry stands for.
    pub fn bytes(&self, font: FontId) -> Option<&Arc<[u8]>> {
        self.bytes.get(usize::try_from(font.get()).ok()?)
    }

    fn push(&mut self, mut entry: FontEntry, bytes: Arc<[u8]>) -> Result<FontId, RenderError> {
        let id = u32::try_from(self.entries.len())
            .map(FontId::new)
            .map_err(|_| RenderError::Backend("the font table is full".into()))?;
        entry.id = id;
        self.entries.push(entry);
        self.bytes.push(bytes);
        Ok(id)
    }

    fn native(
        &mut self,
        resources: &impl Resources,
        identity: ResourceIdentity,
        file: &str,
        face_index: u32,
    ) -> Result<FontId, RenderError> {
        if let Some(&font) = self.native.get(&(identity, face_index)) {
            return Ok(font);
        }
        let resource = font_resource(resources, &identity)?;
        let info = inspect(&resource.bytes, face_index);
        let font = self.push(
            FontEntry {
                id: FontId::new(0),
                file: file.to_owned(),
                face_index,
                format: info.format.unwrap_or(FontFormat::Unknown),
                postscript_name: info.postscript_name,
                family: info.family,
                glyph_names: None,
                metrics: None,
            },
            Arc::clone(&resource.bytes),
        )?;
        self.native.insert((identity, face_index), font);
        Ok(font)
    }

    fn classic(
        &mut self,
        resources: &impl Resources,
        program: ResourceIdentity,
        encoding: ResourceIdentity,
        names: &ClassicNames,
    ) -> Result<FontId, RenderError> {
        if let Some(&font) = self.classic.get(&(program, encoding)) {
            return Ok(font);
        }
        let program_resource = font_resource(resources, &program)?;
        let encoding_resource = font_resource(resources, &encoding)?;
        let info = inspect(&program_resource.bytes, 0);
        let font = self.push(
            FontEntry {
                id: FontId::new(0),
                file: names.program.to_string(),
                face_index: 0,
                format: info.format.unwrap_or(FontFormat::Unknown),
                postscript_name: info.postscript_name,
                family: info.family,
                glyph_names: Some(parse_encoding(&encoding_resource.bytes)?),
                metrics: Some(names.tfm.to_string()),
            },
            Arc::clone(&program_resource.bytes),
        )?;
        self.classic.insert((program, encoding), font);
        Ok(font)
    }
}

fn font_resource<'a>(
    resources: &'a impl Resources,
    identity: &ResourceIdentity,
) -> Result<&'a Resource, RenderError> {
    resources
        .get(identity)
        .ok_or_else(|| RenderError::Resource("analyzed font bytes disappeared".into()))
}

/// Instructions for one page of a plan.
pub(crate) fn draw_page(
    resources: &impl Resources,
    fonts: &mut DrawingFonts,
    index: usize,
    plan: &PagePlan,
) -> Result<PageDrawing, RenderError> {
    let mut ops = Vec::with_capacity(plan.operations.len());
    for operation in &plan.operations {
        ops.extend(instruction(resources, fonts, operation)?);
    }
    Ok(PageDrawing {
        index,
        width_bp: plan.width_bp,
        height_bp: plan.height_bp,
        ops,
        links: plan.links.iter().map(session::Link::from).collect(),
        destinations: plan
            .destinations
            .iter()
            .map(session::Destination::from)
            .collect(),
        source_files: Vec::new(),
        sources: Vec::new(),
    })
}

fn instruction(
    resources: &impl Resources,
    fonts: &mut DrawingFonts,
    operation: &DrawOperation,
) -> Result<Option<DrawOp>, RenderError> {
    Ok(Some(match operation {
        DrawOperation::Rule {
            height,
            width,
            transform,
            color,
        } => DrawOp::Rule(RuleDraw {
            x: transform.e,
            y: transform.f,
            width_bp: sp_to_bp(*width),
            height_bp: sp_to_bp(*height),
            matrix: placed(*transform),
            color: rgba(*color),
        }),
        DrawOperation::NativeGlyphs {
            identity,
            file,
            face_index,
            size,
            glyphs,
            color,
            extend,
            slant,
            embolden,
            vertical,
        } => {
            let Some(first) = glyphs.first() else {
                return Ok(None);
            };
            let effects = GlyphEffects {
                extend: fixed_16_16(*extend),
                slant: fixed_16_16(*slant),
                embolden: fixed_16_16(*embolden),
                vertical: *vertical,
            };
            let plain = *extend == FIXED_ONE && *slant == 0 && *embolden == 0 && !*vertical;
            DrawOp::Glyphs(GlyphRun {
                font: fonts.native(resources, *identity, file, *face_index)?,
                size_bp: sp_to_bp(*size),
                color: rgba(*color),
                matrix: placed(first.transform),
                effects: (!plain).then_some(effects),
                glyphs: glyphs
                    .iter()
                    .map(|glyph| PlacedGlyph {
                        id: u32::from(glyph.glyph_id),
                        x: glyph.transform.e,
                        y: glyph.transform.f,
                    })
                    .collect(),
            })
        }
        DrawOperation::ClassicChars {
            program_identity,
            encoding_identity,
            names,
            scale,
            chars,
            color,
            ..
        } => {
            let Some(first) = chars.first() else {
                return Ok(None);
            };
            DrawOp::Glyphs(GlyphRun {
                font: fonts.classic(resources, *program_identity, *encoding_identity, names)?,
                size_bp: *scale as f32 * SP_TO_BP,
                color: rgba(*color),
                matrix: placed(first.transform),
                effects: None,
                glyphs: chars
                    .iter()
                    .map(|character| PlacedGlyph {
                        id: character.character,
                        x: character.transform.e,
                        y: character.transform.f,
                    })
                    .collect(),
            })
        }
        DrawOperation::Image {
            identity,
            file,
            kind,
            transform,
            page,
            width,
            height,
        } => {
            let resource = resources
                .get(identity)
                .ok_or_else(|| RenderError::Resource("analyzed image bytes disappeared".into()))?;
            let frame = match kind {
                ImageKind::Raster => pixel_size(&resource.bytes)
                    .and_then(|size| frame_of(*transform, size, *width, *height)),
                ImageKind::Pdf => None,
            };
            DrawOp::Image(ImageDraw {
                file: file.to_string(),
                kind: match kind {
                    ImageKind::Raster => WireImageKind::Raster,
                    ImageKind::Pdf => WireImageKind::Pdf,
                },
                page: *page,
                matrix: affine(*transform),
                frame,
            })
        }
        DrawOperation::PathFill {
            path,
            even_odd,
            transform,
            color,
        } => DrawOp::Fill {
            path: path_draw(path, *even_odd, *transform),
            color: rgba(*color),
        },
        DrawOperation::PathStroke {
            path,
            style,
            transform,
            color,
        } => DrawOp::Stroke {
            path: path_draw(path, false, *transform),
            style: stroke_style(style),
            color: rgba(*color),
        },
        DrawOperation::ClipPath {
            path,
            even_odd,
            transform,
        } => DrawOp::Clip(path_draw(path, *even_odd, *transform)),
        DrawOperation::PopClip => DrawOp::PopClip,
    }))
}

fn rgba(color: Color) -> Rgba {
    Rgba {
        red: color.red,
        green: color.green,
        blue: color.blue,
        alpha: color.alpha,
    }
}

fn affine(matrix: Matrix) -> Affine {
    Affine {
        a: matrix.a,
        b: matrix.b,
        c: matrix.c,
        d: matrix.d,
        e: matrix.e,
        f: matrix.f,
    }
}

/// The linear part of a placement, or `None` for the upright one that is left out.
fn placed(matrix: Matrix) -> Option<LinearMap> {
    let linear = LinearMap {
        a: matrix.a,
        b: matrix.b,
        c: matrix.c,
        d: matrix.d,
    };
    (linear != LinearMap::UPRIGHT).then_some(linear)
}

/// The page rectangle a bitmap covers, sized as MuPDF would size it.
fn frame_of(
    transform: Matrix,
    (pixel_width, pixel_height): (u32, u32),
    width: Option<f32>,
    height: Option<f32>,
) -> Option<Rect> {
    if pixel_width == 0 || pixel_height == 0 {
        return None;
    }
    let (natural_width, natural_height) = (pixel_width as f32, pixel_height as f32);
    let ratio = natural_width / natural_height;
    let (width, height) = match (width, height) {
        (Some(width), Some(height)) => (width, height),
        (Some(width), None) => (width, width / ratio),
        (None, Some(height)) => (height * ratio, height),
        (None, None) => (natural_width, natural_height),
    };
    let corners = [(0.0, 0.0), (width, 0.0), (0.0, height), (width, height)].map(|(x, y)| {
        (
            transform.a * x + transform.c * y + transform.e,
            transform.b * x + transform.d * y + transform.f,
        )
    });
    let fold = |pick: fn(&(f32, f32)) -> f32, join: fn(f32, f32) -> f32| {
        corners.iter().map(pick).reduce(join)
    };
    Some(Rect {
        left: fold(|corner| corner.0, f32::min)?,
        top: fold(|corner| corner.1, f32::min)?,
        right: fold(|corner| corner.0, f32::max)?,
        bottom: fold(|corner| corner.1, f32::max)?,
    })
}

fn path_draw(path: &Path, even_odd: bool, transform: Matrix) -> PathDraw {
    PathDraw {
        steps: path
            .commands
            .iter()
            .map(|command| match *command {
                PathCommand::MoveTo(x, y) => PathStep::Move { x, y },
                PathCommand::LineTo(x, y) => PathStep::Line { x, y },
                PathCommand::CurveTo(x1, y1, x2, y2, x, y) => PathStep::Curve {
                    x1,
                    y1,
                    x2,
                    y2,
                    x,
                    y,
                },
                PathCommand::Rect(x0, y0, x1, y1) => PathStep::Rect { x0, y0, x1, y1 },
                PathCommand::Close => PathStep::Close,
            })
            .collect(),
        matrix: affine(transform),
        rule: if even_odd {
            FillRule::EvenOdd
        } else {
            FillRule::NonZero
        },
    }
}

fn stroke_style(style: &StrokeStyle) -> WireStrokeStyle {
    WireStrokeStyle {
        width: style.width,
        cap: match style.cap {
            1 => LineCap::Round,
            2 => LineCap::Square,
            _ => LineCap::Butt,
        },
        join: match style.join {
            1 => LineJoin::Round,
            2 => LineJoin::Bevel,
            _ => LineJoin::Miter,
        },
        miter_limit: style.miter_limit,
        dash: style.dash.iter().take(style.dash_len).copied().collect(),
        dash_phase: style.dash_phase,
    }
}

impl From<&Link> for session::Link {
    fn from(link: &Link) -> Self {
        let (uri, destination) = match &link.action {
            LinkAction::Uri(uri) => (Some(uri.clone()), None),
            LinkAction::Destination(name) => (None, Some(name.clone())),
        };
        Self {
            left: link.rect.left,
            top: link.rect.top,
            right: link.rect.right,
            bottom: link.rect.bottom,
            uri,
            destination,
        }
    }
}

impl From<&Destination> for session::Destination {
    fn from(destination: &Destination) -> Self {
        Self {
            name: destination.name.clone(),
            x_bp: destination.x_bp,
            y_bp: destination.y_bp,
        }
    }
}

#[cfg(test)]
mod tests;
