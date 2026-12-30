//! Kalkulator dan konversi satuan langsung di kolom pencarian.

pub struct Answer {
    /// Untuk ditampilkan, format Indonesia: 1.234,5
    pub shown: String,
    /// Untuk disalin: 1234.5
    pub raw: String,
    /// Bagaimana masukan dibaca, supaya salah baca langsung kelihatan.
    pub input: String,
}

pub fn eval(q: &str) -> Option<Answer> {
    let q = q.trim().trim_start_matches('=').trim();
    if q.is_empty() || q.len() > 200 || !q.chars().any(|c| c.is_ascii_digit() || c == 'π') && !q.contains("pi") {
        return None;
    }
    if let Some(a) = convert(q) {
        return Some(a);
    }
    let toks = lex(q)?;
    // Angka polos bukan hitungan.
    if toks.len() < 2 {
        return None;
    }
    let mut p = Parser { t: &toks, i: 0, depth: 0 };
    let v = p.expr()?.0;
    if p.i != toks.len() || !v.is_finite() {
        return None;
    }
    Some(Answer { shown: fmt_id(v), raw: fmt_raw(v), input: pretty(&toks) })
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Op(char),
    Fun(&'static str),
}

const FUNS: &[&str] = &["sqrt", "akar", "sin", "cos", "tan", "ln", "log", "abs", "round", "bulat"];

/// "1.500.000" dan "1.500,5" dibaca gaya Indonesia, "1.5" tetap desimal.
fn number(s: &str) -> Option<f64> {
    let dots = s.matches('.').count();
    let commas = s.matches(',').count();
    let grouped = |sep: char, s: &str| {
        let mut parts = s.split(sep);
        matches!(parts.next(), Some(h) if (1..=3).contains(&h.len())) && parts.all(|p| p.len() == 3)
    };
    let norm = if commas == 1 {
        let (a, b) = s.split_once(',')?;
        if b.contains('.') {
            // Gaya Inggris: 1,500.25
            if !grouped(',', &s[..s.find('.')?]) {
                return None;
            }
            s.replace(',', "")
        } else if dots == 0 || grouped('.', a) {
            format!("{}.{}", a.replace('.', ""), b)
        } else {
            return None;
        }
    } else if commas > 1 {
        let int = s.split('.').next()?;
        if dots > 1 || !grouped(',', int) {
            return None;
        }
        s.replace(',', "")
    } else if dots > 1 {
        if !grouped('.', s) {
            return None;
        }
        s.replace('.', "")
    } else {
        s.to_string()
    };
    norm.parse().ok()
}

fn lex(q: &str) -> Option<Vec<Tok>> {
    let c: Vec<char> = q.to_lowercase().chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        if ch.is_whitespace() {
            i += 1;
        } else if ch.is_ascii_digit() || ((ch == '.' || ch == ',') && c.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            let s = i;
            while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.' || c[i] == ',') {
                i += 1;
            }
            out.push(Tok::Num(number(&c[s..i].iter().collect::<String>())?));
        } else if ch.is_alphabetic() {
            let s = i;
            while i < c.len() && c[i].is_alphabetic() {
                i += 1;
            }
            let w: String = c[s..i].iter().collect();
            match w.as_str() {
                "pi" | "π" => out.push(Tok::Num(std::f64::consts::PI)),
                "x" => out.push(Tok::Op('*')),
                "dari" | "of" => out.push(Tok::Op('*')),
                "mod" => out.push(Tok::Op('m')),
                _ => out.push(Tok::Fun(FUNS.iter().find(|f| **f == w)?)),
            }
        } else {
            out.push(Tok::Op(match ch {
                '+' | '-' | '*' | '/' | '^' | '(' | ')' | '%' => ch,
                '×' | '·' => '*',
                '÷' | ':' => '/',
                '−' | '–' => '-',
                '√' => {
                    out.push(Tok::Fun("sqrt"));
                    i += 1;
                    continue;
                }
                _ => return None,
            }));
            i += 1;
        }
    }
    Some(out)
}

