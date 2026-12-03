use std::sync::Arc;

use qassatex_preview_protocol::drawing::{
    Affine, DrawOp, FontFormat, FontId, ImageKind, LinearMap, PlacedGlyph, Rgba,
};

use super::*;
use crate::resource::{ResourceKind, ResourceRequest};
use crate::testxdv::XdvBuilder;
use crate::{HotRenderer, ResourceProvider};

const INCONSOLATA: &[u8] = include_bytes!("../../../../tests/assets/Inconsolatazi4-Regular.otf");
const CMR10_TFM: &[u8] = include_bytes!("../../../../tests/assets/cmr10.tfm");
const CMR10_PFB: &[u8] = include_bytes!("../../../../tests/assets/cmr10.pfb");
const REDBOX: &[u8] = include_bytes!("../../../../tests/assets/redbox.png");
const ONE_PAGE: &[u8] = include_bytes!("../../../../tests/tex-outputs/the_letter_a.xdv");
const IMAGE_PAGE: &[u8] = include_bytes!("../../../../tests/tex-outputs/redbox_png.xdv");

/// The fonts and picture of the test assets, by the names the fixtures use.
struct Assets;

impl ResourceProvider for Assets {
    fn resolve(&self, request: &ResourceRequest) -> Result<Option<Resource>, RenderError> {
        let bytes: &[u8] = match (request.kind, request.name.as_str()) {
            (ResourceKind::FontProgram, "inconsolata.otf") => INCONSOLATA,
            (ResourceKind::Tfm, "cmr10") => CMR10_TFM,
            (ResourceKind::FontProgram, "cmr10") => CMR10_PFB,
            (ResourceKind::Image, "redbox.png") => REDBOX,
            _ => return Ok(None),
        };
        Ok(Some(Resource::from_bytes(bytes)))
    }
}

fn red() -> Rgba {
    Rgba {
        red: 1.0,
        green: 0.0,
        blue: 0.0,
        alpha: 1.0,
    }
}

const BLACK: Rgba = Rgba {
    red: 0.0,
    green: 0.0,
    blue: 0.0,
    alpha: 1.0,
};

/// Pages of `xdv` as drawings, with the font table they filled.
fn drawings(xdv: &[u8], pages: &[usize]) -> (Vec<PageDrawing>, DrawingFonts) {
    let mut fonts = DrawingFonts::default();
    let analysis = HotRenderer::new(Assets).analyze(Arc::from(xdv)).unwrap();
    let drawings = analysis.drawings(&mut fonts, pages).unwrap();
    (drawings, fonts)
}

#[test]
fn native_glyphs_rule_colour_and_font_table_are_exact() {
    let mut xdv = XdvBuilder::new(1000);
    xdv.begin_page();
    xdv.right(131_072)
        .down(262_144)
        .native_font(0, 10 << 16, "inconsolata.otf", 0)
        .select_font(0)
        .special("color push rgb 1 0 0")
        .glyphs(786_432, &[(0, 0, 36), (393_216, 0, 37)])
        .special("color pop")
        .set_rule(65_536, 1_310_720)
        .end_page();
    let (pages, fonts) = drawings(&xdv.finish(), &[0]);

    let [page] = pages.as_slice() else {
        panic!("expected one page");
    };
    assert_eq!(page.index, 0);
    let left = 72.0 + sp_to_bp(131_072);
    let baseline = 72.0 + sp_to_bp(262_144);
    assert!((left - 73.9925).abs() < 1e-3 && (baseline - 75.9851).abs() < 1e-3);
    assert_eq!(
        page.ops,
        [
            DrawOp::Glyphs(GlyphRun {
                font: FontId::new(0),
                size_bp: sp_to_bp(10 << 16),
                color: red(),
                matrix: None,
                effects: None,
                glyphs: vec![
                    PlacedGlyph {
                        id: 36,
                        x: left,
                        y: baseline
                    },
                    PlacedGlyph {
                        id: 37,
                        x: 72.0 + sp_to_bp(131_072 + 393_216),
                        y: baseline
                    },
                ],
            }),
            DrawOp::Rule(RuleDraw {
                x: 72.0 + sp_to_bp(131_072 + 786_432),
                y: baseline,
                width_bp: sp_to_bp(1_310_720),
                height_bp: sp_to_bp(65_536),
                matrix: None,
                color: BLACK,
            }),
        ]
    );
    assert_eq!(
        fonts.entries(),
        [FontEntry {
            id: FontId::new(0),
            file: "inconsolata.otf".into(),
            face_index: 0,
            format: FontFormat::OpenType,
            postscript_name: Some("Inconsolatazi4-Regular".into()),
            family: Some("Inconsolatazi4".into()),
            glyph_names: None,
            metrics: None,
        }]
    );
    assert_eq!(fonts.bytes(FontId::new(0)).unwrap().as_ref(), INCONSOLATA);
    assert!(fonts.bytes(FontId::new(1)).is_none());
}

