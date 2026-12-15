//! Turns MathJax's SVG output into GSK paths, so formulas are drawn as
//! vector shapes in the editor: sharp at any zoom, in the text's color.
//!
//! MathJax (with `fontCache: "none"`) writes every glyph as a `<path>`, every
//! rule as a `<rect>` or `<line>`, nested in `<g transform>` groups. That
//! small subset is all this reads; anything else (`<text>` for characters
//! outside MathJax's fonts) makes the conversion fail, and the editor keeps
//! showing the source.

use gtk::{gdk, gsk};

/// A formula in em units, origin on the baseline at its left edge, y down.
pub struct MathShape {
    /// Fills by color; `None` is the surrounding text color.
    pub fills: Vec<(Option<gdk::RGBA>, gsk::Path)>,
    pub width: f32,
    pub ascent: f32,
    pub depth: f32,
}

impl std::fmt::Debug for MathShape {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "MathShape({}x{}+{} em)", self.width, self.ascent, self.depth)
    }
}

#[derive(Clone, Copy)]
struct Affine([f32; 6]);

impl Affine {
    const ID: Affine = Affine([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

    fn then(self, inner: Affine) -> Affine {
        // self ∘ inner: apply `inner` first, then `self`.
        let [a, b, c, d, e, f] = self.0;
        let [a2, b2, c2, d2, e2, f2] = inner.0;
        Affine([
            a * a2 + c * b2,
            b * a2 + d * b2,
            a * c2 + c * d2,
            b * c2 + d * d2,
            a * e2 + c * f2 + e,
            b * e2 + d * f2 + f,
        ])
    }

    fn apply(&self, x: f32, y: f32) -> (f32, f32) {
        let [a, b, c, d, e, f] = self.0;
        (a * x + c * y + e, b * x + d * y + f)
    }
}

fn numbers(s: &str) -> Vec<f32> {
    let mut out = Vec::new();
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == b'-' || c == b'+' || c == b'.' || c.is_ascii_digit() {
            let start = i;
            i += 1;
            let mut dot = c == b'.';
            while i < b.len() {
                let c = b[i];
                if c.is_ascii_digit() {
                    i += 1;
                } else if c == b'.' && !dot {
                    dot = true;
                    i += 1;
                } else if (c == b'e' || c == b'E') && i + 1 < b.len() {
                    i += 1;
                    if b[i] == b'-' || b[i] == b'+' {
                        i += 1;
                    }
                } else {
                    break;
                }
            }
            if let Ok(v) = s[start..i].parse() {
                out.push(v);
            }
        } else {
            i += 1;
        }
    }
    out
}

fn parse_transform(s: &str) -> Affine {
    let mut m = Affine::ID;
    for part in s.split(')') {
        let Some((name, args)) = part.split_once('(') else { continue };
        let v = numbers(args);
        let t = match (name.trim().trim_start_matches(',').trim(), v.as_slice()) {
            ("translate", [x]) => Affine([1.0, 0.0, 0.0, 1.0, *x, 0.0]),
            ("translate", [x, y, ..]) => Affine([1.0, 0.0, 0.0, 1.0, *x, *y]),
            ("scale", [k]) => Affine([*k, 0.0, 0.0, *k, 0.0, 0.0]),
            ("scale", [x, y, ..]) => Affine([*x, 0.0, 0.0, *y, 0.0, 0.0]),
            ("matrix", [a, b, c, d, e, f]) => Affine([*a, *b, *c, *d, *e, *f]),
            ("rotate", [deg, ..]) => {
                let (s, c) = deg.to_radians().sin_cos();
                let r = Affine([c, s, -s, c, 0.0, 0.0]);
                if let [_, cx, cy] = v.as_slice() {
                    Affine([1.0, 0.0, 0.0, 1.0, *cx, *cy]).then(r).then(Affine([1.0, 0.0, 0.0, 1.0, -cx, -cy]))
                } else {
                    r
                }
            }
            _ => continue,
        };
        m = m.then(t);
    }
    m
}

/// Appends SVG path data to `pb`, mapped through `m`.
fn add_path_data(pb: &gsk::PathBuilder, d: &str, m: &Affine) {
    let b = d.as_bytes();
    let mut i = 0;
    let (mut cx, mut cy) = (0.0f32, 0.0f32);
    let (mut sx, mut sy) = (0.0f32, 0.0f32);
    // Last control point, for S and T.
    let mut last_c: Option<(f32, f32)> = None;
    let mut last_q: Option<(f32, f32)> = None;
    let mut cmd = b'M';
    let mut open = false;
    let to = |x: f32, y: f32| m.apply(x, y);
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_alphabetic() {
            cmd = c;
            i += 1;
            if cmd == b'Z' || cmd == b'z' {
                if open {
                    pb.close();
                    open = false;
                }
                cx = sx;
                cy = sy;
                last_c = None;
                last_q = None;
            }
            continue;
        }
        // Gather the numbers up to the next command letter.
        let start = i;
        while i < b.len() && !(b[i].is_ascii_alphabetic() && b[i] != b'e' && b[i] != b'E') {
            i += 1;
        }
        let v = numbers(&d[start..i]);
        let rel = cmd.is_ascii_lowercase();
        let (ox, oy) = if rel { (cx, cy) } else { (0.0, 0.0) };
        let arity = match cmd.to_ascii_uppercase() {
            b'M' | b'L' | b'T' => 2,
            b'H' | b'V' => 1,
            b'C' => 6,
            b'S' | b'Q' => 4,
            b'A' => 7,
            _ => 0,
        };
        if arity == 0 {
            continue;
        }
        let mut first = true;
        for chunk in v.chunks_exact(arity) {
            let (ox, oy) = if rel { (cx, cy) } else { (ox, oy) };
            match cmd.to_ascii_uppercase() {
                b'M' if first => {
                    if open {
                        pb.close();
                    }
                    cx = ox + chunk[0];
                    cy = oy + chunk[1];
                    sx = cx;
                    sy = cy;
                    let (x, y) = to(cx, cy);
                    pb.move_to(x, y);
                    open = true;
                    last_c = None;
                    last_q = None;
                }
                b'M' | b'L' => {
                    cx = ox + chunk[0];
                    cy = oy + chunk[1];
                    let (x, y) = to(cx, cy);
                    pb.line_to(x, y);
                    last_c = None;
                    last_q = None;
                }
                b'H' => {
                    cx = if rel { cx + chunk[0] } else { chunk[0] };
                    let (x, y) = to(cx, cy);
                    pb.line_to(x, y);
                    last_c = None;
                    last_q = None;
                }
                b'V' => {
                    cy = if rel { cy + chunk[0] } else { chunk[0] };
                    let (x, y) = to(cx, cy);
                    pb.line_to(x, y);
                    last_c = None;
                    last_q = None;
                }
                b'C' => {
                    let (x1, y1) = (ox + chunk[0], oy + chunk[1]);
                    let (x2, y2) = (ox + chunk[2], oy + chunk[3]);
                    cx = ox + chunk[4];
                    cy = oy + chunk[5];
                    let (p1, p2, p3) = (to(x1, y1), to(x2, y2), to(cx, cy));
                    pb.cubic_to(p1.0, p1.1, p2.0, p2.1, p3.0, p3.1);
                    last_c = Some((x2, y2));
                    last_q = None;
                }
                b'S' => {
                    let (x1, y1) = match last_c {
                        Some((lx, ly)) => (2.0 * cx - lx, 2.0 * cy - ly),
                        None => (cx, cy),
                    };
                    let (x2, y2) = (ox + chunk[0], oy + chunk[1]);
                    cx = ox + chunk[2];
                    cy = oy + chunk[3];
                    let (p1, p2, p3) = (to(x1, y1), to(x2, y2), to(cx, cy));
                    pb.cubic_to(p1.0, p1.1, p2.0, p2.1, p3.0, p3.1);
                    last_c = Some((x2, y2));
                    last_q = None;
                }
                b'Q' => {
                    let (x1, y1) = (ox + chunk[0], oy + chunk[1]);
                    cx = ox + chunk[2];
                    cy = oy + chunk[3];
                    let (p1, p2) = (to(x1, y1), to(cx, cy));
                    pb.quad_to(p1.0, p1.1, p2.0, p2.1);
                    last_q = Some((x1, y1));
                    last_c = None;
                }
                b'T' => {
                    let (x1, y1) = match last_q {
                        Some((lx, ly)) => (2.0 * cx - lx, 2.0 * cy - ly),
                        None => (cx, cy),
                    };
                    cx = ox + chunk[0];
                    cy = oy + chunk[1];
                    let (p1, p2) = (to(x1, y1), to(cx, cy));
                    pb.quad_to(p1.0, p1.1, p2.0, p2.1);
                    last_q = Some((x1, y1));
                    last_c = None;
                }
                b'A' => {
                    // MathJax's fonts have no arcs; a straight segment keeps
                    // the outline closed if one ever appears.
                    cx = ox + chunk[5];
                    cy = oy + chunk[6];
                    let (x, y) = to(cx, cy);
                    pb.line_to(x, y);
                    last_c = None;
                    last_q = None;
                }
                _ => {}
            }
            first = false;
        }
    }
    if open {
        pb.close();
    }
}

