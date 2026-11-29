//! Pure renaming logic: tokens, suggestions, rules, template, plan, apply, undo.
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Rule {
    pub find: String,
    pub replace: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub removals: Vec<String>,
    pub rules: Vec<Rule>,
    pub template: String,
    pub clean_separators: bool,
    pub regex_mode: bool,
    pub arabic_digits: bool,
    pub num_words: bool,
    pub ext_filter: String,
    pub recursive: bool,
    pub pair_subs: bool,
    pub prefix: String,
    pub suffix: String,
    pub case_mode: u8,
    pub strip_symbols: bool,
    pub strip_brackets: bool,
    pub clean_video: bool,
    pub digits_conv: u8,
    pub fix_encoding: bool,
    pub num_start: i64,
    pub num_step: i64,
    pub sort: u8,
    pub change_ext: String,
    pub auto_number: bool,
    pub protect_hidden: bool,
    pub move_mode: u8,
    pub shorten_long: bool,
    pub date_fmt: String,
    #[serde(skip)]
    pub excluded: HashSet<PathBuf>,
    #[serde(skip)]
    pub overrides: HashMap<PathBuf, String>,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            removals: vec![],
            rules: vec![],
            template: "{name}".into(),
            clean_separators: true,
            regex_mode: false,
            arabic_digits: false,
            num_words: false,
            ext_filter: String::new(),
            recursive: false,
            pair_subs: true,
            prefix: String::new(),
            suffix: String::new(),
            case_mode: 0,
            strip_symbols: false,
            strip_brackets: false,
            clean_video: false,
            digits_conv: 0,
            fix_encoding: false,
            num_start: 1,
            num_step: 1,
            sort: 0,
            change_ext: String::new(),
            auto_number: true,
            protect_hidden: true,
            move_mode: 0,
            shorten_long: false,
            date_fmt: "%Y-%m-%d".into(),
            excluded: HashSet::new(),
            overrides: HashMap::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct FileItem {
    pub path: PathBuf,
    pub stem: String,
    pub ext: String, // with leading dot or empty
}

impl FileItem {
    pub fn dir(&self) -> PathBuf {
        self.path.parent().map(|p| p.to_path_buf()).unwrap_or_default()
    }
}

pub const SUB_EXTS: &[&str] = &["srt", "ass", "ssa", "sub", "vtt", "idx", "sup"];

fn skip_name(name: &str) -> bool {
    name.starts_with('.') || name.eq_ignore_ascii_case("nem-undo.json")
}

/// Scan a folder (and optionally its subfolders). Hidden files and folders are skipped.
#[cfg(windows)]
fn is_hidden_sys(e: &fs::DirEntry) -> bool {
    use std::os::windows::fs::MetadataExt;
    e.metadata().map(|m| m.file_attributes() & 0x6 != 0).unwrap_or(false)
}
#[cfg(not(windows))]
fn is_hidden_sys(_e: &fs::DirEntry) -> bool {
    false
}

pub fn scan_folder(dir: &Path, recursive: bool) -> std::io::Result<Vec<FileItem>> {
    scan_folder_p(dir, recursive, true)
}

/// `protect`: skip hidden/system files and dot-files.
pub fn scan_folder_p(dir: &Path, recursive: bool, protect: bool) -> std::io::Result<Vec<FileItem>> {
    fn walk(dir: &Path, recursive: bool, protect: bool, depth: usize, v: &mut Vec<FileItem>) -> std::io::Result<()> {
        for e in fs::read_dir(dir)? {
            let e = e?;
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            if name.eq_ignore_ascii_case("nem-undo.json") || name.starts_with(".nem-") || (protect && (skip_name(&name) || is_hidden_sys(&e))) {
                continue;
            }
            let ft = e.file_type()?;
            if ft.is_dir() {
                if recursive && depth < 12 && !ft.is_symlink() {
                    let _ = walk(&p, recursive, protect, depth + 1, v);
                }
                continue;
            }
            if !ft.is_file() {
                continue;
            }
            let (stem, ext) = split_name(&name);
            v.push(FileItem { path: p, stem, ext });
        }
        Ok(())
    }
    let mut v = vec![];
    walk(dir, recursive, protect, 0, &mut v)?;
    v.sort_by(|a, b| {
        a.dir().cmp(&b.dir()).then_with(|| natural_key(&a.stem).cmp(&natural_key(&b.stem))).then_with(|| a.ext.cmp(&b.ext))
    });
    Ok(v)
}

pub fn parse_exts(s: &str) -> Vec<String> {
    s.split(|c: char| c == ',' || c == ';' || c.is_whitespace())
        .map(|x| x.trim().trim_start_matches('.').to_lowercase())
        .filter(|x| !x.is_empty())
        .collect()
}

/// Apply the extension filter. With `pair_subs`, subtitle files that sit next to an
/// included video with the same name are kept so they are renamed together.
pub fn select(all: &[FileItem], opts: &Options) -> Vec<FileItem> {
    let exts = parse_exts(&opts.ext_filter);
    if exts.is_empty() {
        return all.to_vec();
    }
    let ext_of = |i: &FileItem| i.ext.trim_start_matches('.').to_lowercase();
    let mut keys: HashSet<(PathBuf, String)> = HashSet::new();
    for i in all {
        if exts.contains(&ext_of(i)) {
            keys.insert((i.dir(), i.stem.to_lowercase()));
        }
    }
    all.iter()
        .filter(|i| {
            exts.contains(&ext_of(i))
                || (opts.pair_subs
                    && SUB_EXTS.contains(&ext_of(i).as_str())
                    && keys.contains(&(i.dir(), i.stem.to_lowercase())))
        })
        .cloned()
        .collect()
}

pub fn split_name(name: &str) -> (String, String) {
    match name.rfind('.') {
        Some(i) if i > 0 && name.len() - i <= 6 && !name[i + 1..].contains(' ') => {
            (name[..i].to_string(), name[i..].to_string())
        }
        _ => (name.to_string(), String::new()),
    }
}

/// Sort key that orders digit runs numerically (2 before 10).
pub fn natural_key(s: &str) -> Vec<(u8, String, u64)> {
    let mut out = vec![];
    let mut buf = String::new();
    let mut num = false;
    let flush = |buf: &mut String, num: bool, out: &mut Vec<(u8, String, u64)>| {
        if buf.is_empty() {
            return;
        }
        if num {
            out.push((0, String::new(), buf.parse::<u64>().unwrap_or(u64::MAX)));
        } else {
            out.push((1, buf.to_lowercase(), 0));
        }
        buf.clear();
    };
    for c in s.chars() {
        let d = c.is_ascii_digit();
        if d != num {
            flush(&mut buf, num, &mut out);
            num = d;
        }
        buf.push(c);
    }
    flush(&mut buf, num, &mut out);
    out
}

fn is_sep(c: char) -> bool {
    c.is_whitespace() || matches!(c, '.' | '_' | '[' | ']' | '(' | ')' | '{' | '}' | ',')
}

/// Split into chunks on separators (hyphens stay inside, so WEB-DL stays one chunk).
pub fn tokens(stem: &str) -> Vec<String> {
    stem.split(is_sep)
        .map(|t| t.trim_matches('-').to_string())
        .filter(|t| !t.is_empty())
        .collect()
}

/// Chunks repeated across files, most frequent first.
pub fn suggestions(items: &[FileItem], already: &[String], limit: usize) -> Vec<(String, usize)> {
    if items.len() < 2 {
        return vec![];
    }
    let ep = Regex::new(r"(?i)^s\d+e\d+$|^\d+$|^e\d+$|^s\d+$").unwrap();
    let mut count: HashMap<String, usize> = HashMap::new();
    let mut first_seen: HashMap<String, usize> = HashMap::new();
    let mut at_start: HashMap<String, usize> = HashMap::new();
    for it in items {
        let mut seen = HashSet::new();
        for (i, t) in tokens(&it.stem).into_iter().enumerate() {
            if ep.is_match(&t) {
                continue;
            }
            let k = t.to_lowercase();
            if i == 0 {
                *at_start.entry(k.clone()).or_insert(0) += 1;
            }
            if seen.insert(k.clone()) {
                *count.entry(k.clone()).or_insert(0) += 1;
                first_seen.entry(k).or_insert(i);
            }
        }
    }
    let have: HashSet<String> = already.iter().map(|s| s.to_lowercase()).collect();
    let min = 2usize.max(items.len() / 2);
    let mut v: Vec<(String, usize)> = count
        .into_iter()
        .filter(|(k, c)| {
            // a chunk that opens most names is the title, not junk
            let st = at_start.get(k).copied().unwrap_or(0);
            *c >= min && !have.contains(k) && st * 10 < *c * 8
        })
        .collect();
    // display original-cased token
    let mut disp: HashMap<String, String> = HashMap::new();
    for it in items {
        for t in tokens(&it.stem) {
            disp.entry(t.to_lowercase()).or_insert(t);
        }
    }
    v.sort_by(|a, b| b.1.cmp(&a.1).then(first_seen[&a.0].cmp(&first_seen[&b.0])).then(a.0.cmp(&b.0)));
    v.into_iter()
        .take(limit)
        .map(|(k, c)| (disp.get(&k).cloned().unwrap_or(k), c))
        .collect()
}

/// Remove `needle` (case-insensitive) when it stands as its own chunk, i.e. is
/// not glued to letters or digits on either side. Multi-word needles work too.
pub fn remove_chunk(s: &str, needle: &str) -> String {
    let needle = needle.trim();
    if needle.is_empty() {
        return s.to_string();
    }
    let re = Regex::new(&format!(
        r"(?i)(^|[^\p{{L}}\p{{N}}])({})($|[^\p{{L}}\p{{N}}])",
        regex::escape(needle)
    ))
    .unwrap();
    let mut cur = s.to_string();
    // loop because matches share boundary characters
    for _ in 0..50 {
        let next = re.replace_all(&cur, "$1\u{1}$3").to_string();
        if next == cur {
            break;
        }
        cur = next.replace('\u{1}', "");
    }
    cur
}

/// Pattern -> regex. `{n}` captures digits.
fn rule_regex(find: &str) -> Option<Regex> {
    if find.trim().is_empty() {
        return None;
    }
    let esc = regex::escape(find).replace(r"\{n\}", r"(?P<n>\d+)").replace(r"\{nn\}", r"(?P<n>\d+)");
    Regex::new(&format!("(?i){}", esc)).ok()
}

/// Replace every standalone match. A match must not start inside a word (if the
/// pattern starts with a letter) nor end inside a number or word (by its last
/// character), so E{n} works in S01E02 and S01 works in S01E01.
pub fn apply_rule(s: &str, rule: &Rule, arabic: bool) -> String {
    apply_rule_fmt(s, rule, if arabic { NumFmt::Arabic } else { NumFmt::Digits })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NumFmt {
    Digits,
    Arabic,
    Words,
}

const ORD_M: [&str; 20] = ["الأول", "الثاني", "الثالث", "الرابع", "الخامس", "السادس", "السابع", "الثامن", "التاسع", "العاشر", "الحادي عشر", "الثاني عشر", "الثالث عشر", "الرابع عشر", "الخامس عشر", "السادس عشر", "السابع عشر", "الثامن عشر", "التاسع عشر", "العشرون"];
const ORD_F: [&str; 20] = ["الأولى", "الثانية", "الثالثة", "الرابعة", "الخامسة", "السادسة", "السابعة", "الثامنة", "التاسعة", "العاشرة", "الحادية عشرة", "الثانية عشرة", "الثالثة عشرة", "الرابعة عشرة", "الخامسة عشرة", "السادسة عشرة", "السابعة عشرة", "الثامنة عشرة", "التاسعة عشرة", "العشرون"];

/// Arabic ordinal word for 1..=20 (feminine for words like حلقة); None above 20.
pub fn ordinal_word(n: u32, fem: bool) -> Option<&'static str> {
    if (1..=20).contains(&n) {
        Some(if fem { ORD_F[n as usize - 1] } else { ORD_M[n as usize - 1] })
    } else {
        None
    }
}

fn is_ar(c: char) -> bool {
    ('\u{600}'..='\u{6FF}').contains(&c)
}

fn apply_rule_fmt(s: &str, rule: &Rule, fmt: NumFmt) -> String {
    let Some(re) = rule_regex(&rule.find) else { return s.to_string() };
    let has_n = rule.find.contains("{n}");
    let first = rule.find.chars().next().unwrap();
    let last = rule.find.chars().last().unwrap();
    let ends_num = last.is_ascii_digit() || rule.find.ends_with("{n}");
    let mut out = String::new();
    let mut pos = 0usize; // copied up to here
    let mut search = 0usize;
    while search <= s.len() {
        let Some(c) = re.captures_at(s, search) else { break };
        let m = c.get(0).unwrap();
        if m.end() == m.start() {
            break;
        }
        let prev = s[..m.start()].chars().next_back();
        let next = s[m.end()..].chars().next();
        let pre_ok = if first.is_alphabetic() {
            !prev.map(|p| p.is_alphabetic()).unwrap_or(false)
        } else if first.is_ascii_digit() {
            !prev.map(|p| p.is_ascii_digit()).unwrap_or(false)
        } else {
            true
        };
        let post_ok = if ends_num {
            !next.map(|n| n.is_ascii_digit()).unwrap_or(false)
        } else if last.is_alphabetic() {
            !next.map(|n| n.is_alphanumeric()).unwrap_or(false)
        } else {
            true
        };
        if !(pre_ok && post_ok) {
            search = m.start() + s[m.start()..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
            continue;
        }
        let mut rep = rule.replace.clone();
        if has_n {
            let n = c.name("n").map(|x| x.as_str()).unwrap_or("");
            let trimmed = n.trim_start_matches('0');
            let plain = if trimmed.is_empty() { "0" } else { trimmed };
            let (two, one) = (format!("{:0>2}", plain), plain.to_string());
            let val: u32 = plain.parse().unwrap_or(0);
            let (two, one) = if fmt == NumFmt::Arabic { (to_arabic_digits(&two), to_arabic_digits(&one)) } else { (two, one) };
            let word = |fem: bool| ordinal_word(val, fem).map(|w| w.to_string());
            // {w} masculine, {wf} feminine word; with the words option {n} becomes a word too,
            // feminine when the word before it ends with ة (حلقة، الحلقة)
            rep = rep
                .replace("{wf}", &word(true).unwrap_or_else(|| one.clone()))
                .replace("{w}", &word(false).unwrap_or_else(|| one.clone()));
            if fmt == NumFmt::Words {
                if let Some(at) = rep.find("{n}").or_else(|| rep.find("{nn}")) {
                    let fem = rep[..at].trim_end().chars().next_back() == Some('ة');
                    let w = word(fem).unwrap_or_else(|| one.clone());
                    rep = rep.replace("{nn}", &w).replace("{n}", &w);
                }
            }
            rep = rep.replace("{nn}", &two).replace("{n}", &one);
        }
        out.push_str(&s[pos..m.start()]);
        let before = out.chars().next_back();
        if let (Some(b), Some(r)) = (before, rep.chars().next()) {
            if (has_n || is_ar(b) != is_ar(r)) && b.is_alphanumeric() && r.is_alphanumeric() {
                out.push(' ');
            }
        }
        out.push_str(&rep);
        if let (Some(r), Some(n)) = (rep.chars().next_back(), next) {
            if (has_n || is_ar(r) != is_ar(n)) && r.is_alphanumeric() && n.is_alphanumeric() {
                out.push(' ');
            }
        }
        pos = m.end();
        search = m.end();
    }
    out.push_str(&s[pos..]);
    out
}

pub fn tidy(s: &str, clean_separators: bool) -> String {
    let s = &crate::extra::drop_empty_brackets(s);
    let mut t = if clean_separators {
        s.replace(['_', '.'], " ")
    } else {
        s.to_string()
    };
    while t.contains("  ") {
        t = t.replace("  ", " ");
    }
    // drop dangling separators left behind
    let t = t.trim_matches(|c: char| c.is_whitespace() || c == '-' || c == '.' || c == '_');
    let t = Regex::new(r"\s+-(\s+-)+").unwrap().replace_all(t, " -").to_string();
    t.trim().to_string()
}

pub fn to_arabic_digits(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '0'..='9' => char::from_u32('٠' as u32 + (c as u32 - '0' as u32)).unwrap(),
            _ => c,
        })
        .collect()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ep {
    pub series: String,
    pub season: Option<u32>,
    pub ep: Option<u32>,
}

/// Find S01E02 or 1x02 in a name. `series` is the text before it.
pub fn parse_ep(stem: &str) -> Option<Ep> {
    let re = Regex::new(r"(?i)(?:^|[^a-z0-9])(?:s(\d{1,2})[ ._-]?e(\d{1,3})|(\d{1,2})x(\d{2,3}))(?:[^0-9]|$)").ok()?;
    let c = re.captures(stem)?;
    let (season, ep) = if let Some(sn) = c.get(1) {
        (sn.as_str().parse().ok(), c.get(2)?.as_str().parse().ok())
    } else {
        (c.get(3)?.as_str().parse().ok(), c.get(4)?.as_str().parse().ok())
    };
    let m = c.get(0)?;
    let series = tidy(&stem[..m.start()].replace(['.', '_'], " "), false);
    Some(Ep { series, season, ep })
}

#[derive(Clone, Debug, PartialEq)]
pub struct SeriesInfo {
    pub title: String,
    pub season: Option<u32>,
    pub count: usize,
}

/// Most common series title and season across the files.
pub fn detect_series(items: &[FileItem]) -> Option<SeriesInfo> {
    let mut titles: HashMap<String, usize> = HashMap::new();
    let mut seasons: HashMap<u32, usize> = HashMap::new();
    let mut count = 0;
    for it in items {
        if let Some(e) = parse_ep(&it.stem) {
            count += 1;
            if !e.series.is_empty() {
                *titles.entry(e.series).or_insert(0) += 1;
            }
            if let Some(s) = e.season {
                *seasons.entry(s).or_insert(0) += 1;
            }
        }
    }
    if count == 0 {
        return None;
    }
    let title = titles.into_iter().max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0))).map(|x| x.0)?;
    let season = seasons.into_iter().max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0))).map(|x| x.0);
    Some(SeriesInfo { title, season, count })
}

