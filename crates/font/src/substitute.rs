// Modificado en Tizona (2026) a partir de GraimitoPDF 0.1.4: ver NOTICE.md.
use crate::{
    FontSpec,
    sfnt::{Cmaps, Face},
};
use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex, Weak},
};

macro_rules! liberation {
    ($family:literal, $variant:literal) => {
        include_bytes!(concat!("../data/Liberation", $family, "-", $variant, ".ttf"))
    };
}

pub(crate) const FACES: [&[u8]; 15] = [
    liberation!("Sans", "Regular"),
    liberation!("Sans", "Bold"),
    liberation!("Sans", "Italic"),
    liberation!("Sans", "BoldItalic"),
    liberation!("Serif", "Regular"),
    liberation!("Serif", "Bold"),
    liberation!("Serif", "Italic"),
    liberation!("Serif", "BoldItalic"),
    liberation!("Mono", "Regular"),
    liberation!("Mono", "Bold"),
    liberation!("Mono", "Italic"),
    liberation!("Mono", "BoldItalic"),
    include_bytes!("../data/NotoSansSymbols2-Regular.ttf"),
    include_bytes!("../data/NotoSansSymbols-Regular.ttf"),
    include_bytes!("../data/NotoSansMath-Regular.ttf"),
];

/// Chino, japonés y coreano en Linux y Windows: colección (por su inicial), con remates, negrita, fichero y miembro. A igual
/// parecido, la primera que haya. Son demasiado grandes para llevarlas dentro.
const CJK: [(u8, bool, bool, &str, usize); 41] = [
    (b'J', false, false, "NotoSansCJK-Regular.ttc", 0),
    (b'J', false, true, "NotoSansCJK-Bold.ttc", 0),
    (b'J', true, false, "NotoSerifCJK-Regular.ttc", 0),
    (b'J', true, true, "NotoSerifCJK-Bold.ttc", 0),
    (b'J', false, false, "ipag.ttf", 0),
    (b'J', true, false, "ipam.ttf", 0),
    (b'J', false, false, "fonts-japanese-gothic.ttf", 0),
    (b'J', true, false, "fonts-japanese-mincho.ttf", 0),
    (b'J', false, false, "YuGothR.ttc", 0),
    (b'J', false, true, "YuGothB.ttc", 0),
    (b'J', true, false, "yumin.ttf", 0),
    (b'J', true, false, "msmincho.ttc", 0),
    (b'J', false, false, "msgothic.ttc", 0),
    (b'K', false, false, "NotoSansCJK-Regular.ttc", 1),
    (b'K', false, true, "NotoSansCJK-Bold.ttc", 1),
    (b'K', true, false, "NotoSerifCJK-Regular.ttc", 1),
    (b'K', true, true, "NotoSerifCJK-Bold.ttc", 1),
    (b'K', false, false, "NanumGothic.ttf", 0),
    (b'K', false, true, "NanumGothicBold.ttf", 0),
    (b'K', true, false, "NanumMyeongjo.ttf", 0),
    (b'K', false, false, "malgun.ttf", 0),
    (b'K', false, true, "malgunbd.ttf", 0),
    (b'K', true, false, "batang.ttc", 0),
    (b'G', false, false, "NotoSansCJK-Regular.ttc", 2),
    (b'G', false, true, "NotoSansCJK-Bold.ttc", 2),
    (b'G', true, false, "NotoSerifCJK-Regular.ttc", 2),
    (b'G', true, true, "NotoSerifCJK-Bold.ttc", 2),
    (b'G', false, false, "wqy-microhei.ttc", 0),
    (b'G', false, false, "wqy-zenhei.ttc", 0),
    (b'G', true, false, "uming.ttc", 0),
    (b'G', false, false, "msyh.ttc", 0),
    (b'G', false, true, "msyhbd.ttc", 0),
    (b'G', true, false, "simsun.ttc", 0),
    (b'C', false, false, "NotoSansCJK-Regular.ttc", 3),
    (b'C', false, true, "NotoSansCJK-Bold.ttc", 3),
    (b'C', true, false, "NotoSerifCJK-Regular.ttc", 3),
    (b'C', true, true, "NotoSerifCJK-Bold.ttc", 3),
    (b'C', false, false, "msjh.ttc", 0),
    (b'C', false, true, "msjhbd.ttc", 0),
    (b'C', true, false, "mingliu.ttc", 0),
    (b'G', false, false, "DroidSansFallbackFull.ttf", 0),
];

