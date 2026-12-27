//! Apariencias que faltan: los campos de formulario (§12.7.4.3) y las anotaciones que llegan sin /AP. De sus datos se escribe
//! un contenido, en el espacio de la página, y se ejecuta como otro cualquiera.
use super::Interp;
use super::annot::norotate_matrix;
use crate::state::GState;
use gr_base::{Matrix, Point, Rect, Result};
use gr_comp::Mode;
use gr_doc::{Dict, Lexer, Obj, Token};
use gr_font::Font;
use std::collections::{BTreeSet, HashMap};
use std::fmt::Write;
use std::sync::Arc;

/// Letras de un texto, números de una lista y opciones de un campo que se miran.
const MAX_TEXT: usize = 1 << 14;
const MAX_POINTS: usize = 1 << 16;
const MAX_OPTIONS: usize = 1 << 12;
/// Padres por los que se busca lo que hereda un campo.
const MAX_PARENTS: usize = 32;
/// Trabajo por elemento de una lista, por cita que hay que seguir y por letra que se mide.
const ITEM: u64 = 8;
const HOP: u64 = 40;
const LETTER: u64 = 24;
/// Lo que ocupa una línea de Helvetica y lo que baja, por punto de cuerpo.
const LINE: f64 = 1.156;
const DESCENT: f64 = 0.207;
/// De un cuarto de círculo de radio 1 a su Bézier.
const CURVE: f64 = 0.5523;
/// /Ff de los campos de texto, de los botones y de los de elegir.
const MULTILINE: i64 = 1 << 12;
const PASSWORD: i64 = 1 << 13;
const COMB: i64 = 1 << 24;
const RADIO: i64 = 1 << 15;
const PUSH: i64 = 1 << 16;
const COMBO: i64 = 1 << 17;

/// Lo que comparten las anotaciones de una página.
#[derive(Default)]
pub(super) struct Desk {
    form: Option<Option<Arc<Dict>>>,
    hands: Vec<(Arc<Dict>, Hand)>,
}

/// Una apariencia a medio escribir.
#[derive(Default)]
struct Sheet {
    out: String,
    fonts: Vec<(gr_doc::Bytes, Obj)>,
    multiply: bool,
}

/// Una fuente y cómo se escribe con ella: el código de cada carácter o, sin tabla, UTF-16.
#[derive(Clone)]
struct Hand {
    dict: Arc<Dict>,
    font: Arc<Font>,
    codes: Option<Arc<HashMap<char, u8>>>,
}

/// El borde de una anotación.
struct Pen {
    width: f64,
    style: u8,
    dash: Vec<f64>,
}

/// Lo que dice /DA: fuente, cuerpo (0, el que quepa) y color.
struct Style {
    font: Vec<u8>,
    size: f64,
    color: String,
}

impl Sheet {
    fn put(&mut self, args: &[f64], op: &str) {
        for v in args {
            _ = write!(self.out, "{v:.4} ");
        }
        self.out += op;
        self.out.push('\n');
    }

    /// Un trazado de rectas que empieza en el primer punto.
    fn trace(&mut self, points: impl IntoIterator<Item = Point>) {
        for (i, p) in points.into_iter().enumerate() {
            self.put(&[p.x, p.y], if i == 0 { "m" } else { "l" });
        }
    }

    fn ellipse(&mut self, r: Rect) {
        let (cx, cy) = ((r.x0 + r.x1) / 2., (r.y0 + r.y1) / 2.);
        let (rx, ry) = ((r.x1 - r.x0) / 2., (r.y1 - r.y0) / 2.);
        let (kx, ky) = (rx * CURVE, ry * CURVE);
        self.put(&[r.x1, cy], "m");
        self.put(&[r.x1, cy + ky, cx + kx, r.y1, cx, r.y1], "c");
        self.put(&[cx - kx, r.y1, r.x0, cy + ky, r.x0, cy], "c");
        self.put(&[r.x0, cy - ky, cx - kx, r.y0, cx, r.y0], "c");
        self.put(&[cx + kx, r.y0, r.x1, cy - ky, r.x1, cy], "c");
        self.out += "h\n";
    }

    fn rect(&mut self, r: Rect) {
        self.put(&[r.x0, r.y0, r.x1 - r.x0, r.y1 - r.y0], "re");
    }

    fn pen(&mut self, pen: &Pen) {
        self.put(&[pen.width], "w");
        if pen.style == b'D' {
            self.out.push('[');
            pen.dash.iter().for_each(|d| _ = write!(self.out, "{d:.4} "));
            self.out += "]0 d\n";
        }
    }

    /// Pinta el trazado con lo que haya: relleno, trazo o los dos.
    fn paint(&mut self, fill: bool, stroke: bool) {
        self.out += ["n\n", "S\n", "f\n", "B\n"][usize::from(fill) * 2 + usize::from(stroke)];
    }

    /// Empieza un texto con esa fuente, cuerpo y color.
    fn text(&mut self, hand: &Hand, size: f64, color: &str) {
        let name = format!("T{}", self.fonts.len());
        self.fonts.push((name.as_bytes().into(), Obj::Dict(hand.dict.clone())));
        _ = writeln!(self.out, "BT {color}/{name} {size:.4} Tf");
    }

    fn line(&mut self, bytes: &[u8], x: f64, y: f64) {
        _ = write!(self.out, "1 0 0 1 {x:.4} {y:.4} Tm<");
        bytes.iter().for_each(|b| _ = write!(self.out, "{b:02x}"));
        self.out += ">Tj\n";
    }

    /// El final de una línea, de los de /LE: `at` es la punta y `d` hacia dónde mira. Devuelve si había que pintar algo.
    fn ending(&mut self, name: &[u8], at: Point, d: Point, width: f64, fill: bool) {
        let r = 3. * width.max(0.5) + 1.5;
        let to =
            |along: f64, side: f64| Point { x: at.x + d.x * along - d.y * side, y: at.y + d.y * along + d.x * side };
        match name {
            b"OpenArrow" | b"ClosedArrow" | b"ROpenArrow" | b"RClosedArrow" => {
                let (tip, back) = if name[0] == b'R' { (-2. * r, 0.) } else { (0., -2. * r) };
                self.trace([to(back, r), to(tip, 0.), to(back, -r)]);
                if name.ends_with(b"ClosedArrow") {
                    self.out += "h\n";
                    self.paint(fill, true);
                } else {
                    self.paint(false, true);
                }
            }
            b"Square" | b"Diamond" => {
                let k = if name == b"Diamond" {
                    [(r, 0.), (0., r), (-r, 0.), (0., -r)]
                } else {
                    [(r, r), (-r, r), (-r, -r), (r, -r)]
                };
                self.trace(k.map(|(a, s)| to(a, s)));
                self.out += "h\n";
                self.paint(fill, true);
            }
            b"Circle" => {
                self.ellipse(Rect { x0: at.x - r, y0: at.y - r, x1: at.x + r, y1: at.y + r });
                self.paint(fill, true);
            }
            b"Butt" | b"Slash" => {
                let lean = if name == b"Slash" { r / 2. } else { 0. };
                self.trace([to(lean, r), to(-lean, -r)]);
                self.paint(false, true);
            }
            _ => {}
        }
    }
}

impl Hand {
    /// `text` en los códigos de la fuente; lo que no tenga se salta.
    fn write(&self, text: &str) -> Vec<u8> {
        match &self.codes {
            Some(codes) => text.chars().filter_map(|c| codes.get(&c).copied()).collect(),
            None => text.encode_utf16().flat_map(u16::to_be_bytes).collect(),
        }
    }

    /// ¿Tiene todas las letras de `text`?
    fn knows(&self, text: &str) -> bool {
        let Some(codes) = &self.codes else { return true };
        let drawn = |code: u8| self.font.decode(&[code]).next().is_some_and(|g| g.gid & 0xffff != 0);
        text.chars().all(|c| matches!(c, '\n' | ' ') || codes.get(&c).is_some_and(|&code| drawn(code)))
    }

    /// Ancho con cuerpo 1.
    fn width(&self, bytes: &[u8]) -> f64 {
        self.font.decode(bytes).map(|g| g.width).sum::<f64>() / 1000.
    }

