//! Just enough of GTK's CSS dialect to read a theme's named colors:
//! `@define-color`, `@import`, and the color expressions GTK allows
//! (`#hex`, `rgb[a]()`, `@ref`, `alpha()`, `shade()`, `mix()`, `lighter()`,
//! `darker()`).

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}

impl Color {
    pub const WHITE: Color = Color::rgb(1.0, 1.0, 1.0);
    pub const BLACK: Color = Color::rgb(0.0, 0.0, 0.0);

    pub const fn rgb(r: f64, g: f64, b: f64) -> Self {
        Self { r, g, b, a: 1.0 }
    }

    /// WCAG relative luminance.
    pub fn luminance(&self) -> f64 {
        let lin = |c: f64| {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(self.r) + 0.7152 * lin(self.g) + 0.0722 * lin(self.b)
    }

    /// Black or white, whichever reads better on this color.
    pub fn contrasting(&self) -> Color {
        if self.luminance() > 0.18 { Color::BLACK } else { Color::WHITE }
    }

    /// CSS text: `#rrggbb`, or `rgb(r g b / a)` when translucent.
    pub fn css(&self) -> String {
        let c = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        if self.a >= 0.999 {
            format!("#{:02x}{:02x}{:02x}", c(self.r), c(self.g), c(self.b))
        } else {
            format!("rgb({} {} {} / {:.3})", c(self.r), c(self.g), c(self.b), self.a.clamp(0.0, 1.0))
        }
    }

    fn mix(a: Color, b: Color, f: f64) -> Color {
        let l = |x: f64, y: f64| x + (y - x) * f;
        Color {
            r: l(a.r, b.r),
            g: l(a.g, b.g),
            b: l(a.b, b.b),
            a: l(a.a, b.a),
        }
    }

    /// GTK's `shade()`: scales lightness and saturation in HLS space.
    fn shade(self, f: f64) -> Color {
        let (h, l, s) = rgb_to_hls(self.r, self.g, self.b);
        let (r, g, b) = hls_to_rgb(h, (l * f).clamp(0.0, 1.0), (s * f).clamp(0.0, 1.0));
        Color { r, g, b, a: self.a }
    }
}

fn rgb_to_hls(r: f64, g: f64, b: f64) -> (f64, f64, f64) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    if (max - min).abs() < f64::EPSILON {
        return (0.0, l, 0.0);
    }
    let d = max - min;
    let s = if l <= 0.5 { d / (max + min) } else { d / (2.0 - max - min) };
    let h = if r == max {
        (g - b) / d
    } else if g == max {
        2.0 + (b - r) / d
    } else {
        4.0 + (r - g) / d
    } * 60.0;
    (h.rem_euclid(360.0), l, s)
}

fn hls_to_rgb(h: f64, l: f64, s: f64) -> (f64, f64, f64) {
    if s == 0.0 {
        return (l, l, l);
    }
    let m2 = if l <= 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let m1 = 2.0 * l - m2;
    let ch = |hue: f64| {
        let hue = hue.rem_euclid(360.0);
        if hue < 60.0 {
            m1 + (m2 - m1) * hue / 60.0
        } else if hue < 180.0 {
            m2
        } else if hue < 240.0 {
            m1 + (m2 - m1) * (240.0 - hue) / 60.0
        } else {
            m1
        }
    };
    (ch(h + 120.0), ch(h), ch(h - 120.0))
}

/// Raw `@define-color` expressions, later definitions overriding earlier.
#[derive(Debug, Default)]
pub struct Defines {
    pub raw: HashMap<String, String>,
    /// Every file read, imports included (for change detection).
    pub files: Vec<PathBuf>,
}

impl Defines {
    /// Reads `path` and its `@import`s (depth-limited). Missing files are
    /// skipped silently.
    pub fn load_file(&mut self, path: &Path) {
        self.load(path, 0);
    }

    fn load(&mut self, path: &Path, depth: u8) {
        if depth > 6 || self.files.iter().any(|f| f == path) {
            return;
        }
        let Ok(text) = std::fs::read_to_string(path) else {
            return;
        };
        self.files.push(path.to_owned());
        let text = strip_comments(&text);
        let base = path.parent().unwrap_or(Path::new("/"));
        for stmt in statements(&text) {
            if let Some(rest) = stmt.strip_prefix("@import") {
                if let Some(target) = import_target(rest) {
                    // `file:///usr/share/…` as well as plain paths.
                    let target = target.strip_prefix("file://").unwrap_or(target);
                    let p = if target.starts_with('/') {
                        PathBuf::from(target)
                    } else {
                        base.join(target)
                    };
                    self.load(&p, depth + 1);
                }
            } else if let Some(rest) = stmt.strip_prefix("@define-color") {
                let rest = rest.trim_start();
                let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
                let (name, value) = rest.split_at(end);
                let value = value.trim();
                if !name.is_empty() && !value.is_empty() {
                    self.raw.insert(name.to_owned(), value.to_owned());
                }
            }
        }
    }

