//! Extra helpers: file info (size, dates, photo date, resolution, duration), dates,
//! case, symbols, brackets, video noise list, digit conversion, broken Arabic repair.
use regex::Regex;
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Debug, Default)]
pub struct Info {
    pub size: u64,
    pub modified: Option<i64>,
    pub created: Option<i64>,
    pub photo: Option<i64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub dur: Option<f64>,
}

fn cache() -> &'static Mutex<HashMap<PathBuf, Info>> {
    static C: OnceLock<Mutex<HashMap<PathBuf, Info>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn clear_cache() {
    if let Ok(mut c) = cache().lock() {
        c.clear();
    }
}

#[cfg(windows)]
pub fn local_offset_secs() -> i64 {
    use windows_sys::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
    unsafe {
        let mut tz: TIME_ZONE_INFORMATION = std::mem::zeroed();
        let r = GetTimeZoneInformation(&mut tz);
        let mut bias = tz.Bias as i64;
        if r == 2 {
            bias += tz.DaylightBias as i64;
        }
        -bias * 60
    }
}

#[cfg(not(windows))]
pub fn local_offset_secs() -> i64 {
    0
}

fn systime_secs(t: std::time::SystemTime) -> Option<i64> {
    let s = match t.duration_since(std::time::UNIX_EPOCH) {
        Ok(d) => d.as_secs() as i64,
        Err(e) => -(e.duration().as_secs() as i64),
    };
    Some(s + local_offset_secs())
}

/// days since 1970-01-01 -> (y, m, d)
pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as i64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as i64;
    let mp = if m > 2 { m - 3 } else { m + 9 } as i64;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// Format seconds (already in the wanted wall clock) with %Y %m %d %H %M %S.
pub fn format_date(secs: i64, fmt: &str) -> String {
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let (y, m, d) = civil_from_days(days);
    let (hh, mm, ss) = (rem / 3600, rem % 3600 / 60, rem % 60);
    fmt.replace("%Y", &format!("{:04}", y))
        .replace("%m", &format!("{:02}", m))
        .replace("%d", &format!("{:02}", d))
        .replace("%H", &format!("{:02}", hh))
        .replace("%M", &format!("{:02}", mm))
        .replace("%S", &format!("{:02}", ss))
}

fn rd(f: &mut fs::File, off: u64, n: usize) -> Vec<u8> {
    let mut v = vec![0u8; n];
    if f.seek(SeekFrom::Start(off)).is_err() {
        return vec![];
    }
    let mut got = 0;
    while got < n {
        match f.read(&mut v[got..]) {
            Ok(0) | Err(_) => break,
            Ok(k) => got += k,
        }
    }
    v.truncate(got);
    v
}

fn be16(b: &[u8], o: usize) -> Option<u32> {
    Some(u16::from_be_bytes([*b.get(o)?, *b.get(o + 1)?]) as u32)
}
fn be32(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_be_bytes([*b.get(o)?, *b.get(o + 1)?, *b.get(o + 2)?, *b.get(o + 3)?]))
}
fn be64(b: &[u8], o: usize) -> Option<u64> {
    let mut a = [0u8; 8];
    a.copy_from_slice(b.get(o..o + 8)?);
    Some(u64::from_be_bytes(a))
}

fn find(h: &[u8], n: &[u8], from: usize) -> Option<usize> {
    if h.len() < n.len() || from > h.len() - n.len() {
        return None;
    }
    (from..=h.len() - n.len()).find(|&i| &h[i..i + n.len()] == n)
}

fn parse_exif_date(b: &[u8]) -> Option<i64> {
    // JPEG APP1 Exif
    if b.len() < 12 || b[0] != 0xFF || b[1] != 0xD8 {
        return None;
    }
    let mut p = 2usize;
    while p + 4 < b.len() {
        if b[p] != 0xFF {
            return None;
        }
        let marker = b[p + 1];
        let len = be16(b, p + 2)? as usize;
        if marker == 0xE1 && b.get(p + 4..p + 10) == Some(b"Exif\0\0") {
            let t = &b[p + 10..(p + 2 + len).min(b.len())];
            return tiff_date(t);
        }
        if marker == 0xDA {
            return None;
        }
        p += 2 + len;
    }
    None
}

