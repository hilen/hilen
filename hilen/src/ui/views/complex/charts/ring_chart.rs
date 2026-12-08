use std::f32::consts::TAU;

use crate::{
    self as hilen,
    deps::{
        refs::{Weak, weak_from_ref},
        vents::Event,
    },
    gm::{
        ToF32,
        color::{CLEAR, Color},
        flat::{Point, StrokeStyle, VectorPath},
    },
    ui::{
        DrawingView, DynamicColor, FillRule, Setup, Theme, UIColor, UIEvents, ViewData, ViewFrame, ViewTouch,
        view,
    },
};

const CENTER: DynamicColor = DynamicColor::new(Color::hex("#E5E5EA"), Color::hex("#3A3A3C"));
const PALETTE: [DynamicColor; 8] = [
    DynamicColor::new(Color::hex("#F25C5C"), Color::hex("#FF6B6B")),
    DynamicColor::new(Color::hex("#F2AE2E"), Color::hex("#FFD166")),
    DynamicColor::new(Color::hex("#06B88F"), Color::hex("#06D6A0")),
    DynamicColor::new(Color::hex("#2FA4D9"), Color::hex("#4CC9F0")),
    DynamicColor::new(Color::hex("#8C5BDB"), Color::hex("#A783F5")),
    DynamicColor::new(Color::hex("#E2407A"), Color::hex("#F72585")),
    DynamicColor::new(Color::hex("#EE7A2F"), Color::hex("#FF9F5A")),
    DynamicColor::new(Color::hex("#4F72D9"), Color::hex("#7C9BFF")),
];
const RINGS: usize = 4;
/// The share of the radius the center takes.
const CENTER_SHARE: f32 = 0.3;
/// Points between the rings and between the pieces of a ring.
const GAP: f32 = 2.0;
/// A piece with less color than this at its outer edge, after the gaps on
/// both sides, is left out with its children. A folder of thousands of
/// small files drew a fan of stray hairlines.
const MIN_WIDTH: f32 = 2.0;
/// The arcs are polygons with a corner every 3 degrees.
const STEP: f32 = TAU / 120.0;
/// Each ring keeps this share of the alpha of the ring inside it, so the
/// background shows through more the deeper a piece is, light or dark.
const FADE: f32 = 0.72;
/// The line around the lit piece, in the color of text.
const OUTLINE: DynamicColor = DynamicColor::new(Color::hex("#1C1C1E"), Color::hex("#F2F2F4"));
const OUTLINE_WIDTH: f32 = 2.0;
/// How far a lit piece goes toward white.
const LIGHT: f32 = 0.3;
/// The hue of the first piece of `set_hue_by_angle` and how far the hues turn
/// over the pieces of the first ring, green through blue, pink and orange.
const HUE_START: f32 = 130.0;
const HUE_TURN: f32 = 330.0;

/// A piece of a ring chart with the pieces of the next ring inside it, like
/// a folder with what it holds. A child takes its share of the angle of its
/// parent, so children that add up to less than the parent leave a gap.
#[derive(Clone, Default)]
pub struct RingPiece {
    pub value:    f64,
    /// `None` takes the color of the parent with less alpha. A piece of
    /// the first ring with none takes a color of the chart's own set.
    pub color:    Option<UIColor>,
    pub children: Vec<RingPiece>,
}

impl RingPiece {
    pub fn new(value: f64) -> Self {
        Self {
            value,
            ..Self::default()
        }
    }

    pub fn color(mut self, color: impl Into<UIColor>) -> Self {
        self.color = Some(color.into());
        self
    }

    pub fn children(mut self, children: impl IntoIterator<Item = RingPiece>) -> Self {
        self.children = children.into_iter().collect();
        self
    }
}

/// What a point of a ring chart is on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RingHit {
    Center,
    /// The indexes from the first ring down, `[2, 0]` is the first child of
    /// the third piece.
    Piece(Vec<usize>),
}

struct Drawn {
    path:  Vec<usize>,
    inner: f32,
    outer: f32,
    /// Radians from the top, clockwise.
    start: f32,
    end:   f32,
    color: Color,
}

struct Rings {
    center: Point,
    /// The radius of the center, then the outer radius of each ring.
    edges:  Vec<f32>,
}

impl Rings {
    fn core(&self) -> f32 {
        self.edges[0]
    }

    fn count(&self) -> usize {
        self.edges.len() - 1
    }

    fn has_room(&self) -> bool {
        self.edges.last().is_some_and(|outer| *outer > self.core())
    }
}