    pub fn set(&mut self, name: &str, value: String) {
        self.raw.insert(name.to_owned(), value);
    }

    pub fn get(&self, name: &str) -> Option<Color> {
        self.resolve(name, 0)
    }

    /// The first of `names` that resolves.
    pub fn first(&self, names: &[&str]) -> Option<Color> {
        names.iter().find_map(|n| self.get(n))
    }

    fn resolve(&self, name: &str, depth: u8) -> Option<Color> {
        if depth > 16 {
            return None;
        }
        self.eval(self.raw.get(name)?, depth + 1)
    }

    fn eval(&self, expr: &str, depth: u8) -> Option<Color> {
        if depth > 16 {
            return None;
        }
        let e = expr.trim();
        if let Some(r) = e.strip_prefix('@') {
            return self.resolve(r, depth);
        }
        if let Some(h) = e.strip_prefix('#') {
            return hex(h);
        }
        match e.to_ascii_lowercase().as_str() {
            "white" => return Some(Color::WHITE),
            "black" => return Some(Color::BLACK),
            "transparent" => return Some(Color { a: 0.0, ..Color::BLACK }),
            _ => {}
        }
        let open = e.find('(')?;
        let func = e[..open].trim().to_ascii_lowercase();
        let inner = e[open + 1..].strip_suffix(')')?;
        let mut args = split_args(inner);
        // CSS Color 4: `rgb(r g b)` / `rgb(r g b / a)`, also what `css()` writes.
        if matches!(func.as_str(), "rgb" | "rgba") && args.len() == 1 {
            args = inner.split(|c: char| c.is_whitespace() || c == '/').filter(|a| !a.is_empty()).collect();
        }
        let num = |i: usize| args.get(i).and_then(|a| number(a));
        match (func.as_str(), args.len()) {
            ("rgb" | "rgba", 3 | 4) => {
                let ch = |i: usize| channel(args.get(i)?);
                Some(Color {
                    r: ch(0)?,
                    g: ch(1)?,
                    b: ch(2)?,
                    a: if args.len() == 4 { num(3)? } else { 1.0 },
                })
            }
            ("alpha", 2) => {
                let c = self.eval(args[0], depth + 1)?;
                Some(Color { a: c.a * num(1)?, ..c })
            }
            ("shade", 2) => Some(self.eval(args[0], depth + 1)?.shade(num(1)?)),
            ("lighter", 1) => Some(self.eval(args[0], depth + 1)?.shade(1.3)),
            ("darker", 1) => Some(self.eval(args[0], depth + 1)?.shade(0.7)),
            ("mix", 3) => Some(Color::mix(
                self.eval(args[0], depth + 1)?,
                self.eval(args[1], depth + 1)?,
                num(2)?,
            )),
            _ => None,
        }
    }
}

/// Removes `/* … */` comments, leaving quoted strings alone.
fn strip_comments(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.char_indices().peekable();
    let mut quote: Option<char> = None;
    while let Some((i, c)) = chars.next() {
        match quote {
            Some(q) => {
                out.push(c);
                if c == '\\' {
                    if let Some((_, n)) = chars.next() {
                        out.push(n);
                    }
                } else if c == q {
                    quote = None;
                }
            }
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                out.push(c);
            }
            None if c == '/' && s[i..].starts_with("/*") => match s[i + 2..].find("*/") {
                Some(j) => {
                    let end = i + 2 + j + 2;
                    while chars.peek().is_some_and(|(k, _)| *k < end) {
                        chars.next();
                    }
                }
                None => return out,
            },
            None => out.push(c),
        }
    }
    out
}

/// Top-level at-rule statements (`@…;`), skipping rule blocks.
fn statements(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut start: Option<usize> = None;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (i, ch) in text.char_indices() {
        if let Some(q) = quote {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '{' => {
                depth += 1;
                start = None;
            }
            '}' => depth = depth.saturating_sub(1),
            '@' if depth == 0 && start.is_none() => start = Some(i),
            ';' if depth == 0 => {
                if let Some(s) = start.take() {
                    out.push(text[s..i].trim());
                }
            }
            _ => {}
        }
    }
    out
}

fn import_target(rest: &str) -> Option<&str> {
    let r = rest.trim();
    let r = r.strip_prefix("url(").map(|x| x.trim_end().trim_end_matches(')')).unwrap_or(r);
    let r = r.trim().trim_matches(|c| c == '"' || c == '\'');
    (!r.is_empty()).then_some(r)
}