fn pad(n: u32, width: usize, arabic: bool) -> String {
    let s = format!("{:0>w$}", n, w = width);
    if arabic { to_arabic_digits(&s) } else { s }
}

/// First invalid pattern when regex mode is on.
pub fn regex_error(opts: &Options) -> Option<String> {
    if !opts.regex_mode {
        return None;
    }
    for r in &opts.removals {
        if Regex::new(&format!("(?i){}", r)).is_err() {
            return Some(r.clone());
        }
    }
    for r in &opts.rules {
        if !r.find.trim().is_empty() && Regex::new(&format!("(?i){}", r.find)).is_err() {
            return Some(r.find.clone());
        }
    }
    None
}

fn apply_template(t: &str, name: &str, value: i64, it: &FileItem, ep: &Option<Ep>, opts: &Options) -> String {
    let arabic = opts.arabic_digits;
    let re = Regex::new(r"\{(index|season|ep)(?::(\d+))?\}").unwrap();
    let mut out = t.replace("{name}", name).replace("{series}", ep.as_ref().map(|e| e.series.as_str()).unwrap_or(""));
    out = re
        .replace_all(&out, |c: &regex::Captures| {
            let w: usize = c.get(2).and_then(|x| x.as_str().parse().ok()).unwrap_or(0).min(9);
            let v: Option<u32> = match &c[1] {
                "index" => Some(value.max(0) as u32),
                "season" => ep.as_ref().and_then(|e| e.season),
                _ => ep.as_ref().and_then(|e| e.ep),
            };
            v.map(|n| pad(n, w, arabic)).unwrap_or_default()
        })
        .to_string();
    let needs = ["{size}", "{res}", "{dur}", "{date}", "{created}", "{photodate}", "{parent}"];
    if needs.iter().any(|n| out.contains(n)) {
        let info = crate::extra::info_of(&it.path);
        let date = |v: Option<i64>| v.map(|x| crate::extra::format_date(x, &opts.date_fmt)).unwrap_or_default();
        out = out
            .replace("{size}", &if info.size > 0 { crate::extra::human_size(info.size) } else { String::new() })
            .replace("{res}", &crate::extra::res_label(&info, &it.stem))
            .replace("{dur}", &info.dur.map(crate::extra::human_dur).unwrap_or_default())
            .replace("{date}", &date(info.modified))
            .replace("{created}", &date(info.created))
            .replace("{photodate}", &date(info.photo.or(info.modified)))
            .replace("{parent}", &it.dir().file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default());
    }
    out
}