/// The colors of `set_hue_by_angle`.
#[derive(Clone, Copy)]
struct Hues {
    /// The angle the pieces of the first ring take together, the rainbow
    /// runs over it once.
    span: f32,
    dark: bool,
}

impl Hues {
    fn color(self, angle: f32, depth: usize) -> Color {
        let share = (angle / self.span.max(f32::EPSILON)).clamp(0.0, 1.0);
        let hue = (HUE_START + HUE_TURN * share).rem_euclid(360.0);
        let depth = depth.to_f32();
        let base = if self.dark { 0.6 } else { 0.55 };
        hsl(
            hue,
            (0.72 - 0.04 * depth).max(0.35),
            (base + 0.06 * depth).min(0.86),
        )
    }
}

/// What every piece of 1 layout reads.
struct Layout<'a> {
    rings: &'a Rings,
    hues:  Option<Hues>,
}

/// Rings of pieces around a center, each ring 1 level deeper, like the
/// folders of a disk around the folder that holds them. The angle of a piece
/// is its share of its parent. The pointer over a piece or the center lights
/// it and sends `hover_changed`, a tap sends `tapped`. The chart is a circle
/// as big as the shorter side of the view, in its middle.
#[view]
pub struct RingChart {
    pieces:        Vec<RingPiece>,
    total:         Option<f64>,
    rings:         usize,
    falloff:       f32,
    hue_by_angle:  bool,
    center:        Option<UIColor>,
    center_border: Option<(f32, UIColor)>,
    lit:           Option<RingHit>,
    drawn:         Vec<Drawn>,

    /// The piece or the center under the pointer changed, `None` when the
    /// pointer is on neither.
    pub hover_changed: Event<Option<RingHit>>,
    pub tapped:        Event<RingHit>,

    #[init]
    plot: DrawingView,
}

impl RingChart {
    /// Replaces the pieces of the first ring.
    pub fn set_pieces(&self, pieces: impl IntoIterator<Item = RingPiece>) -> &Self {
        let mut this = weak_from_ref(self);
        this.pieces = pieces.into_iter().collect();
        this.lit = None;
        self.redraw();
        self
    }

    /// The value of the whole first ring, `None` for the sum of its pieces.
    /// A bigger total leaves the rest of the ring empty, like the free space
    /// of a disk.
    pub fn set_total(&self, total: Option<f64>) -> &Self {
        weak_from_ref(self).total = total;
        self.redraw();
        self
    }

    /// How many rings are drawn, 4 by default. Deeper pieces are left out.
    pub fn set_rings(&self, rings: usize) -> &Self {
        weak_from_ref(self).rings = rings;
        self.redraw();
        self
    }

    /// Each ring is `share` as wide as the ring inside it, 1 by default. A
    /// share under 1 gives the inner rings with the big pieces more room and
    /// the outer rings with the many small ones less.
    pub fn set_ring_falloff(&self, share: f32) -> &Self {
        weak_from_ref(self).falloff = share;
        self.redraw();
        self
    }

    /// Gives every piece without its own color a hue by where it sits
    /// around the chart, a rainbow over the pieces of the first ring, and
    /// lighter in each ring further out. Off by default, then the first ring
    /// takes the colors of the chart's set and the rings outside it fade.
    pub fn set_hue_by_angle(&self, on: bool) -> &Self {
        weak_from_ref(self).hue_by_angle = on;
        self.redraw();
        self
    }

    pub fn set_center_color(&self, color: impl Into<UIColor>) -> &Self {
        weak_from_ref(self).center = Some(color.into());
        self.redraw();
        self
    }

    /// A line of `width` points around the center.
    pub fn set_center_border(&self, width: f32, color: impl Into<UIColor>) -> &Self {
        weak_from_ref(self).center_border = Some((width, color.into()));
        self.redraw();
        self
    }

    /// The piece or the center that is lit, the one under the pointer.
    pub fn lit(&self) -> Option<&RingHit> {
        self.lit.as_ref()
    }

    /// What `point` of the view is on, `None` for a gap, an empty part of a
    /// ring or a place outside the rings.
    pub fn hit(&self, point: impl Into<Point>) -> Option<RingHit> {
        let point = point.into();
        let rings = self.rings_now();
        let (dx, dy) = (point.x - rings.center.x, point.y - rings.center.y);
        let distance = dx.hypot(dy);
        if distance <= rings.core() {
            return Some(RingHit::Center);
        }
        let angle = dx.atan2(-dy).rem_euclid(TAU);
        self.drawn
            .iter()
            .find(|piece| {
                (piece.inner..piece.outer).contains(&distance) && (piece.start..piece.end).contains(&angle)
            })
            .map(|piece| RingHit::Piece(piece.path.clone()))
    }