    /// Reparte `text` en líneas de `room` de ancho con cuerpo 1: por palabras, y por letras la que no quepa sola.
    fn wrap(&self, text: &str, room: f64) -> Vec<Vec<u8>> {
        let mut lines = Vec::new();
        for paragraph in text.split('\n') {
            let (mut line, mut used) = (Vec::new(), 0.);
            for word in paragraph.split_inclusive(' ') {
                let solid = self.width(&self.write(word.trim_end()));
                let whole = [word.to_owned()];
                let parts = if solid > room { word.chars().map(String::from).collect() } else { whole.to_vec() };
                for part in parts {
                    let bytes = self.write(&part);
                    if used + self.width(&self.write(part.trim_end())) > room && !line.is_empty() {
                        lines.push(std::mem::take(&mut line));
                        used = 0.;
                    }
                    used += self.width(&bytes);
                    line.extend(bytes);
                }
            }
            lines.push(line);
        }
        lines
    }
}

/// Una cadena de texto (§7.9.2.2): UTF-16 o UTF-8 si lleva su marca y, si no, PDFDocEncoding.
fn text_string(bytes: &[u8]) -> String {
    let bytes = &bytes[..bytes.len().min(4 * MAX_TEXT)];
    let wide = |rest: &[u8], order: fn([u8; 2]) -> u16| {
        let units: Vec<_> = rest.as_chunks::<2>().0.iter().map(|&u| order(u)).collect();
        // Entre dos ESC va el idioma.
        let spoken = units.split(|&u| u == 0x1b).enumerate().filter(|(i, _)| i % 2 == 0).flat_map(|(_, u)| u).copied();
        char::decode_utf16(spoken).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)).collect::<String>()
    };
    let text = match bytes {
        [0xfe, 0xff, rest @ ..] => wide(rest, u16::from_be_bytes),
        [0xff, 0xfe, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => {
            let one = |&b: &u8| if matches!(b, b'\n' | b'\r' | b'\t') { Some(b.into()) } else { gr_font::pdf_doc(b) };
            bytes.iter().filter_map(one).collect()
        }
    };
    let text = text.replace("\r\n", "\n").replace(['\r', '\u{2028}', '\u{2029}'], "\n").replace('\t', " ");
    text.chars().filter(|c| *c == '\n' || !c.is_control()).take(MAX_TEXT).collect()
}

/// La estándar que más se parece a un nombre de fuente, entero o de los cortos que usan los formularios.
fn familiar(name: &[u8]) -> &'static str {
    let name = String::from_utf8_lossy(name).to_ascii_lowercase();
    let has = |all: &[&str]| all.iter().any(|s| name.contains(s));
    if has(&["zadb", "dingbat"]) {
        return "ZapfDingbats";
    }
    if has(&["symb"]) {
        return "Symbol";
    }
    let bold = has(&["bold", "hebo", "tibo", "cobo", "black"]);
    if has(&["tiro", "tibo", "tiit", "tibi", "times", "serif", "roman", "georgia", "garamond"]) && !has(&["sans"]) {
        if bold { "Times-Bold" } else { "Times-Roman" }
    } else if has(&["cour", "cobo", "mono", "consol"]) {
        if bold { "Courier-Bold" } else { "Courier" }
    } else if bold {
        "Helvetica-Bold"
    } else {
        "Helvetica"
    }
}

fn dict(pairs: Vec<(&[u8], Obj)>) -> Arc<Dict> {
    Arc::new(Dict::from_pairs(pairs.into_iter().map(|(k, v)| (k.into(), v)).collect()))
}

/// Una fuente estándar con esa /Encoding.
fn standard(name: &str, encoding: Obj) -> Arc<Dict> {
    dict(vec![
        (b"Type", Obj::name(b"Font")),
        (b"Subtype", Obj::name(b"Type1")),
        (b"BaseFont", Obj::name(name.as_bytes())),
        (b"Encoding", encoding),
    ])
}

/// La colección de caracteres con la que escribir `text`, si es chino, japonés o coreano, y el CMap que la lee en UTF-16.
fn collection(text: &str) -> Option<(&'static str, &'static str)> {
    let any = |ranges: &[(u32, u32)]| text.chars().any(|c| ranges.iter().any(|r| (r.0..=r.1).contains(&c.into())));
    if any(&[(0x1100, 0x11ff), (0x3130, 0x318f), (0xac00, 0xd7a3)]) {
        Some(("Korea1", "UniKS-UTF16-H"))
    } else if any(&[(0x3040, 0x30ff), (0xff66, 0xff9f)]) {
        Some(("Japan1", "UniJIS-UTF16-H"))
    } else {
        any(&[(0x2e80, 0x9fff), (0xf900, 0xfaff), (0xff00, 0xffef), (0x20000, 0x3ffff)])
            .then_some(("GB1", "UniGB-UTF16-H"))
    }
}

/// Fuente de UTF-16 para esa colección, que pone el sistema.
fn wide_font((ordering, cmap): (&str, &str)) -> Arc<Dict> {
    let info = dict(vec![
        (b"Registry", Obj::Str(b"Adobe"[..].into())),
        (b"Ordering", Obj::Str(ordering.as_bytes().into())),
        (b"Supplement", Obj::Int(0)),
    ]);
    let child = dict(vec![
        (b"Type", Obj::name(b"Font")),
        (b"Subtype", Obj::name(b"CIDFontType0")),
        (b"BaseFont", Obj::name(b"Tizona")),
        (b"CIDSystemInfo", Obj::Dict(info)),
        (b"DW", Obj::Int(1000)),
        // Las letras latinas son las primeras de todas las colecciones.
        (b"W", Obj::Array([1, 94, 556].map(Obj::Int)[..].into())),
    ]);
    dict(vec![
        (b"Type", Obj::name(b"Font")),
        (b"Subtype", Obj::name(b"Type0")),
        (b"BaseFont", Obj::name(b"Tizona")),
        (b"Encoding", Obj::name(cmap.as_bytes())),
        (b"DescendantFonts", Obj::Array([Obj::Dict(child)][..].into())),
    ])
}

fn inset(r: Rect, d: f64) -> Rect {
    Rect { x0: r.x0 + d, y0: r.y0 + d, x1: (r.x1 - d).max(r.x0 + d), y1: (r.y1 - d).max(r.y0 + d) }
}

fn pairs(v: &[f64]) -> impl Iterator<Item = Point> + '_ {
    v.as_chunks::<2>().0.iter().map(|&[x, y]| Point { x, y })
}

/// De `a` hacia `b`, con longitud 1.
fn toward(a: Point, b: Point) -> Option<Point> {
    let n = (b.x - a.x).hypot(b.y - a.y);
    (n > 1e-6).then(|| Point { x: (b.x - a.x) / n, y: (b.y - a.y) / n })
}

