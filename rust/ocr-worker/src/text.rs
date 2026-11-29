// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 StarChat contributors
//! Chat-line text rules: header parsing, normalisation and fuzzy identity.
use regex::Regex;
use std::collections::HashMap;
use std::sync::OnceLock;

pub fn header() -> &'static Regex {
    static HEADER: OnceLock<Regex> = OnceLock::new();
    HEADER.get_or_init(|| Regex::new(r"^\s*(?:\[([^\]]*)\]\s*)?([A-Za-z0-9_.-]{1,80})\s*:\s*(.*)$").unwrap())
}

const KNOWN_CHANNELS: [&str; 5] = ["global", "local", "party", "org", "organization"];

/// Printable ASCII only, trimmed (the decoder's character set).
pub fn ascii(text: &str) -> String {
    text.chars().filter(|c| (32..=126).contains(&(*c as u32))).collect::<String>().trim().to_string()
}

/// difflib.SequenceMatcher(None, a, b, autojunk=False).ratio()
pub fn ratio(a: &str, b: &str) -> f64 {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.is_empty() && b.is_empty() {
        return 1.0;
    }
    let mut b2j: HashMap<char, Vec<usize>> = HashMap::new();
    for (j, c) in b.iter().enumerate() {
        b2j.entry(*c).or_default().push(j);
    }
    let mut matches = 0usize;
    let mut queue = vec![(0usize, a.len(), 0usize, b.len())];
    while let Some((alo, ahi, blo, bhi)) = queue.pop() {
        // find_longest_match: earliest longest block in a, then earliest in b.
        let (mut best_i, mut best_j, mut best_size) = (alo, blo, 0usize);
        let mut previous: HashMap<usize, usize> = HashMap::new();
        for i in alo..ahi {
            let mut current: HashMap<usize, usize> = HashMap::new();
            if let Some(indices) = b2j.get(&a[i]) {
                for &j in indices {
                    if j < blo {
                        continue;
                    }
                    if j >= bhi {
                        break;
                    }
                    let k = if j > 0 { previous.get(&(j - 1)).copied().unwrap_or(0) } else { 0 } + 1;
                    current.insert(j, k);
                    if k > best_size {
                        best_i = i + 1 - k;
                        best_j = j + 1 - k;
                        best_size = k;
                    }
                }
            }
            previous = current;
        }
        if best_size > 0 {
            matches += best_size;
            if alo < best_i && blo < best_j {
                queue.push((alo, best_i, blo, best_j));
            }
            if best_i + best_size < ahi && best_j + best_size < bhi {
                queue.push((best_i + best_size, ahi, best_j + best_size, bhi));
            }
        }
    }
    2.0 * matches as f64 / (a.len() + b.len()) as f64
}

fn squash(text: &str) -> String {
    text.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A long header must not make two short remarks (yes -> no) look identical.
pub fn same_text(a: &str, b: &str) -> bool {
    let (left, right) = (header().captures(a), header().captures(b));
    if left.is_some() != right.is_some() {
        return false;
    }
    let (mut a, mut b) = (a.to_string(), b.to_string());
    let headed = left.is_some();
    if let (Some(l), Some(r)) = (&left, &right) {
        let group = |c: &regex::Captures, i: usize| c.get(i).map_or("", |m| m.as_str()).to_string();
        let (ca, cb) = (group(l, 1).to_lowercase(), group(r, 1).to_lowercase());
        let (ha, hb) = (group(l, 2).to_lowercase(), group(r, 2).to_lowercase());
        let handle_same = ha == hb || (ha.len().min(hb.len()) >= 5 && ratio(&ha, &hb) >= 0.88);
        if !handle_same || (KNOWN_CHANNELS.contains(&ca.as_str()) && KNOWN_CHANNELS.contains(&cb.as_str()) && ca != cb) {
            return false;
        }
        a = group(l, 3);
        b = group(r, 3);
    }
    let (mut a, mut b) = (squash(&a), squash(&b));
    if headed && a.len().min(b.len()) >= 4 {
        let strip = |s: &str| s.chars().filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit()).collect::<String>();
        a = strip(&a);
        b = strip(&b);
    }
    if a.len().min(b.len()) < 4 {
        return a == b;
    }
    ratio(&a, &b) >= 0.80
}