fn add_polygon(pb: &gsk::PathBuilder, pts: &[(f32, f32)], m: &Affine) {
    let mut it = pts.iter();
    let Some(&(x, y)) = it.next() else { return };
    let (x, y) = m.apply(x, y);
    pb.move_to(x, y);
    for &(x, y) in it {
        let (x, y) = m.apply(x, y);
        pb.line_to(x, y);
    }
    pb.close();
}

/// A stroked segment as a filled quad.
fn add_line(pb: &gsk::PathBuilder, (x1, y1): (f32, f32), (x2, y2): (f32, f32), w: f32, m: &Affine) {
    let (dx, dy) = (x2 - x1, y2 - y1);
    let len = (dx * dx + dy * dy).sqrt();
    if len == 0.0 || w <= 0.0 {
        return;
    }
    let (nx, ny) = (-dy / len * w / 2.0, dx / len * w / 2.0);
    add_polygon(pb, &[(x1 + nx, y1 + ny), (x2 + nx, y2 + ny), (x2 - nx, y2 - ny), (x1 - nx, y1 - ny)], m);
}

#[derive(Clone)]
struct Style {
    fill: Option<Option<gdk::RGBA>>,
    stroke: Option<Option<gdk::RGBA>>,
    stroke_width: f32,
}

fn paint(v: &str) -> Option<Option<gdk::RGBA>> {
    match v.trim() {
        "none" | "transparent" => None,
        "currentColor" | "inherit" | "" => Some(None),
        other => Some(gdk::RGBA::parse(other).ok()),
    }
}

