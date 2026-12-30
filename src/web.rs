use crate::config::Config;

/// Alamat web yang diketik langsung, misalnya "tokopedia.com" atau "localhost:3000".
pub fn as_url(q: &str) -> Option<String> {
    let q = q.trim();
    if q.contains(char::is_whitespace) || q.len() < 4 {
        return None;
    }
    let l = q.to_ascii_lowercase();
    if (l.starts_with("http://") && l.len() > 7) || (l.starts_with("https://") && l.len() > 8) {
        return Some(q.into());
    }
    let host = l.split(['/', '?', '#']).next()?;
    let (host, port) = host.split_once(':').map_or((host, None), |(h, p)| (h, Some(p)));
    if port.is_some_and(|p| p.is_empty() || p.parse::<u16>().is_err()) {
        return None;
    }
    let is_ip = host.split('.').count() == 4 && host.split('.').all(|p| p.parse::<u8>().is_ok());
    if is_ip || (host == "localhost" && l.len() > host.len()) {
        return Some(format!("http://{q}"));
    }
    let labels: Vec<&str> = host.split('.').collect();
    let tld = labels.last()?;
    let ok = labels.len() >= 2
        && labels.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_alphanumeric() || c == '-') && !p.starts_with('-'))
        && (TLDS.contains(tld) || (host.starts_with("www.") && labels.len() >= 3));
    ok.then(|| format!("https://{q}"))
}

/// Daftar pendek, supaya "laporan.pdf" atau "main.rs" tidak dikira situs.
const TLDS: &[&str] = &[
    "com", "org", "net", "id", "io", "dev", "app", "ai", "co", "me", "edu", "gov", "info", "biz", "xyz", "site", "online", "store", "shop", "tech",
    "cloud", "blog", "tv", "gg", "us", "uk", "jp", "sg", "my", "au", "de", "fr", "nl", "in", "eu", "ca", "cn", "kr", "ru", "br", "to", "ly", "be",
    "link", "page", "news", "wiki", "live", "pro",
];

pub fn fill(tpl: &str, q: &str) -> String {
    let mut e = String::with_capacity(q.len() * 3);
    for b in q.trim().bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => e.push(b as char),
            _ => e += &format!("%{b:02X}"),
        }
    }
    if tpl.contains("{q}") { tpl.replace("{q}", &e) } else { format!("{tpl}{e}") }
}

/// "yt lofi" → (YouTube, url, "lofi")
pub fn site<'a>(c: &'a Config, q: &'a str) -> Option<(&'a str, String, &'a str)> {
    let (k, rest) = q.trim_start().split_once(' ')?;
    let rest = rest.trim();
    let (name, tpl) = c.situs.get(&k.to_lowercase())?;
    (!rest.is_empty()).then(|| (name.as_str(), fill(tpl, rest), rest))
}

pub fn host(url: &str) -> &str {
    let h = url.split_once("://").map_or(url, |x| x.1).split(['/', '?', '#']).next().unwrap_or(url);
    h.strip_prefix("www.").unwrap_or(h)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn alamat() {
        for (q, a) in [
            ("tokopedia.com", Some("https://tokopedia.com")),
            ("www.contoh.museum/a", Some("https://www.contoh.museum/a")),
            ("localhost:3000/x", Some("http://localhost:3000/x")),
            ("192.168.1.1", Some("http://192.168.1.1")),
            ("https://a.b/c d", None),
            ("laporan.pdf", None),
            ("main.rs", None),
            ("3.14", None),
            ("halo", None),
            ("a..com", None),
            ("detik.com:abc", None),
        ] {
            assert_eq!(as_url(q).as_deref(), a, "{q}");
        }
    }
    #[test]
    fn isi_pola() {
        assert_eq!(fill("https://x/?q={q}&z=1", "kopi & susu é"), "https://x/?q=kopi%20%26%20susu%20%C3%A9&z=1");
        let c: Config = toml::from_str(&crate::config::default_toml()).unwrap();
        assert_eq!(site(&c, "yt lofi hip hop").unwrap().2, "lofi hip hop");
        assert!(site(&c, "yt ").is_none());
        assert_eq!(host("https://www.detik.com/a?b"), "detik.com");
    }
}