pub fn new_stem(stem: &str, opts: &Options, index: usize) -> String {
    let it = FileItem { path: PathBuf::from(stem), stem: stem.to_string(), ext: String::new() };
    new_stem_item(&it, opts, index)
}

pub fn new_stem_item(it: &FileItem, opts: &Options, index: usize) -> String {
    let stem = it.stem.as_str();
    let ep = parse_ep(stem);
    let mut s = stem.to_string();
    if opts.fix_encoding {
        if let Some(f) = crate::extra::fix_mojibake(&s) {
            s = f;
        }
    }
    for r in &opts.removals {
        s = if opts.regex_mode {
            match Regex::new(&format!("(?i){}", r)) {
                Ok(re) => re.replace_all(&s, "").to_string(),
                Err(_) => s,
            }
        } else {
            remove_chunk(&s, r)
        };
    }
    for r in &opts.rules {
        s = if opts.regex_mode {
            match Regex::new(&format!("(?i){}", r.find)) {
                Ok(re) if !r.find.trim().is_empty() => re.replace_all(&s, r.replace.as_str()).to_string(),
                _ => s,
            }
        } else {
            apply_rule_fmt(&s, r, if opts.num_words { NumFmt::Words } else if opts.arabic_digits { NumFmt::Arabic } else { NumFmt::Digits })
        };
    }
    if opts.clean_video {
        for n in crate::extra::VIDEO_NOISE {
            s = remove_chunk(&s, n);
        }
    }
    if opts.strip_brackets {
        s = crate::extra::remove_brackets(&s);
    }
    if opts.strip_symbols {
        s = crate::extra::remove_symbols(&s);
    }
    if opts.digits_conv != 0 {
        s = crate::extra::convert_digits(&s, opts.digits_conv);
    }
    s = tidy(&s, opts.clean_separators);
    if opts.case_mode != 0 {
        s = crate::extra::convert_case(&s, opts.case_mode);
    }
    let t = if opts.template.trim().is_empty() { "{name}" } else { &opts.template };
    let value = opts.num_start + opts.num_step * index as i64;
    // episode tokens on a file that is not an episode: keep its name instead of making junk
    let ep_tokens = ["{series}", "{season}", "{ep", "{ep:"];
    let t = if ep.is_none() && ep_tokens.iter().any(|x| t.contains(x)) { "{name}" } else { t };
    let mut out = apply_template(t, &s, value, it, &ep, opts);
    out = format!("{}{}{}", opts.prefix, out, opts.suffix);
    tidy(&out, false)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Unchanged,
    Ok,
    Empty,
    Duplicate,
    Exists,
    BadChars,
    BadPattern,
    TooLong,
    Excluded,
}

#[derive(Clone, Debug)]
pub struct PlanItem {
    pub from: PathBuf,
    pub old: String,
    pub new: String,
    /// sub folder (relative to the file's folder, '/' separated) when moving
    pub sub: String,
    pub status: Status,
}

impl PlanItem {
    pub fn dir(&self) -> PathBuf {
        self.from.parent().map(|p| p.to_path_buf()).unwrap_or_default()
    }
}

const BAD: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];

pub const MAX_PATH: usize = 259;

impl PlanItem {
    /// Name as shown to the user, with the destination folder when moving.
    pub fn shown(&self) -> String {
        if self.sub.is_empty() { self.new.clone() } else { format!("{}/{}", self.sub, self.new) }
    }
    pub fn rel_new(&self) -> String {
        self.shown()
    }
}

fn clean_folder(s: &str) -> String {
    let t: String = s.chars().filter(|c| !BAD.contains(c)).collect();
    t.trim_matches(|c: char| c == '.' || c.is_whitespace()).to_string()
}

fn sub_folder(it: &FileItem, series: &Option<SeriesInfo>, opts: &Options) -> String {
    let ep = parse_ep(&it.stem);
    let r = match opts.move_mode {
        1 => {
            let ser = ep
                .as_ref()
                .map(|e| e.series.clone())
                .filter(|x| !x.is_empty())
                .or_else(|| series.as_ref().map(|s| s.title.clone()))
                .unwrap_or_default();
            let season = ep.as_ref().and_then(|e| e.season);
            match (ser.is_empty(), season) {
                (true, _) => String::new(),
                (false, Some(n)) => format!("{}/الموسم {}", clean_folder(&ser), n),
                (false, None) => clean_folder(&ser),
            }
        }
        2 => ep.as_ref().and_then(|e| e.season).map(|n| format!("الموسم {}", n)).unwrap_or_default(),
        3 => crate::extra::kind_folder(&it.ext).to_string(),
        4 => {
            let e = it.ext.trim_start_matches('.').to_uppercase();
            if e.is_empty() { "بدون امتداد".to_string() } else { clean_folder(&e) }
        }
        _ => String::new(),
    };
    r
}

fn sort_key(it: &FileItem, mode: u8) -> i64 {
    if mode == 0 {
        return 0;
    }
    let i = crate::extra::info_of(&it.path);
    match mode {
        1 => i.modified.unwrap_or(0),
        2 => i.size as i64,
        3 => i.created.unwrap_or(0),
        _ => i.photo.or(i.modified).unwrap_or(0),
    }
}