/// Dónde está cada una de [`CJK`] que haya en `roots`. Cada distribución las pone en una carpeta, pero con el mismo nombre.
pub(crate) fn installed(roots: &[PathBuf]) -> BTreeMap<&'static str, PathBuf> {
    let mut found = BTreeMap::new();
    let mut open: Vec<_> = roots.iter().map(|r| (r.clone(), 0)).collect();
    let mut left = 20_000;
    while let Some((dir, depth)) = open.pop() {
        for item in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            left -= 1;
            if left == 0 {
                return found;
            }
            let (name, path) = (item.file_name(), item.path());
            if let Some(row) = CJK.iter().find(|r| name.eq_ignore_ascii_case(r.3)) {
                found.entry(row.3).or_insert(path);
            } else if depth < 3 && item.file_type().is_ok_and(|t| t.is_dir()) {
                open.push((path, depth + 1));
            }
        }
    }
    found
}

/// Los signos que Unicode repite en vertical, y su forma corriente.
const FORMS: [(u32, u32); 31] = [
    (0xfe10, 0xff0c),
    (0xfe11, 0x3001),
    (0xfe12, 0x3002),
    (0xfe13, 0xff1a),
    (0xfe14, 0xff1b),
    (0xfe15, 0xff01),
    (0xfe16, 0xff1f),
    (0xfe17, 0x3016),
    (0xfe18, 0x3017),
    (0xfe19, 0x2026),
    (0xfe30, 0x2025),
    (0xfe31, 0x2014),
    (0xfe32, 0x2013),
    (0xfe35, 0xff08),
    (0xfe36, 0xff09),
    (0xfe37, 0xff5b),
    (0xfe38, 0xff5d),
    (0xfe39, 0x3014),
    (0xfe3a, 0x3015),
    (0xfe3b, 0x3010),
    (0xfe3c, 0x3011),
    (0xfe3d, 0x300a),
    (0xfe3e, 0x300b),
    (0xfe3f, 0x3008),
    (0xfe40, 0x3009),
    (0xfe41, 0x300c),
    (0xfe42, 0x300d),
    (0xfe43, 0x300e),
    (0xfe44, 0x300f),
    (0xfe47, 0xff3b),
    (0xfe48, 0xff3d),
];

/// Glifo de `u` en vertical: el que diga la fuente, si no el de su carácter vertical, y si no el corriente.
pub(crate) fn upright(maps: &Cmaps, turned: &HashMap<u16, u16>, u: u32) -> Option<u16> {
    let (form, base) = FORMS.into_iter().find(|f| f.0 == u || f.1 == u).unwrap_or((u, u));
    let flat = maps.unicode(base);
    flat.and_then(|g| turned.get(&g).copied()).or_else(|| maps.unicode(form)).or(flat)
}

// Los glifos de construcción de Symbol preceden a su inclusión en Unicode.
pub(crate) fn symbol_alias(u: u32) -> u32 {
    match u {
        0xf6d9 | 0xf8e9 => 0xa9,
        0xf6da | 0xf8e8 => 0xae,
        0xf6db | 0xf8ea => 0x2122,
        0x2329 => 0x27e8,
        0x232a => 0x27e9,
        0xf8e5 => 0x23af,
        0xf8e6 => 0x23d0,
        0xf8e7 => 0x23af,
        0xf8eb..=0xf8ed => 0x239b + (u - 0xf8eb),
        0xf8ee..=0xf8f0 => 0x23a1 + (u - 0xf8ee),
        0xf8f1..=0xf8f4 => 0x23a7 + (u - 0xf8f1),
        0xf8f5 => 0x23ae,
        0xf8f6..=0xf8f8 => 0x239e + (u - 0xf8f6),
        0xf8f9..=0xf8fb => 0x23a4 + (u - 0xf8f9),
        0xf8fc..=0xf8fe => 0x23ab + (u - 0xf8fc),
        _ => u,
    }
}

pub(crate) struct Choice {
    pub(crate) style: usize,
    pub(crate) standard: bool,
    name: String,
    /// Inicial de la colección de caracteres, si es de chino, japonés o coreano.
    cjk: Option<u8>,
}

impl Choice {
    pub(crate) fn new(spec: &FontSpec) -> Self {
        let raw = spec.base_font.trim_start_matches('/');
        let raw = raw
            .split_once('+')
            .filter(|(pre, _)| pre.len() == 6 && pre.bytes().all(|b| b.is_ascii_uppercase()))
            .map_or(raw, |(_, n)| n);
        let name: String = raw.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect();
        let standard = name.starts_with("helvetica")
            || name.starts_with("courier")
            || name.starts_with("times") && !name.starts_with("timesnewroman")
            || name == "symbol"
            || name == "zapfdingbats";
        let d = &spec.descriptor;
        let bold = name.contains("bold") || name.contains("black") || d.weight >= 600 || d.flags & (1 << 18) != 0;
        let italic = name.contains("italic") || name.contains("oblique") || d.italic_angle != 0. || d.flags & 64 != 0;
        let family = if name.contains("courier") || name.contains("mono") || d.flags & 1 != 0 {
            8
        } else if name.contains("times") || name.contains("serif") && !name.contains("sans") || d.flags & 2 != 0 {
            4
        } else {
            0
        };
        let style = if name.contains("dingbat") {
            13
        } else if name == "symbol" {
            12
        } else {
            family + usize::from(bold) + 2 * usize::from(italic)
        };
        let known = matches!(spec.ordering.as_str(), "Japan1" | "Japan2" | "GB1" | "CNS1" | "Korea1" | "KR");
        let cjk = known.then(|| spec.ordering.as_bytes()[0]);
        Self { style, standard, name, cjk }
    }