/// Word Ninja's frequency-ordered English word list (MIT, see data/wordninja-LICENSE.txt).
const WORDS: &str = include_str!("../data/wordninja_words.txt");
const MIN_GLUED_LENGTH: usize = 10;

struct Splitter {
    /// Word -> position in the frequency-ordered list.
    rank: std::collections::HashMap<&'static str, usize>,
    model: wordninja::LanguageModel<'static>,
}

/// Star Citizen names and chat shorthand missing from the English list. They are
/// words for the splitter too, so "waitingatlorville" becomes "waiting at lorville".
const GAME_WORDS: &[&str] = &[
    "lorville", "microtech", "arccorp", "orison", "babbage", "stanton", "hurston", "crusader", "pyro", "nyx", "olisar", "everus", "tressler",
    "baijini", "seraphim", "cellin", "daymar", "yela", "aberdeen", "arial", "magda", "lyria", "wala", "calliope", "clio", "euterpe", "grimhex",
    "ruin", "checkmate", "orbituary", "klescher", "quantanium", "quantainium", "hadanite", "aphorite", "dolivine", "janalite", "bexalite",
    "taranite", "laranite", "agricium", "aegis", "anvil", "drake", "misc", "origin", "esperia", "gatac", "argo", "aopoa", "banu", "tevarin",
    "vanduul", "xian", "polaris", "idris", "javelin", "hammerhead", "carrack", "cutlass", "avenger", "gladius", "sabre", "vanguard",
    "retaliator", "redeemer", "corsair", "constellation", "freelancer", "starfarer", "caterpillar", "reclaimer", "vulture", "prospector",
    "terrapin", "valkyrie", "perseus", "kraken", "ursa", "nursa", "medpen", "multitool", "aurora", "mustang", "pisces", "nomad", "zeus",
    "auec", "uec", "uex", "scu", "tbh", "imo", "idk", "afk", "brb", "pvp", "pve", "wts", "wtb", "lfg", "hmm", "lol", "lmao", "thx", "pls", "plz",
    "spaceport", "dropship", "gunship", "hangar", "bunker", "medbay", "respawn", "salvage",
];

fn splitter() -> &'static Splitter {
    static SPLITTER: OnceLock<Splitter> = OnceLock::new();
    SPLITTER.get_or_init(|| {
        // Word Ninja ranks by position (Zipf). Game and glossary names go after the
        // 3000 most common words: likelier than rare words, never ahead of everyday ones.
        // A game word the list only knows as a rare word ("cutlass" at 64 647) moves up as well,
        // otherwise two commoner words win ("cut lass").
        let mut extra: Vec<&'static str> = GAME_WORDS.to_vec();
        if let Ok(names) = protected().read() {
            let mut names: Vec<&String> = names.iter().filter(|w| !extra.contains(&w.as_str())).collect();
            names.sort();
            extra.extend(names.into_iter().map(|w| &*Box::leak(w.clone().into_boxed_str())));
        }
        let moved: std::collections::HashSet<&'static str> = extra.iter().copied().collect();
        let mut ordered: Vec<&'static str> = WORDS.lines().filter(|w| !w.is_empty()).collect();
        let at = ordered.len().min(3000);
        // Only words beyond the insertion point move; everyday words keep their place.
        let mut position = 0;
        ordered.retain(|w| { position += 1; position <= at || !moved.contains(w) });
        let front: std::collections::HashSet<&'static str> = ordered[..at].iter().copied().collect();
        extra.retain(|w| !front.contains(w));
        ordered.splice(at..at, extra.iter().copied());
        Splitter { rank: ordered.iter().copied().enumerate().map(|(i, w)| (w, i)).collect(), model: wordninja::LanguageModel::new(&ordered) }
    })
}

/// Names that are not English words but must never be split: player handles seen
/// in the chat and the names of the translation glossary (ships, places, ...).
fn protected() -> &'static std::sync::RwLock<std::collections::HashSet<String>> {
    static PROTECTED: OnceLock<std::sync::RwLock<std::collections::HashSet<String>>> = OnceLock::new();
    PROTECTED.get_or_init(Default::default)
}