fn shorten(stem: &str, ext: &str, dir_len: usize) -> String {
    // total path = dir + 1 + name; name <= 255
    let room = MAX_PATH.saturating_sub(dir_len + 1).min(255);
    let ext_len = ext.chars().count();
    if stem.chars().count() + ext_len <= room {
        return stem.to_string();
    }
    let keep = room.saturating_sub(ext_len).max(1);
    stem.chars().take(keep).collect::<String>().trim_end().to_string()
}

pub fn build_plan(items: &[FileItem], opts: &Options) -> Vec<PlanItem> {
    let bad_pattern = regex_error(opts).is_some();
    let series = detect_series(items);
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by(|&a, &b| {
        let (x, y) = (&items[a], &items[b]);
        x.dir()
            .cmp(&y.dir())
            .then_with(|| {
                let (kx, ky) = (sort_key(x, opts.sort), sort_key(y, opts.sort));
                kx.cmp(&ky)
            })
            .then_with(|| natural_key(&x.stem).cmp(&natural_key(&y.stem)))
            .then_with(|| x.ext.cmp(&y.ext))
    });
    // {index}: files that share folder and name (a video and its subtitles) share a number
    let mut group: HashMap<(PathBuf, String), usize> = HashMap::new();
    struct Cand {
        i: usize,
        stem: String,
        ext: String,
        sub: String,
        over: bool,
        excluded: bool,
    }
    let mut cands: Vec<Cand> = vec![];
    let mut counter = 0usize;
    for &i in &order {
        let it = &items[i];
        let excluded = opts.excluded.contains(&it.path);
        let ext = if opts.change_ext.trim().is_empty() {
            it.ext.clone()
        } else {
            format!(".{}", opts.change_ext.trim().trim_start_matches('.'))
        };
        let sub = if excluded { String::new() } else { sub_folder(it, &series, opts) };
        if excluded {
            cands.push(Cand { i, stem: it.stem.clone(), ext: it.ext.clone(), sub, over: false, excluded });
            continue;
        }
        if let Some(full) = opts.overrides.get(&it.path) {
            let (st, ex) = split_name(full);
            cands.push(Cand { i, stem: st, ext: ex, sub, over: true, excluded });
            continue;
        }
        let idx = if opts.pair_subs {
            let n = group.len();
            *group.entry((it.dir(), it.stem.to_lowercase())).or_insert(n)
        } else {
            counter += 1;
            counter - 1
        };
        let ns = new_stem_item(it, opts, idx);
        cands.push(Cand { i, stem: ns, ext, sub, over: false, excluded });
    }
    // shorten names that are too long for Windows
    if opts.shorten_long {
        for c in cands.iter_mut().filter(|c| !c.excluded && !c.over) {
            let d = items[c.i].dir().join(&c.sub);
            c.stem = shorten(&c.stem, &c.ext, d.to_string_lossy().chars().count());
        }
    }
    let key = |dir: &Path, n: &str| (dir.to_path_buf(), n.to_lowercase());
    let to_dir = |c: &Cand| if c.sub.is_empty() { items[c.i].dir() } else { items[c.i].dir().join(&c.sub) };
    let olds: HashSet<(PathBuf, String)> = cands.iter().map(|c| key(&items[c.i].dir(), &format!("{}{}", items[c.i].stem, items[c.i].ext))).collect();
    // auto-resolve conflicts by adding a number (video and its subtitles keep the same number)
    if opts.auto_number {
        let mut used: HashSet<(PathBuf, String)> = HashSet::new();
        for c in cands.iter() {
            let old = format!("{}{}", items[c.i].stem, items[c.i].ext);
            let new = format!("{}{}", c.stem, c.ext);
            if c.excluded || (new == old && c.sub.is_empty()) {
                used.insert(key(&items[c.i].dir(), &old));
            }
        }
        let mut done: HashMap<(PathBuf, String), String> = HashMap::new();
        for c in cands.iter_mut() {
            let old = format!("{}{}", items[c.i].stem, items[c.i].ext);
            if c.excluded || (format!("{}{}", c.stem, c.ext) == old && c.sub.is_empty()) || c.over {
                continue;
            }
            let td = if c.sub.is_empty() { items[c.i].dir() } else { items[c.i].dir().join(&c.sub) };
            let gk = (items[c.i].dir(), items[c.i].stem.to_lowercase());
            let base = c.stem.clone();
            let taken = |stem: &str, used: &HashSet<(PathBuf, String)>| {
                let n = format!("{}{}", stem, c.ext);
                let k = key(&td, &n);
                used.contains(&k) || (td.join(&n).exists() && !olds.contains(&k))
            };
            if opts.pair_subs {
                if let Some(s) = done.get(&(gk.0.clone(), format!("{}|{}", gk.1, base))) {
                    c.stem = s.clone();
                    used.insert(key(&td, &format!("{}{}", c.stem, c.ext)));
                    continue;
                }
            }
            let mut stem = base.clone();
            let mut n = 1;
            while taken(&stem, &used) && n < 500 {
                n += 1;
                stem = format!("{} ({})", base, n);
            }
            if opts.pair_subs {
                done.insert((gk.0.clone(), format!("{}|{}", gk.1, base)), stem.clone());
            }
            c.stem = stem;
            used.insert(key(&td, &format!("{}{}", c.stem, c.ext)));
        }
    }
    let mut plan: Vec<PlanItem> = cands
        .iter()
        .map(|c| PlanItem {
            from: items[c.i].path.clone(),
            old: format!("{}{}", items[c.i].stem, items[c.i].ext),
            new: format!("{}{}", c.stem, c.ext),
            sub: c.sub.clone(),
            status: if c.excluded { Status::Excluded } else { Status::Ok },
        })
        .collect();
    let dirs: Vec<PathBuf> = cands.iter().map(to_dir).collect();
    let mut seen: HashMap<(PathBuf, String), usize> = HashMap::new();
    for (p, d) in plan.iter().zip(dirs.iter()) {
        if p.status == Status::Excluded {
            continue;
        }
        *seen.entry(key(d, &p.new)).or_insert(0) += 1;
    }
    for (p, d) in plan.iter_mut().zip(dirs.iter()) {
        if p.status == Status::Excluded {
            p.new = p.old.clone();
            continue;
        }
        let stem_empty = split_name(&p.new).0.trim().is_empty();
        let total = d.to_string_lossy().chars().count() + 1 + p.new.chars().count();
        p.status = if bad_pattern {
            Status::BadPattern
        } else if p.new == p.old && p.sub.is_empty() {
            Status::Unchanged
        } else if stem_empty {
            Status::Empty
        } else if p.new.contains(BAD) {
            Status::BadChars
        } else if total > MAX_PATH || p.new.chars().count() > 255 {
            Status::TooLong
        } else if seen[&key(d, &p.new)] > 1 {
            Status::Duplicate
        } else {
            let target = d.join(&p.new);
            if target.exists() && !olds.contains(&key(d, &p.new)) {
                Status::Exists
            } else {
                Status::Ok
            }
        };
    }
    plan
}

pub fn blocking_issues(plan: &[PlanItem]) -> usize {
    plan.iter()
        .filter(|p| !matches!(p.status, Status::Ok | Status::Unchanged | Status::Excluded))
        .count()
}

pub fn changes(plan: &[PlanItem]) -> usize {
    plan.iter().filter(|p| p.status == Status::Ok).count()
}