#[test]
fn a_font_used_on_several_pages_keeps_one_id_and_a_new_one_gets_the_next() {
    let mut xdv = XdvBuilder::new(1000);
    xdv.native_font(0, 10 << 16, "inconsolata.otf", 0);
    for glyph in [3, 4] {
        xdv.begin_page();
        xdv.select_font(0)
            .glyphs(65_536, &[(0, 0, glyph)])
            .end_page();
    }
    xdv.begin_page();
    xdv.native_font(1, 10 << 16, "inconsolata.otf", 1)
        .select_font(1)
        .glyphs(65_536, &[(0, 0, 5)])
        .end_page();
    let (pages, fonts) = drawings(&xdv.finish(), &[0, 1, 2]);
    let font_of = |page: usize| match &pages[page].ops[0] {
        DrawOp::Glyphs(run) => run.font,
        other => panic!("not text: {other:?}"),
    };
    assert_eq!(
        [font_of(0), font_of(1), font_of(2)],
        [FontId::new(0), FontId::new(0), FontId::new(1)]
    );
    assert_eq!(fonts.entries().len(), 2);
    assert_eq!(fonts.entries()[1].face_index, 1);
}

#[test]
fn classic_text_names_character_codes_and_carries_the_encoding() {
    let (pages, fonts) = drawings(ONE_PAGE, &[0]);
    let [DrawOp::Glyphs(letter), DrawOp::Glyphs(number)] = pages[0].ops.as_slice() else {
        panic!("expected two text runs, got {:?}", pages[0].ops);
    };
    assert_eq!(letter.font, FontId::new(0));
    assert_eq!(number.font, letter.font);
    assert_eq!(letter.size_bp, 655_360.0 * crate::units::SP_TO_BP);
    assert_eq!(
        (letter.matrix, letter.effects, letter.color),
        (None, None, BLACK)
    );
    let ([letter_glyph], [number_glyph]) = (letter.glyphs.as_slice(), number.glyphs.as_slice())
    else {
        panic!("expected one glyph in each run");
    };
    assert_eq!(letter_glyph.id, u32::from(b'a'));
    assert_eq!(number_glyph.id, u32::from(b'1'));
    assert!((letter_glyph.x - 91.925).abs() < 1e-2 && (letter_glyph.y - 81.963).abs() < 1e-2);

    let [font] = fonts.entries() else {
        panic!("expected one font");
    };
    assert_eq!(
        (
            font.file.as_str(),
            font.metrics.as_deref(),
            font.format,
            font.postscript_name.as_deref()
        ),
        ("cmr10", Some("cmr10"), FontFormat::Type1, Some("CMR10"))
    );
    let names = font.glyph_names.as_ref().unwrap();
    assert_eq!(names.len(), 256);
    assert_eq!(names[usize::from(b'a')], "a");
}

#[test]
fn a_picture_reports_its_file_placement_and_frame() {
    let (pages, _) = drawings(IMAGE_PAGE, &[0]);
    let image = pages[0]
        .ops
        .iter()
        .find_map(|op| match op {
            DrawOp::Image(image) => Some(image),
            _ => None,
        })
        .expect("no picture");
    assert_eq!(image.file, "redbox.png");
    assert_eq!((image.kind, image.page), (ImageKind::Raster, 0));
    // The natural 12 by 12 pixels sit on the baseline with the identity placement.
    let Affine { a, b, c, d, e, f } = image.matrix;
    assert_eq!((a, b, c, d), (1.0, 0.0, 0.0, -1.0));
    let frame = image.frame.expect("a PNG has a known size");
    assert_eq!(frame.left, e);
    assert_eq!(frame.right, e + 12.0);
    assert_eq!(frame.bottom, f);
    assert_eq!(frame.top, f - 12.0);
}