/// Adds every alphabetic run of `name` (and the name without separators) to the protected set.
pub fn protect(name: &str) {
    let lower = name.to_lowercase();
    let mut pieces: Vec<String> = lower.split(|c: char| !c.is_ascii_alphabetic()).filter(|p| p.len() >= 4).map(str::to_string).collect();
    pieces.push(lower.chars().filter(char::is_ascii_alphabetic).collect());
    if let Ok(mut set) = protected().write() {
        if set.len() < 20_000 {
            set.extend(pieces.into_iter().filter(|p| p.len() >= 4));
        }
    }
}

const SHORT: [&str; 31] = ["to", "of", "in", "is", "it", "on", "at", "be", "we", "he", "my", "me", "do", "go", "no", "so", "up", "us", "or",
                           "an", "as", "if", "am", "by", "hi", "ok", "im", "id", "oh", "ya", "gg"];

/// A piece the splitter may produce. The list also holds rare fragments, so short
/// pieces must be common words; only "a" and "i" may stand alone.
fn solid(piece: &str) -> bool {
    let lower = piece.to_ascii_lowercase();
    let Some(&rank) = splitter().rank.get(lower.as_str()) else { return false };
    match lower.trim_matches('\'').len() {
        0 => false,
        1 => lower == "a" || lower == "i",
        2 => SHORT.contains(&lower.as_str()),
        3 => rank < 5_000,
        4 => rank < 15_000,
        5 => rank < 40_000,
        _ => true,
    }
}

/// A misspelling: one edit (a letter dropped, added, changed, or two swapped)
/// away from a word of the list. This is the only notion of a typo here; there
/// is no correction, such a stretch is simply kept in one piece.
fn near_word(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    if bytes.len() < 6 || !bytes.iter().all(u8::is_ascii_lowercase) {
        return false;
    }
    let known = |candidate: &[u8]| candidate.len() >= 5
        && std::str::from_utf8(candidate).ok().and_then(|w| splitter().rank.get(w)).map_or(false, |rank| *rank < 60_000);
    let mut candidate: Vec<u8> = Vec::with_capacity(bytes.len() + 1);
    for i in 0..=bytes.len() {
        if i < bytes.len() {
            candidate.clear(); // one letter too many
            candidate.extend_from_slice(&bytes[..i]);
            candidate.extend_from_slice(&bytes[i + 1..]);
            if known(&candidate) {
                return true;
            }
            if i + 1 < bytes.len() && bytes[i] != bytes[i + 1] {
                candidate.clear(); // two letters swapped
                candidate.extend_from_slice(bytes);
                candidate.swap(i, i + 1);
                if known(&candidate) {
                    return true;
                }
            }
        }
        for letter in b'a'..=b'z' {
            candidate.clear(); // one letter missing
            candidate.extend_from_slice(&bytes[..i]);
            candidate.push(letter);
            candidate.extend_from_slice(&bytes[i..]);
            if known(&candidate) {
                return true;
            }
            if i < bytes.len() && letter != bytes[i] {
                candidate.clear(); // one letter wrong
                candidate.extend_from_slice(bytes);
                candidate[i] = letter;
                if known(&candidate) {
                    return true;
                }
            }
        }
    }
    false
}

fn sound(pieces: &[String], letters: usize) -> bool {
    !pieces.is_empty() && pieces.iter().all(|p| solid(p)) && letters * 2 >= pieces.len() * 5 // average of at least 2.5 letters
}

/// Word Ninja's split of `part` if it consists of real words. Its list also has
/// fragments and abbreviations ("seeyou", "misl"); when they spoil the result the
/// same cheapest-split search is repeated with solid words only.
fn pieces_of(part: &str) -> Vec<String> {
    let pieces: Vec<String> = splitter().model.split(part).into_iter().map(|p| p.into_owned()).collect();
    if sound(&pieces, part.len()) || !part.bytes().all(|b| b.is_ascii_alphabetic()) {
        return pieces;
    }
    let n = part.len();
    let scale = (splitter().rank.len() as f64).ln();
    let mut cost = vec![f64::INFINITY; n + 1];
    let mut step = vec![0usize; n + 1];
    cost[0] = 0.0;
    for end in 1..=n {
        for length in 1..=end.min(24) {
            let start = end - length;
            let piece = &part[start..end];
            if cost[start].is_finite() && solid(piece) {
                let rank = splitter().rank[piece.to_ascii_lowercase().as_str()];
                let total = cost[start] + ((rank + 1) as f64 * scale).ln();
                if total < cost[end] {
                    cost[end] = total;
                    step[end] = length;
                }
            }
        }
    }
    if !cost[n].is_finite() {
        return pieces;
    }
    let mut strict = Vec::new();
    let mut end = n;
    while end > 0 {
        strict.push(part[end - step[end]..end].to_string());
        end -= step[end];
    }
    strict.reverse();
    strict
}