fn split_args(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut depth, mut start) = (0usize, 0usize);
    for (i, ch) in s.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                out.push(s[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(s[start..].trim());
    out
}

fn number(s: &str) -> Option<f64> {
    let s = s.trim();
    match s.strip_suffix('%') {
        Some(p) => p.trim().parse::<f64>().ok().map(|v| v / 100.0),
        None => s.parse().ok(),
    }
    .filter(|v: &f64| v.is_finite())
}

/// An rgb() channel: 0–255 or a percentage, as 0–1.
fn channel(s: &str) -> Option<f64> {
    let s = s.trim();
    match s.strip_suffix('%') {
        Some(p) => p.trim().parse::<f64>().ok().map(|v| v / 100.0),
        None => s.parse::<f64>().ok().map(|v| v / 255.0),
    }
    .filter(|v| v.is_finite())
    .map(|v| v.clamp(0.0, 1.0))
}

fn hex(h: &str) -> Option<Color> {
    let h = h.trim();
    if !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |s: &str| u8::from_str_radix(s, 16).ok().map(|v| v as f64 / 255.0);
    let nib = |c: &str| byte(&c.repeat(2));
    match h.len() {
        3 | 4 => Some(Color {
            r: nib(&h[0..1])?,
            g: nib(&h[1..2])?,
            b: nib(&h[2..3])?,
            a: if h.len() == 4 { nib(&h[3..4])? } else { 1.0 },
        }),
        6 | 8 => Some(Color {
            r: byte(&h[0..2])?,
            g: byte(&h[2..4])?,
            b: byte(&h[4..6])?,
            a: if h.len() == 8 { byte(&h[6..8])? } else { 1.0 },
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn defs(css: &str) -> Defines {
        let mut d = Defines::default();
        let text = strip_comments(css);
        for stmt in statements(&text) {
            if let Some(rest) = stmt.strip_prefix("@define-color") {
                let rest = rest.trim_start();
                let (n, v) = rest.split_at(rest.find(char::is_whitespace).unwrap());
                d.set(n, v.trim().to_owned());
            }
        }
        d
    }

    #[test]
    fn resolves_refs_and_functions() {
        let d = defs(
            "/* c */ @define-color a #83d5c6;\n@define-color b @a;\n\
             window { color: red; }\n\
             @define-color c alpha(@b, 0.5);\n@define-color d mix(#000000, #ffffff, 0.5);\n\
             @define-color e rgba(255, 0, 0, 0.25);\n@define-color f shade(#808080, 1.0);",
        );
        assert_eq!(d.get("b").unwrap().css(), "#83d5c6");
        assert_eq!(d.get("c").unwrap().css(), "rgb(131 213 198 / 0.500)");
        assert_eq!(d.get("d").unwrap().css(), "#808080");
        assert_eq!(d.get("e").unwrap().css(), "rgb(255 0 0 / 0.250)");
        assert_eq!(d.get("f").unwrap().css(), "#808080");
        assert!(d.get("missing").is_none());
    }

    #[test]
    fn modern_rgb_and_round_trip() {
        let d = defs("@define-color a rgb(255 0 0 / 0.5);\n@define-color b rgb(0 255 0);\n@define-color n rgb(NaN, 0, 0);");
        let a = d.get("a").unwrap();
        assert_eq!((a.r, a.g, a.a), (1.0, 0.0, 0.5));
        assert_eq!(d.get("b").unwrap().g, 1.0);
        assert!(d.get("n").is_none());
        let again = defs(&format!("@define-color c {};", a.css()));
        assert_eq!(again.get("c").unwrap().css(), a.css());
    }

    #[test]
    fn quotes_hide_comment_markers_and_braces() {
        assert_eq!(strip_comments("a \"/* x */\" /* gone */b"), "a \"/* x */\" b");
        let t = "x { content: \"}\"; } @define-color a #fff;";
        assert_eq!(statements(t), ["@define-color a #fff"]);
    }

    #[test]
    fn deep_nesting_gives_up() {
        let deep = format!("{}#fff{}", "lighter(".repeat(400), ")".repeat(400));
        let d = defs(&format!("@define-color x {deep};"));
        assert!(d.get("x").is_none());
    }

    #[test]
    fn short_hex_and_cycles() {
        let d = defs("@define-color x #fff;\n@define-color y @z;\n@define-color z @y;");
        assert_eq!(d.get("x").unwrap(), Color::WHITE);
        assert!(d.get("y").is_none());
    }

    #[test]
    fn follows_imports() {
        let dir = std::env::temp_dir().join(format!("natsu-theme-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("gtk.css"), "@import url(\"colors.css\");\n@define-color b @a;").unwrap();
        std::fs::write(dir.join("colors.css"), "@define-color a #102030;").unwrap();
        let mut d = Defines::default();
        d.load_file(&dir.join("gtk.css"));
        assert_eq!(d.get("b").unwrap().css(), "#102030");
        assert_eq!(d.files.len(), 2);
        std::fs::remove_dir_all(dir).ok();
    }
}