    pub(crate) fn bundled(&self) -> &'static [u8] {
        FACES[match self.style {
            12 => 0,
            13 => 12,
            i => i,
        }]
    }

    pub(crate) fn system(&self) -> Option<(Arc<Vec<u8>>, usize)> {
        if self.cjk.is_some() {
            static FOUND: LazyLock<BTreeMap<&str, PathBuf>> = LazyLock::new(|| {
                let windows = std::env::var_os("SystemRoot").filter(|_| cfg!(windows));
                let windows = windows.map(|r| Path::new(&r).join("Fonts"));
                installed(
                    &["/usr/share/fonts".into(), "/usr/local/share/fonts".into()]
                        .into_iter()
                        .chain(windows)
                        .collect::<Vec<_>>(),
                )
            });
            let mac = read(&apple("Supplemental/Arial Unicode.ttf")).map(|data| (data, 0));
            return mac.or_else(|| self.similar(&FOUND));
        }
        // Las estándar, con los dibujos de siempre y no con los de su equivalente métrica.
        if self.standard {
            let file = match self.style {
                12 => "Symbol.ttf",
                13 => "ZapfDingbats.ttf",
                0..4 => "Helvetica.ttc",
                4..8 => "Times.ttc",
                _ => "Courier.ttc",
            };
            return Some((read(&apple(file))?, if self.style < 12 { self.style % 4 } else { 0 }));
        }
        // Solo nombres de la lista local: nada de interpolar rutas arbitrarias del PDF.
        let name = self.name.trim_end_matches("mt").trim_end_matches("ps");
        let family = name.trim_end_matches("italic").trim_end_matches("bold").trim_end_matches("ps");
        let family = match family {
            "arial" => "Arial",
            "arialnarrow" => "Arial Narrow",
            "arialblack" => "Arial Black",
            "times" | "timesroman" | "timesnewroman" => "Times New Roman",
            "couriernew" => "Courier New",
            "impact" => "Impact",
            "calibri" => "Calibri",
            "verdana" => "Verdana",
            "georgia" => "Georgia",
            "tahoma" => "Tahoma",
            "trebuchetms" => "Trebuchet MS",
            "comicssansms" | "comicsansms" => "Comic Sans MS",
            "arialunicode" => "Arial Unicode",
            _ => return None,
        };
        let variant = if matches!(family, "Arial Black" | "Impact") {
            ""
        } else {
            ["", " Bold", " Italic", " Bold Italic"][self.style % 4]
        };
        Some((read(&apple(&format!("Supplemental/{family}{variant}.ttf")))?, 0))
    }

    /// La de `found` que más se parece: antes la colección que los remates, y los remates que la negrita. A falta de la suya,
    /// una china, que son las que más letras de las otras traen.
    pub(crate) fn similar(&self, found: &BTreeMap<&str, PathBuf>) -> Option<(Arc<Vec<u8>>, usize)> {
        let serif = (4..8).contains(&self.style)
            || ["min", "song", "sun", "batang", "myung", "myeong"].iter().any(|s| self.name.contains(s));
        let bold = self.style < 12 && self.style % 2 == 1;
        let mut rows: Vec<_> = CJK.iter().filter(|r| found.contains_key(r.3)).collect();
        rows.sort_by_key(|r| (Some(r.0) != self.cjk, r.0 != b'G', r.1 != serif, r.2 != bold));
        rows.into_iter().find_map(|r| {
            let data = read(&found[r.3])?;
            // Las variables traen los contornos en otra tabla, que aquí no se lee.
            let drawn = |f: Face| !f.table(b"glyf").is_empty() || !f.table(b"CFF ").is_empty();
            Face::nth(&data, r.4).is_some_and(drawn).then_some((data, r.4))
        })
    }
}

fn apple(file: &str) -> PathBuf {
    Path::new("/System/Library/Fonts").join(file)
}

/// Las del sistema se comparten: la de CJK ocupa 23 MB y un documento puede pedirla varias veces.
fn read(path: &Path) -> Option<Arc<Vec<u8>>> {
    static OPEN: Mutex<BTreeMap<PathBuf, Weak<Vec<u8>>>> = Mutex::new(BTreeMap::new());
    let mut open = OPEN.lock().ok()?;
    if let Some(data) = open.get(path).and_then(Weak::upgrade) {
        return Some(data);
    }
    if std::fs::metadata(path).ok()?.len() > 64 << 20 {
        return None;
    }
    let data = Arc::new(std::fs::read(path).ok()?);
    open.insert(path.into(), Arc::downgrade(&data));
    Some(data)
}