struct Parser<'a> {
    t: &'a [Tok],
    i: usize,
    depth: u32,
}

/// Nilai, dan apakah ia persen: "200 + 10%" berarti 220.
type Val = (f64, bool);

impl Parser<'_> {
    fn op(&mut self, ops: &str) -> Option<char> {
        match self.t.get(self.i) {
            Some(Tok::Op(c)) if ops.contains(*c) => {
                self.i += 1;
                Some(*c)
            }
            _ => None,
        }
    }
    fn expr(&mut self) -> Option<Val> {
        self.depth += 1;
        if self.depth > 50 {
            return None;
        }
        let mut a = self.term()?;
        while let Some(o) = self.op("+-") {
            let b = self.term()?;
            let bv = if b.1 && !a.1 { a.0 * b.0 } else { b.0 };
            a = (if o == '+' { a.0 + bv } else { a.0 - bv }, a.1 && b.1);
        }
        self.depth -= 1;
        Some(a)
    }
    fn term(&mut self) -> Option<Val> {
        let mut a = self.unary()?;
        while let Some(o) = self.op("*/m") {
            let b = self.unary()?;
            a = (
                match o {
                    '*' => a.0 * b.0,
                    '/' => a.0 / b.0,
                    _ => a.0.rem_euclid(b.0),
                },
                false,
            );
        }
        Some(a)
    }
    fn unary(&mut self) -> Option<Val> {
        let mut neg = false;
        while let Some(o) = self.op("+-") {
            neg ^= o == '-';
        }
        let v = self.power()?;
        Some(if neg { (-v.0, v.1) } else { v })
    }
    fn power(&mut self) -> Option<Val> {
        let mut a = self.atom()?;
        if self.op("%").is_some() {
            a = (a.0 / 100.0, true);
        }
        if self.op("^").is_some() {
            self.depth += 1;
            if self.depth > 50 {
                return None;
            }
            a = (a.0.powf(self.unary()?.0), false);
            self.depth -= 1;
        }
        Some(a)
    }
    fn atom(&mut self) -> Option<Val> {
        match self.t.get(self.i)?.clone() {
            Tok::Num(n) => {
                self.i += 1;
                Some((n, false))
            }
            Tok::Op('(') => {
                self.i += 1;
                let v = self.expr()?;
                self.op(")")?;
                Some((v.0, false))
            }
            Tok::Fun(f) => {
                self.i += 1;
                self.depth += 1;
                if self.depth > 50 {
                    return None;
                }
                let v = self.atom()?.0;
                self.depth -= 1;
                Some((
                    match f {
                        "sqrt" | "akar" => v.sqrt(),
                        "sin" => v.to_radians().sin(),
                        "cos" => v.to_radians().cos(),
                        "tan" => v.to_radians().tan(),
                        "ln" => v.ln(),
                        "log" => v.log10(),
                        "abs" => v.abs(),
                        _ => v.round(),
                    },
                    false,
                ))
            }
            _ => None,
        }
    }
}

fn pretty(t: &[Tok]) -> String {
    let mut s = String::new();
    for (i, k) in t.iter().enumerate() {
        match k {
            Tok::Num(n) if *n == std::f64::consts::PI => s.push('π'),
            Tok::Num(n) => s += &fmt_id(*n),
            Tok::Fun(f) => s += f,
            Tok::Op(c @ ('(' | ')' | '%' | '^')) => s.push(*c),
            Tok::Op(c) => {
                let unary = i == 0 || matches!(t[i - 1], Tok::Op(p) if p != ')' && p != '%');
                let c = match c {
                    '*' => "×",
                    '/' => "÷",
                    '-' => "−",
                    'm' => "mod",
                    _ => "+",
                };
                if unary { s += c } else { s += &format!(" {c} ") }
            }
        }
    }
    s
}