fn tiff_date(t: &[u8]) -> Option<i64> {
    let le = match t.get(0..2)? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let u16f = |o: usize| -> Option<u32> {
        let x = [*t.get(o)?, *t.get(o + 1)?];
        Some(if le { u16::from_le_bytes(x) } else { u16::from_be_bytes(x) } as u32)
    };
    let u32f = |o: usize| -> Option<u32> {
        let x = [*t.get(o)?, *t.get(o + 1)?, *t.get(o + 2)?, *t.get(o + 3)?];
        Some(if le { u32::from_le_bytes(x) } else { u32::from_be_bytes(x) })
    };
    let ifd0 = u32f(4)? as usize;
    let entries = |ifd: usize| -> Vec<(u32, u32, u32)> {
        let n = u16f(ifd).unwrap_or(0) as usize;
        (0..n.min(200))
            .filter_map(|i| {
                let e = ifd + 2 + i * 12;
                Some((u16f(e)?, u32f(e + 4)?, u32f(e + 8)?))
            })
            .collect()
    };
    let mut exif_ifd = None;
    let mut dt0 = None;
    for (tag, _cnt, val) in entries(ifd0) {
        if tag == 0x8769 {
            exif_ifd = Some(val as usize);
        }
        if tag == 0x0132 {
            dt0 = Some(val as usize);
        }
    }
    let read = |off: usize| -> Option<i64> {
        let s = std::str::from_utf8(t.get(off..off + 19)?).ok()?;
        parse_colon_date(s)
    };
    if let Some(e) = exif_ifd {
        for want in [0x9003u32, 0x9004] {
            for (tag, _c, val) in entries(e) {
                if tag == want {
                    if let Some(v) = read(val as usize) {
                        return Some(v);
                    }
                }
            }
        }
    }
    dt0.and_then(read)
}

fn parse_colon_date(s: &str) -> Option<i64> {
    let re = Regex::new(r"^(\d{4}):(\d{2}):(\d{2}) (\d{2}):(\d{2}):(\d{2})").ok()?;
    let c = re.captures(s)?;
    let g = |i: usize| c[i].parse::<i64>().ok();
    let (y, mo, d, h, mi, se) = (g(1)?, g(2)?, g(3)?, g(4)?, g(5)?, g(6)?);
    if y < 1970 || !(1..=12).contains(&mo) || !(1..=31).contains(&d) {
        return None;
    }
    Some(days_from_civil(y, mo as u32, d as u32) * 86400 + h * 3600 + mi * 60 + se)
}

fn image_dims(b: &[u8]) -> Option<(u32, u32)> {
    if b.starts_with(b"\x89PNG") {
        return Some((be32(b, 16)?, be32(b, 20)?));
    }
    if b.starts_with(b"GIF8") {
        let w = u16::from_le_bytes([*b.get(6)?, *b.get(7)?]) as u32;
        let h = u16::from_le_bytes([*b.get(8)?, *b.get(9)?]) as u32;
        return Some((w, h));
    }
    if b.starts_with(b"BM") {
        let w = i32::from_le_bytes([*b.get(18)?, *b.get(19)?, *b.get(20)?, *b.get(21)?]);
        let h = i32::from_le_bytes([*b.get(22)?, *b.get(23)?, *b.get(24)?, *b.get(25)?]);
        return Some((w.unsigned_abs(), h.unsigned_abs()));
    }
    if b.len() > 4 && b[0] == 0xFF && b[1] == 0xD8 {
        let mut p = 2usize;
        while p + 9 < b.len() {
            if b[p] != 0xFF {
                p += 1;
                continue;
            }
            let m = b[p + 1];
            if m == 0xFF {
                p += 1;
                continue;
            }
            if (0xC0..=0xCF).contains(&m) && !matches!(m, 0xC4 | 0xC8 | 0xCC) {
                return Some((be16(b, p + 7)?, be16(b, p + 5)?));
            }
            if m == 0xD8 || m == 0x01 || (0xD0..=0xD7).contains(&m) {
                p += 2;
                continue;
            }
            p += 2 + be16(b, p + 2)? as usize;
        }
    }
    None
}

fn mp4_info(b: &[u8], info: &mut Info) {
    if info.dur.is_none() {
        if let Some(i) = find(b, b"mvhd", 0) {
            let v = b.get(i + 4).copied().unwrap_or(0);
            let (ts, du) = if v == 1 {
                (be32(b, i + 4 + 4 + 16), be64(b, i + 4 + 4 + 20))
            } else {
                (be32(b, i + 4 + 4 + 8), be32(b, i + 4 + 4 + 12).map(|x| x as u64))
            };
            if let (Some(ts), Some(du)) = (ts, du) {
                if ts > 0 && du != u64::MAX && du != 0xFFFF_FFFF {
                    info.dur = Some(du as f64 / ts as f64);
                }
            }
        }
    }
    if info.width.is_none() {
        for t in [&b"avc1"[..], b"hvc1", b"hev1", b"av01", b"vp09", b"mp4v"] {
            let mut from = 0;
            while let Some(i) = find(b, t, from) {
                if let (Some(w), Some(h)) = (be16(b, i + 4 + 24), be16(b, i + 4 + 26)) {
                    if (64..=8192).contains(&w) && (64..=8192).contains(&h) {
                        info.width = Some(w);
                        info.height = Some(h);
                        return;
                    }
                }
                from = i + 4;
            }
        }
    }
}