impl Interp<'_> {
    /// ¿Hay que rehacer la apariencia de este campo? Es lo que pide /NeedAppearances: quien lo rellenó no la puso al día. Si
    /// el valor lleva un formato que pone un guion de JavaScript, la que trae es la única que lo tiene.
    pub(super) fn outdated(&self, annot: &Dict, desk: &mut Desk) -> Result<bool> {
        let Some(form) = self.acroform(desk) else { return Ok(false) };
        if self.doc.at(&form, b"NeedAppearances")?.as_bool() != Some(true) {
            return Ok(false);
        }
        let kind = self.inherited(annot, b"FT")?;
        if !matches!(kind.as_name(), Some(b"Tx" | b"Ch")) || self.value(annot)?.is_empty() {
            return Ok(false);
        }
        let actions = self.inherited(annot, b"AA")?;
        Ok(actions.as_dict().is_none_or(|a| a.get(b"F").is_none()))
    }

    /// Pinta una anotación sin apariencia. Lo que no se sepa dibujar se queda sin pintar, como antes.
    pub(super) fn invent(&mut self, annot: &Dict, turn: Option<(Rect, u16)>, desk: &mut Desk) -> Result<()> {
        let sheet = match annot.name(b"Subtype") {
            Some(b"Widget") => self.widget(annot, desk)?,
            Some(b"Highlight" | b"Underline" | b"StrikeOut" | b"Squiggly") => self.markup(annot)?,
            Some(b"Square" | b"Circle") => self.frame(annot)?,
            Some(b"Line" | b"PolyLine" | b"Polygon" | b"Ink") => self.strokes(annot)?,
            Some(b"FreeText") => self.free_text(annot, desk)?,
            Some(b"Text") => self.note(annot)?,
            _ => None,
        };
        let Some(sheet) = sheet.filter(|s| !s.out.is_empty()) else { return Ok(()) };
        let turn = turn.map_or(Matrix::IDENTITY, |(rect, rotate)| norotate_matrix(rect, rotate));
        self.gs = GState::new(turn.then(&self.base));
        if sheet.multiply {
            self.gs.blend = Mode::Multiply;
        }
        let number = |key: &[u8]| self.doc.at(annot, key).ok().and_then(|o| o.as_f64()).filter(|n| n.is_finite());
        let alpha = number(b"CA").unwrap_or(1.).clamp(0., 1.);
        self.gs.alpha_stroke = alpha as f32;
        self.gs.alpha_fill = number(b"ca").unwrap_or(alpha).clamp(0., 1.) as f32;
        self.budget.work(sheet.out.len() as u64)?;
        let fonts = Obj::Dict(Dict::from_pairs(sheet.fonts).into());
        self.pure = None;
        self.run(sheet.out.as_bytes(), &dict(vec![(b"Font", fonts)]), &mut Vec::new(), true).map(|_| ())
    }

    fn acroform(&self, desk: &mut Desk) -> Option<Arc<Dict>> {
        let find = || {
            let root = self.doc.at(self.doc.trailer(), b"Root").ok()?;
            if let Obj::Dict(form) = self.doc.at(root.as_dict()?, b"AcroForm").ok()? { Some(form) } else { None }
        };
        desk.form.get_or_insert_with(find).clone()
    }

    /// `key` del campo o, si no la tiene, del primero de sus padres que la tenga.
    fn inherited(&self, field: &Dict, key: &[u8]) -> Result<Obj> {
        let mut found = self.doc.at(field, key)?;
        let mut up = self.doc.at(field, b"Parent")?;
        for _ in 0..MAX_PARENTS {
            let Some(d) = up.as_dict().filter(|_| found.is_null()) else { break };
            self.budget.work(HOP)?;
            found = self.doc.at(d, key)?;
            up = self.doc.at(d, b"Parent")?;
        }
        Ok(found)
    }

    /// Los números de una lista, hasta el primero que no lo sea. Los que no caben en ninguna página, tampoco aquí.
    fn numbers(&self, list: &Obj) -> Result<Vec<f64>> {
        let mut out = Vec::new();
        for item in list.as_array().unwrap_or_default().iter().take(MAX_POINTS) {
            self.budget.work(if item.as_ref().is_some() { HOP } else { ITEM })?;
            let Some(v) = self.doc.resolve(item)?.as_f64().filter(|v| v.abs() < 1e7) else { break };
            out.push(v);
        }
        Ok(out)
    }

    fn list(&self, d: &Dict, key: &[u8]) -> Result<Vec<f64>> {
        self.numbers(&self.doc.at(d, key)?)
    }

    /// Un color como operador de relleno o de trazo: `None` si no hay, o si es la lista vacía, que es transparente.
    fn ink(&self, d: &Dict, key: &[u8], stroke: bool) -> Result<Option<String>> {
        let v = self.list(d, key)?;
        let op = match v.len() {
            1 => ["g", "G"],
            3 => ["rg", "RG"],
            4 => ["k", "K"],
            _ => return Ok(None),
        };
        let mut s = Sheet::default();
        s.put(&v, op[usize::from(stroke)]);
        Ok(Some(s.out))
    }

    /// /C, o `other` si no viene.
    fn color(&self, annot: &Dict, stroke: bool, other: &str) -> Result<Option<String>> {
        if annot.get(b"C").is_none() { Ok(Some(other.into())) } else { self.ink(annot, b"C", stroke) }
    }

    /// /BS o, si no, /Border; sin ninguno, una línea de un punto.
    fn pen(&self, annot: &Dict) -> Result<Pen> {
        let mut pen = Pen { width: 1., style: b'S', dash: vec![3.] };
        let size = |o: &Obj| o.as_f64().filter(|w| (0. ..1e4).contains(w));
        if let Obj::Dict(bs) = self.doc.at(annot, b"BS")? {
            pen.width = size(&self.doc.at(&bs, b"W")?).unwrap_or(1.);
            pen.style = bs.name(b"S").and_then(|s| s.first().copied()).unwrap_or(b'S');
            pen.dash = Some(self.list(&bs, b"D")?).filter(|d| !d.is_empty()).unwrap_or(pen.dash);
        } else if let Obj::Array(b) = self.doc.at(annot, b"Border")? {
            pen.width = b.get(2).map(|w| self.doc.resolve(w)).transpose()?.and_then(|w| size(&w)).unwrap_or(1.);
            if let Some(dash) = b.get(3) {
                pen.dash = self.numbers(&self.doc.resolve(dash)?)?;
                pen.style = if pen.dash.is_empty() { b'S' } else { b'D' };
            }
        }
        pen.dash.truncate(crate::state::MAX_DASH);
        Ok(pen)
    }

    /// /Rect menos lo que diga /RD.
    fn inner_rect(&self, annot: &Dict) -> Result<Option<Rect>> {
        let Some(r) = self.rect_of(annot)? else { return Ok(None) };
        let [l, b, t, e] = self.list(annot, b"RD")?[..] else { return Ok(Some(r)) };
        let less = Rect { x0: r.x0 + l, y0: r.y0 + b, x1: r.x1 - t, y1: r.y1 - e };
        Ok(Some(if less.is_empty() { r } else { less }))
    }

    /// Resaltado, subrayado y tachado, por cada cuadrilátero de /QuadPoints.
    fn markup(&mut self, annot: &Dict) -> Result<Option<Sheet>> {
        let kind = annot.name(b"Subtype").unwrap_or_default();
        let fill = kind == b"Highlight";
        let Some(color) = self.color(annot, !fill, if fill { "1 1 0 rg\n" } else { "0 G\n" })? else { return Ok(None) };
        let mut quads = self.list(annot, b"QuadPoints")?;
        if quads.len() < 8 {
            let Some(r) = self.rect_of(annot)? else { return Ok(None) };
            quads = vec![r.x0, r.y1, r.x1, r.y1, r.x0, r.y0, r.x1, r.y0];
        }
        let mut s = Sheet { out: color, multiply: fill, ..Sheet::default() };
        let mut waves = MAX_POINTS;
        for q in quads.as_chunks::<8>().0 {
            let [a, b, mut c, mut d] = std::array::from_fn(|i| Point { x: q[2 * i], y: q[2 * i + 1] });
            // El texto va de `a` a `b`. La norma da la vuelta al cuadrilátero, y casi todos van en zigzag, por arriba o por
            // abajo primero: la otra línea se ordena como esta, y la base es la que quede a la derecha de la marcha.
            let Some(t) = toward(a, b) else { continue };
            let (along, up) = (|p: Point| p.x * t.x + p.y * t.y, |p: Point| p.y * t.x - p.x * t.y);
            if along(c) > along(d) {
                (c, d) = (d, c);
            }
            let high = (up(c) + up(d) - up(a) - up(b)) / 2.;
            let (from, to, h) = if high > 0. { (a, b, high) } else { (c, d, -high) };
            if fill {
                s.trace([a, b, d, c]);
                s.out += "h f\n";
                continue;
            }
            let raise = |p: Point, k: f64| Point { x: p.x - t.y * h * k, y: p.y + t.x * h * k };
            s.put(&[h / 16.], "w");
            if kind == b"Squiggly" {
                let long = (to.x - from.x).hypot(to.y - from.y);
                let n = (long / (h / 8.).max(0.1)).clamp(2., 2048.) as usize;
                // Gastadas las ondas, una raya.
                let n = if n < waves { n } else { 1 };
                waves -= n.min(waves);
                self.budget.work(ITEM * n as u64)?;
                s.trace((0..=n).map(|i| {
                    let k = i as f64 / n as f64;
                    let p = Point { x: from.x + (to.x - from.x) * k, y: from.y + (to.y - from.y) * k };
                    raise(p, if i % 2 == 0 { 0.04 } else { 0.14 })
                }));
            } else {
                let k = if kind == b"Underline" { 0.07 } else { 0.45 };
                s.trace([raise(from, k), raise(to, k)]);
            }
            s.out += "S\n";
        }
        Ok(Some(s))
    }

    fn frame(&mut self, annot: &Dict) -> Result<Option<Sheet>> {
        let (Some(r), pen) = (self.inner_rect(annot)?, self.pen(annot)?) else { return Ok(None) };
        let inside = self.ink(annot, b"IC", false)?;
        let line = self.ink(annot, b"C", true)?.filter(|_| pen.width > 0.);
        if inside.is_none() && line.is_none() {
            return Ok(None);
        }
        let mut s = Sheet { out: [&inside, &line].into_iter().flatten().cloned().collect(), ..Sheet::default() };
        s.pen(&pen);
        let r = inset(r, if line.is_some() { pen.width / 2. } else { 0. });
        if annot.name(b"Subtype") == Some(b"Circle") {
            s.ellipse(r)
        } else {
            s.rect(r)
        }
        s.paint(inside.is_some(), line.is_some());
        Ok(Some(s))
    }

    /// Línea, línea quebrada, polígono y trazo a mano.
    fn strokes(&mut self, annot: &Dict) -> Result<Option<Sheet>> {
        let pen = self.pen(annot)?;
        let Some(color) = self.color(annot, true, "0 G\n")?.filter(|_| pen.width > 0.) else { return Ok(None) };
        let inside = self.ink(annot, b"IC", false)?;
        let mut s = Sheet { out: [&inside, &Some(color)].into_iter().flatten().cloned().collect(), ..Sheet::default() };
        s.pen(&pen);
        let kind = annot.name(b"Subtype").unwrap_or_default();
        if kind == b"Ink" {
            s.out += "1 J 1 j\n";
            let lists = self.doc.at(annot, b"InkList")?;
            let mut left = MAX_POINTS;
            for one in lists.as_array().unwrap_or_default() {
                self.budget.work(HOP)?;
                let points = self.numbers(&self.doc.resolve(one)?)?;
                left = left.saturating_sub(points.len() + 1);
                if left == 0 {
                    break;
                }
                s.trace(pairs(&points));
                // De un solo punto queda la marca del lápiz.
                if let [x, y] | [x, y, _] = points[..] {
                    s.put(&[x, y], "l");
                }
                s.out += "S\n";
            }
            return Ok(Some(s));
        }
        let mut points: Vec<_> = pairs(&self.list(annot, if kind == b"Line" { b"L" } else { b"Vertices" })?).collect();
        if kind == b"Line"
            && let [a, b] = points[..]
            && let Some(t) = toward(a, b)
        {
            // Las líneas de cota salen a la derecha de la marcha.
            let number = |key: &[u8]| -> Result<f64> {
                Ok(self.doc.at(annot, key)?.as_f64().filter(|v| v.abs() < 1e4).unwrap_or(0.))
            };
            let (long, more, gap) = (number(b"LL")?, number(b"LLE")?.max(0.), number(b"LLO")?.max(0.));
            if long != 0. {
                let away = |p: Point, k: f64| {
                    let k = k * long.signum();
                    Point { x: p.x + t.y * k, y: p.y - t.x * k }
                };
                for p in [a, b] {
                    s.trace([away(p, gap), away(p, gap + long.abs() + more)]);
                    s.out += "S\n";
                }
                points = vec![away(a, gap + long.abs()), away(b, gap + long.abs())];
            }
        }
        if points.len() < 2 {
            return Ok(None);
        }
        s.trace(points.iter().copied());
        if kind == b"Polygon" {
            s.out += "h\n";
            s.paint(inside.is_some(), true);
            return Ok(Some(s));
        }
        s.out += "S\n";
        let ends = self.doc.at(annot, b"LE")?;
        if let [first, last] = ends.as_array().unwrap_or_default() {
            let n = points.len();
            if pen.style == b'D' {
                s.out += "[]0 d\n";
            }
            for (name, tip, from) in [(first, points[0], points[1]), (last, points[n - 1], points[n - 2])] {
                if let (Some(name), Some(d)) = (self.doc.resolve(name)?.as_name(), toward(from, tip)) {
                    s.ending(name, tip, d, pen.width, inside.is_some());
                }
            }
        }
        Ok(Some(s))
    }

    /// El icono de una nota: un papel con tres renglones, del color de la anotación.
    fn note(&mut self, annot: &Dict) -> Result<Option<Sheet>> {
        let Some(r) = self.rect_of(annot)? else { return Ok(None) };
        let color = self.color(annot, false, "1 .85 .2 rg\n")?.unwrap_or("1 g\n".into());
        let side = (r.x1 - r.x0).min(r.y1 - r.y0).min(24.);
        let paper = inset(Rect { x0: r.x0, y0: r.y1 - side, x1: r.x0 + side, y1: r.y1 }, side / 12.);
        let mut s = Sheet { out: color + ".3 G\n", ..Sheet::default() };
        s.put(&[side / 20.], "w");
        s.rect(paper);
        s.paint(true, true);
        let (w, h) = (paper.x1 - paper.x0, paper.y1 - paper.y0);
        for (k, long) in [(0.72, 0.8), (0.5, 0.8), (0.28, 0.55)] {
            let y = paper.y0 + h * k;
            s.trace([Point { x: paper.x0 + w * 0.2, y }, Point { x: paper.x0 + w * long, y }]);
        }
        s.out += "S\n";
        Ok(Some(s))
    }

    fn free_text(&mut self, annot: &Dict, desk: &mut Desk) -> Result<Option<Sheet>> {
        let Some(r) = self.inner_rect(annot)? else { return Ok(None) };
        let style = self.style(self.doc.at(annot, b"DA")?.as_str().unwrap_or_default())?;
        let mut pen = self.pen(annot)?;
        if annot.get(b"BS").is_none() && annot.get(b"Border").is_none() {
            pen.width = 0.;
        }
        let inside = self.ink(annot, b"C", false)?;
        // El borde y la llamada van del color del texto.
        let line = style.color.to_uppercase();
        let mut s = Sheet { out: inside.clone().unwrap_or_default() + &line, ..Sheet::default() };
        s.pen(&pen);
        s.rect(inset(r, pen.width / 2.));
        s.paint(inside.is_some(), pen.width > 0.);
        let call: Vec<_> = pairs(&self.list(annot, b"CL")?).take(3).collect();
        if call.len() > 1 && annot.name(b"IT") == Some(b"FreeTextCallout") {
            s.put(&[pen.width.max(1.)], "w");
            s.trace(call.iter().copied());
            s.out += "S\n";
            if let (Some(name), Some(d)) = (self.doc.at(annot, b"LE")?.as_name(), toward(call[1], call[0])) {
                s.ending(name, call[0], d, pen.width.max(1.), false);
            }
        }
        let text = text_string(self.doc.at(annot, b"Contents")?.as_str().unwrap_or_default());
        if !text.is_empty() {
            let align = self.doc.at(annot, b"Q")?.as_int().unwrap_or(0);
            let room = inset(r, 2. * pen.width);
            self.lines(&mut s, &text, &style, room, align, desk)?;
        }
        Ok(Some(s))
    }

    /// Un campo de formulario: su fondo, su borde y su valor.
    fn widget(&mut self, annot: &Dict, desk: &mut Desk) -> Result<Option<Sheet>> {
        let Some(rect) = self.rect_of(annot)? else { return Ok(None) };
        let kind = self.inherited(annot, b"FT")?;
        let kind = kind.as_name().unwrap_or_default();
        if !matches!(kind, b"Tx" | b"Ch" | b"Btn") {
            return Ok(None); // una firma sin apariencia no se ve
        }
        let flags = self.inherited(annot, b"Ff")?.as_int().unwrap_or(0);
        let look = self.doc.at(annot, b"MK")?;
        let none = Dict::default();
        let look = look.as_dict().unwrap_or(&none);
        let caption = self.doc.at(look, b"CA")?;
        let caption = caption.as_str().unwrap_or_default();
        let radio = kind == b"Btn" && flags & RADIO != 0;
        // En los botones de marcar, el código de su signo en ZapfDingbats.
        let mark = caption.first().copied().unwrap_or(if radio { b'l' } else { b'4' });
        let round = radio && mark == b'l';

        let (w, h) = (rect.x1 - rect.x0, rect.y1 - rect.y0);
        let turn = self.doc.at(look, b"R")?.as_int().unwrap_or(0).rem_euclid(360) / 90;
        let (w, h) = if turn % 2 == 1 { (h, w) } else { (w, h) };
        let mut s = Sheet { out: "q\n".into(), ..Sheet::default() };
        s.put(
            &match turn {
                1 => [0., 1., -1., 0., rect.x1, rect.y0],
                2 => [-1., 0., 0., -1., rect.x1, rect.y1],
                3 => [0., -1., 1., 0., rect.x0, rect.y1],
                _ => [1., 0., 0., 1., rect.x0, rect.y0],
            },
            "cm",
        );
        let (pen, all) = (self.pen(annot)?, Rect { x0: 0., y0: 0., x1: w, y1: h });
        let shape = |s: &mut Sheet, r: Rect| if round { s.ellipse(r) } else { s.rect(r) };
        if let Some(back) = self.ink(look, b"BG", false)? {
            s.out += &back;
            shape(&mut s, all);
            s.out += "f\n";
        }
        let line = self.ink(look, b"BC", true)?.filter(|_| pen.width > 0.);
        if let Some(line) = &line {
            s.out += line;
            s.pen(&pen);
            if pen.style == b'U' {
                s.trace([Point { x: 0., y: pen.width / 2. }, Point { x: w, y: pen.width / 2. }]);
            } else {
                shape(&mut s, inset(all, pen.width / 2.));
            }
            s.out += "S\n";
        }
        let wide = if matches!(pen.style, b'B' | b'I') { 2. } else { 1. };
        let edge = wide * pen.width;
        let room = inset(all, 2. * edge.max(1.));

        let da = self.inherited(annot, b"DA")?;
        let form = self.acroform(desk);
        let common = |key: &[u8]| form.as_ref().map_or(Ok(Obj::Null), |f| self.doc.at(f, key));
        let da = if da.as_str().is_some() { da } else { common(b"DA")? };
        let mut style = self.style(da.as_str().unwrap_or_default())?;
        let align = match self.inherited(annot, b"Q")?.as_int() {
            Some(q) => q,
            None => common(b"Q")?.as_int().unwrap_or(0),
        };
        if kind == b"Btn" && flags & PUSH == 0 {
            let state = match self.doc.at(annot, b"AS")? {
                Obj::Null => self.inherited(annot, b"V")?,
                state => state,
            };
            if state.as_name().is_some_and(|v| v != b"Off" && !v.is_empty()) {
                self.mark(&mut s, mark, &style, all)?;
            }
            s.out += "Q\n";
            return Ok(Some(s));
        }
        s.rect(inset(all, edge));
        s.out += "W n\n";
        let mut value = if kind == b"Btn" { text_string(caption) } else { self.value(annot)? };
        if kind == b"Tx" && flags & PASSWORD != 0 {
            value = "*".repeat(value.chars().count());
        }
        if kind == b"Ch" && flags & COMBO == 0 {
            self.choices(&mut s, annot, &style, room, desk)?;
        } else if kind == b"Tx" && flags & MULTILINE != 0 {
            if !value.is_empty() {
                self.lines(&mut s, &value, &style, room, align, desk)?;
            }
        } else {
            let value = value.replace('\n', " ");
            let cells = self.inherited(annot, b"MaxLen")?.as_int().filter(|n| (1..=1000).contains(n));
            let hand = self.hand(&style.font, &value, desk)?;
            self.budget.work(LETTER * value.len() as u64)?;
            if let Some(cells) = cells.filter(|_| kind == b"Tx" && flags & (COMB | PASSWORD) == COMB) {
                let (cell, n) = (w / cells as f64, value.chars().count() as i64);
                if line.is_some() {
                    for i in 1..cells {
                        s.trace([Point { x: i as f64 * cell, y: 0. }, Point { x: i as f64 * cell, y: h }]);
                    }
                    s.out += "S\n";
                }
                if style.size == 0. {
                    style.size = ((room.y1 - room.y0) / LINE).min(1.2 * cell);
                }
                let first = [0, (cells - n) / 2, cells - n].get(align as usize).map_or(0, |&f| f.max(0));
                s.text(&hand, style.size, &style.color);
                let y = (h - LINE * style.size) / 2. + DESCENT * style.size;
                for (i, c) in (first..cells).zip(value.chars()) {
                    let c = hand.write(c.encode_utf8(&mut [0; 4]));
                    s.line(&c, (i as f64 + 0.5) * cell - hand.width(&c) * style.size / 2., y);
                }
                s.out += "ET\n";
            } else if !value.is_empty() {
                let bytes = hand.write(&value);
                let long = hand.width(&bytes);
                if style.size == 0. {
                    style.size = ((room.y1 - room.y0) / LINE).min((room.x1 - room.x0) / long.max(1e-3)).max(4.);
                }
                let slack = room.x1 - room.x0 - long * style.size;
                let align = if kind == b"Btn" { 1 } else { align };
                let x =
                    room.x0 + if slack > 0. { slack * [0., 0.5, 1.].get(align as usize).unwrap_or(&0.) } else { 0. };
                s.text(&hand, style.size, &style.color);
                s.line(&bytes, x, (h - LINE * style.size) / 2. + DESCENT * style.size);
                s.out += "ET\n";
            }
        }
        s.out += "Q\n";
        Ok(Some(s))
    }

    /// El valor de un campo como texto; el de uno de elegir, como se enseña.
    fn value(&self, annot: &Dict) -> Result<String> {
        let value = match self.inherited(annot, b"V")? {
            Obj::Array(a) if a.len() == 1 => self.doc.resolve(&a[0])?,
            value => value,
        };
        let value = match value {
            Obj::Str(s) => {
                self.budget.work(s.len().min(4 * MAX_TEXT) as u64)?;
                text_string(&s)
            }
            Obj::Name(n) => String::from_utf8_lossy(&n).chars().take(MAX_TEXT).collect(),
            _ => return Ok(String::new()),
        };
        let options = self.inherited(annot, b"Opt")?;
        let options = options.as_array().unwrap_or_default();
        // /I solo cuenta si dice lo mismo que /V: sirve para saber cuál es si hay dos que valen igual.
        let index = self.list(annot, b"I")?.first().and_then(|&i| options.get(i as usize));
        for option in index.into_iter().chain(options.iter().take(MAX_OPTIONS)) {
            let (export, shown) = self.option(option)?;
            if export == value {
                return Ok(shown);
            }
        }
        Ok(value)
    }

    /// Una opción: lo que vale y lo que se lee.
    fn option(&self, option: &Obj) -> Result<(String, String)> {
        self.budget.work(HOP)?;
        let option = self.doc.resolve(option)?;
        let text = |o: &Obj| -> Result<String> {
            let o = self.doc.resolve(o)?;
            let bytes = o.as_str().unwrap_or_default();
            self.budget.work(bytes.len() as u64)?;
            Ok(text_string(bytes))
        };
        Ok(match option.as_array() {
            Some([export, shown, ..]) => (text(export)?, text(shown)?),
            Some([one]) => (text(one)?, text(one)?),
            _ => (text(&option)?, text(&option)?),
        })
    }

    /// Las opciones que se ven de una lista, con las elegidas sobre fondo azul.
    fn choices(&mut self, s: &mut Sheet, annot: &Dict, style: &Style, room: Rect, desk: &mut Desk) -> Result<()> {
        let size = if style.size == 0. { 12. } else { style.size };
        let step = LINE * size;
        let options = self.inherited(annot, b"Opt")?;
        let top = usize::try_from(self.inherited(annot, b"TI")?.as_int().unwrap_or(0)).unwrap_or(0);
        let fit = ((room.y1 - room.y0) / step).ceil().clamp(0., 256.) as usize;
        let chosen = self.inherited(annot, b"V")?;
        let chosen: Vec<_> = chosen.as_array().unwrap_or(std::slice::from_ref(&chosen)).iter().take(256).collect();
        let chosen: Vec<_> = chosen.into_iter().map(|o| Ok(self.option(o)?.0)).collect::<Result<_>>()?;
        let index = self.list(annot, b"I")?;
        let listed = options.as_array().unwrap_or_default();
        let (mut agree, none) = (!index.is_empty(), chosen.iter().all(String::is_empty));
        for option in index.iter().take(256).map(|&i| listed.get(i as usize)) {
            agree &= match option {
                Some(o) => none || chosen.contains(&self.option(o)?.0),
                None => false,
            };
        }
        let (mut shown, mut left) = (Vec::new(), chosen);
        for (i, option) in listed.iter().enumerate().take(top.saturating_add(fit).min(MAX_OPTIONS)) {
            let (export, text) = self.option(option)?;
            // Sin /I, de las que valen lo mismo se elige la primera.
            let on = if agree {
                index.contains(&(i as f64))
            } else {
                left.iter().position(|v| !v.is_empty() && *v == export).map(|k| left.swap_remove(k)).is_some()
            };
            if i >= top {
                shown.push((text.replace('\n', " "), on));
            }
        }
        let all: String = shown.iter().map(|o| o.0.as_str()).collect();
        let hand = self.hand(&style.font, &all, desk)?;
        for (i, _) in shown.iter().enumerate().filter(|(_, o)| o.1) {
            s.out += ".6 .75 .85 rg\n";
            s.put(&[room.x0 - 1., room.y1 - step * (i + 1) as f64, room.x1 - room.x0 + 2., step], "re");
            s.out += "f\n";
        }
        s.text(&hand, size, &style.color);
        for (i, (text, _)) in shown.iter().enumerate() {
            s.line(&hand.write(text), room.x0, room.y1 - step * (i + 1) as f64 + DESCENT * size);
        }
        s.out += "ET\n";
        Ok(())
    }

    /// La marca de una casilla o de un botón de opción, centrada.
    fn mark(&mut self, s: &mut Sheet, mark: u8, style: &Style, all: Rect) -> Result<()> {
        let font = standard("ZapfDingbats", Obj::Null);
        let hand = Hand { font: self.written_with(&font)?.0, dict: font, codes: None };
        let Some(path) = hand.font.decode(&[mark]).next().and_then(|g| hand.font.outline(g.gid)) else { return Ok(()) };
        let b = path.bounds();
        let (w, h) = ((b.x1 - b.x0) / 1000., (b.y1 - b.y0) / 1000.);
        if w <= 0. || h <= 0. {
            return Ok(());
        }
        let part = if mark == b'l' { 0.5 } else { 0.75 };
        let most = (part * all.x1 / w).min(part * all.y1 / h);
        let size = if style.size == 0. { most } else { style.size };
        let (x, y) = ((all.x1 - w * size) / 2. - b.x0 / 1000. * size, (all.y1 - h * size) / 2. - b.y0 / 1000. * size);
        s.text(&hand, size, &style.color);
        s.line(&[mark], x, y);
        s.out += "ET\n";
        Ok(())
    }

    /// `text` en varias líneas desde arriba, recortado a lo que quepa.
    fn lines(
        &mut self,
        s: &mut Sheet,
        text: &str,
        style: &Style,
        room: Rect,
        align: i64,
        desk: &mut Desk,
    ) -> Result<()> {
        let hand = self.hand(&style.font, text, desk)?;
        let (w, h) = (room.x1 - room.x0, room.y1 - room.y0);
        let mut size = if style.size == 0. { 12. } else { style.size };
        let lines = loop {
            self.budget.work(3 * LETTER * text.len() as u64)?;
            let lines = hand.wrap(text, w / size);
            if style.size != 0. || size <= 4. || lines.len() as f64 * LINE * size <= h {
                break lines;
            }
            size -= 0.5;
        };
        s.text(&hand, size, &style.color);
        for (i, bytes) in lines.iter().enumerate() {
            let y = room.y1 - LINE * size * (i + 1) as f64 + DESCENT * size;
            if y + size < room.y0 {
                break;
            }
            let end =
                bytes.iter().rposition(|&b| b != b' ').filter(|_| hand.codes.is_some()).map_or(bytes.len(), |n| n + 1);
            let slack = w - hand.width(&bytes[..end]) * size;
            s.line(bytes, room.x0 + slack * [0., 0.5, 1.].get(align as usize).unwrap_or(&0.), y);
        }
        s.out += "ET\n";
        Ok(())
    }

    /// Lee /DA, que es un trozo de contenido: solo interesan la fuente y el color.
    fn style(&self, da: &[u8]) -> Result<Style> {
        let mut style = Style { font: Vec::new(), size: 12., color: "0 g\n".into() };
        let da = &da[..da.len().min(4096)];
        self.budget.work(ITEM * da.len() as u64)?;
        let (mut lx, mut ops) = (Lexer::new(da, 0), Vec::new());
        loop {
            match lx.token() {
                Token::Eof => return Ok(style),
                Token::Keyword(op) => {
                    let numbers: Vec<_> = ops.iter().filter_map(Obj::as_f64).filter(|v| v.abs() < 1e4).collect();
                    match (op, &numbers[..]) {
                        (b"Tf", [size]) => {
                            style.size = size.abs();
                            style.font = ops.iter().find_map(Obj::as_name).unwrap_or_default().into();
                        }
                        (b"g", [_]) | (b"rg", [_, _, _]) | (b"k", [_, _, _, _]) => {
                            let mut s = Sheet::default();
                            s.put(&numbers, std::str::from_utf8(op).unwrap_or("g"));
                            style.color = s.out;
                        }
                        _ => {}
                    }
                    ops.clear();
                }
                first => ops.extend(lx.object_from(first, false).ok()),
            }
        }
    }

    /// Con qué escribir `text`: la fuente de ese nombre en los recursos del formulario, si tiene todas sus letras, o una
    /// estándar parecida que las tenga.
    fn hand(&mut self, name: &[u8], text: &str, desk: &mut Desk) -> Result<Hand> {
        let form = self.acroform(desk);
        let own = form.and_then(|f| {
            let res = self.doc.at(&f, b"DR").ok()?;
            let fonts = self.doc.at(res.as_dict()?, b"Font").ok()?;
            if let Obj::Dict(d) = self.doc.at(fonts.as_dict()?, name).ok()? { Some(d) } else { None }
        });
        self.budget.work(LETTER * text.len() as u64)?;
        let mut like = familiar(name);
        if let Some(own) = own {
            let hand = self.known(own, desk)?;
            if hand.codes.as_ref().is_some_and(|c| !c.is_empty()) && hand.knows(text) {
                return Ok(hand);
            }
            if let Some(base) = self.doc.at(&hand.dict, b"BaseFont")?.as_name() {
                like = familiar(base);
            }
        }
        if matches!(like, "ZapfDingbats" | "Symbol") {
            like = "Helvetica";
        }
        let hand = self.known(standard(like, Obj::name(b"WinAnsiEncoding")), desk)?;
        if hand.knows(text) {
            return Ok(hand);
        }
        if let Some(c) = collection(text) {
            return Ok(Hand { codes: None, ..self.known(wide_font(c), desk)? });
        }
        // Un código por letra distinta, por su número en Unicode.
        let letters: BTreeSet<char> = text.chars().filter(|&c| c != '\n').take(MAX_TEXT).collect();
        let names = letters.iter().take(255).map(|&c| Obj::name(format!("u{:04X}", c as u32).as_bytes()));
        let differences = Obj::Array(std::iter::once(Obj::Int(1)).chain(names).collect());
        self.known(standard(like, Obj::Dict(dict(vec![(b"Differences", differences)]))), desk)
    }

    /// Abre una fuente y ve cómo se escribe con ella. Un formulario usa la misma en cientos de campos.
    fn known(&mut self, font: Arc<Dict>, desk: &mut Desk) -> Result<Hand> {
        if let Some((_, hand)) = desk.hands.iter().find(|(d, _)| Arc::ptr_eq(d, &font) || d == &font) {
            return Ok(hand.clone());
        }
        let (open, codes) = self.written_with(&font)?;
        let hand = Hand { dict: font.clone(), font: open, codes: Some(codes.into()) };
        if desk.hands.len() == 16 {
            desk.hands.clear();
        }
        desk.hands.push((font, hand.clone()));
        Ok(hand)
    }
}