struct Out {
    fills: Vec<(Option<gdk::RGBA>, gsk::PathBuilder)>,
}

impl Out {
    fn builder(&mut self, color: Option<gdk::RGBA>) -> &gsk::PathBuilder {
        let i = match self.fills.iter().position(|(c, _)| *c == color) {
            Some(i) => i,
            None => {
                self.fills.push((color, gsk::PathBuilder::new()));
                self.fills.len() - 1
            }
        };
        &self.fills[i].1
    }
}

fn attr_f(n: &roxmltree::Node, name: &str) -> f32 {
    n.attribute(name).and_then(|v| numbers(v).first().copied()).unwrap_or(0.0)
}

fn walk(n: roxmltree::Node, m: Affine, style: &Style, out: &mut Out) -> Result<(), String> {
    let mut style = style.clone();
    if let Some(v) = n.attribute("fill") {
        style.fill = paint(v);
    }
    if let Some(v) = n.attribute("stroke") {
        style.stroke = paint(v);
    }
    if let Some(v) = n.attribute("stroke-width") {
        style.stroke_width = numbers(v).first().copied().unwrap_or(0.0);
    }
    let m = match n.attribute("transform") {
        Some(t) => m.then(parse_transform(t)),
        None => m,
    };
    match n.tag_name().name() {
        "g" | "a" => {
            for c in n.children().filter(|c| c.is_element()) {
                walk(c, m, &style, out)?;
            }
        }
        "svg" => {
            // Nested viewport: x, y and an optional viewBox scale.
            let mut inner = m.then(Affine([1.0, 0.0, 0.0, 1.0, attr_f(&n, "x"), attr_f(&n, "y")]));
            if let Some(vb) = n.attribute("viewBox") {
                let v = numbers(vb);
                let (w, h) = (attr_f(&n, "width"), attr_f(&n, "height"));
                if v.len() == 4 && v[2] > 0.0 && v[3] > 0.0 && w > 0.0 && h > 0.0 {
                    inner = inner.then(Affine([w / v[2], 0.0, 0.0, h / v[3], -v[0] * w / v[2], -v[1] * h / v[3]]));
                }
            }
            for c in n.children().filter(|c| c.is_element()) {
                walk(c, inner, &style, out)?;
            }
        }
        "path" => {
            if let (Some(d), Some(color)) = (n.attribute("d"), style.fill) {
                add_path_data(out.builder(color), d, &m);
            }
        }
        "rect" => {
            let (x, y, w, h) = (attr_f(&n, "x"), attr_f(&n, "y"), attr_f(&n, "width"), attr_f(&n, "height"));
            if let Some(color) = style.fill {
                add_polygon(out.builder(color), &[(x, y), (x + w, y), (x + w, y + h), (x, y + h)], &m);
            }
            if let Some(color) = style.stroke {
                let sw = style.stroke_width;
                if sw > 0.0 {
                    let pb = out.builder(color);
                    add_line(pb, (x - sw / 2.0, y), (x + w + sw / 2.0, y), sw, &m);
                    add_line(pb, (x - sw / 2.0, y + h), (x + w + sw / 2.0, y + h), sw, &m);
                    add_line(pb, (x, y), (x, y + h), sw, &m);
                    add_line(pb, (x + w, y), (x + w, y + h), sw, &m);
                }
            }
        }
        "line" => {
            let color = style.stroke.unwrap_or(None);
            let a = (attr_f(&n, "x1"), attr_f(&n, "y1"));
            let b = (attr_f(&n, "x2"), attr_f(&n, "y2"));
            add_line(out.builder(color), a, b, style.stroke_width.max(1.0), &m);
        }
        "polygon" | "polyline" => {
            if let (Some(p), Some(color)) = (n.attribute("points"), style.fill) {
                let v = numbers(p);
                let pts: Vec<(f32, f32)> = v.chunks_exact(2).map(|c| (c[0], c[1])).collect();
                add_polygon(out.builder(color), &pts, &m);
            }
        }
        "text" | "foreignObject" | "image" => return Err(format!("unsupported <{}>", n.tag_name().name())),
        // defs, title, desc, style, metadata: nothing to draw.
        _ => {}
    }
    Ok(())
}