/// Plain text list of the planned changes, for export.
pub fn export_text(plan: &[PlanItem]) -> String {
    let mut out = String::new();
    for p in plan.iter().filter(|p| p.status == Status::Ok) {
        out.push_str(&format!("{}\n  -> {}\n", p.from.display(), p.shown()));
    }
    out
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct UndoLog {
    pub entries: Vec<(String, String, String)>, // folder, original name, new name (may include sub folders)
    #[serde(default)]
    pub ts: u64,
}

fn group_by_dir(entries: &[(String, String, String)]) -> Vec<(String, Vec<(String, String)>)> {
    let mut out: Vec<(String, Vec<(String, String)>)> = vec![];
    for (d, o, n) in entries {
        match out.iter_mut().find(|(x, _)| x == d) {
            Some((_, v)) => v.push((o.clone(), n.clone())),
            None => out.push((d.clone(), vec![(o.clone(), n.clone())])),
        }
    }
    out
}

/// Two-phase rename per folder so swaps and chains never collide. If a later folder
/// fails, the folders already done are put back (never overwriting anything).
pub fn apply_plan(plan: &[PlanItem]) -> Result<UndoLog, String> {
    if blocking_issues(plan) > 0 {
        return Err("fix conflicts first".into());
    }
    let todo: Vec<&PlanItem> = plan.iter().filter(|p| p.status == Status::Ok).collect();
    if todo.is_empty() {
        return Err("nothing to rename".into());
    }
    let entries: Vec<(String, String, String)> = todo
        .iter()
        .map(|p| (p.dir().to_string_lossy().to_string(), p.old.clone(), p.rel_new()))
        .collect();
    run_entries(&entries, false)?;
    let ts = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    Ok(UndoLog { entries, ts })
}

fn run_entries(entries: &[(String, String, String)], reverse: bool) -> Result<(), String> {
    let groups = group_by_dir(entries);
    let mut done: Vec<(String, Vec<(String, String)>)> = vec![];
    for (d, pairs) in groups {
        let pairs: Vec<(String, String)> = if reverse {
            pairs.iter().map(|(o, n)| (n.clone(), o.clone())).collect()
        } else {
            pairs
        };
        if let Err(e) = do_renames(Path::new(&d), &pairs) {
            let mut stuck = vec![];
            for (dd, pp) in done.iter().rev() {
                let back: Vec<(String, String)> = pp.iter().map(|(a, b)| (b.clone(), a.clone())).collect();
                if let Err(re) = do_renames(Path::new(dd), &back) {
                    stuck.push(format!("{}: {}", dd, re));
                }
            }
            return if stuck.is_empty() {
                Err(e)
            } else {
                Err(format!("{}; could not fully restore: {}", e, stuck.join("; ")))
            };
        }
        done.push((d, pairs));
    }
    Ok(())
}

/// Move that never replaces an existing destination, decided atomically by the OS.
/// Windows: MoveFileExW without MOVEFILE_REPLACE_EXISTING. Other hosts (development
/// only): hard link then unlink, which also fails if the destination exists.
#[cfg(windows)]
pub fn move_noreplace(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    let w = |p: &Path| -> Vec<u16> { p.as_os_str().encode_wide().chain(std::iter::once(0)).collect() };
    let (f, t) = (w(from), w(to));
    let ok = unsafe { windows_sys::Win32::Storage::FileSystem::MoveFileExW(f.as_ptr(), t.as_ptr(), 0) };
    if ok == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
pub fn move_noreplace(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::hard_link(from, to)?;
    fs::remove_file(from)
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct Journal {
    entries: Vec<(String, String, String)>, // original, temp, final
}

/// Name of the recovery journal written next to the files while a batch runs.
pub const JOURNAL: &str = ".nem-recovery.json";

fn do_renames(dir: &Path, pairs: &[(String, String)]) -> Result<(), String> {
    // Early, friendly checks. The real guarantee is move_noreplace below.
    let moving: HashSet<String> = pairs.iter().map(|(f, _)| f.to_lowercase()).collect();
    for (from, to) in pairs {
        if !dir.join(from).exists() {
            return Err(format!("missing: {}", from));
        }
        if dir.join(to).exists() && !moving.contains(&to.to_lowercase()) {
            return Err(format!("already exists: {}", to));
        }
    }
    let tag = std::process::id();
    let entries: Vec<(String, String, String)> = pairs
        .iter()
        .enumerate()
        .map(|(i, (f, t))| (f.clone(), format!(".nem-tmp-{}-{}", tag, i), t.clone()))
        .collect();
    let jpath = dir.join(JOURNAL);
    if jpath.exists() {
        return Err(format!("an unfinished batch was left in this folder, see {}", JOURNAL));
    }
    let journal = Journal { entries: entries.clone() };
    fs::write(&jpath, serde_json::to_string_pretty(&journal).unwrap()).map_err(|e| format!("journal: {}", e))?;

    // phase 1: originals -> temp names (unique, ours)
    let mut staged = 0usize;
    let mut err: Option<String> = None;
    for (f, t, _) in entries.iter() {
        if let Err(e) = move_noreplace(&dir.join(f), &dir.join(t)) {
            err = Some(format!("{}: {}", f, e));
            break;
        }
        staged += 1;
    }
    // phase 2: temp -> final, only if phase 1 completed
    let mut created: Vec<PathBuf> = vec![];
    let mut finished = 0usize;
    if err.is_none() {
        for (f, t, fin) in entries.iter() {
            if let Some(par) = dir.join(fin).parent() {
                let mut missing = vec![];
                let mut cur = par.to_path_buf();
                while !cur.exists() && cur != dir {
                    missing.push(cur.clone());
                    match cur.parent() {
                        Some(x) => cur = x.to_path_buf(),
                        None => break,
                    }
                }
                if !missing.is_empty() {
                    if let Err(e) = fs::create_dir_all(par) {
                        err = Some(format!("{}: {}", fin, e));
                        break;
                    }
                    created.extend(missing);
                }
            }
            if let Err(e) = move_noreplace(&dir.join(t), &dir.join(fin)) {
                err = Some(format!("{}: {}", fin, e));
                let _ = f;
                break;
            }
            finished += 1;
        }
    }
    let Some(e) = err else {
        let _ = fs::remove_file(&jpath);
        return Ok(());
    };
    // rollback with the same no-replace move, never overwriting anything
    let mut stuck: Vec<String> = vec![];
    for (f, t, fin) in entries.iter().take(finished).rev() {
        if let Err(re) = move_noreplace(&dir.join(fin), &dir.join(t)) {
            stuck.push(format!("{} ({})", fin, re));
        }
        let _ = f;
    }
    for (f, t, _) in entries.iter().take(staged).rev() {
        if dir.join(t).exists() {
            if let Err(re) = move_noreplace(&dir.join(t), &dir.join(f)) {
                stuck.push(format!("{} ({})", t, re));
            }
        }
    }
    for c in created.iter() {
        let _ = fs::remove_dir(c);
    }
    if stuck.is_empty() {
        let _ = fs::remove_file(&jpath);
        Err(e)
    } else {
        // keep the journal: it lists every original, temp and final name
        Err(format!("{}; rollback incomplete, kept {} with details: {}", e, JOURNAL, stuck.join(", ")))
    }
}

pub fn undo(log: &UndoLog) -> Result<(), String> {
    for (d, _, new) in &log.entries {
        if !Path::new(d).join(new).exists() {
            return Err(format!("missing: {}", new));
        }
    }
    run_entries(&log.entries, true)?;
    // remove folders that the rename created and that are now empty (never touches files)
    for (d, _, new) in &log.entries {
        let root = Path::new(d);
        let mut p = root.join(new).parent().map(|x| x.to_path_buf());
        while let Some(cur) = p {
            if cur == root || !cur.starts_with(root) {
                break;
            }
            if fs::remove_dir(&cur).is_err() {
                break;
            }
            p = cur.parent().map(|x| x.to_path_buf());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(n: &str) -> FileItem {
        let (stem, ext) = split_name(n);
        FileItem { path: PathBuf::from(n), stem, ext }
    }

    #[test]
    fn split() {
        assert_eq!(split_name("a.b.mkv"), ("a.b".into(), ".mkv".into()));
        assert_eq!(split_name("noext"), ("noext".into(), "".into()));
    }

    #[test]
    fn natural() {
        assert!(natural_key("e2") < natural_key("e10"));
    }

    #[test]
    fn remove() {
        assert_eq!(tidy(&remove_chunk("Vikings.S01E01.1080p.WEB-DL.x264", "1080p"), true), "Vikings S01E01 WEB-DL x264");
        assert_eq!(remove_chunk("abc1080pdef", "1080p"), "abc1080pdef");
        assert_eq!(tidy(&remove_chunk("A WEB-DL B WEB-DL", "web-dl"), true), "A B");
        assert_eq!(tidy(&remove_chunk("A - ArabSeed - B", "ArabSeed"), true), "A - B");
    }

    #[test]
    fn rules() {
        let e = Rule { find: "E{n}".into(), replace: "حلقة {n}".into() };
        assert_eq!(apply_rule("Vikings S01E01 x", &e, false), "Vikings S01 حلقة 1 x");
        let s = Rule { find: "S01".into(), replace: "الموسم الأول".into() };
        assert_eq!(apply_rule("Vikings S01E01", &s, false), "Vikings الموسم الأول E01");
        assert_eq!(apply_rule("Vikings S01 E01", &s, false), "Vikings الموسم الأول E01");
        let sn = Rule { find: "S{n}".into(), replace: "الموسم {n}".into() };
        assert_eq!(apply_rule("Vikings S02 E10", &sn, false), "Vikings الموسم 2 E10");
        let two = Rule { find: "E{n}".into(), replace: "E{nn}".into() };
        assert_eq!(apply_rule("a E5 b E07", &two, false), "a E05 b E07");
    }

    #[test]
    fn full_flow() {
        let mut o = Options::default();
        o.removals = vec!["1080p".into(), "WEB-DL".into(), "ArabSeed".into()];
        o.rules = vec![
            Rule { find: "S{n}".into(), replace: "الموسم {n}".into() },
            Rule { find: "E{n}".into(), replace: "حلقة {n}".into() },
        ];
        assert_eq!(
            new_stem("Vikings.S01E02.1080p.WEB-DL.ArabSeed", &o, 0),
            "Vikings الموسم 1 حلقة 2"
        );
    }

    #[test]
    fn suggest() {
        let items: Vec<FileItem> = (1..=6)
            .map(|i| item(&format!("Vikings.S01E0{}.1080p.WEB-DL.ArabSeed.mkv", i)))
            .collect();
        let s = suggestions(&items, &[], 10);
        let names: Vec<&str> = s.iter().map(|x| x.0.as_str()).collect();
        assert!(names.contains(&"1080p") && names.contains(&"WEB-DL") && names.contains(&"ArabSeed"));
        assert!(!names.iter().any(|n| n.contains("S01E")));
        assert!(!names.contains(&"Vikings"));
    }

    #[test]
    fn apply_and_undo() {
        let d = std::env::temp_dir().join(format!("nemtest{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        for n in ["a1.txt", "a2.txt", "b.txt"] {
            fs::write(d.join(n), n).unwrap();
        }
        let items = scan_folder(&d, false).unwrap();
        let mut o = Options::default();
        o.template = "{index}".into();
        let plan = build_plan(&items, &o);
        assert_eq!(blocking_issues(&plan), 0);
        let log = apply_plan(&plan).unwrap();
        assert_eq!(fs::read_to_string(d.join("1.txt")).unwrap(), "a1.txt");
        assert_eq!(fs::read_to_string(d.join("3.txt")).unwrap(), "b.txt");
        undo(&log).unwrap();
        assert_eq!(fs::read_to_string(d.join("a2.txt")).unwrap(), "a2.txt");
        // duplicates detected
        o.template = "same".into();
        o.auto_number = false;
        let plan = build_plan(&scan_folder(&d, false).unwrap(), &o);
        assert!(plan.iter().all(|p| p.status == Status::Duplicate));
        assert!(apply_plan(&plan).is_err());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn rollback_and_conflicts() {
        let d = std::env::temp_dir().join(format!("nemroll{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        for n in ["Show.S01E01.720p.mkv", "Show.S01E02.720p.mkv", "Show.S01E03.720p.mkv"] {
            fs::write(d.join(n), n).unwrap();
        }
        let mut o = Options::default();
        o.removals = vec!["720p".into()];
        o.auto_number = false;
        o.rules = vec![Rule { find: "E{n}".into(), replace: "حلقة {n}".into() }];
        let plan = build_plan(&scan_folder(&d, false).unwrap(), &o);
        assert_eq!(plan[0].new, "Show S01 حلقة 1.mkv");
        // a file disappears after preview: apply must fail and restore everything else
        fs::remove_file(d.join("Show.S01E03.720p.mkv")).unwrap();
        assert!(apply_plan(&plan).is_err());
        assert!(d.join("Show.S01E01.720p.mkv").exists() && d.join("Show.S01E02.720p.mkv").exists());
        assert!(!fs::read_dir(&d).unwrap().any(|e| e.unwrap().file_name().to_string_lossy().starts_with(".nem-tmp")));
        // existing file with the target name blocks the plan
        fs::write(d.join("Show S01 حلقة 1.mkv"), "x").unwrap();
        let items: Vec<FileItem> = scan_folder(&d, false).unwrap().into_iter().filter(|i| !i.stem.contains("حلقة")).collect();
        let plan = build_plan(&items, &o);
        assert_eq!(plan.iter().find(|p| p.old.contains("E01")).unwrap().status, Status::Exists);
        assert!(apply_plan(&plan).is_err());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn never_overwrites_and_undo_blocked() {
        let d = std::env::temp_dir().join(format!("nemov{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("A.1080p.mkv"), "a").unwrap();
        fs::write(d.join("B.1080p.mkv"), "b").unwrap();
        let mut o = Options::default();
        o.removals = vec!["1080p".into()];
        let log = apply_plan(&build_plan(&scan_folder(&d, false).unwrap(), &o)).unwrap();
        assert_eq!(fs::read_to_string(d.join("A.mkv")).unwrap(), "a");
        // original name gets occupied by a different file: undo must refuse and lose nothing
        fs::write(d.join("A.1080p.mkv"), "other").unwrap();
        assert!(undo(&log).is_err());
        assert_eq!(fs::read_to_string(d.join("A.mkv")).unwrap(), "a");
        assert_eq!(fs::read_to_string(d.join("B.mkv")).unwrap(), "b");
        assert_eq!(fs::read_to_string(d.join("A.1080p.mkv")).unwrap(), "other");
        // direct low-level call with an occupied target (different case) is refused too
        fs::write(d.join("x.txt"), "x").unwrap();
        fs::write(d.join("Y.txt"), "y").unwrap();
        let r = do_renames(&d, &[("x.txt".into(), "Y.txt".into())]);
        assert!(r.is_err());
        assert_eq!(fs::read_to_string(d.join("Y.txt")).unwrap(), "y");
        assert_eq!(fs::read_to_string(d.join("x.txt")).unwrap(), "x");
        // case-only rename works and is a swap-safe
        do_renames(&d, &[("x.txt".into(), "X.txt".into())]).unwrap();
        assert!(fs::read_dir(&d).unwrap().any(|e| e.unwrap().file_name() == "X.txt"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn noreplace_primitive_and_journal() {
        let d = std::env::temp_dir().join(format!("nemnr{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("a"), "a").unwrap();
        fs::write(d.join("b"), "b").unwrap();
        // destination exists: primitive refuses, both intact
        assert!(move_noreplace(&d.join("a"), &d.join("b")).is_err());
        assert_eq!(fs::read_to_string(d.join("a")).unwrap(), "a");
        assert_eq!(fs::read_to_string(d.join("b")).unwrap(), "b");
        // destination appears after the early check (simulated: occupy final name of the
        // second pair after journal creation is not possible, so occupy the TEMP-free
        // final name with a directory-less file while the first pair succeeds)
        fs::write(d.join("x1"), "1").unwrap();
        fs::write(d.join("x2"), "2").unwrap();
        // pair 2's final target is made to exist only through pair 1's final name = "x2"? no:
        // use a stale journal to prove an unfinished batch is never overwritten or deleted
        fs::write(d.join(JOURNAL), "keep").unwrap();
        assert!(do_renames(&d, &[("x1".into(), "y1".into())]).is_err());
        assert_eq!(fs::read_to_string(d.join(JOURNAL)).unwrap(), "keep");
        fs::remove_file(d.join(JOURNAL)).unwrap();
        // a successful batch leaves no journal and no temp files
        do_renames(&d, &[("x1".into(), "y1".into()), ("x2".into(), "y2".into())]).unwrap();
        let names: Vec<String> = fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
        assert!(names.contains(&"y1".to_string()) && names.contains(&"y2".to_string()));
        assert!(!names.iter().any(|n| n.starts_with(".nem")));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn destination_created_after_check_is_not_overwritten() {
        // Drive phase 2 manually: stage, then create the destination, then use the primitive
        // exactly as do_renames does. The existing file must survive and the staged file stay recoverable.
        let d = std::env::temp_dir().join(format!("nemrace{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("src"), "mine").unwrap();
        move_noreplace(&d.join("src"), &d.join(".nem-tmp-1-0")).unwrap();
        fs::write(d.join("final"), "someone else").unwrap(); // appears between check and move
        assert!(move_noreplace(&d.join(".nem-tmp-1-0"), &d.join("final")).is_err());
        assert_eq!(fs::read_to_string(d.join("final")).unwrap(), "someone else");
        assert_eq!(fs::read_to_string(d.join(".nem-tmp-1-0")).unwrap(), "mine");
        // rollback target occupied: refuse, keep staged file
        fs::write(d.join("src"), "squatter").unwrap();
        assert!(move_noreplace(&d.join(".nem-tmp-1-0"), &d.join("src")).is_err());
        assert_eq!(fs::read_to_string(d.join("src")).unwrap(), "squatter");
        assert_eq!(fs::read_to_string(d.join(".nem-tmp-1-0")).unwrap(), "mine");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn episode_parse_and_template_vars() {
        let e = parse_ep("Vikings.S02E05.1080p").unwrap();
        assert_eq!((e.series.as_str(), e.season, e.ep), ("Vikings", Some(2), Some(5)));
        let e = parse_ep("Show 3x07 HD").unwrap();
        assert_eq!((e.season, e.ep), (Some(3), Some(7)));
        assert!(parse_ep("Movie 2019 1080p").is_none());
        let mut o = Options::default();
        o.template = "{series} - الموسم {season} - حلقة {ep:2}".into();
        assert_eq!(new_stem("Vikings.S02E05.1080p", &o, 0), "Vikings - الموسم 2 - حلقة 05");
        o.arabic_digits = true;
        assert_eq!(new_stem("Vikings.S02E05.1080p", &o, 0), "Vikings - الموسم ٢ - حلقة ٠٥");
        o.template = "{name} {index:3}".into();
        assert_eq!(new_stem("a", &o, 6), "a ٠٠٧");
        let items: Vec<FileItem> = (1..=4).map(|i| FileItem { path: PathBuf::from(format!("/x/Vikings.S01E0{}.mkv", i)), stem: format!("Vikings.S01E0{}", i), ext: ".mkv".into() }).collect();
        let d = detect_series(&items).unwrap();
        assert_eq!((d.title.as_str(), d.season, d.count), ("Vikings", Some(1), 4));
    }

    #[test]
    fn regex_mode_and_errors() {
        let mut o = Options::default();
        o.regex_mode = true;
        o.removals = vec![r"\d{3,4}p".into(), r"x26[45]".into()];
        o.rules = vec![Rule { find: r"S(\d+)E(\d+)".into(), replace: "${1}x${2}".into() }];
        assert_eq!(new_stem("Vikings.S01E02.1080p.x264", &o, 0), "Vikings 01x02");
        o.removals = vec!["(".into()];
        assert!(regex_error(&o).is_some());
        let items = vec![FileItem { path: PathBuf::from("/x/a.mkv"), stem: "a".into(), ext: ".mkv".into() }];
        assert_eq!(build_plan(&items, &o)[0].status, Status::BadPattern);
    }

    #[test]
    fn subfolders_filter_and_subtitle_pairing() {
        let d = std::env::temp_dir().join(format!("nemsub{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("S1")).unwrap();
        for n in ["A.1080p.mkv", "A.1080p.srt", "B.1080p.mkv", "B.1080p.srt", "notes.txt"] {
            fs::write(d.join(n), n).unwrap();
        }
        fs::write(d.join("S1").join("C.1080p.mkv"), "c").unwrap();
        fs::write(d.join("S1").join("C.1080p.srt"), "c").unwrap();
        let flat = scan_folder(&d, false).unwrap();
        assert_eq!(flat.len(), 5);
        let all = scan_folder(&d, true).unwrap();
        assert_eq!(all.len(), 7);
        let mut o = Options::default();
        o.ext_filter = ".mkv".into();
        o.removals = vec!["1080p".into()];
        o.template = "{name} {index}".into();
        let sel = select(&all, &o);
        assert_eq!(sel.len(), 6); // 3 videos + their 3 subtitles, not notes.txt
        let plan = build_plan(&sel, &o);
        let a_mkv = plan.iter().find(|p| p.old == "A.1080p.mkv").unwrap();
        let a_srt = plan.iter().find(|p| p.old == "A.1080p.srt").unwrap();
        assert_eq!(a_mkv.new, "A 1.mkv");
        assert_eq!(a_srt.new, "A 1.srt"); // same number as its video
        let log = apply_plan(&plan).unwrap();
        assert!(d.join("S1").join("C 3.mkv").exists() && d.join("S1").join("C 3.srt").exists());
        assert!(d.join("notes.txt").exists());
        undo(&log).unwrap();
        assert!(d.join("S1").join("C.1080p.srt").exists() && d.join("A.1080p.mkv").exists());
        // without the ext filter or pairing the srt must not be included
        o.pair_subs = false;
        assert_eq!(select(&all, &o).len(), 3);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn same_name_in_different_folders_is_not_a_duplicate() {
        let d = std::env::temp_dir().join(format!("nemdup{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("x")).unwrap();
        fs::write(d.join("a.1080p.mkv"), "1").unwrap();
        fs::write(d.join("x").join("a.1080p.mkv"), "2").unwrap();
        let mut o = Options::default();
        o.removals = vec!["1080p".into()];
        let plan = build_plan(&scan_folder(&d, true).unwrap(), &o);
        assert_eq!(blocking_issues(&plan), 0);
        let log = apply_plan(&plan).unwrap();
        assert_eq!(fs::read_to_string(d.join("x").join("a.mkv")).unwrap(), "2");
        undo(&log).unwrap();
        assert_eq!(fs::read_to_string(d.join("a.1080p.mkv")).unwrap(), "1");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn episode_number_words_and_plain_replace() {
        let r = Rule { find: "EP{n}".into(), replace: "حلقة {n}".into() };
        assert_eq!(apply_rule("Show EP02 x", &r, false), "Show حلقة 2 x");
        let f = |s: &str, r: &Rule, w: bool| {
            let mut o = Options::default();
            o.rules = vec![r.clone()];
            o.num_words = w;
            new_stem(s, &o, 0)
        };
        assert_eq!(f("Show EP02", &r, true), "Show حلقة الثانية");
        assert_eq!(f("Show EP12", &r, true), "Show حلقة الثانية عشرة");
        let s = Rule { find: "S{n}".into(), replace: "الموسم {n}".into() };
        assert_eq!(f("Show S03", &s, true), "Show الموسم الثالث");
        let w = Rule { find: "EP{n}".into(), replace: "الحلقة {wf}".into() };
        assert_eq!(f("Show EP01", &w, false), "Show الحلقة الأولى");
        assert_eq!(f("Show EP30", &r, true), "Show حلقة 30");
        // plain word replace
        let p = Rule { find: "720".into(), replace: "500".into() };
        assert_eq!(apply_rule("a 720p b 1720 c", &p, false), "a 500p b 1720 c");
        let n = Rule { find: "Vikings".into(), replace: "فايكنج".into() };
        assert_eq!(apply_rule("vikings 720", &n, false), "فايكنج 720");
    }

    fn tmpdir(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("nemx{}{}", n, std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn auto_number_resolves_conflicts() {
        let d = tmpdir("an");
        for n in ["a1.txt", "a2.txt", "b.txt"] {
            fs::write(d.join(n), n).unwrap();
        }
        let mut o = Options::default();
        o.template = "same".into();
        let plan = build_plan(&scan_folder(&d, false).unwrap(), &o);
        assert_eq!(blocking_issues(&plan), 0);
        let names: Vec<&str> = plan.iter().map(|p| p.new.as_str()).collect();
        assert_eq!(names, ["same.txt", "same (2).txt", "same (3).txt"]);
        apply_plan(&plan).unwrap();
        assert!(d.join("same (3).txt").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn numbering_start_step_sort_and_pad() {
        let d = tmpdir("ns");
        for (n, sz) in [("a.txt", 30), ("b.txt", 10), ("c.txt", 20)] {
            fs::write(d.join(n), vec![b'x'; sz]).unwrap();
        }
        let mut o = Options::default();
        o.template = "{index:3}".into();
        o.num_start = 10;
        o.num_step = 5;
        o.sort = 2; // by size
        let plan = build_plan(&scan_folder(&d, false).unwrap(), &o);
        let m: Vec<(String, String)> = plan.iter().map(|p| (p.old.clone(), p.new.clone())).collect();
        assert_eq!(m, vec![("b.txt".into(), "010.txt".into()), ("c.txt".into(), "015.txt".into()), ("a.txt".into(), "020.txt".into())]);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn text_tools() {
        let mut o = Options::default();
        o.case_mode = 3;
        assert_eq!(new_stem("the QUICK brown", &o, 0), "The Quick Brown");
        o.case_mode = 1;
        assert_eq!(new_stem("ABC Def", &o, 0), "abc def");
        o.case_mode = 0;
        o.strip_symbols = true;
        o.strip_brackets = true;
        assert_eq!(new_stem("Movie! [Group] (2019) #1", &o, 0), "Movie 1");
        o = Options::default();
        o.clean_video = true;
        assert_eq!(new_stem("Show.S01E02.1080p.WEB-DL.x264.H.264.AAC", &o, 0), "Show S01E02");
        o = Options::default();
        o.digits_conv = 1;
        assert_eq!(new_stem("ep 12", &o, 0), "ep ١٢");
        o.digits_conv = 2;
        assert_eq!(new_stem("حلقة ١٢ و ۳", &o, 0), "حلقة 12 و 3");
        o = Options::default();
        o.prefix = "A_".into();
        o.suffix = "_Z".into();
        assert_eq!(new_stem("x", &o, 0), "A_x_Z");
    }

    #[test]
    fn mojibake_repair() {
        let ar = "مسلسل حلقة";
        // UTF-8 bytes decoded as Windows-1252
        let bad: String = ar.bytes().map(|b| crate::cp::CP1252[b as usize]).collect();
        assert_eq!(crate::extra::fix_mojibake(&bad).as_deref(), Some(ar));
        // Windows-1256 bytes decoded as Windows-1252
        let b56: Vec<u8> = ar.chars().map(|c| if c == ' ' { 32 } else { crate::cp::CP1256.iter().position(|&x| x == c).unwrap() as u8 }).collect();
        let bad2: String = b56.iter().map(|&b| if b < 128 { b as char } else { crate::cp::CP1252[b as usize] }).collect();
        assert_eq!(crate::extra::fix_mojibake(&bad2).as_deref(), Some(ar));
        assert_eq!(crate::extra::fix_mojibake("plain name"), None);
        assert_eq!(crate::extra::fix_mojibake(ar), None);
    }

    #[test]
    fn move_into_folders_and_undo_removes_empty() {
        let d = tmpdir("mv");
        for n in ["Show.S01E01.mkv", "Show.S01E01.srt", "Show.S02E01.mkv", "a.jpg"] {
            fs::write(d.join(n), n).unwrap();
        }
        let mut o = Options::default();
        o.move_mode = 1;
        let plan = build_plan(&scan_folder(&d, false).unwrap(), &o);
        let p = plan.iter().find(|p| p.old == "Show.S02E01.mkv").unwrap();
        assert_eq!(p.sub, "Show/الموسم 2");
        let log = apply_plan(&plan).unwrap();
        assert!(d.join("Show/الموسم 1").join("Show S01E01.srt").exists());
        assert!(d.join("Show/الموسم 2").join("Show S02E01.mkv").exists());
        undo(&log).unwrap();
        assert!(d.join("Show.S02E01.mkv").exists() && d.join("a.jpg").exists());
        assert!(!d.join("Show").exists(), "empty folders removed after undo");
        // by type
        o.move_mode = 3;
        let plan = build_plan(&scan_folder(&d, false).unwrap(), &o);
        let subs: Vec<&str> = plan.iter().map(|p| p.sub.as_str()).collect();
        assert!(subs.contains(&"صور") && subs.contains(&"فيديو") && subs.contains(&"ترجمة"));
        // never overwrites: file already in the target folder
        fs::create_dir_all(d.join("صور")).unwrap();
        fs::write(d.join("صور/a.jpg"), "keep").unwrap();
        o.auto_number = false;
        let plan = build_plan(&scan_folder(&d, false).unwrap(), &o);
        assert_eq!(plan.iter().find(|p| p.old == "a.jpg").unwrap().status, Status::Exists);
        assert!(apply_plan(&plan).is_err());
        assert_eq!(fs::read_to_string(d.join("صور/a.jpg")).unwrap(), "keep");
        o.auto_number = true;
        let plan = build_plan(&scan_folder(&d, false).unwrap(), &o);
        assert_eq!(plan.iter().find(|p| p.old == "a.jpg").unwrap().new, "a (2).jpg");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn exclude_override_ext_and_long() {
        let d = tmpdir("ex");
        for n in ["a.txt", "b.txt"] {
            fs::write(d.join(n), n).unwrap();
        }
        let mut o = Options::default();
        o.prefix = "x_".into();
        o.excluded.insert(d.join("a.txt"));
        o.overrides.insert(d.join("b.txt"), "custom name.txt".into());
        let plan = build_plan(&scan_folder(&d, false).unwrap(), &o);
        assert_eq!(plan[0].status, Status::Excluded);
        assert_eq!(plan[1].new, "custom name.txt");
        apply_plan(&plan).unwrap();
        assert!(d.join("a.txt").exists() && d.join("custom name.txt").exists());
        let mut o = Options::default();
        o.change_ext = "md".into();
        let plan = build_plan(&scan_folder(&d, false).unwrap(), &o);
        assert_eq!(plan[0].new, "a.md");
        // long names
        let long = "x".repeat(300);
        let it = FileItem { path: d.join("a.txt"), stem: "a".into(), ext: ".txt".into() };
        let mut o = Options::default();
        o.template = long.clone();
        assert_eq!(build_plan(&[it.clone()], &o)[0].status, Status::TooLong);
        o.shorten_long = true;
        let p = &build_plan(&[it], &o)[0];
        assert_eq!(p.status, Status::Ok);
        assert!(d.to_string_lossy().chars().count() + 1 + p.new.chars().count() <= MAX_PATH);
        assert!(p.new.ends_with(".txt"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn hidden_protection_and_dates() {
        let d = tmpdir("hd");
        fs::write(d.join(".secret"), "s").unwrap();
        fs::write(d.join("a.txt"), "a").unwrap();
        assert_eq!(scan_folder_p(&d, false, true).unwrap().len(), 1);
        assert_eq!(scan_folder_p(&d, false, false).unwrap().len(), 2);
        assert_eq!(crate::extra::format_date(1_700_000_000, "%Y-%m-%d %H:%M:%S"), "2023-11-14 22:13:20");
        assert_eq!(crate::extra::days_from_civil(2023, 11, 14) * 86400 + 22 * 3600 + 13 * 60 + 20, 1_700_000_000);
        let mut o = Options::default();
        o.template = "{date}_{size}_{name}".into();
        let it = &scan_folder(&d, false).unwrap()[0];
        let n = new_stem_item(it, &o, 0);
        assert!(n.ends_with("_1B_a") && n.starts_with("20"), "{}", n);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn media_info_parsing() {
        // PNG dims
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend_from_slice(&640u32.to_be_bytes());
        png.extend_from_slice(&480u32.to_be_bytes());
        let d = tmpdir("mi");
        fs::write(d.join("p.png"), &png).unwrap();
        let i = crate::extra::info_of(&d.join("p.png"));
        assert_eq!((i.width, i.height), (Some(640), Some(480)));
        // mp4 mvhd: timescale 1000, duration 90000 -> 90 s
        let mut mp4 = vec![0u8; 8];
        mp4.extend_from_slice(b"mvhd");
        mp4.extend_from_slice(&[0, 0, 0, 0]);
        mp4.extend_from_slice(&[0u8; 8]);
        mp4.extend_from_slice(&1000u32.to_be_bytes());
        mp4.extend_from_slice(&90000u32.to_be_bytes());
        fs::write(d.join("v.mp4"), &mp4).unwrap();
        let i = crate::extra::info_of(&d.join("v.mp4"));
        assert_eq!(i.dur.map(|x| x.round() as i64), Some(90));
        assert_eq!(crate::extra::human_dur(3900.0), "1h05m");
        assert_eq!(crate::extra::human_size(1536 * 1024 * 1024), "1.50GB");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn diff_colors_arabic_whole_words() {
        let (_, mn) = crate::extra::diff_masks("Show.EP01", "Show حلقة 1");
        assert!(mn.iter().any(|&x| x) && !mn[0]);
        let (ma, _) = crate::extra::diff_masks("abc", "abd");
        assert_eq!(ma, vec![false, false, true]);
    }

    #[test]
    fn exif_photo_date_and_non_episode_keeps_name() {
        let mut tiff: Vec<u8> = b"MM\0\x2a".to_vec();
        tiff.extend_from_slice(&8u32.to_be_bytes());
        tiff.extend_from_slice(&1u16.to_be_bytes());
        tiff.extend_from_slice(&0x8769u16.to_be_bytes());
        tiff.extend_from_slice(&4u16.to_be_bytes());
        tiff.extend_from_slice(&1u32.to_be_bytes());
        tiff.extend_from_slice(&26u32.to_be_bytes());
        tiff.extend_from_slice(&0u32.to_be_bytes());
        tiff.extend_from_slice(&1u16.to_be_bytes());
        tiff.extend_from_slice(&0x9003u16.to_be_bytes());
        tiff.extend_from_slice(&2u16.to_be_bytes());
        tiff.extend_from_slice(&20u32.to_be_bytes());
        tiff.extend_from_slice(&44u32.to_be_bytes());
        tiff.extend_from_slice(&0u32.to_be_bytes());
        tiff.extend_from_slice(b"2021:05:06 07:08:09\0");
        let mut jpg = vec![0xFF, 0xD8, 0xFF, 0xE1];
        jpg.extend_from_slice(&((2 + 6 + tiff.len()) as u16).to_be_bytes());
        jpg.extend_from_slice(b"Exif\0\0");
        jpg.extend_from_slice(&tiff);
        jpg.extend_from_slice(&[0xFF, 0xD9]);
        let d = tmpdir("exif");
        fs::write(d.join("IMG_1.jpg"), &jpg).unwrap();
        let mut o = Options::default();
        o.template = "{photodate}_{index:2}".into();
        o.date_fmt = "%Y%m%d-%H%M%S".into();
        let it = &scan_folder(&d, false).unwrap()[0];
        assert_eq!(new_stem_item(it, &o, 0), "20210506-070809_01");
        let mut o = Options::default();
        o.template = "{series} - حلقة {ep:2}".into();
        assert_eq!(new_stem("notes", &o, 0), "notes");
        let _ = fs::remove_dir_all(&d);
    }
}