#[cfg(test)]
mod tests {
    use super::super::annot::tests::{count, draw, pdf, pixel};
    use super::{collection, familiar, text_string};
    use crate::{Options, render};

    const RED: [u8; 3] = [255, 0, 0];
    const GREEN: [u8; 3] = [0, 255, 0];
    const WHITE: [u8; 3] = [255, 255, 255];
    const PAGE: &str = "/MediaBox [0 0 100 100] /Annots [5 0 R]";

    /// Una página de 100 × 100 con una sola anotación.
    fn one(annot: &str) -> Vec<u8> {
        draw(PAGE, "", &[&format!("<< /Type /Annot {annot} >>")])
    }

    /// Lo mismo con un campo de un formulario que tiene Helvetica.
    fn field(form: &str, annot: &str) -> Vec<u8> {
        let form = format!(
            "/AcroForm << /DR << /Font << /H << /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >> >> >> /DA (/H 10 Tf 0 g) {form} >>"
        );
        let extra = [&*format!("<< /Type /Annot /Subtype /Widget {annot} >>"), AP];
        let doc = pdf(&form, PAGE, "", &extra);
        render(&doc, &doc.page(0).unwrap(), 100, 100, &Options { k: Some(1) }).unwrap()
    }

    /// Una apariencia que lo pinta todo de rojo.
    const AP: &str =
        "<< /Type /XObject /Subtype /Form /BBox [0 0 1 1] /Length 21 >>\nstream\n1 0 0 rg 0 0 1 1 re f\nendstream";