pub fn fmt_raw(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    let a = v.abs();
    if !(1e-9..1e15).contains(&a) {
        return format!("{v:e}");
    }
    // Buang sisa pembulatan biner: 0.1 + 0.2 tampil 0.3
    let digits = (12 - a.log10().floor() as i32).clamp(0, 14) as usize;
    let s = format!("{v:.digits$}");
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

pub fn fmt_id(v: f64) -> String {
    let r = fmt_raw(v);
    if r.contains('e') {
        return r.replace('.', ",").replacen('e', " × 10^", 1);
    }
    let (sign, r) = r.strip_prefix('-').map_or(("", r.as_str()), |x| ("−", x));
    let (int, frac) = r.split_once('.').map_or((r, None), |(a, b)| (a, Some(b)));
    let mut g = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            g.push('.');
        }
        g.push(c);
    }
    match frac {
        Some(f) => format!("{sign}{g},{f}"),
        None => format!("{sign}{g}"),
    }
}

/// (nama, jenis, faktor ke satuan dasar)
const UNITS: &[(&str, u8, f64)] = &[
    ("mm", 0, 0.001),
    ("cm", 0, 0.01),
    ("m", 0, 1.0),
    ("meter", 0, 1.0),
    ("km", 0, 1000.0),
    ("inci", 0, 0.0254),
    ("inch", 0, 0.0254),
    ("in", 0, 0.0254),
    ("ft", 0, 0.3048),
    ("kaki", 0, 0.3048),
    ("yard", 0, 0.9144),
    ("mil", 0, 1609.344),
    ("mi", 0, 1609.344),
    ("mile", 0, 1609.344),
    ("miles", 0, 1609.344),
    ("mg", 1, 1e-6),
    ("g", 1, 0.001),
    ("gram", 1, 0.001),
    ("ons", 1, 0.1),
    ("kg", 1, 1.0),
    ("kuintal", 1, 100.0),
    ("ton", 1, 1000.0),
    ("lb", 1, 0.45359237),
    ("lbs", 1, 0.45359237),
    ("pon", 1, 0.45359237),
    ("oz", 1, 0.028349523125),
    ("b", 2, 1.0),
    ("byte", 2, 1.0),
    ("kb", 2, 1e3),
    ("mb", 2, 1e6),
    ("gb", 2, 1e9),
    ("tb", 2, 1e12),
    ("kib", 2, 1024.0),
    ("mib", 2, 1048576.0),
    ("gib", 2, 1073741824.0),
    ("tib", 2, 1099511627776.0),
    ("detik", 3, 1.0),
    ("menit", 3, 60.0),
    ("jam", 3, 3600.0),
    ("hari", 3, 86400.0),
    ("minggu", 3, 604800.0),
    ("ml", 4, 0.001),
    ("l", 4, 1.0),
    ("liter", 4, 1.0),
    ("galon", 4, 3.785411784),
    ("gallon", 4, 3.785411784),
    ("m2", 5, 1.0),
    ("are", 5, 100.0),
    ("ha", 5, 10000.0),
    ("hektar", 5, 10000.0),
    ("km2", 5, 1e6),
    ("acre", 5, 4046.8564224),
    ("kmh", 6, 1.0 / 3.6),
    ("km/jam", 6, 1.0 / 3.6),
    ("km/h", 6, 1.0 / 3.6),
    ("mph", 6, 0.44704),
    ("m/s", 6, 1.0),
    ("knot", 6, 0.514444444),
    ("c", 7, 0.0),
    ("°c", 7, 0.0),
    ("celcius", 7, 0.0),
    ("celsius", 7, 0.0),
    ("f", 7, 1.0),
    ("°f", 7, 1.0),
    ("fahrenheit", 7, 1.0),
    ("k", 7, 2.0),
    ("kelvin", 7, 2.0),
];