fn mkv_info(b: &[u8], info: &mut Info) {
    // TimecodeScale 2A D7 B1 (size 1..4), Duration 44 89 (float)
    let mut scale = 1_000_000f64;
    if let Some(i) = find(b, &[0x2A, 0xD7, 0xB1], 0) {
        if let Some(&sz) = b.get(i + 3) {
            let n = (sz & 0x7F) as usize;
            if sz & 0x80 != 0 && (1..=8).contains(&n) {
                if let Some(v) = b.get(i + 4..i + 4 + n) {
                    scale = v.iter().fold(0u64, |a, &x| (a << 8) | x as u64) as f64;
                }
            }
        }
    }
    if let Some(i) = find(b, &[0x44, 0x89], 0) {
        match b.get(i + 2) {
            Some(0x84) => {
                if let Some(v) = be32(b, i + 3) {
                    info.dur = Some(f32::from_bits(v) as f64 * scale / 1e9);
                }
            }
            Some(0x88) => {
                if let Some(v) = be64(b, i + 3) {
                    info.dur = Some(f64::from_bits(v) * scale / 1e9);
                }
            }
            _ => {}
        }
    }
    // PixelWidth B0 (2 bytes) then PixelHeight BA
    let mut from = 0;
    while let Some(i) = find(b, &[0xB0, 0x82], from) {
        if b.get(i + 4..i + 6) == Some(&[0xBA, 0x82]) {
            if let (Some(w), Some(h)) = (be16(b, i + 2), be16(b, i + 6)) {
                if (64..=8192).contains(&w) && (64..=8192).contains(&h) {
                    info.width = Some(w);
                    info.height = Some(h);
                    return;
                }
            }
        }
        from = i + 1;
    }
}

pub fn info_of(path: &Path) -> Info {
    if let Ok(c) = cache().lock() {
        if let Some(i) = c.get(path) {
            return i.clone();
        }
    }
    let mut info = Info::default();
    if let Ok(md) = fs::metadata(path) {
        info.size = md.len();
        info.modified = md.modified().ok().and_then(systime_secs);
        info.created = md.created().ok().and_then(systime_secs).or(info.modified);
    }
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let is_img = matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "gif" | "bmp" | "tif" | "tiff" | "heic" | "webp");
    let is_mp4 = matches!(ext.as_str(), "mp4" | "m4v" | "mov" | "m4a" | "3gp");
    let is_mkv = matches!(ext.as_str(), "mkv" | "webm");
    if is_img || is_mp4 || is_mkv {
        if let Ok(mut f) = fs::File::open(path) {
            let head = rd(&mut f, 0, if is_img { 262_144 } else { 2_097_152 });
            if is_img {
                info.photo = parse_exif_date(&head);
                if let Some((w, h)) = image_dims(&head) {
                    info.width = Some(w);
                    info.height = Some(h);
                }
            } else if is_mp4 {
                mp4_info(&head, &mut info);
                if info.dur.is_none() || info.width.is_none() {
                    let len = info.size;
                    if len > 2_097_152 {
                        let tail = rd(&mut f, len - 2_097_152.min(len), 2_097_152);
                        mp4_info(&tail, &mut info);
                    }
                }
            } else {
                mkv_info(&head, &mut info);
            }
        }
    }
    if let Ok(mut c) = cache().lock() {
        c.insert(path.to_path_buf(), info.clone());
    }
    info
}

pub fn human_size(n: u64) -> String {
    let f = n as f64;
    if f >= 1073741824.0 {
        format!("{:.2}GB", f / 1073741824.0)
    } else if f >= 1048576.0 {
        format!("{:.1}MB", f / 1048576.0)
    } else if f >= 1024.0 {
        format!("{:.0}KB", f / 1024.0)
    } else {
        format!("{}B", n)
    }
}

pub fn human_dur(s: f64) -> String {
    let t = s.round() as u64;
    let (h, m, sec) = (t / 3600, t % 3600 / 60, t % 60);
    if h > 0 {
        format!("{}h{:02}m", h, m)
    } else if m > 0 {
        format!("{}m{:02}s", m, sec)
    } else {
        format!("{}s", sec)
    }
}