    /// La caja de lo que no es blanco: izquierda, arriba, derecha y abajo.
    fn inked(px: &[u8]) -> Option<[usize; 4]> {
        let dark = (0..100 * 100).filter(|i| px[i * 3..][..3] != WHITE).map(|i| (i % 100, i / 100));
        dark.fold(None, |b, (x, y)| {
            let [l, t, r, d] = b.unwrap_or([x, y, x, y]);
            Some([l.min(x), t.min(y), r.max(x), d.max(y)])
        })
    }

    #[test]
    fn square_and_circle() {
        let px = one("/Subtype /Square /Rect [10 10 90 90] /C [1 0 0] /IC [0 1 0] /BS << /W 10 >>");
        assert_eq!((count(&px, GREEN), count(&px, RED)), (60 * 60, 80 * 80 - 60 * 60));
        // /RD mete el dibujo; el borde sin /C no se ve; y el círculo no llega a las esquinas.
        let px = one("/Subtype /Square /Rect [0 0 100 100] /RD [10 20 30 40] /IC [0 1 0]");
        assert_eq!(inked(&px), Some([10, 40, 69, 79]));
        let px = one("/Subtype /Circle /Rect [0 0 100 100] /IC [0 1 0] /Border [0 0 0]");
        assert_eq!((pixel(&px, 100, 50, 50), pixel(&px, 100, 5, 5)), (GREEN, WHITE));
        assert!(one("/Subtype /Square /Rect [0 0 100 100]").iter().all(|&v| v == 255));
    }

