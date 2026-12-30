//! Pencocokan teks: potongan kata, singkatan ("lapkeu" → Laporan Keuangan,
//! "vsc" → Visual Studio Code), dan toleransi satu salah ketik.

use memchr::memmem;

/// Huruf kecil tanpa mengubah posisi byte, supaya hasil cocok bisa langsung
/// dipakai untuk menyorot teks aslinya.
pub fn lower_same_len(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_ascii() {
            out.push(c.to_ascii_lowercase());
        } else {
            let mut l = c.to_lowercase();
            match (l.next(), l.next()) {
                (Some(x), None) if x.len_utf8() == c.len_utf8() => out.push(x),
                _ => out.push(c),
            }
        }
    }
    out
}

/// Sidik huruf 64-bit. Nama yang tidak punya semua huruf dari kueri bisa
/// dilewati tanpa membaca teksnya.
pub fn mask(low: &str) -> u64 {
    low.bytes().fold(0, |m, b| {
        m | 1u64
            << match b {
                b'a'..=b'z' => b - b'a',
                b'0'..=b'9' => 26 + (b - b'0'),
                b' ' | b'-' | b'_' | b'.' => 36,
                128.. => 38 + (b % 24),
                _ => 37,
            }
    })
}

fn is_boundary(orig: &[u8], i: usize) -> bool {
    if i == 0 {
        return true;
    }
    let (p, c) = (orig[i - 1], orig[i]);
    if c & 0xC0 == 0x80 {
        return false;
    }
    (p < 0x80 && !p.is_ascii_alphanumeric())
        || (c.is_ascii_uppercase() && p.is_ascii_lowercase())
        || (c.is_ascii_digit() != p.is_ascii_digit() && p.is_ascii_alphanumeric() && c.is_ascii_alphanumeric())
}

/// Rentang byte yang cocok, untuk disorot di tampilan.
pub type Spans = Vec<(u32, u32)>;

/// Nilai 0..1 untuk satu kata kueri terhadap satu nama.
pub fn score_token(orig: &str, low: &str, tok: &str, fuzzy: bool, mut spans: Option<&mut Spans>) -> f32 {
    let (o, l, t) = (orig.as_bytes(), low.as_bytes(), tok.as_bytes());
    if t.is_empty() || l.is_empty() {
        return 0.0;
    }
    let coverage = 0.08 * (t.len() as f32 / l.len() as f32).min(1.0);
    let mut best = (0.0f32, 0usize);
    for p in memmem::find_iter(l, t) {
        let s = if p == 0 {
            let stem = low.rfind('.').filter(|&d| d > 0).unwrap_or(low.len());
            if t.len() == l.len() || t.len() == stem { 1.0 } else { 0.90 }
        } else if is_boundary(o, p) {
            0.82
        } else {
            0.55
        };
        if s > best.0 {
            best = (s, p);
        }
        if s >= 0.82 {
            break;
        }
    }
    if best.0 > 0.0 {
        if let Some(sp) = spans.as_deref_mut() {
            sp.push((best.1 as u32, (best.1 + t.len()) as u32));
        }
        return best.0 + coverage;
    }
    if t.len() >= 2 {
        let mut pos = [0u32; 32];
        if t.len() <= 32 && l.len() <= 256 {
            for start in 0..l.len() {
                if l[start] == t[0] && is_boundary(o, start) {
                    pos[0] = start as u32;
                    let mut budget = 400u32;
                    if jump(o, l, t, 1, start, &mut pos, &mut budget) {
                        if let Some(sp) = spans.as_deref_mut() {
                            for &p in &pos[..t.len()] {
                                match sp.last_mut() {
                                    Some(x) if x.1 == p => x.1 += 1,
                                    _ => sp.push((p, p + 1)),
                                }
                            }
                        }
                        return if start == 0 { 0.72 } else { 0.60 } + coverage;
                    }
                }
            }
        }
    }
    if fuzzy && tok.chars().count() >= 4 {
        let t: Vec<char> = tok.chars().collect();
        for (i, _) in low.char_indices().filter(|&(i, _)| is_boundary(o, i)) {
            let w: Vec<char> = low[i..].chars().take_while(|c| c.is_alphanumeric()).collect();
            if near_prefix(&w, &t) {
                return 0.50 + coverage;
            }
        }
    }
    0.0
}

