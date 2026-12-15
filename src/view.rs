//! `MdView`: a GtkSourceView that paints the parts of the Markdown look a
//! text tag cannot: rounded code cards, quote bars, callouts, rules and
//! inline images.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::glib;
use gtk::{gdk, graphene, gsk, pango};
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use sourceview::prelude::*;
use sourceview::subclass::prelude::*;

use crate::vector::MathShape;

#[derive(Clone, Debug)]
pub enum ItemKind {
    /// `inline_render`: the block has a picture in Write mode, so its card
    /// only shows while the cursor is inside it.
    Code { label: String, inline_render: bool },
    Rendered { texture: gdk::Texture, w: f32, h: f32, scale: f32 },
    /// A formula drawn as vector shapes, `em` pixels to the em. `at`: the
    /// line and byte index of an inline formula's slot; `None` for a display
    /// formula, drawn under its block.
    Math { shape: Rc<MathShape>, em: f32, at: Option<(i32, i32)> },
    Quote { color: gdk::RGBA, fill: bool },
    Front,
    Rule,
    Image { texture: gdk::Texture, w: f32, h: f32 },
}

#[derive(Clone, Debug)]
pub struct Item {
    pub kind: ItemKind,
    pub lines: (i32, i32),
}

#[derive(Clone, Debug)]
pub struct Paint {
    pub card: gdk::RGBA,
    pub card_border: gdk::RGBA,
    pub label: gdk::RGBA,
    pub rule: gdk::RGBA,
    pub quote: gdk::RGBA,
    pub text: gdk::RGBA,
}

impl Default for Paint {
    fn default() -> Self {
        let c = gdk::RGBA::new(0.5, 0.5, 0.5, 0.1);
        Paint { card: c, card_border: c, label: c, rule: c, quote: c, text: gdk::RGBA::new(0.5, 0.5, 0.5, 1.0) }
    }
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct MdView {
        pub items: RefCell<Vec<Item>>,
        pub paint: RefCell<Paint>,
        pub rich: Cell<bool>,
        pub active: Cell<(i32, i32)>,
        pub max_width: Cell<i32>,
        pub min_margin: Cell<i32>,
        pub margin_pending: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for MdView {
        const NAME: &'static str = "LucentMdView";
        type Type = super::MdView;
        type ParentType = sourceview::View;
    }

    impl ObjectImpl for MdView {}

    impl WidgetImpl for MdView {
        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            self.parent_size_allocate(width, height, baseline);
            let obj = self.obj();
            let max = self.max_width.get();
            let min = self.min_margin.get();
            let gutter = if obj.shows_line_numbers() { 48 } else { 0 };
            let margin = if max > 0 { ((width - gutter - max) / 2).max(min) } else { min };
            if (obj.left_margin() != margin || obj.right_margin() != margin) && !self.margin_pending.get() {
                self.margin_pending.set(true);
                let weak = obj.downgrade();
                glib::idle_add_local_once(move || {
                    if let Some(v) = weak.upgrade() {
                        v.imp().margin_pending.set(false);
                        v.set_left_margin(margin);
                        v.set_right_margin(margin);
                    }
                });
            }
        }
    }

    impl TextViewImpl for MdView {
        fn snapshot_layer(&self, layer: gtk::TextViewLayer, snapshot: gtk::Snapshot) {
            if layer == gtk::TextViewLayer::BelowText {
                self.draw_below(&snapshot);
            }
            self.parent_snapshot_layer(layer, snapshot.clone());
            if layer == gtk::TextViewLayer::AboveText {
                self.draw_above(&snapshot);
            }
        }
    }

    impl ViewImpl for MdView {}

    impl MdView {
        fn yspan(&self, lines: (i32, i32)) -> Option<(f32, f32)> {
            let obj = self.obj();
            let buf = obj.buffer();
            let a = buf.iter_at_line(lines.0)?;
            let b = buf.iter_at_line(lines.1).unwrap_or_else(|| buf.end_iter());
            let (y0, _) = obj.line_yrange(&a);
            let (y1, h1) = obj.line_yrange(&b);
            // In Write mode a line's gap is above it, and belongs to the line before.
            let gap = if self.rich.get() { LINE_GAP as f32 } else { 0.0 };
            Some((y0 as f32 + gap, (y1 + h1) as f32 + gap))
        }

        fn column(&self) -> (f32, f32) {
            let obj = self.obj();
            let vis = obj.visible_rect();
            let left = obj.left_margin() as f32;
            let right = (vis.width() - obj.right_margin()) as f32;
            (left, right.max(left + 40.0))
        }