/// Splits one alphabetic run. `min_length` is ten for a word standing alone.
/// `open_start`/`open_end`: the run touches a digit there, so a one-letter
/// leftover ("x" in "myx1") is allowed at that end.
///
/// There is no spelling correction. When the whole run does not come apart into
/// real words, one unknown stretch (a typo, slang, a name) is kept as it is and
/// the words before and after it are still separated: "butiwannaearnmywikky"
/// becomes "but i wanna earn my wikky".
fn split_run(run: &str, min_length: usize, open_start: bool, open_end: bool) -> Option<Vec<String>> {
    let n = run.len();
    let lower = run.to_ascii_lowercase();
    // Keyboard mashing and laughter ("aaaaaaaaaa", "lolololol") are not glued words.
    let mut letters: Vec<u8> = lower.bytes().filter(u8::is_ascii_alphabetic).collect();
    letters.sort_unstable();
    letters.dedup();
    if n < min_length || letters.len() < 5 || splitter().rank.contains_key(lower.as_str())
        || protected().read().map_or(false, |set| set.contains(&lower)) {
        return None;
    }
    // One misspelt word ("consistant", "contruction") is not two words ("consist ant").
    if near_word(run) {
        return None;
    }
    let whole = pieces_of(run);
    if whole.len() >= 2 && sound(&whole, n) {
        return Some(whole);
    }
    // The word next to the unknown stretch must be long or very common, otherwise
    // the split would bite letters off the unknown word ("mis" + "labled").
    let anchor = |piece: &String| piece.len() >= 4 || splitter().rank.get(piece.to_ascii_lowercase().as_str()).map_or(false, |r| *r < 3_000);
    let mut prefix: Vec<Option<Vec<String>>> = vec![None; n + 1];
    let mut suffix: Vec<Option<Vec<String>>> = vec![None; n + 1];
    prefix[0] = Some(Vec::new());
    suffix[n] = Some(Vec::new());
    for i in 2..n {
        if !run.is_char_boundary(i) {
            continue;
        }
        let head = pieces_of(&run[..i]);
        if sound(&head, i) && head.last().map_or(false, anchor) {
            prefix[i] = Some(head);
        }
        let tail = pieces_of(&run[i..]);
        if sound(&tail, n - i) && tail.first().map_or(false, anchor) {
            suffix[i] = Some(tail);
        }
    }
    let mut best: Option<(usize, usize, Vec<String>)> = None; // unknown letters, words, result
    let mut near_cache: std::collections::HashMap<(usize, usize), bool> = std::collections::HashMap::new();
    for i in 0..n {
        let Some(head) = &prefix[i] else { continue };
        for j in i + 1..=n {
            let Some(tail) = &suffix[j] else { continue };
            if head.is_empty() && tail.is_empty() {
                continue;
            }
            let gap = j - i;
            let minimum = if (i == 0 && open_start) || (j == n && open_end) { 1 } else { 3 };
            let covered = n - gap;
            // The known words must carry the split: more known than unknown letters,
            // and either two words or one long one.
            let words = head.len() + tail.len();
            if gap < minimum || (words < 2 && covered < 5) {
                continue;
            }
            // A misspelt word in the middle counts as a word ("secret llocation"), not as unknown letters.
            // Two glued real words ("canyou") are not a misspelling of a third ("canyon").
            let near = gap >= 7 && *near_cache.entry((i, j)).or_insert_with(|| {
                let inner = pieces_of(&run[i..j]);
                near_word(&run[i..j]) && !(inner.len() >= 2 && sound(&inner, gap))
            });
            if !near && covered < gap {
                continue;
            }
            // Among misspellings the longest stretch wins: "secret llocation", not "secretl location".
            let (gap, words) = if near { (0, words * 100 + (n - gap)) } else { (gap, words * 100) };
            if best.as_ref().map_or(true, |b| (gap, words) < (b.0, b.1)) {
                let mut result = head.clone();
                result.push(run[i..j].to_string());
                result.extend(tail.iter().cloned());
                best = Some((gap, words, result));
            }
        }
    }
    best.map(|b| b.2)
}