    /// The middle of a drawn piece in the points of the view, `None` when the
    /// piece is too deep or too thin to be drawn.
    pub fn piece_center(&self, path: &[usize]) -> Option<Point> {
        let rings = self.rings_now();
        self.drawn.iter().find(|piece| piece.path == path).map(|piece| {
            at(
                rings.center,
                f32::midpoint(piece.inner, piece.outer),
                f32::midpoint(piece.start, piece.end),
            )
        })
    }

    fn rings_now(&self) -> Rings {
        let size = self.size();
        let radius = (size.width.min(size.height) / 2.0).max(0.0);
        let count = if self.rings == 0 { RINGS } else { self.rings };
        let falloff = if self.falloff > 0.0 { self.falloff } else { 1.0 };
        let core = radius * CENTER_SHARE;
        let mut weights = Vec::with_capacity(count);
        let mut weight = 1.0;
        for _ in 0..count {
            weights.push(weight);
            weight *= falloff;
        }
        let sum: f32 = weights.iter().sum();
        let mut edges = Vec::with_capacity(count + 1);
        let mut edge = core;
        edges.push(edge);
        for weight in weights {
            edge += (radius - core) * weight / sum;
            edges.push(edge);
        }
        Rings {
            center: Point::new(size.width / 2.0, size.height / 2.0),
            edges,
        }
    }

    /// Lays the pieces out again and paints them, for new data, a new size
    /// or a new theme.
    fn redraw(&self) {
        let mut this = weak_from_ref(self);
        let rings = this.rings_now();
        let mut drawn = Vec::new();
        if rings.has_room() {
            let sum: f64 = this.pieces.iter().map(|piece| piece.value.max(0.0)).sum();
            let whole = this.total.unwrap_or(sum).max(sum).max(f64::MIN_POSITIVE);
            let layout = Layout {
                rings: &rings,
                hues:  this.hue_by_angle.then(|| Hues {
                    span: (sum / whole).to_f32() * TAU,
                    dark: Theme::current() == Theme::Dark,
                }),
            };
            let mut start = 0.0;
            for (index, piece) in this.pieces.iter().enumerate() {
                let sweep = (piece.value.max(0.0) / whole).to_f32() * TAU;
                let color = PALETTE[index % PALETTE.len()].resolve();
                lay(piece, vec![index], (start, sweep), color, &layout, &mut drawn);
                start += sweep;
            }
        }
        this.drawn = drawn;
        this.paint();
    }

    fn paint(&self) {
        let this = weak_from_ref(self);
        this.plot.remove_all_paths();
        let rings = this.rings_now();
        if !rings.has_room() {
            return;
        }
        let mut outline = None;
        for piece in &this.drawn {
            let lit = matches!(&this.lit, Some(RingHit::Piece(path)) if *path == piece.path);
            let color = if lit { lighter(piece.color) } else { piece.color };
            if let Some(path) = sector(rings.center, piece) {
                this.plot.add_fill(&path, color, FillRule::NonZero);
                if lit {
                    outline = Some(path);
                }
            }
        }
        let circle = VectorPath::circle(rings.center, rings.core());
        let center = this.center.unwrap_or(CENTER.into()).resolve();
        if this.lit == Some(RingHit::Center) {
            this.plot.add_fill(&circle, lighter(center), FillRule::NonZero);
            outline = Some(VectorPath::circle(rings.center, rings.core()));
        } else {
            this.plot.add_fill(&circle, center, FillRule::NonZero);
        }
        if let Some((width, color)) = this.center_border {
            this.plot.add_stroke(&circle, color.resolve(), StrokeStyle::width(width));
        }
        // A lighter fill alone looks like the faded children on a light
        // page, the outline marks the lit piece in both themes.
        if let Some(path) = outline {
            this.plot
                .add_stroke(&path, OUTLINE.resolve(), StrokeStyle::width(OUTLINE_WIDTH));
        }
    }

    fn light(mut self: Weak<Self>, hit: Option<RingHit>) {
        if self.is_null() || self.lit == hit {
            return;
        }
        self.lit.clone_from(&hit);
        self.paint();
        self.hover_changed.trigger(hit);
    }
}