        fn is_active(&self, lines: (i32, i32)) -> bool {
            let (a, b) = self.active.get();
            lines.0 <= b && a <= lines.1
        }

        fn draw_below(&self, snapshot: &gtk::Snapshot) {
            let items = self.items.borrow();
            if items.is_empty() {
                return;
            }
            let paint = self.paint.borrow();
            let vis = self.obj().visible_rect();
            let (top, bottom) = (vis.y() as f32 - 50.0, (vis.y() + vis.height()) as f32 + 50.0);
            let (left, right) = self.column();
            let rich = self.rich.get();
            for item in items.iter() {
                let Some((y0, y1)) = self.yspan(item.lines) else { continue };
                if y1 < top || y0 > bottom {
                    continue;
                }
                if let ItemKind::Code { inline_render: true, .. } = item.kind {
                    if rich && !self.is_active(item.lines) {
                        continue;
                    }
                }
                match &item.kind {
                    ItemKind::Code { .. } | ItemKind::Front => {
                        let pad = if rich { 16.0 } else { 10.0 };
                        let r = graphene::Rect::new(left - pad, y0, right - left + 2.0 * pad, y1 - y0);
                        let radius = if rich { 12.0 } else { 8.0 };
                        let rr = gsk::RoundedRect::from_rect(r, radius);
                        let (fill, border) = if matches!(item.kind, ItemKind::Front) {
                            let mut f = paint.card;
                            f.set_alpha(f.alpha() * 0.6);
                            (f, paint.card_border)
                        } else {
                            (paint.card, paint.card_border)
                        };
                        snapshot.push_rounded_clip(&rr);
                        snapshot.append_color(&fill, &r);
                        snapshot.pop();
                        snapshot.append_border(&rr, &[1.0; 4], &[border; 4]);
                    }
                    ItemKind::Quote { color, fill } => {
                        let x = left - if rich { 18.0 } else { 12.0 };
                        if *fill {
                            let r = graphene::Rect::new(x, y0, right - x + 8.0, y1 - y0);
                            let mut c = *color;
                            c.set_alpha(0.085);
                            let rr = gsk::RoundedRect::from_rect(r, 10.0);
                            snapshot.push_rounded_clip(&rr);
                            snapshot.append_color(&c, &r);
                            snapshot.pop();
                        }
                        let bar = graphene::Rect::new(x, y0 + 2.0, 3.0, (y1 - y0 - 4.0).max(4.0));
                        let rr = gsk::RoundedRect::from_rect(bar, 1.5);
                        snapshot.push_rounded_clip(&rr);
                        snapshot.append_color(color, &bar);
                        snapshot.pop();
                    }
                    _ => {}
                }
            }
        }