    #[test]
    fn markup_accepts_any_order_of_points() {
        // En zigzag por arriba y por abajo, y dando la vuelta en los dos sentidos: siempre la misma marca.
        let orders = [
            "10 60 90 60 10 40 90 40",
            "10 40 90 40 10 60 90 60",
            "10 40 90 40 90 60 10 60",
            "10 60 90 60 90 40 10 40",
        ];
        for kind in ["Highlight", "Underline", "StrikeOut", "Squiggly"] {
            let all = orders.map(|q| one(&format!("/Subtype /{kind} /C [1 0 0] /QuadPoints [{q}]")));
            assert!(all.iter().all(|px| *px == all[0]), "{kind}");
            let [_, top, _, low] = inked(&all[0]).unwrap();
            match kind {
                "Highlight" => assert_eq!(count(&all[0], RED), 80 * 20),
                "StrikeOut" => assert!(top >= 48 && low <= 53, "{top} {low}"),
                _ => assert!(top >= 55 && low <= 60, "{kind} {top} {low}"),
            }
        }
        // De abajo arriba, la base queda a la derecha.
        let px = one("/Subtype /Underline /QuadPoints [40 10 40 90 60 10 60 90]");
        let [left, _, right, _] = inked(&px).unwrap();
        assert!(left >= 55 && right <= 60, "{left} {right}");
        // El resaltado multiplica: no tapa lo que hay debajo.
        let annot = "<< /Type /Annot /Subtype /Highlight /C [1 1 0] /Rect [0 0 100 100] >>";
        assert_eq!(count(&draw(PAGE, "1 0 0 rg 0 0 100 100 re f", &[annot]), RED), 100 * 100);
    }