#[test]
fn a_picture_scaled_by_its_placement_gets_the_scaled_frame() {
    let mut xdv = XdvBuilder::new(1000);
    xdv.begin_page();
    xdv.special("pdf:image matrix 2 0 0 3 0 0 page 1 (redbox.png)")
        .end_page();
    let (pages, _) = drawings(&xdv.finish(), &[0]);
    let [DrawOp::Image(image)] = pages[0].ops.as_slice() else {
        panic!("expected one picture");
    };
    let frame = image.frame.unwrap();
    assert_eq!(
        (frame.right - frame.left, frame.bottom - frame.top),
        (24.0, 36.0)
    );
}

#[test]
fn a_link_arrives_with_the_page_it_is_on() {
    let mut xdv = XdvBuilder::new(1000);
    xdv.begin_page();
    xdv.special("pdf:bann<</Type/Annot/Subtype/Link/A<</S/URI/URI(https://x.test)>>>>")
        .set_rule(655_360, 1_310_720)
        .special("pdf:eann")
        .special("pdf:dest (target) [@thispage /XYZ @xpos @ypos null]")
        .end_page();
    let (pages, _) = drawings(&xdv.finish(), &[0]);
    let DrawOp::Rule(rule) = &pages[0].ops[0] else {
        panic!("expected the rule");
    };
    let [link] = pages[0].links.as_slice() else {
        panic!("expected one link, got {:?}", pages[0].links);
    };
    assert_eq!(
        (link.uri.as_deref(), link.destination.as_deref()),
        (Some("https://x.test"), None)
    );
    assert_eq!((link.left, link.bottom), (rule.x, rule.y));
    assert!((link.right - (rule.x + rule.width_bp)).abs() < 1e-3);
    assert!((link.top - (rule.y - rule.height_bp)).abs() < 1e-3);
    assert_eq!(pages[0].destinations.len(), 1);
    assert_eq!(pages[0].destinations[0].name, "target");
}

#[test]
fn transformed_text_and_rules_carry_the_linear_part() {
    let mut xdv = XdvBuilder::new(1000);
    xdv.begin_page();
    xdv.special("pdf:btrans matrix 2 0 0 3 4 5")
        .native_font(0, 10 << 16, "inconsolata.otf", 0)
        .select_font(0)
        .glyphs(65_536, &[(0, 0, 9)])
        .set_rule(65_536, 65_536)
        .special("pdf:etrans")
        .end_page();
    let (pages, _) = drawings(&xdv.finish(), &[0]);
    let scaled = Some(LinearMap {
        a: 2.0,
        b: 0.0,
        c: 0.0,
        d: -3.0,
    });
    let [DrawOp::Glyphs(run), DrawOp::Rule(rule)] = pages[0].ops.as_slice() else {
        panic!("expected text then a rule, got {:?}", pages[0].ops);
    };
    assert_eq!(run.matrix, scaled);
    assert_eq!(rule.matrix, scaled);
    assert_eq!((run.glyphs[0].x, run.glyphs[0].y), (76.0, 67.0));
}

#[test]
fn styled_native_fonts_keep_their_effects() {
    let mut define = vec![252];
    define.extend(0i32.to_be_bytes());
    define.extend((10i32 << 16).to_be_bytes());
    define.extend(0x7300u16.to_be_bytes());
    define.push(15);
    define.extend(b"inconsolata.otf");
    define.extend(2u32.to_be_bytes());
    define.extend(0xff000080u32.to_be_bytes());
    define.extend((2u32 << 16).to_be_bytes());
    define.extend((-16_384i32).to_be_bytes());
    define.extend(6_554u32.to_be_bytes());
    let mut xdv = XdvBuilder::new(1000);
    xdv.begin_page();
    xdv.raw(&define)
        .select_font(0)
        .glyphs(65_536, &[(0, 0, 9)])
        .end_page();
    let (pages, fonts) = drawings(&xdv.finish(), &[0]);
    let [DrawOp::Glyphs(run)] = pages[0].ops.as_slice() else {
        panic!("expected one run");
    };
    let effects = run.effects.expect("effects");
    assert_eq!(
        (effects.extend, effects.slant, effects.vertical),
        (2.0, -0.25, true)
    );
    assert!((effects.embolden - 0.1).abs() < 1e-3);
    assert_eq!(run.color.red, 1.0);
    assert!((run.color.alpha - 128.0 / 255.0).abs() < 1e-6);
    assert_eq!(fonts.entries()[0].face_index, 2);
}