pub fn res_label(info: &Info, stem: &str) -> String {
    if let (Some(w), Some(h)) = (info.width, info.height) {
        let ext_img = info.dur.is_none() && info.photo.is_some() || info.dur.is_none() && w < 2000 && h < 2000 && false;
        let _ = ext_img;
        if info.dur.is_some() {
            return if w >= 3600 || h >= 2000 {
                "2160p".into()
            } else if w >= 2400 || h >= 1400 {
                "1440p".into()
            } else if w >= 1800 || h >= 1000 {
                "1080p".into()
            } else if w >= 1200 || h >= 700 {
                "720p".into()
            } else if w >= 800 || h >= 460 {
                "480p".into()
            } else {
                format!("{}p", h)
            };
        }
        return format!("{}x{}", w, h);
    }
    if let Some(c) = Regex::new(r"(?i)(?:^|[^0-9])(2160|1440|1080|720|576|480|360)p").unwrap().captures(stem) {
        return format!("{}p", &c[1]);
    }
    if Regex::new(r"(?i)(^|[^a-z0-9])4k($|[^a-z0-9])").unwrap().is_match(stem) {
        return "2160p".into();
    }
    String::new()
}

// ---------- text helpers ----------

pub fn convert_case(s: &str, mode: u8) -> String {
    match mode {
        1 => s.to_lowercase(),
        2 => s.to_uppercase(),
        3 => {
            let mut out = String::new();
            let mut start = true;
            for c in s.chars() {
                if c.is_alphanumeric() {
                    if start {
                        out.extend(c.to_uppercase());
                    } else {
                        out.extend(c.to_lowercase());
                    }
                    start = false;
                } else {
                    start = !(c == '\'' || c == '\u{2019}');
                    out.push(c);
                }
            }
            out
        }
        4 => {
            let lower = s.to_lowercase();
            let mut out = String::new();
            let mut done = false;
            for c in lower.chars() {
                if !done && c.is_alphabetic() {
                    out.extend(c.to_uppercase());
                    done = true;
                } else {
                    out.push(c);
                }
            }
            out
        }
        _ => s.to_string(),
    }
}

pub fn remove_symbols(s: &str) -> String {
    const SYM: &str = "!@#$%^&*+=~`'\"\u{201c}\u{201d}\u{2018}\u{2019};:,\u{60c}\u{61b}\u{61f}?|\\/<>\u{ab}\u{bb}\u{a1}\u{bf}";
    s.chars().filter(|c| !SYM.contains(*c)).collect()
}

pub fn remove_brackets(s: &str) -> String {
    let re = Regex::new(r"\[[^\]]*\]|\([^)]*\)|\{[^}]*\}").unwrap();
    let mut cur = s.to_string();
    for _ in 0..5 {
        let n = re.replace_all(&cur, " ").to_string();
        if n == cur {
            break;
        }
        cur = n;
    }
    cur
}

pub const VIDEO_NOISE: &[&str] = &[
    "2160p", "1440p", "1080p", "1080i", "720p", "576p", "480p", "360p", "4K", "UHD", "FHD", "WEB-DL", "WEBDL", "WEBRip", "WEB", "BluRay", "Blu-Ray", "BRRip", "BDRip",
    "DVDRip", "DVDScr", "HDTV", "HDRip", "HDCAM", "CAM", "x264", "x265", "H264", "H.264", "H265", "H.265", "HEVC", "AVC", "XviD", "10bit", "8bit", "AAC", "AAC5.1", "AAC2.0",
    "AC3", "EAC3", "DTS", "DD5.1", "DD2.0", "DDP5.1", "DDP2.0", "HDR", "HDR10", "SDR", "REMUX", "PROPER", "REPACK", "EXTENDED", "UNRATED", "NF", "AMZN", "DSNP", "HMAX", "YIFY",
    "YTS", "RARBG", "ETRG", "PSA", "MeGusta", "NTb", "FGT",
];

pub fn convert_digits(s: &str, mode: u8) -> String {
    match mode {
        1 => crate::core::to_arabic_digits(s),
        2 => s
            .chars()
            .map(|c| match c {
                '\u{660}'..='\u{669}' => char::from_u32('0' as u32 + (c as u32 - 0x660)).unwrap(),
                '\u{6F0}'..='\u{6F9}' => char::from_u32('0' as u32 + (c as u32 - 0x6F0)).unwrap(),
                _ => c,
            })
            .collect(),
        _ => s.to_string(),
    }
}