    #[test]
    fn lines_and_ink() {
        let px = one("/Subtype /Line /L [10 50 90 50] /C [1 0 0] /BS << /W 4 >>");
        assert_eq!((count(&px, RED), inked(&px)), (80 * 4, Some([10, 48, 89, 51])));
        let arrow = one("/Subtype /Line /L [10 50 90 50] /C [1 0 0] /BS << /W 4 >> /LE [/None /OpenArrow]");
        let [_, top, _, low] = inked(&arrow).unwrap();
        assert!(top < 40 && low > 60 && pixel(&arrow, 100, 12, 45) == WHITE);
        let px = one("/Subtype /Polygon /Vertices [10 10 90 10 90 90 10 90] /C [1 0 0] /IC [0 1 0] /BS << /W 2 >>");
        assert_eq!((pixel(&px, 100, 50, 50), pixel(&px, 100, 10, 50)), (GREEN, RED));
        // Un trazo de un solo punto es una mancha, y uno partido por algo que no es un número llega hasta ahí.
        let px = one("/Subtype /Ink /InkList [[50 50]] /C [1 0 0] /BS << /W 10 >>");
        assert_eq!(inked(&px), Some([45, 45, 54, 54]));
        let px = one("/Subtype /Ink /InkList [[10 50 50 50 /X 90 90]] /C [1 0 0] /BS << /W 2 >>");
        assert_eq!(inked(&px), Some([9, 49, 50, 50]));
    }

    #[test]
    fn text_fields() {
        let same = |annot: &str, content: &str| {
            let font = "/Resources << /Font << /H << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >>";
            let px = draw(&format!("/MediaBox [0 0 100 100] {font}"), content, &[]);
            assert!(field("", annot) == px, "{annot}");
        };
        let text = "/FT /Tx /Rect [10 40 90 60]";
        // (20 - 11,56) / 2 + 2,07 sobre el borde de abajo, a dos puntos del lado.
        same(&format!("{text} /V (Hola)"), "BT /H 10 Tf 12 46.29 Td (Hola) Tj ET");
        same(&format!("{text} /V (Hola) /DA (1 0 0 rg /H 8 Tf)"), "BT 1 0 0 rg /H 8 Tf 12 47.032 Td (Hola) Tj ET");
        // La contraseña no se lee, tampoco en varias líneas.
        same(&format!("{text} /Ff 8192 /V (Hola)"), "BT /H 10 Tf 12 46.29 Td (****) Tj ET");
        assert!(field("", &format!("{text} /Ff 12288 /V (Hola)")) == field("", &format!("{text} /Ff 4096 /V (****)")));
        // Lo que falta sale del padre, y el fondo y el borde, de /MK.
        same(
            "/Parent << /FT /Tx /V (Hola) /Q 0 >> /Rect [10 40 90 60] /MK << /BG [0 1 0] >>",
            "0 1 0 rg 10 40 80 20 re f 0 g BT /H 10 Tf 12 46.29 Td (Hola) Tj ET",
        );
        let edge = |q: u8| inked(&field("", &format!("{text} /V (Hola) /Q {q}"))).unwrap();
        assert!(edge(0)[0] < 15 && edge(2)[2] > 84);
        assert!((edge(1)[0] + edge(1)[2]).abs_diff(99) <= 2);
        // Cuerpo 0: el que quepa, a lo alto y a lo ancho.
        let auto = |v: &str| inked(&field("", &format!("{text} /DA (/H 0 Tf) /V ({v})"))).unwrap();
        let (short, long) = (auto("H"), auto("HHHHHHHHHHHHHHH"));
        assert!(short[3] - short[1] >= 9 && long[3] - long[1] < 9 && long[2] <= 88, "{short:?} {long:?}");
    }