#[test]
fn path_operations_become_steps_with_their_placement() {
    let mut xdv = XdvBuilder::new(1000);
    xdv.begin_page();
    xdv.special("pdf:code q 1 0 0 rg 0 0 m 10 0 l 10 10 l h f* Q")
        .special("pdf:code 2 w 1 J 0 0 m 5 5 l S")
        .end_page();
    let (pages, _) = drawings(&xdv.finish(), &[0]);
    let [DrawOp::Fill { path, color }, DrawOp::Stroke { style, .. }] = pages[0].ops.as_slice()
    else {
        panic!("expected a fill and a stroke, got {:?}", pages[0].ops);
    };
    assert_eq!(*color, red());
    assert_eq!(
        path.rule,
        qassatex_preview_protocol::drawing::FillRule::EvenOdd
    );
    assert_eq!(
        path.steps.last(),
        Some(&qassatex_preview_protocol::drawing::PathStep::Close)
    );
    assert_eq!(
        (style.width, style.cap),
        (2.0, qassatex_preview_protocol::drawing::LineCap::Round)
    );
}

#[test]
fn only_the_selected_pages_come_back_and_bad_selections_are_refused() {
    let mut xdv = XdvBuilder::new(1000);
    for width in [65_536, 131_072, 196_608] {
        xdv.begin_page();
        xdv.set_rule(65_536, width).end_page();
    }
    let xdv = xdv.finish();
    let (pages, _) = drawings(&xdv, &[2, 0]);
    let widths: Vec<_> = pages
        .iter()
        .map(|page| match &page.ops[0] {
            DrawOp::Rule(rule) => (page.index, rule.width_bp),
            other => panic!("not a rule: {other:?}"),
        })
        .collect();
    assert_eq!(widths, [(2, sp_to_bp(196_608)), (0, sp_to_bp(65_536))]);

    let analysis = HotRenderer::new(Assets).analyze(Arc::from(xdv)).unwrap();
    let mut fonts = DrawingFonts::default();
    assert!(analysis.drawings(&mut fonts, &[3]).is_err());
    assert!(analysis.drawings(&mut fonts, &[1, 1]).is_err());
}

#[test]
fn retained_drawings_match_those_of_the_analysis_and_stale_pages_are_reachable() {
    let mut xdv = XdvBuilder::new(1000);
    for width in [65_536, 131_072] {
        xdv.begin_page();
        xdv.set_rule(65_536, width).end_page();
    }
    let mut renderer = HotRenderer::new(Assets);
    let analysis = renderer.analyze(Arc::from(xdv.finish())).unwrap();
    let mut fonts = DrawingFonts::default();
    let direct = analysis.drawings(&mut fonts, &[0, 1]).unwrap();
    let retained = renderer.drawings_retained(&mut fonts, &[0, 1]).unwrap();
    assert_eq!(direct, retained);
    assert!(renderer.drawings_retained(&mut fonts, &[2]).is_err());
}

/// What a backend is asked to draw: glyph ids with positions, and rules.
#[derive(Default)]
struct Recorder {
    glyphs: Vec<(u32, f32, f32)>,
    sizes: Vec<f32>,
    rules: Vec<(f32, f32, f32, f32)>,
}

impl crate::Backend for Recorder {
    fn begin_page(&mut self, _: f32, _: f32) -> Result<(), RenderError> {
        Ok(())
    }

    fn register_font(
        &mut self,
        _: ResourceIdentity,
        _: &[u8],
        _: u32,
    ) -> Result<crate::FontId, RenderError> {
        Ok(crate::FontId(0))
    }