fn has_arabic(s: &str) -> bool {
    s.chars().any(|c| ('\u{600}'..='\u{6FF}').contains(&c))
}

fn arabic_score(s: &str) -> usize {
    s.chars().filter(|c| ('\u{621}'..='\u{64A}').contains(c)).count()
}

/// Repair names that were decoded with the wrong code page. Returns None when the
/// name looks fine or no safe repair exists.
pub fn fix_mojibake(s: &str) -> Option<String> {
    if has_arabic(s) || s.is_ascii() {
        return None;
    }
    let to_bytes = |table: &[char; 256]| -> Option<Vec<u8>> {
        s.chars()
            .map(|c| {
                if (c as u32) < 128 {
                    Some(c as u8)
                } else {
                    table.iter().position(|&x| x == c).map(|p| p as u8)
                }
            })
            .collect()
    };
    // UTF-8 bytes shown as Windows-1252 (Ø§Ù„...)
    if let Some(b) = to_bytes(&crate::cp::CP1252) {
        if let Ok(t) = String::from_utf8(b.clone()) {
            if t != s && (arabic_score(&t) > 0 || t.chars().any(|c| c as u32 > 0x2FF)) {
                return Some(t);
            }
        }
        // Windows-1256 bytes shown as Windows-1252 (ÇáÓáÇã)
        let t: String = b.iter().map(|&x| if x < 128 { x as char } else { crate::cp::CP1256[x as usize] }).collect();
        if arabic_score(&t) >= 2 && arabic_score(&t) * 2 >= s.chars().filter(|c| !c.is_ascii()).count() {
            return Some(t);
        }
    }
    None
}

/// Remove empty brackets left after cleaning.
pub fn drop_empty_brackets(s: &str) -> String {
    let re = Regex::new(r"\(\s*\)|\[\s*\]|\{\s*\}").unwrap();
    re.replace_all(s, "").to_string()
}

pub fn kind_folder(ext: &str) -> &'static str {
    match ext.trim_start_matches('.').to_lowercase().as_str() {
        "mkv" | "mp4" | "avi" | "mov" | "wmv" | "flv" | "webm" | "m4v" | "ts" | "mpg" | "mpeg" | "3gp" => "فيديو",
        "srt" | "ass" | "ssa" | "sub" | "vtt" | "idx" | "sup" => "ترجمة",
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" | "heic" | "tif" | "tiff" | "svg" => "صور",
        "mp3" | "wav" | "flac" | "aac" | "m4a" | "ogg" | "wma" | "opus" => "صوت",
        "pdf" | "doc" | "docx" | "txt" | "xls" | "xlsx" | "ppt" | "pptx" | "odt" | "csv" | "rtf" => "مستندات",
        "zip" | "rar" | "7z" | "tar" | "gz" => "أرشيف",
        _ => "أخرى",
    }
}

/// Char level diff. Returns (changed mask over `old`, changed mask over `new`).
/// Arabic words that changed at all are marked whole, so letter joining stays intact.
pub fn diff_masks(old: &str, new: &str) -> (Vec<bool>, Vec<bool>) {
    let a: Vec<char> = old.chars().collect();
    let b: Vec<char> = new.chars().collect();
    let (n, m) = (a.len(), b.len());
    if n * m > 250_000 {
        return (vec![true; n], vec![true; m]);
    }
    let mut dp = vec![0u16; (n + 1) * (m + 1)];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i * (m + 1) + j] = if a[i] == b[j] {
                dp[(i + 1) * (m + 1) + j + 1] + 1
            } else {
                dp[(i + 1) * (m + 1) + j].max(dp[i * (m + 1) + j + 1])
            };
        }
    }
    let (mut ma, mut mb) = (vec![true; n], vec![true; m]);
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if a[i] == b[j] {
            ma[i] = false;
            mb[j] = false;
            i += 1;
            j += 1;
        } else if dp[(i + 1) * (m + 1) + j] >= dp[i * (m + 1) + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    widen_arabic(&a, &mut ma);
    widen_arabic(&b, &mut mb);
    (ma, mb)
}

fn widen_arabic(s: &[char], mask: &mut [bool]) {
    let word = |c: char| c.is_alphanumeric();
    let mut i = 0;
    while i < s.len() {
        if !word(s[i]) {
            i += 1;
            continue;
        }
        let st = i;
        while i < s.len() && word(s[i]) {
            i += 1;
        }
        let ar = s[st..i].iter().any(|c| ('\u{600}'..='\u{6FF}').contains(c));
        if ar && mask[st..i].iter().any(|&x| x) {
            for k in st..i {
                mask[k] = true;
            }
        }
    }
}