/// Tiap huruf berikutnya harus menyambung, atau melompat ke awal kata lain.
fn jump(o: &[u8], l: &[u8], t: &[u8], i: usize, prev: usize, pos: &mut [u32; 32], budget: &mut u32) -> bool {
    if i == t.len() {
        return true;
    }
    if *budget == 0 {
        return false;
    }
    *budget -= 1;
    if l.get(prev + 1) == Some(&t[i]) {
        pos[i] = prev as u32 + 1;
        if jump(o, l, t, i + 1, prev + 1, pos, budget) {
            return true;
        }
    }
    if t[i] & 0xC0 == 0x80 {
        return false;
    }
    for p in prev + 2..l.len() {
        if l[p] == t[i] && is_boundary(o, p) {
            pos[i] = p as u32;
            if jump(o, l, t, i + 1, p, pos, budget) {
                return true;
            }
        }
    }
    false
}

/// Apakah `t` berjarak satu suntingan (sisip, hapus, ganti, tukar) dari awalan `w`?
fn near_prefix(w: &[char], t: &[char]) -> bool {
    if w.len() + 1 < t.len() {
        return false;
    }
    let Some(d) = (0..t.len()).find(|&i| w.get(i) != Some(&t[i])) else { return true };
    // Huruf pertama harus benar, supaya hasilnya tidak ngawur.
    if d == 0 {
        return false;
    }
    let rest = |a: usize, b: usize| t.len() - b <= w.len().saturating_sub(a) && t[b..] == w[a..a + t.len() - b];
    (d < w.len() && rest(d + 1, d + 1))
        || rest(d, d + 1)
        || (d < w.len() && rest(d + 1, d))
        || (d + 1 < t.len() && d + 1 < w.len() && w[d] == t[d + 1] && w[d + 1] == t[d] && rest(d + 2, d + 2))
}

/// Semua kata harus cocok; nilainya rata-rata.
pub fn score_all(orig: &str, low: &str, toks: &[String], fuzzy: bool) -> f32 {
    let mut sum = 0.0;
    for t in toks {
        let s = score_token(orig, low, t, fuzzy, None);
        if s == 0.0 {
            return 0.0;
        }
        sum += s;
    }
    sum / toks.len().max(1) as f32
}

pub fn highlight(orig: &str, toks: &[String]) -> Spans {
    let low = lower_same_len(orig);
    let mut sp = Spans::new();
    for t in toks {
        score_token(orig, &low, t, false, Some(&mut sp));
    }
    sp.sort_unstable();
    let mut out: Spans = Vec::with_capacity(sp.len());
    for s in sp {
        match out.last_mut() {
            Some(l) if s.0 <= l.1 => l.1 = l.1.max(s.1),
            _ => out.push(s),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn s(name: &str, q: &str) -> f32 {
        let toks: Vec<String> = q.split_whitespace().map(|x| x.to_lowercase()).collect();
        score_all(name, &lower_same_len(name), &toks, true)
    }

    #[test]
    fn urutan_masuk_akal() {
        assert!(s("Firefox", "firefox") > s("Firefox Developer", "firefox"));
        assert!(s("Firefox Developer", "fire") > s("Campfire", "fire"));
        assert!(s("laporan-pajak.pdf", "pajak") > s("perpajakan.pdf", "pajak"));
    }

    #[test]
    fn singkatan() {
        assert!(s("Visual Studio Code", "vsc") > 0.5);
        assert!(s("Laporan Keuangan 2026.xlsx", "lapkeu") > 0.5);
        assert!(s("LibreOffice Writer", "low") > 0.5);
        assert_eq!(s("Kalkulator", "ktr"), 0.0);
    }

    #[test]
    fn salah_ketik() {
        for q in ["firfox", "fierfox", "firefix", "firrefox"] {
            assert!(s("Firefox", q) > 0.0, "{q}");
        }
        assert_eq!(s("Firefox", "chrome"), 0.0);
        assert_eq!(s("Fir", "firxyz"), 0.0);
    }

    #[test]
    fn banyak_kata_dan_unicode() {
        assert!(s("Surat Lamaran Kerja.docx", "kerja surat") > 0.0);
        assert_eq!(s("Surat Lamaran.docx", "surat pajak"), 0.0);
        assert!(s("Résumé Ünal.pdf", "résumé") > 0.0);
        assert!(s("履歴書 2026.pdf", "履歴") > 0.0);
        assert_eq!(highlight("Laporan Keuangan", &["lapkeu".into()]), vec![(0, 3), (8, 11)]);
        for (a, b) in highlight("École Été.txt", &["été".into()]) {
            assert!("École Été.txt".get(a as usize..b as usize).is_some());
        }
    }

    #[test]
    fn sidik_tidak_membuang_yang_cocok() {
        for (n, q) in [("Résumé.pdf", "résumé"), ("a-b_c 9.tar", "9.tar"), ("履歴書", "書")] {
            let (n, q) = (lower_same_len(n), lower_same_len(q));
            assert_eq!(mask(&q) & !mask(&n), 0);
        }
    }
}