fn convert(q: &str) -> Option<Answer> {
    let l = q.to_lowercase();
    let split = l.char_indices().find(|(_, c)| !(c.is_ascii_digit() || matches!(c, '.' | ',' | '-' | ' ')))?.0;
    let n = number(l[..split].trim().trim_start_matches('-').trim())?;
    let n = if l.starts_with('-') { -n } else { n };
    let mut words: Vec<&str> = l[split..].split_whitespace().collect();
    if words.len() == 3 && ["ke", "to", "in", "=", "jadi", "dalam"].contains(&words[1]) {
        words.remove(1);
    }
    let [a, b] = words[..] else { return None };
    let find = |w: &str| UNITS.iter().find(|u| u.0 == w);
    let (ua, ub) = (find(a)?, find(b)?);
    if ua.1 != ub.1 {
        return None;
    }
    let v = if ua.1 == 7 {
        let c = match ua.2 as u8 {
            0 => n,
            1 => (n - 32.0) / 1.8,
            _ => n - 273.15,
        };
        match ub.2 as u8 {
            0 => c,
            1 => c * 1.8 + 32.0,
            _ => c + 273.15,
        }
    } else {
        n * ua.2 / ub.2
    };
    // Empat angka di belakang koma cukup untuk dibaca; yang disalin tetap lengkap.
    let nice = if v.abs() >= 1.0 { (v * 1e4).round() / 1e4 } else { v };
    let unit = |u: &str| match u {
        "c" | "°c" | "celcius" | "celsius" => "°C".to_string(),
        "f" | "°f" | "fahrenheit" => "°F".to_string(),
        "k" | "kelvin" => "K".to_string(),
        "kb" | "mb" | "gb" | "tb" | "b" => u.to_uppercase(),
        "l" => "L".to_string(),
        "m2" => "m²".to_string(),
        "km2" => "km²".to_string(),
        "kmh" | "km/h" => "km/jam".to_string(),
        _ => u.to_string(),
    };
    Some(Answer { shown: format!("{} {}", fmt_id(nice), unit(ub.0)), raw: fmt_raw(v), input: format!("{} {}", fmt_id(n), unit(ua.0)) })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn e(q: &str) -> String {
        eval(q).map_or("-".into(), |a| a.shown)
    }
    #[test]
    fn hitung() {
        for (q, a) in [
            ("2+2*3", "8"),
            ("(2+2)*3", "12"),
            ("2^3^2", "512"),
            ("-3^2", "−9"),
            ("0.1+0.2", "0,3"),
            ("1.500.000 * 11%", "165.000"),
            ("200 + 10%", "220"),
            ("200-25%", "150"),
            ("15% dari 200", "30"),
            ("sqrt(16)+1", "5"),
            ("akar 144", "12"),
            ("10/4", "2,5"),
            ("1,5*2", "3"),
            ("1.250,5 + 1", "1.251,5"),
            ("10 mod 3", "1"),
            ("3 x 4", "12"),
            ("1/0", "-"),
            ("2024", "-"),
            ("halo", "-"),
            ("2+", "-"),
            ("(2+3", "-"),
            ("2*-3", "−6"),
            ("sin 30", "0,5"),
            ("2 * pi", "6,28318530718"),
            ("1,500.25*2", "3.000,5"),
        ] {
            assert_eq!(e(q), a, "{q}");
        }
    }
    #[test]
    fn satuan() {
        for (q, a) in [
            ("10 km ke mil", "6,2137 mil"),
            ("100 c to f", "212 °F"),
            ("32f c", "0 °C"),
            ("5 kg lb", "11,0231 lb"),
            ("1 gb ke mb", "1.000 MB"),
            ("2,5 jam menit", "150 menit"),
            ("-40 c f", "−40 °F"),
            ("5 kg km", "-"),
        ] {
            assert_eq!(e(q), a, "{q}");
        }
    }
    #[test]
    fn tidak_meledak() {
        for q in ["(".repeat(200), "-".repeat(200), "sqrt ".repeat(39) + "4", "2^".repeat(90) + "2", "9^9^9".into(), "1é2".into(), "5 °".into()] {
            let _ = eval(&q);
        }
    }
}