#[derive(PartialEq)]
enum Kind {
    Letters,
    Digits,
    Other,
}

/// The recogniser often drops the gaps between words ("sayingidwant") and after
/// punctuation ("iappreciateit,butiwanna"). Each space-separated chunk with ten
/// or more letters is taken apart at punctuation and digits, its letter runs
/// are split into words (see `split_run`), and the missing spaces are put back.
/// Handles (@name, names with an underscore, names seen in chat) and links are
/// left alone.
pub fn split_glued(text: &str) -> String {
    if text.len() < MIN_GLUED_LENGTH {
        return text.to_string();
    }
    let mut out: Vec<String> = Vec::new();
    for chunk in text.split(' ') {
        let letters = chunk.bytes().filter(u8::is_ascii_alphabetic).count();
        let lower = chunk.to_ascii_lowercase();
        if letters < MIN_GLUED_LENGTH || !chunk.is_ascii() || chunk.contains('_') || chunk.contains('@') || chunk.ends_with(':')
            || lower.contains("://") || lower.contains("www.") || lower.contains(".com") || lower.contains(".net") || lower.contains(".org") {
            out.push(chunk.to_string());
            continue;
        }
        // Segments: letter runs (an apostrophe inside a word belongs to it), digit runs, everything else.
        let bytes = chunk.as_bytes();
        let kind = |index: usize| {
            let b = bytes[index];
            if b.is_ascii_alphabetic() || (b == b'\'' && index > 0 && index + 1 < bytes.len() && bytes[index - 1].is_ascii_alphabetic() && bytes[index + 1].is_ascii_alphabetic()) {
                Kind::Letters
            } else if b.is_ascii_digit() {
                Kind::Digits
            } else {
                Kind::Other
            }
        };
        let mut segments: Vec<(Kind, &str)> = Vec::new();
        let mut start = 0;
        for index in 1..=bytes.len() {
            if index == bytes.len() || kind(index) != kind(start) || kind(start) == Kind::Other {
                segments.push((kind(start), &chunk[start..index]));
                start = index;
            }
        }
        let runs = segments.iter().filter(|s| s.0 == Kind::Letters).count();
        // A lone word needs ten letters; inside an obviously glued chunk shorter runs are split too.
        let minimum = if runs == 1 { MIN_GLUED_LENGTH } else { 7 };
        let split: Vec<Option<Vec<String>>> = (0..segments.len()).map(|k| {
            if segments[k].0 != Kind::Letters {
                return None;
            }
            let digit = |s: Option<&(Kind, &str)>| s.map_or(false, |s| s.0 == Kind::Digits);
            split_run(segments[k].1, minimum, k > 0 && digit(segments.get(k - 1)), digit(segments.get(k + 1)))
        }).collect();
        let mut rebuilt = String::new();
        for (k, (segment_kind, value)) in segments.iter().enumerate() {
            if k > 0 {
                let (previous_kind, previous) = (&segments[k - 1].0, segments[k - 1].1);
                let word_like = *segment_kind != Kind::Other;
                // A space is missing after sentence punctuation that is followed by a word.
                // A full stop or colon only counts between two real words ("e.g.", "3:1", ":/").
                let after_mark = *previous_kind == Kind::Other && word_like && match previous {
                    "," | ";" | "!" | "?" => true,
                    "." | ":" => *segment_kind == Kind::Letters && value.len() >= 3
                        && (0..k - 1).rev().find(|p| segments[*p].0 != Kind::Other || !matches!(segments[*p].1, "." | ":"))
                            .map_or(false, |p| segments[p].0 == Kind::Letters && segments[p].1.len() >= 3),
                    _ => false,
                };
                // Between a number and a run that was split; a one or two letter leftover stays attached ("x1").
                let attached = |pieces: &Option<Vec<String>>, first: bool| pieces.as_ref().map_or(true, |p| {
                    if first { p.first().map_or(true, |w| w.len() <= 2 && !solid(w)) } else { p.last().map_or(true, |w| w.len() <= 2 && !solid(w)) }
                });
                let number_edge = (*previous_kind == Kind::Digits && *segment_kind == Kind::Letters && !attached(&split[k], true))
                    || (*previous_kind == Kind::Letters && *segment_kind == Kind::Digits && !attached(&split[k - 1], false));
                if after_mark || number_edge {
                    rebuilt.push(' ');
                }
            }
            match &split[k] {
                Some(pieces) => rebuilt.push_str(&pieces.join(" ").replace(" '", "'")),
                None => rebuilt.push_str(value),
            }
        }
        out.push(rebuilt);
    }
    out.join(" ")
}
/// The game font's square brackets are often read as I, 1, t, ) or i
/// ("[GLOBAL]" -> "IGLOBAL1", "[GLOBAL)"). Without its label a header line is
/// taken for a continuation of the previous speaker, so bracket look-alikes are
/// accepted. Returns the line as "[Channel] handle: body", or None.
/// Mirrors `recover_label` in ocr/geometry.py.
fn recover_label(text: &str) -> Option<String> {
    const OPEN: &str = r"[\[\(\{<|IiltTLU!]";
    const CLOSE: &str = r"[\]\)\}>|Iil1!Y]";
    const HANDLE: &str = r"([A-Za-z0-9_.-]{1,80})\s*:\s*(.*)$";
    const CHANNEL: &str = r"(GL[O0]BAL|L[O0]CAL|PARTY|[O0]RGANIZATI[O0]N|[O0]RG)";
    static SPACED: OnceLock<Regex> = OnceLock::new();
    static GLUED: OnceLock<Regex> = OnceLock::new();
    static UNKNOWN: OnceLock<Regex> = OnceLock::new();
    let name = |raw: &str| {
        let upper = raw.to_uppercase().replace('0', "O");
        format!("{}{}", &upper[..1], upper[1..].to_lowercase())
    };
    // A known channel name with a bracket (look-alike) on at least one side and a
    // space after it. A plain "Global chat: ..." body line is left alone.
    let spaced = SPACED.get_or_init(|| Regex::new(&format!(r"(?i)^\s*(?:{OPEN}{CHANNEL}{CLOSE}?|{CHANNEL}{CLOSE})\s+{HANDLE}")).unwrap());
    if let Some(c) = spaced.captures(text) {
        let channel = c.get(1).or(c.get(2)).map_or("", |m| m.as_str());
        return Some(format!("[{}] {}: {}", name(channel), &c[3], &c[4]));
    }
    // Glued to the handle: split only at an unmistakable closing bracket, so the
    // first letter of a handle is never cut off.
    let glued = GLUED.get_or_init(|| Regex::new(&format!(r"(?i)^\s*{OPEN}?{CHANNEL}[\]\)\}}>1]{HANDLE}")).unwrap());
    if let Some(c) = glued.captures(text) {
        return Some(format!("[{}] {}: {}", name(&c[1]), &c[2], &c[3]));
    }
    // Unknown channel (e.g. Korean read as garbage): a real bracket on one side,
    // or an upper-case word between two bracket look-alikes.
    let unknown = UNKNOWN.get_or_init(|| Regex::new(&format!(
        r"^\s*(?:[\[\(\{{][^\s\[\]\(\)\{{\}}]{{0,12}}{CLOSE}?|[^\s\[\]\(\)\{{\}}]{{0,12}}[\]\)\}}]|[IiltTLU|!][A-Z0-9]{{3,12}}[Iil1!Y|])\s+{HANDLE}")).unwrap());
    unknown.captures(text).map(|c| format!("[] {}: {}", &c[1], &c[2]))
}