        fn draw_above(&self, snapshot: &gtk::Snapshot) {
            let items = self.items.borrow();
            if items.is_empty() {
                return;
            }
            let obj = self.obj();
            let paint = self.paint.borrow();
            let vis = obj.visible_rect();
            let (top, bottom) = (vis.y() as f32 - 400.0, (vis.y() + vis.height()) as f32 + 50.0);
            let (left, right) = self.column();
            let rich = self.rich.get();
            for item in items.iter() {
                let Some((y0, y1)) = self.yspan(item.lines) else { continue };
                if y1 < top || y0 > bottom {
                    continue;
                }
                match &item.kind {
                    ItemKind::Rule if rich && !self.is_active(item.lines) => {
                        let y = ((y0 + y1) / 2.0).round();
                        let r = graphene::Rect::new(left, y, right - left, 1.0);
                        let stops = [
                            gsk::ColorStop::new(0.0, gdk::RGBA::new(0.0, 0.0, 0.0, 0.0)),
                            gsk::ColorStop::new(0.5, paint.rule),
                            gsk::ColorStop::new(1.0, gdk::RGBA::new(0.0, 0.0, 0.0, 0.0)),
                        ];
                        snapshot.append_linear_gradient(
                            &r,
                            &graphene::Point::new(left, y),
                            &graphene::Point::new(right, y),
                            &stops,
                        );
                    }
                    ItemKind::Code { label, inline_render: false } if rich && !label.is_empty() && !self.is_active(item.lines) => {
                        let layout = obj.create_pango_layout(Some(label));
                        let mut desc = pango::FontDescription::new();
                        desc.set_family("Inter, Cantarell, sans-serif");
                        desc.set_absolute_size(10.5 * pango::SCALE as f64);
                        desc.set_weight(pango::Weight::Semibold);
                        layout.set_font_description(Some(&desc));
                        let (_, logical) = layout.pixel_extents();
                        snapshot.save();
                        snapshot.translate(&graphene::Point::new(right + 4.0 - logical.width() as f32, y0 + 7.0));
                        snapshot.append_layout(&layout, &paint.label);
                        snapshot.restore();
                    }
                    ItemKind::Rendered { texture, w, h, scale } if rich && !self.is_active(item.lines) => {
                        let col = right - left;
                        let k = if *w > col { col / w } else { 1.0 };
                        let (dw, dh) = (w * k, h * k);
                        let x = left + (col - dw) / 2.0;
                        let Some((ly, _)) = self.yspan((item.lines.1, item.lines.1)) else { continue };
                        let y = ly + 6.0;
                        let full = graphene::Rect::new(
                            x,
                            y,
                            texture.width() as f32 / scale * k,
                            texture.height() as f32 / scale * k,
                        );
                        snapshot.push_clip(&graphene::Rect::new(x, y, dw, dh));
                        snapshot.append_texture(texture, &full);
                        snapshot.pop();
                    }
                    ItemKind::Math { shape, em, at } if rich && !self.is_active(item.lines) => {
                        let color = paint.text;
                        match at {
                            Some((line, index)) => {
                                let Some(iter) = obj.buffer().iter_at_line_index(*line, *index) else { continue };
                                // The slot is exactly as wide as the formula and
                                // its run reaches exactly the formula's ascent
                                // above the baseline: the caret rectangle at its
                                // start reports both. (iter_location is off when
                                // hidden text precedes it on the line.)
                                let (caret, _) = obj.cursor_locations(Some(&iter));
                                let x = caret.x() as f32;
                                let baseline = caret.y() as f32 + shape.ascent.max(0.0) * em;
                                draw_math(snapshot, shape, x, baseline, *em, &color);
                            }
                            None => {
                                let col = right - left;
                                let e = if shape.width * em > col { col / shape.width } else { *em };
                                let x = left + (col - shape.width * e) / 2.0;
                                let Some((ly, _)) = self.yspan((item.lines.1, item.lines.1)) else { continue };
                                let baseline = ly + MATH_PAD + shape.ascent * e;
                                draw_math(snapshot, shape, x, baseline, e, &color);
                            }
                        }
                    }
                    ItemKind::Image { texture, w, h } => {
                        let r = graphene::Rect::new(left, y0 + 6.0, *w, *h);
                        let rr = gsk::RoundedRect::from_rect(r, 10.0);
                        snapshot.push_rounded_clip(&rr);
                        snapshot.append_texture(texture, &r);
                        snapshot.pop();
                    }
                    _ => {}
                }
            }
        }
    }
}

/// Space between lines in Write mode, in pixels.
///
/// It must go above lines (`pixels-above-lines`), never below them. For a
/// click in the space below a line, GTK (4.18) takes the line's length with
/// its hidden text for one without it, runs on into the lines that follow,
/// and aborts: "Byte index … is off the end of the line".
pub const LINE_GAP: i32 = 7;

/// Space above a display formula, in pixels.
pub const MATH_PAD: f32 = 8.0;

fn draw_math(snapshot: &gtk::Snapshot, shape: &MathShape, x: f32, baseline: f32, em: f32, color: &gdk::RGBA) {
    snapshot.save();
    snapshot.translate(&graphene::Point::new(x, baseline));
    snapshot.scale(em, em);
    for (c, path) in &shape.fills {
        snapshot.append_fill(path, gsk::FillRule::Winding, c.as_ref().unwrap_or(color));
    }
    snapshot.restore();
}

glib::wrapper! {
    pub struct MdView(ObjectSubclass<imp::MdView>)
        @extends sourceview::View, gtk::TextView, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Scrollable;
}

impl MdView {
    pub fn new() -> Self {
        glib::Object::new()
    }

    pub fn set_items(&self, items: Vec<Item>) {
        *self.imp().items.borrow_mut() = items;
        self.queue_draw();
    }

    pub fn set_paint(&self, paint: Paint) {
        *self.imp().paint.borrow_mut() = paint;
        self.queue_draw();
    }

    pub fn set_rich(&self, rich: bool) {
        self.imp().rich.set(rich);
        self.queue_draw();
    }

    pub fn set_active(&self, lines: (i32, i32)) {
        self.imp().active.set(lines);
        self.queue_draw();
    }

    /// Center a column of at most `max` pixels, never closer than `min` to the edges.
    pub fn set_column(&self, max: i32, min: i32) {
        self.imp().max_width.set(max);
        self.imp().min_margin.set(min);
        self.queue_allocate();
    }
}

impl Default for MdView {
    fn default() -> Self {
        Self::new()
    }
}
