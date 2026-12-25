//! Computed CSS style model used by the native HTML layout engine.
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self { Self { r, g, b, a } }
    pub const fn transparent() -> Self { Self { r: 0, g: 0, b: 0, a: 0 } }
    pub const fn black() -> Self { Self { r: 0, g: 0, b: 0, a: 255 } }
    pub const fn white() -> Self { Self { r: 255, g: 255, b: 255, a: 255 } }
    pub fn with_alpha(self, factor: f32) -> Self {
        Self { a: (self.a as f32 * factor.clamp(0.0, 1.0)).round() as u8, ..self }
    }
    pub fn is_visible(self) -> bool { self.a > 0 }
    pub fn to_gpui(self) -> gpui_fluent_ui::Rgba {
        gpui_fluent_ui::Rgba {
            r: self.r as f32 / 255.0,
            g: self.g as f32 / 255.0,
            b: self.b as f32 / 255.0,
            a: self.a as f32 / 255.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Display {
    None,
    Block,
    Inline,
    InlineBlock,
    Flex,
    InlineFlex,
    Grid,
    InlineGrid,
    Table,
    InlineTable,
    TableRow,
    TableCell,
    TableRowGroup,
    TableHeaderGroup,
    TableFooterGroup,
    TableColumn,
    TableColumnGroup,
    TableCaption,
    ListItem,
}

impl Display {
    pub fn is_inline_level(self) -> bool {
        matches!(self, Display::Inline | Display::InlineBlock | Display::InlineFlex | Display::InlineGrid | Display::InlineTable)
    }
    pub fn is_block_level(self) -> bool {
        !matches!(self, Display::None) && !self.is_inline_level()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Size {
    Auto,
    Px(f32),
    Pct(f32),
    Calc { px: f32, pct: f32 },
}

impl Size {
    pub fn px(self) -> f32 {
        match self { Size::Px(v) => v, _ => 0.0 }
    }
    pub fn is_auto(self) -> bool { matches!(self, Size::Auto) }
    pub fn resolve_width(self, containing: f32) -> Option<f32> {
        match self {
            Size::Auto => None,
            Size::Px(v) => Some(v),
            Size::Pct(p) => Some(containing * p / 100.0),
            Size::Calc { px, pct } => Some(px + containing * pct / 100.0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BorderStyle {
    None,
    Solid,
    Dashed,
    Dotted,
    Double,
    Groove,
    Ridge,
    Inset,
    Outset,
}

impl BorderStyle {
    pub fn is_visible(self) -> bool { !matches!(self, BorderStyle::None) }
}

#[derive(Clone, Debug)]
pub struct BorderSide {
    pub width: f32,
    pub color: Option<Color>,
    pub style: BorderStyle,
}

impl BorderSide {
    pub fn none() -> Self { Self { width: 0.0, color: None, style: BorderStyle::None } }
    pub fn effective_width(&self) -> f32 {
        if self.style.is_visible() { self.width.max(0.0) } else { 0.0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LineHeight {
    Normal,
    Factor(f32),
    Px(f32),
}

impl LineHeight {
    pub fn resolve(&self, font_size: f32) -> f32 {
        match *self {
            LineHeight::Normal => font_size * 1.2,
            LineHeight::Factor(f) => font_size * f,
            LineHeight::Px(px) => px,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontStyleKind { Normal, Italic }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAlign { Left, Center, Right, Justify }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextTransform { None, Uppercase, Lowercase, Capitalize }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WhiteSpace { Normal, Nowrap, Pre, PreWrap, PreLine }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextDecoration {
    pub underline: bool,
    pub line_through: bool,
    pub overline: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum VerticalAlign {
    Baseline,
    Top,
    Middle,
    Bottom,
    TextTop,
    TextBottom,
    Sub,
    Super,
    Length(f32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Position { Static, Relative, Absolute, Fixed }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FloatSide { None, Left, Right }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlexDirection { Row, RowReverse, Column, ColumnReverse }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlexWrap { NoWrap, Wrap, WrapReverse }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JustifyContent { FlexStart, FlexEnd, Center, SpaceBetween, SpaceAround, SpaceEvenly }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignItems { Stretch, FlexStart, FlexEnd, Center, Baseline }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignSelf { Auto, Stretch, FlexStart, FlexEnd, Center, Baseline }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignContent { Stretch, FlexStart, FlexEnd, Center, SpaceBetween, SpaceAround, SpaceEvenly }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoxSizing { ContentBox, BorderBox }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility { Visible, Hidden, Collapse }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListStyleType {
    Disc, Circle, Square, Decimal, DecimalLeadingZero,
    LowerAlpha, UpperAlpha, LowerRoman, UpperRoman, None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListStylePosition { Outside, Inside }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BorderCollapse { Separate, Collapse }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction { Ltr, Rtl }

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BackgroundSize {
    Auto,
    Cover,
    Contain,
    Explicit { w: Size, h: Size },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BgRepeat {
    Repeat,
    NoRepeat,
    RepeatX,
    RepeatY,
    Space,
    Round,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BackgroundPosition {
    Pct(f32),
    Px(f32),
}

impl Default for BackgroundPosition {
    fn default() -> Self { BackgroundPosition::Pct(0.0) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GradientKind {
    Linear,
    Radial,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GradientStop {
    pub color: Color,
    /// Offset along the gradient line in the range 0..1, if explicitly specified.
    pub pos: Option<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Gradient {
    pub kind: GradientKind,
    /// CSS angle in degrees (0 = to top, 90 = to right), or 180 (top to bottom).
    pub angle: f32,
    pub stops: Vec<GradientStop>,
    pub radial_shape: Option<String>,
    pub radial_position: [BackgroundPosition; 2],
}

#[derive(Clone, Debug, PartialEq)]
pub enum GridTrack {
    Fr(f32),
    Px(f32),
    Pct(f32),
    Auto,
    MinMax(Box<GridTrack>, Box<GridTrack>),
    AutoRepeat { fit: bool, tracks: Vec<GridTrack> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridAutoFlow { Row, Column, RowDense, ColumnDense }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct GridLinePlacement {
    pub start: Option<i32>,
    pub span: i32,
}

impl GridLinePlacement {
    pub fn span1() -> Self { Self { start: None, span: 1 } }
    pub fn is_auto(&self) -> bool { self.start.is_none() && self.span <= 1 }
}

#[derive(Clone, Debug, PartialEq)]
pub enum TransformOp {
    Translate(Size, Size),
    Scale(f32, f32),
}

#[derive(Clone, Debug, PartialEq)]
pub enum ClipPath {
    Inset { top: Size, right: Size, bottom: Size, left: Size },
    Rect { top: Size, right: Size, bottom: Size, left: Size },
    Circle { radius: Size, cx: Size, cy: Size },
    Ellipse { rx: Size, ry: Size, cx: Size, cy: Size },
    Polygon(Vec<(f32, f32)>),
}

/// Border sides order: top, right, bottom, left.
#[derive(Clone, Debug)]
pub struct ComputedStyle {
    pub display: Display,
    pub position: Position,
    pub float: FloatSide,
    pub clear: Option<FloatSide>,

    pub color: Color,
    pub background_color: Option<Color>,
    pub background_image: Option<String>,
    pub background_gradient: Option<Gradient>,
    pub background_size: BackgroundSize,
    pub background_repeat: [BgRepeat; 2],
    pub background_position: [BackgroundPosition; 2],

    pub font_family: String,
    pub font_size: f32,
    pub font_weight: u16,
    pub font_style: FontStyleKind,
    pub line_height: LineHeight,
    pub letter_spacing: f32,
    pub word_spacing: f32,
    pub text_align: TextAlign,
    pub text_decoration: TextDecoration,
    pub text_transform: TextTransform,
    pub white_space: WhiteSpace,
    pub vertical_align: VerticalAlign,
    pub direction: Direction,

    pub width: Size,
    pub height: Size,
    pub min_width: Size,
    pub max_width: Size,
    pub min_height: Size,
    pub max_height: Size,
    pub margin: [Size; 4],
    pub padding: [Size; 4],
    pub border: [BorderSide; 4],
    pub border_radius: [f32; 4],
    pub border_radius_pct: [f32; 4],
    pub box_sizing: BoxSizing,
    pub overflow_hidden: bool,
    pub opacity: f32,
    pub visibility: Visibility,

    pub top: Size,
    pub right: Size,
    pub bottom: Size,
    pub left: Size,

    pub flex_direction: FlexDirection,
    pub flex_wrap: FlexWrap,
    pub justify_content: JustifyContent,
    pub align_items: AlignItems,
    pub align_self: AlignSelf,
    pub align_content: AlignContent,
    pub flex_grow: f32,
    pub flex_shrink: f32,
    pub flex_basis: Size,
    pub order: i32,
    pub row_gap: f32,
    pub column_gap: f32,

    pub grid_template_columns: Vec<GridTrack>,
    pub grid_template_rows: Vec<GridTrack>,
    pub grid_auto_columns: Vec<GridTrack>,
    pub grid_auto_rows: Vec<GridTrack>,
    pub grid_auto_flow: GridAutoFlow,
    pub grid_column: GridLinePlacement,
    pub grid_row: GridLinePlacement,
    pub justify_items: AlignSelf,
    pub justify_self: AlignSelf,

    pub transform_ops: Vec<TransformOp>,
    pub transform_origin: [Size; 2],
    pub clip_path: Option<ClipPath>,

    pub list_style_type: ListStyleType,
    pub list_style_position: ListStylePosition,
    pub border_collapse: BorderCollapse,
    pub border_spacing: [f32; 2],
    pub word_wrap: bool,
    pub z_index: i32,
    pub vars: HashMap<String, String>,
}

impl ComputedStyle {
    pub fn initial() -> Self {
        Self {
            display: Display::Inline,
            position: Position::Static,
            float: FloatSide::None,
            clear: None,
            color: Color::black(),
            background_color: None,
            background_image: None,
            background_gradient: None,
            background_size: BackgroundSize::Auto,
            background_repeat: [BgRepeat::Repeat, BgRepeat::Repeat],
            background_position: [BackgroundPosition::Pct(0.0), BackgroundPosition::Pct(0.0)],
            font_family: "Times New Roman".into(),
            font_size: 16.0,
            font_weight: 400,
            font_style: FontStyleKind::Normal,
            line_height: LineHeight::Normal,
            letter_spacing: 0.0,
            word_spacing: 0.0,
            text_align: TextAlign::Left,
            text_decoration: TextDecoration::default(),
            text_transform: TextTransform::None,
            white_space: WhiteSpace::Normal,
            vertical_align: VerticalAlign::Baseline,
            direction: Direction::Ltr,
            width: Size::Auto,
            height: Size::Auto,
            min_width: Size::Auto,
            max_width: Size::Auto,
            min_height: Size::Auto,
            max_height: Size::Auto,
            margin: [Size::Px(0.0); 4],
            padding: [Size::Px(0.0); 4],
            border: [BorderSide::none(), BorderSide::none(), BorderSide::none(), BorderSide::none()],
            border_radius: [0.0; 4],
            border_radius_pct: [0.0; 4],
            box_sizing: BoxSizing::ContentBox,
            overflow_hidden: false,
            opacity: 1.0,
            visibility: Visibility::Visible,
            top: Size::Auto,
            right: Size::Auto,
            bottom: Size::Auto,
            left: Size::Auto,
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::NoWrap,
            justify_content: JustifyContent::FlexStart,
            align_items: AlignItems::Stretch,
            align_self: AlignSelf::Auto,
            align_content: AlignContent::Stretch,
            flex_grow: 0.0,
            flex_shrink: 1.0,
            flex_basis: Size::Auto,
            order: 0,
            row_gap: 0.0,
            column_gap: 0.0,
            grid_template_columns: Vec::new(),
            grid_template_rows: Vec::new(),
            grid_auto_columns: Vec::new(),
            grid_auto_rows: Vec::new(),
            grid_auto_flow: GridAutoFlow::Row,
            grid_column: GridLinePlacement::span1(),
            grid_row: GridLinePlacement::span1(),
            justify_items: AlignSelf::Stretch,
            justify_self: AlignSelf::Auto,
            transform_ops: Vec::new(),
            transform_origin: [Size::Pct(50.0), Size::Pct(50.0)],
            clip_path: None,
            list_style_type: ListStyleType::Disc,
            list_style_position: ListStylePosition::Outside,
            border_collapse: BorderCollapse::Separate,
            border_spacing: [2.0, 2.0],
            word_wrap: false,
            z_index: 0,
            vars: HashMap::new(),
        }
    }

    /// Initial style with all inherited CSS properties copied from `parent`.
    pub fn inherited_from(parent: &ComputedStyle) -> Self {
        let mut s = Self::initial();
        s.color = parent.color;
        s.font_family = parent.font_family.clone();
        s.font_size = parent.font_size;
        s.font_weight = parent.font_weight;
        s.font_style = parent.font_style;
        s.line_height = parent.line_height;
        s.letter_spacing = parent.letter_spacing;
        s.word_spacing = parent.word_spacing;
        s.text_align = parent.text_align;
        s.text_transform = parent.text_transform;
        s.white_space = parent.white_space;
        s.direction = parent.direction;
        s.list_style_type = parent.list_style_type;
        s.list_style_position = parent.list_style_position;
        s.visibility = parent.visibility;
        s.border_collapse = parent.border_collapse;
        s.border_spacing = parent.border_spacing;
        s.vars = parent.vars.clone();
        s
    }

    pub fn line_height_px(&self) -> f32 {
        self.line_height.resolve(self.font_size).max(0.0)
    }

    pub fn border_widths(&self) -> [f32; 4] {
        [
            self.border[0].effective_width(),
            self.border[1].effective_width(),
            self.border[2].effective_width(),
            self.border[3].effective_width(),
        ]
    }

    /// Resolve horizontal and vertical margins to pixels for layout, treating
    /// `auto` as zero and percentage margins against the containing width.
    pub fn resolved_margin(&self, containing_width: f32) -> [f32; 4] {
        let f = |v: Size| match v {
            Size::Auto => 0.0,
            Size::Px(x) => x,
            Size::Pct(p) => containing_width * p / 100.0,
            Size::Calc { px, pct } => px + containing_width * pct / 100.0,
        };
        [f(self.margin[0]), f(self.margin[1]), f(self.margin[2]), f(self.margin[3])]
    }

    pub fn resolved_padding(&self, containing_width: f32) -> [f32; 4] {
        let f = |v: Size| match v {
            Size::Auto => 0.0,
            Size::Px(x) => x.max(0.0),
            Size::Pct(p) => (containing_width * p / 100.0).max(0.0),
            Size::Calc { px, pct } => (px + containing_width * pct / 100.0).max(0.0),
        };
        [f(self.padding[0]), f(self.padding[1]), f(self.padding[2]), f(self.padding[3])]
    }

    pub fn is_bold(&self) -> bool { self.font_weight >= 600 }
}