/// Header normalisation, then glued-word splitting of the message body. The
/// speaker's handle is never split and is remembered as a protected name.
pub fn normalized_text(text: &str) -> String {
    let normal = normalize_header(text);
    match header().captures(&normal) {
        Some(c) => {
            protect(&c[2]);
            format!("[{}] {}: {}", c.get(1).map_or("", |m| m.as_str()), &c[2], split_glued(&c[3]))
        }
        None => split_glued(&normal),
    }
}

fn normalize_header(text: &str) -> String {
    static DETACHED: OnceLock<Regex> = OnceLock::new();
    static ISOLATED: OnceLock<Regex> = OnceLock::new();
    let format = |c: &regex::Captures| {
        // Non-English channel text cannot be recognized by the English decoder.
        // Do not turn its ASCII hallucinations into channel IDs.
        let channel = c.get(1).map_or("", |m| m.as_str());
        let channel = if KNOWN_CHANNELS.contains(&channel.to_lowercase().as_str()) { channel } else { "" };
        format!("[{}] {}: {}", channel, &c[2], &c[3])
    };
    if let Some(c) = header().captures(text) {
        return format(&c);
    }
    if let Some(recovered) = recover_label(text) {
        return recovered;
    }
    if text.starts_with('[') || text.starts_with(']') {
        // The English decoder can lose the closing bracket of a Korean channel.
        // Recover a leading handle: boundary, never join it to the previous
        // speaker's continuation line.
        let candidate = match text.split_once(']') {
            Some((_, rest)) => rest.to_string(),
            None => text.trim_start_matches('[').to_string(),
        };
        // A detached dot after the channel is common in the small model.
        let detached = DETACHED.get_or_init(|| Regex::new(r"^\s*[.,;|]+\s+").unwrap());
        let candidate = detached.replace(&candidate, "").to_string();
        if let Some(c) = header().captures(candidate.trim_start()) {
            return format(&c);
        }
    }
    // A Korean channel can be read as a short fragment such as 'IL,' with the
    // brackets lost. Only for a body-less "ID:" header, split the fragment at
    // a separator that cannot be part of a valid handle.
    let isolated = ISOLATED.get_or_init(|| Regex::new(r"^\s*[A-Za-z\[\]|]{1,6}[,;|]\s*([A-Za-z0-9_.-]{2,80})\s*:\s*$").unwrap());
    if let Some(c) = isolated.captures(text) {
        let candidate = format!("{}:", &c[1]);
        if let Some(c) = header().captures(&candidate) {
            return format(&c);
        }
    }
    text.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ratio_matches_difflib() {
        assert!((ratio("abcd", "bcde") - 0.75).abs() < 1e-12);
        assert!((ratio("bobinhed", "bobinned") - 0.875).abs() < 1e-12);
        assert!((ratio("hello world", "hallo wurld") - 9.0 * 2.0 / 22.0).abs() < 1e-12);
        assert_eq!(ratio("", ""), 1.0);
    }

    #[test]
    fn normalizes_headers() {
        assert_eq!(normalized_text("[Global] Pilot: Hello"), "[Global] Pilot: Hello");
        assert_eq!(normalized_text("[IL] Pilot: Hello"), "[] Pilot: Hello");
        assert_eq!(normalized_text("[] . Pilot: Hello"), "[] Pilot: Hello");
        assert_eq!(normalized_text("[IL . Pilot: Hello"), "[IL . Pilot: Hello");
        assert_eq!(normalized_text("IL, Pilot:"), "[] Pilot: ");
        assert_eq!(normalized_text("just a continuation"), "just a continuation");
    }

    #[test]
    fn recovers_misread_channel_brackets() {
        for (read, expected) in [
            ("IGLOBAL1 Apostle_Z:", "[Global] Apostle_Z: "),
            ("[GLOBAL1 shadowxx6B: the lob is dope", "[Global] shadowxx6B: the lob is dope"),
            ("[GLOBAL) Col_Stavrouski:", "[Global] Col_Stavrouski: "),
            ("tGLOBALi lamSnowww: not a dropship", "[Global] lamSnowww: not a dropship"),
            ("[GLOBAL1Tsuya_Arcanys: suicide", "[Global] Tsuya_Arcanys: suicide"),
            ("UGLOBALY Bob: x", "[Global] Bob: x"),
            ("[GLoBAL1 Bob: x", "[Global] Bob: x"),
            ("GLOBAL1 Bob: x", "[Global] Bob: x"),
            ("[GLOBAL IamSnowww: hi", "[Global] IamSnowww: hi"),
            ("IPARTY1 Medic: on my way", "[Party] Medic: on my way"),
            ("[22] Ekim420:", "[] Ekim420: "),
            ("(2) Bo_Nyx: its all the same tbh", "[] Bo_Nyx: its all the same tbh"),
            ("[Global] Pilot: Hello", "[Global] Pilot: Hello"),
            // Body lines must stay continuations.
            ("hmm im stuck in the apartment on new babage and can", "hmm im stuck in the apartment on new babage and can"),
            ("@meta, they said its mislabled on the website", "@meta, they said its mislabled on the website"),
            ("I think Bob: is right", "I think Bob: is right"),
            ("LOL Bob: nice", "LOL Bob: nice"),
            ("the ratio is 3: 1 here", "the ratio is 3: 1 here"),
            ("Global chat: is broken", "Global chat: is broken"),
        ] {
            assert_eq!(normalized_text(read), expected, "{read}");
        }
    }

    #[test]
    fn splits_glued_words_but_not_names() {
        protect("Caterpillar Black");
        for (read, expected) in [
            ("hey imnotsayingidwantheroin but", "hey im not saying id want heroin but"),
            ("thehealthbenefits are real", "the health benefits are real"),
            ("Bringsuppliestothelandingpad please", "Bring supplies to the landing pad please"),
            ("(noreasontobehere)", "(no reason to be here)"),
            // Real words, short words, identifiers and protected names stay as they are.
            ("understanding the international situation", "understanding the international situation"),
            ("ifihad something", "ifihad something"),
            ("ask @shadowwalker or Tsuya_Arcanys about win32intel", "ask @shadowwalker or Tsuya_Arcanys about win32intel"),
            ("my caterpillarblack is ready", "my caterpillarblack is ready"),
            ("zzxqkvwpfjh", "zzxqkvwpfjh"),
            ("aaaaaaaaaaaaaaa lolololololol hahahahahaha", "aaaaaaaaaaaaaaa lolololololol hahahahahaha"),
            ("waitingatlorville", "waiting at lorville"),
            ("sellingquantanium now", "selling quantanium now"),
            ("notadropshipaccordingto CIG", "not a dropship according to CIG"),
            // Currency and the UEX site are words of their own, in any letter case.
            ("IneedaaUEC", "I need a aUEC"),
            ("sellingfortenmillionaUEC", "selling for ten million aUEC"),
            ("checkthepriceonUEX", "check the price on UEX"),
            ("paying in aUEC or UEC, see UEX", "paying in aUEC or UEC, see UEX"),
            // Punctuation and digits are word boundaries too; the missing spaces come back.
            ("iappreciateit,butiwannaearnmywikky", "i appreciate it, but i wanna earn my wikky"),
            ("money,salvageisgreat", "money, salvage is great"),
            ("sellingfor2millionaUEC", "selling for 2 million aUEC"),
            ("apparentlymyx1isverymurder-hobp-y", "apparently my x1 is very murder-hobp-y"),
            ("you'lljustlosethem outright", "you'll just lose them outright"),
            ("okieethankyou!!soundsfun", "okiee thankyou!! sounds fun"),
            // An unknown stretch (typo, slang, name) stays whole; the words around it are still separated.
            ("im mining in some dark secretllocation", "im mining in some dark secret llocation"),
            ("theironclads are 41", "the ironclads are 41"),
            // One misspelt word is not two words.
            ("salvage is more consistant", "salvage is more consistant"),
            ("if its contruction rubble", "if its contruction rubble"),
            // Game words win over commoner fragments; "Handle:" inside a merged line is not touched.
            ("in mystartercutlass, wanna", "in my starter cutlass, wanna"),
            ("and accessyourhanger", "and access your hanger"),
            ("guysD [GLOBAL] Yorikazuki: components", "guysD [GLOBAL] Yorikazuki: components"),
            ("see https://robertsspaceindustries.com/pledge", "see https://robertsspaceindustries.com/pledge"),
        ] {
            assert_eq!(split_glued(read), expected, "{read}");
        }
        // The body is split, the handle is not; the handle becomes a protected name.
        assert_eq!(normalized_text("[Global] Shadowwalker: thanksforthehelp guys"), "[Global] Shadowwalker: thanks for the help guys");
        assert_eq!(split_glued("thanks shadowwalker"), "thanks shadowwalker");
    }

    #[test]
    fn compares_remarks() {
        assert!(same_text("[Global] Pilot: yes", "[Global] Pilot: yes"));
        assert!(!same_text("[Global] Pilot: yes", "[Global] Pilot: no"));
        assert!(!same_text("[Global] PilotA: hello there", "[Global] PilotB: hello there"));
        assert!(same_text("[Global] Pilot: Meet me at the spaceport", "[Global] Pilot: Meet me at the spacepart"));
        assert!(!same_text("[Global] Pilot: hello", "hello"));
    }
}