    #[test]
    fn long_and_combed_text() {
        let area = "/FT /Tx /Rect [10 10 90 90] /Ff 4096";
        let rows = |v: &str| {
            let px = field("", &format!("{area} /V ({v})"));
            let dark = |y: usize| (0..100).any(|x| pixel(&px, 100, x, y) != WHITE);
            (1..100).filter(|&y| dark(y) && !dark(y - 1)).count()
        };
        assert_eq!((rows("HH"), rows("HH\\rHH\\nHH"), rows("HHH HHH HHH HHH HHH")), (1, 3, 2));
        // La palabra que no cabe se parte.
        assert_eq!(rows("HHHHHHHHHHHHHHHHHHHH"), 2);
        // Una letra por casilla, cada una en el centro de la suya.
        let px = field("", "/FT /Tx /Rect [0 40 100 60] /Ff 16777216 /MaxLen 4 /V (HH)");
        let dark = |x: usize| (0..100).any(|y| pixel(&px, 100, x, y) != WHITE);
        assert!((0..100).all(|x| !dark(x) || (8..17).contains(&x) || (33..42).contains(&x)));
        assert!(dark(9) && dark(34));
    }

    #[test]
    fn buttons() {
        let box_ = |v: &str| field("", &format!("/FT /Btn /Rect [20 20 80 80] /DA (/ZaDb 0 Tf 1 0 0 rg) {v}"));
        for mark in ["", "/MK << /CA (8) >>", "/Ff 32768"] {
            let [l, t, r, d] = inked(&box_(&format!("{mark} /AS /Yes"))).unwrap();
            assert!((l + r).abs_diff(99) <= 2 && (t + d).abs_diff(99) <= 2 && r - l > 20, "{mark} {l} {t} {r} {d}");
            assert_eq!(inked(&box_(&format!("{mark} /AS /Off"))), None);
        }
        assert!(inked(&box_("/V /Yes")).is_some());
        let px = field("", "/FT /Btn /Ff 65536 /Rect [20 20 80 80] /MK << /BG [0 1 0] /BC [1 0 0] /CA (Ir) >>");
        assert_eq!((pixel(&px, 100, 22, 30), pixel(&px, 100, 20, 50)), (GREEN, RED));
        assert!(pixel(&px, 100, 22, 30) != pixel(&px, 100, 46, 50) || count(&px, GREEN) < 58 * 58);
    }

    #[test]
    fn choices() {
        let list = |v: &str| field("", &format!("/FT /Ch /Rect [10 10 90 90] /Opt [(A) [(x) (B)] (C) [(x) (D)]] {v}"));
        // Las elegidas, por su fila: cada una mide 11,56 y empiezan a dos puntos del borde.
        let chosen = |v: &str| {
            let px = list(v);
            (0..4).filter(|i| pixel(&px, 100, 80, 12 + 6 + i * 23 / 2) != WHITE).collect::<Vec<_>>()
        };
        assert_eq!(chosen(""), []);
        assert_eq!(chosen("/V (C)"), [2]);
        assert_eq!(chosen("/V [(A) (C)]"), [0, 2]);
        // Dos valen lo mismo: /I dice cuál es y, sin ella, la primera. Si contradice a /V, manda /V.
        assert_eq!(chosen("/V (x)"), [1]);
        assert_eq!(chosen("/V (x) /I [3]"), [3]);
        assert_eq!(chosen("/V (C) /I [0]"), [2]);
        assert_eq!(chosen("/I [1]"), [1]);
        // El desplegable enseña el texto, no el valor.
        let combo = |v: &str| field("", &format!("/FT /Ch /Ff 131072 /Rect [10 40 90 60] /Opt [[(x) (Dos)]] /V ({v})"));
        assert!(combo("x") == combo("Dos") && combo("x") != combo("y"));
    }

    #[test]
    fn stale_appearances_are_redone() {
        let text = "/FT /Tx /Rect [0 0 100 100] /AP << /N 6 0 R >>";
        let red = |form: &str, annot: &str| count(&field(form, &format!("{text} {annot}")), RED) == 100 * 100;
        let need = "/NeedAppearances true";
        assert!(red("", "/V (Hola)") && red("/NeedAppearances false", "/V (Hola)"));
        assert!(!red(need, "/V (Hola)"));
        // Sin valor, o si se lo da un guion, la suya.
        assert!(red(need, "") && red(need, "/V ()") && red(need, "/V (1) /AA << /F << /S /JavaScript >> >>"));
    }

    #[test]
    fn free_text_and_notes() {
        let px = one("/Subtype /FreeText /Rect [10 10 90 90] /DA (/Helv 20 Tf 1 0 0 rg) /Contents (HHHHHHHHH)");
        let [l, t, r, d] = inked(&px).unwrap();
        assert!(l >= 10 && r < 90 && t < 20 && (38..60).contains(&d), "{l} {t} {r} {d}");
        // La línea de llamada, solo si lo es.
        let call = "/Subtype /FreeText /Rect [50 50 90 90] /CL [10 10 50 50]";
        assert_eq!(inked(&one(call)), None);
        assert!(inked(&one(&format!("{call} /IT /FreeTextCallout"))).is_some());
        assert!(inked(&one("/Subtype /Text /Rect [10 70 30 90]")).is_some_and(|b| b[0] >= 10 && b[3] < 30));
    }

    #[test]
    fn hostile_annotations_end() {
        // Un campo que es su propio padre, un color a medias y una lista de cuadriláteros que no es de números.
        let px = field("", "/FT /Tx /Rect [0 0 100 100] /Parent 5 0 R");
        assert_eq!(inked(&px), None);
        assert_eq!(inked(&one("/Subtype /Highlight /Rect [0 0 9 9] /C [0 /X 0]")), Some([0, 91, 8, 99]));
        let quads = "[1 2 3]".repeat(1 << 16);
        assert!(inked(&one(&format!("/Subtype /Highlight /Rect [0 0 9 9] /QuadPoints [{quads}]"))).is_some());
        // Ondas sin fin: las que caben, y luego rayas.
        let quads = "0 1 1e6 1 0 0 1e6 0 ".repeat(1 << 13);
        assert!(inked(&one(&format!("/Subtype /Squiggly /Rect [0 0 9 9] /QuadPoints [{quads}]"))).is_some());
        // Un texto larguísimo en un campo de un punto.
        let text = "H ".repeat(1 << 16);
        for ff in [0, 4096, 1 << 24] {
            field("", &format!("/FT /Tx /Rect [0 0 1 1] /MaxLen 1000 /Ff {ff} /DA (/H 0 Tf) /V ({text})"));
        }
    }

    #[test]
    fn strings_and_fonts() {
        assert_eq!(text_string(b"\xfe\xff\0A\x20\xac\0\x1b\0e\0s\0\x1b\0B"), "A\u{20ac}B");
        assert_eq!(text_string(b"\xff\xfeA\0\r\0\n\0B\0"), "A\nB");
        assert_eq!(text_string("\u{feff}ñ€".as_bytes()), "ñ€");
        assert_eq!(text_string(b"a\xa0\xf1\tb\rc\0"), "a\u{20ac}ñ b\nc");
        assert_eq!(
            ["Helv", "HeBo", "TiRo", "CoBo", "ZaDb", "ABCDEF+Arial,Bold", "MicrosoftSansSerif"]
                .map(|n| familiar(n.as_bytes())),
            [
                "Helvetica",
                "Helvetica-Bold",
                "Times-Roman",
                "Courier-Bold",
                "ZapfDingbats",
                "Helvetica-Bold",
                "Helvetica",
            ]
        );
        assert_eq!(
            ["año", "漢字", "かな漢字", "한국"].map(|t| collection(t).map(|c| c.0)),
            [None, Some("GB1"), Some("Japan1"), Some("Korea1")]
        );
        // Las letras que no tiene la fuente del formulario salen de otra parecida.
        let greek = |v: &str| field("", &format!("/FT /Tx /Rect [10 40 90 60] /V <{v}>"));
        assert!(inked(&greek("FEFF03A903B1")).is_some() && greek("FEFF03A903B1") != greek("FEFF03B103A9"));
    }
}