/// Reads one MathJax `<svg>`.
pub fn math_from_svg(svg: &str) -> Result<MathShape, String> {
    let doc = roxmltree::Document::parse(svg).map_err(|e| e.to_string())?;
    let root = doc.root_element();
    if root.tag_name().name() != "svg" {
        return Err("not an svg".into());
    }
    let vb = numbers(root.attribute("viewBox").ok_or("no viewBox")?);
    let [minx, miny, w, h] = vb[..] else { return Err("bad viewBox".into()) };
    // MathJax units are 1/1000 em, with the baseline at y = 0.
    let m = Affine([0.001, 0.0, 0.0, 0.001, -minx * 0.001, 0.0]);
    let style = Style { fill: Some(None), stroke: None, stroke_width: 0.0 };
    let mut out = Out { fills: Vec::new() };
    for c in root.children().filter(|c| c.is_element()) {
        walk(c, m, &style, &mut out)?;
    }
    Ok(MathShape {
        fills: out.fills.into_iter().map(|(c, pb)| (c, pb.to_path())).collect(),
        width: w * 0.001,
        ascent: -miny * 0.001,
        depth: (miny + h) * 0.001,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_split_like_svg() {
        assert_eq!(numbers("M34 156Q34-270 1.5.5e1"), vec![34.0, 156.0, 34.0, -270.0, 1.5, 5.0]);
    }

    #[test]
    fn transforms_compose() {
        let m = parse_transform("translate(10,20) scale(2)");
        assert_eq!(m.apply(1.0, 1.0), (12.0, 22.0));
        let flip = parse_transform("scale(1,-1)");
        assert_eq!(flip.apply(3.0, 4.0), (3.0, -4.0));
    }

    #[test]
    fn reads_a_mathjax_like_svg() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 -750 1000 1000"><g fill="currentColor" transform="scale(1,-1)"><path d="M0 0L500 0L500 500Z"/><rect x="0" y="0" width="1000" height="60"/><g fill="red"><path d="M0 0h10v10z"/></g></g></svg>"#;
        let s = math_from_svg(svg).unwrap();
        assert_eq!(s.fills.len(), 2);
        assert!((s.ascent - 0.75).abs() < 1e-6 && (s.depth - 0.25).abs() < 1e-6 && (s.width - 1.0).abs() < 1e-6);
        let b = s.fills[0].1.bounds().unwrap();
        // The triangle sits above the baseline once flipped.
        assert!(b.y() < -0.4 && b.y() + b.height() <= 0.0 + 1e-6, "{b:?}");
        assert!(math_from_svg(r#"<svg viewBox="0 0 1 1"><text>x</text></svg>"#).is_err());
    }
}