impl Setup for RingChart {
    fn setup(self: Weak<Self>) {
        self.set_color(CLEAR);
        self.plot.set_color(CLEAR);
        self.plot.place().back();
        self.size_changed().sub(move || self.redraw());
        UIEvents::theme_changed().sub(self, move || self.redraw());

        self.enable_touch();
        self.touch().up_inside.val(self, move |touch| {
            if let Some(hit) = self.hit(touch.position) {
                self.tapped.trigger(hit);
            }
        });

        // A view gets its own `moved` only while it is pressed, the moves of
        // a free pointer come from `pointer_moved` while it is over the chart.
        self.enable_hover();
        self.touch().hovered.val(self, move |over| {
            if over {
                UIEvents::pointer_moved().val(self, move |point| {
                    let frame = self.absolute_frame();
                    self.light(self.hit(Point::new(point.x - frame.x(), point.y - frame.y())));
                });
            } else {
                UIEvents::pointer_moved().unsubscribe(self);
                self.light(None);
            }
        });
    }
}

/// Places `piece` and the pieces inside it. `inherited` is the color it
/// takes when it has none of its own and the hues are off.
fn lay(
    piece: &RingPiece,
    path: Vec<usize>,
    span: (f32, f32),
    inherited: Color,
    layout: &Layout,
    out: &mut Vec<Drawn>,
) {
    let depth = path.len() - 1;
    if depth >= layout.rings.count() {
        return;
    }
    let (start, sweep) = span;
    let outer = layout.rings.edges[depth + 1];
    if sweep * outer < GAP + MIN_WIDTH {
        return;
    }
    let color = match (piece.color, layout.hues) {
        (Some(own), _) => own.resolve(),
        (None, Some(hues)) => hues.color(start + sweep / 2.0, depth),
        (None, None) => inherited,
    };
    let sum: f64 = piece.children.iter().map(|child| child.value.max(0.0)).sum();
    let whole = piece.value.max(sum).max(f64::MIN_POSITIVE);
    let mut at = start;
    for (index, child) in piece.children.iter().enumerate() {
        let part = (child.value.max(0.0) / whole).to_f32() * sweep;
        let mut child_path = path.clone();
        child_path.push(index);
        let faded = color.with_alpha(color.a * FADE);
        lay(child, child_path, (at, part), faded, layout, out);
        at += part;
    }
    out.push(Drawn {
        path,
        inner: layout.rings.edges[depth] + GAP,
        outer,
        start,
        end: start + sweep,
        color,
    });
}

/// A color from a hue in degrees and a saturation and a lightness from 0
/// to 1.
fn hsl(hue: f32, saturation: f32, lightness: f32) -> Color {
    let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let sixth = hue.rem_euclid(360.0) / 60.0;
    let x = chroma * (1.0 - (sixth.rem_euclid(2.0) - 1.0).abs());
    let (r, g, b) = if sixth < 1.0 {
        (chroma, x, 0.0)
    } else if sixth < 2.0 {
        (x, chroma, 0.0)
    } else if sixth < 3.0 {
        (0.0, chroma, x)
    } else if sixth < 4.0 {
        (0.0, x, chroma)
    } else if sixth < 5.0 {
        (x, 0.0, chroma)
    } else {
        (chroma, 0.0, x)
    };
    let base = lightness - chroma / 2.0;
    Color::rgba(r + base, g + base, b + base, 1.0)
}

/// The outline of a piece, with half a gap cut off each side so the gaps
/// between pieces are as wide at the inner edge as at the outer one.
fn sector(center: Point, piece: &Drawn) -> Option<VectorPath> {
    let outer_cut = GAP / 2.0 / piece.outer;
    let (outer_start, outer_end) = (piece.start + outer_cut, piece.end - outer_cut);
    if outer_end <= outer_start {
        return None;
    }
    let inner_cut = GAP / 2.0 / piece.inner;
    let middle = f32::midpoint(piece.start, piece.end);
    let (inner_start, inner_end) = if piece.end - piece.start > inner_cut * 2.0 {
        (piece.start + inner_cut, piece.end - inner_cut)
    } else {
        (middle, middle)
    };
    let mut points = Vec::new();
    let mut angle = outer_start;
    while angle < outer_end {
        points.push(at(center, piece.outer, angle));
        angle += STEP;
    }
    points.push(at(center, piece.outer, outer_end));
    let mut angle = inner_end;
    while angle > inner_start {
        points.push(at(center, piece.inner, angle));
        angle -= STEP;
    }
    points.push(at(center, piece.inner, inner_start));
    Some(VectorPath::polygon(points))
}

/// The point at `radius` from `center`, `angle` radians clockwise from the
/// top.
fn at(center: Point, radius: f32, angle: f32) -> Point {
    Point::new(center.x + radius * angle.sin(), center.y - radius * angle.cos())
}

fn lighter(color: Color) -> Color {
    Color::rgba(
        color.r + (1.0 - color.r) * LIGHT,
        color.g + (1.0 - color.g) * LIGHT,
        color.b + (1.0 - color.b) * LIGHT,
        color.a,
    )
}