    fn register_classic_font(
        &mut self,
        _: ResourceIdentity,
        _: &[u8],
        _: ResourceIdentity,
        _: &[u8],
    ) -> Result<crate::FontId, RenderError> {
        Ok(crate::FontId(0))
    }

    fn fill_rule(
        &mut self,
        width: f32,
        height: f32,
        transform: Matrix,
        _: Color,
    ) -> Result<(), RenderError> {
        self.rules.push((transform.e, transform.f, width, height));
        Ok(())
    }

    fn fill_path(&mut self, _: &Path, _: bool, _: Matrix, _: Color) -> Result<(), RenderError> {
        Ok(())
    }

    fn stroke_path(
        &mut self,
        _: &Path,
        _: StrokeStyle,
        _: Matrix,
        _: Color,
    ) -> Result<(), RenderError> {
        Ok(())
    }

    fn clip_path(&mut self, _: &Path, _: bool, _: Matrix) -> Result<(), RenderError> {
        Ok(())
    }

    fn pop_clip(&mut self) -> Result<(), RenderError> {
        Ok(())
    }

    fn fill_glyphs(
        &mut self,
        _: crate::FontId,
        size: f32,
        glyphs: &[crate::PositionedGlyph],
        _: Color,
        _: crate::FontStyle,
    ) -> Result<(), RenderError> {
        self.sizes.push(size);
        self.glyphs.extend(glyphs.iter().map(|glyph| {
            (
                u32::from(glyph.glyph_id),
                glyph.transform.e,
                glyph.transform.f,
            )
        }));
        Ok(())
    }

    fn fill_chars(
        &mut self,
        _: crate::FontId,
        size: f32,
        chars: &[crate::PositionedChar],
        _: Color,
    ) -> Result<(), RenderError> {
        self.sizes.push(size);
        self.glyphs.extend(
            chars
                .iter()
                .map(|glyph| (glyph.character, glyph.transform.e, glyph.transform.f)),
        );
        Ok(())
    }

    fn draw_image(
        &mut self,
        _: &[u8],
        _: Matrix,
        _: Option<f32>,
        _: Option<f32>,
    ) -> Result<(), RenderError> {
        Ok(())
    }

    fn draw_pdf(&mut self, _: &[u8], _: u32, _: Matrix) -> Result<(), RenderError> {
        Ok(())
    }

    fn finish_page(&mut self) -> Result<Vec<u8>, RenderError> {
        Ok(Vec::new())
    }
}

#[test]
fn drawings_place_exactly_what_the_svg_and_pixel_backends_are_asked_to_draw() {
    let mut xdv = XdvBuilder::new(1000);
    xdv.begin_page();
    xdv.right(131_072)
        .down(262_144)
        .native_font(0, 11 << 16, "inconsolata.otf", 0)
        .select_font(0)
        .glyphs(786_432, &[(0, 0, 36), (393_216, 5_000, 37)])
        .set_rule(65_536, 1_310_720)
        .end_page();
    let xdv = xdv.finish();
    for document in [xdv.as_slice(), ONE_PAGE] {
        let mut renderer = HotRenderer::new(Assets);
        let analysis = renderer.analyze(Arc::from(document)).unwrap();
        let mut recorder = Recorder::default();
        renderer
            .render_pages(&analysis, &[0], &mut recorder)
            .unwrap();
        let drawing = analysis
            .drawings(&mut DrawingFonts::default(), &[0])
            .unwrap()
            .remove(0);

        let (mut glyphs, mut sizes, mut rules) = (Vec::new(), Vec::new(), Vec::new());
        for op in &drawing.ops {
            match op {
                DrawOp::Glyphs(run) => {
                    sizes.push(run.size_bp);
                    glyphs.extend(run.glyphs.iter().map(|glyph| (glyph.id, glyph.x, glyph.y)));
                }
                DrawOp::Rule(rule) => {
                    rules.push((rule.x, rule.y, rule.width_bp, rule.height_bp));
                }
                other => panic!("unexpected {other:?}"),
            }
        }
        assert!(!glyphs.is_empty());
        assert_eq!(glyphs, recorder.glyphs);
        assert_eq!(sizes, recorder.sizes);
        assert_eq!(rules, recorder.rules);
    }
}
