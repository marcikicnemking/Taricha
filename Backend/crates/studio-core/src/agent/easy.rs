//! Simple requests, understood without an AI: "add a red ball with a radius of
//! 1 m on the cube", "move the lamp 2 m up and make it blue", "set box length
//! to 50 cm". On a laptop that is at once instead of 5 to 10 seconds. Every
//! word has to make sense here, or the AI reads it. What comes out is the same
//! block an AI would write, checked and shown the same way.

use super::{name_in, COLORS};
use regex::Regex;
use std::sync::LazyLock;

const NUMBER: &str = r"-?\d*\.?\d+\s*(?:mm|cm|m|km|inch|in|ft|foot|deg)?";
const ON: &str = r"on top of|on|next to|beside|above|over|under|below|behind|in front of|left of|right of";
const WAY: &str = r"right|left|up|down|backwards?|back|front|forwards?";

fn re(pattern: &str) -> Regex {
    let p = pattern.replace("{N}", NUMBER).replace("{ON}", ON).replace("{WAY}", WAY);
    Regex::new(&format!("(?i)^(?:{p})")).expect("a pattern")
}

macro_rules! pattern {
    ($name:ident, $text:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| re(&format!("(?:{})$", $text)));
    };
}

/// The block for what the user typed, or none when it isn't that simple.
pub fn understand(words: &str, sheet: &str, apps: &[&str]) -> Option<String> {
    static POLITE: LazyLock<Regex> = LazyLock::new(|| re(r"(?:please|can you|could you|would you|will you|okay|ok|hey|now|then|and|also)[,\s]+"));
    static AFTER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(?:[,\s]+(?:please|for me|thanks|thank you)|[.!?\s])$").expect("a pattern"));
    static APP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\s+(?:in|into|inside|to)\s+(blender|freecad)\b").expect("a pattern"));
    let mut t = words.trim().to_string();
    if t.len() > 300 || t.contains(['\n', '`']) {
        return None;
    }
    if name_in(&t).is_some() {
        return Some(format!("```act formulas\n{t}\n```"));
    }
    while let Some(m) = POLITE.find(&t) {
        t = t[m.end()..].to_string();
    }
    while let Some(m) = AFTER.find(&t) {
        t = t[..m.start()].to_string();
    }
    let mut app = if let [one] = apps { Some(one.to_string()) } else { None };
    if let Some(m) = APP.captures(&t) {
        app = Some(m[1].to_lowercase()).filter(|a| apps.contains(&a.as_str()));
        app.as_ref()?;
        t = APP.replace(&t, "").to_string();
    }
    let mut out: Vec<(bool, Vec<String>)> = Vec::new();
    for (of_sheet, line) in all(&units(&t), sheet, 0)? {
        match out.last_mut() {
            Some((was, l)) if *was == of_sheet => l.push(line),
            _ => out.push((of_sheet, vec![line])),
        }
    }
    let mut said = String::new();
    for (of_sheet, lines) in out {
        let head = if of_sheet { "formulas".to_string() } else { format!("parts {}", app.as_ref()?) };
        said += &format!("```act {head}\n{}\n```\n", lines.join("\n"));
    }
    Some(said)
}

/// "2 meters" is "2 m".
fn units(text: &str) -> String {
    static WORDS: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
        [("millimet(?:er|re)s?", "mm"), ("centimet(?:er|re)s?", "cm"), ("met(?:er|re)s?", "m"), ("inches", "inch"), ("feet", "ft"), ("degrees?", "deg")]
            .map(|(p, u)| (Regex::new(&format!(r"(?i)(\d)\s*{p}\b")).expect("a pattern"), u)).into()
    });
    WORDS.iter().fold(text.replace('°', " deg"), |t, (p, u)| p.replace_all(&t, format!("$1 {u}")).to_string())
}

/// Whether it is about the sheet, and the line for the block.
type Said = (bool, String);

/// One request, or several joined by "and" or a comma.
fn all(text: &str, sheet: &str, depth: usize) -> Option<Vec<Said>> {
    static AND: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i),\s*(?:and\s+)?(?:then\s+)?|\s(?:and\s+)?then\s+|\sand\s+").expect("a pattern"));
    let text = text.trim();
    if let Some(one) = one(text, sheet) {
        return Some(vec![one]);
    }
    if depth == 6 {
        return None;
    }
    AND.find_iter(text).find_map(|m| {
        let (left, right) = (text[..m.start()].trim(), text[m.end()..].trim());
        let first = one(left, sheet)?;
        // "delete the lamp and the chair", "add a ball and a box".
        let verb = left.split_whitespace().next()?;
        let rest = all(right, sheet, depth + 1).or_else(|| all(&format!("{verb} {right}"), sheet, depth + 1))?;
        Some([vec![first], rest].concat())
    })
}

/// A name as the user says it: without "the", and no sentence.
fn part(said: &str) -> Option<&str> {
    let s = said.trim();
    let low = s.to_lowercase();
    let cut = ["the ", "my "].iter().find(|a| low.starts_with(**a)).map_or(0, |a| a.len());
    let s = s.get(cut..)?.trim().trim_matches(['"', '\'']);
    let first = s.split_whitespace().next()?.to_lowercase();
    let vague = ["a", "an", "all", "every", "everything", "both", "some", "two", "three", "file", "line"].contains(&first.as_str());
    (s.split_whitespace().count() <= 4 && !vague && !s.to_lowercase().contains(" and ") && !s.contains(['=', ','])).then_some(s)
}

/// A line of the sheet as the user says it: "box length" is box_length.
fn line_of(said: &str, sheet: &str) -> Option<String> {
    let want = part(said)?.to_lowercase().replace([' ', '-'], "_");
    sheet.lines().filter_map(name_in).find(|n| n.to_lowercase() == want).map(str::to_string)
}

/// A comma between two digits. "1,5" is one and a half to half of Europe and
/// two numbers to the sheet, so such a wish goes to the AI, which can ask.
/// Every other pattern takes {N}, which has no comma; only `set x to ...` takes
/// whatever the user wrote.
fn comma_number(value: &str) -> bool {
    value.as_bytes().windows(3).any(|w| w[0].is_ascii_digit() && w[1] == b',' && w[2].is_ascii_digit())
}

fn one(t: &str, sheet: &str) -> Option<Said> {
    pattern!(LONG, r"make\s+(.+?)\s+({N})\s+(long|wide|high|tall|thick|deep)");
    pattern!(SET, r"(?:set|change|make|put)\s+(.+?)\s+(?:to|=|be|equal to)\s+(.+)");
    pattern!(SET_SHORT, r"(?:set|make)\s+(.+?)\s+({N})");
    pattern!(DELETE, r"(?:delete|remove|erase)\s+(?:the\s+formula\s+(.+)|(.+))");
    pattern!(ADD, r"(?:add|put|make|create|draw|insert|place|build)\s+(?:a|an|one)\s+(.+)");
    pattern!(MOVE, r"(?:move|shift|slide|push)\s+(.+?)\s+(?:by\s+)?({N})\s+(?:to\s+the\s+)?({WAY})");
    pattern!(MOVE_WAY, r"(?:move|shift|slide|push)\s+(.+?)\s+(?:to\s+the\s+)?({WAY})\s+(?:by\s+)?({N})");
    pattern!(LIFT, r"(raise|lift|lower)\s+(.+?)\s+(?:by\s+)?({N})");
    pattern!(PUT_AT, r"(?:move|put|place)\s+(.+?)\s+(?:to|at)\s+({N}\s*,\s*{N}\s*,\s*{N})");
    pattern!(PUT_ON, r"(?:move|put|place)\s+(.+?)\s+({ON})\s+(.+)");
    pattern!(PAINT, r"(?:make|colou?r|paint|turn|change)\s+(?:the\s+colou?r\s+of\s+)?(.+?)\s+(?:(?:to|into|in)\s+)?(\w+)");
    pattern!(TURN, r"(?:rotate|turn|spin)\s+(.+?)\s+(?:by\s+)?(-?\d*\.?\d+)\s*deg(?:\s+(?:around|about|on|along)\s+(?:the\s+)?([xyz])(?:[\s-]axis)?)?");
    pattern!(SCALE, r"scale\s+(.+?)\s+by\s+(\d*\.?\d+)\s*(?:x|times)?");
    pattern!(TIMES, r"make\s+(.+?)\s+(twice|half|\d*\.?\d+\s*(?:x|times|%))\s*(?:as\s+)?(big|large|bigger|larger|smaller)");
    pattern!(RENAME, r"rename\s+(.+?)\s+(?:to|as)\s+(.+)");
    let change = |name: &str, what: String| Some((false, format!("change {} {what}", part(name)?)));

    if let Some(m) = LONG.captures(t) {
        let of = match m[3].to_lowercase().as_str() { "long" => "length", "wide" => "width", "thick" => "thickness", "deep" => "depth", _ => "height" };
        return Some((true, format!("{} = {}", line_of(&format!("{} {of}", part(&m[1])?), sheet)?, &m[2])));
    }
    if let Some(m) = SET.captures(t).or_else(|| SET_SHORT.captures(t)) {
        if let Some(name) = line_of(&m[1], sheet).filter(|_| !comma_number(&m[2])) {
            return Some((true, format!("{name} = {}", &m[2])));
        }
    }
    if let Some(m) = DELETE.captures(t) {
        return match m.get(1) {
            Some(n) => Some((true, format!("delete {}", line_of(n.as_str(), sheet)?))),
            None => Some((false, format!("delete {}", part(&m[2])?))),
        };
    }
    if let Some(m) = ADD.captures(t) {
        return add(&m[1]).map(|l| (false, l));
    }
    if let Some(m) = MOVE.captures(t) {
        return change(&m[1], format!("move={} {}", &m[3], &m[2]));
    }
    if let Some(m) = MOVE_WAY.captures(t) {
        return change(&m[1], format!("move={} {}", &m[2], &m[3]));
    }
    if let Some(m) = LIFT.captures(t) {
        return change(&m[2], format!("move={} {}", if m[1].eq_ignore_ascii_case("lower") { "down" } else { "up" }, &m[3]));
    }
    if let Some(m) = PUT_AT.captures(t) {
        return change(&m[1], format!("at={}", &m[2]));
    }
    if let Some(m) = PUT_ON.captures(t) {
        return change(&m[1], format!("at={} {}", &m[2], part(&m[3])?));
    }
    if let Some(m) = PAINT.captures(t).filter(|m| is_color(&m[2])) {
        return change(&m[1], format!("color={}", &m[2]));
    }
    if let Some(m) = TURN.captures(t) {
        let by = &m[2];
        let turn = match m.get(3).map(|a| a.as_str().to_lowercase()).as_deref() { Some("x") => format!("{by},0,0"), Some("y") => format!("0,{by},0"), _ => format!("0,0,{by}") };
        return change(&m[1], format!("turn={turn} deg"));
    }
    if let Some(m) = SCALE.captures(t) {
        return change(&m[1], format!("scale={}", &m[2]));
    }
    if let Some(m) = TIMES.captures(t) {
        let (said, how) = (m[2].to_lowercase(), m[3].to_lowercase());
        let n: f64 = said.trim_end_matches(|c: char| !c.is_ascii_digit()).parse().unwrap_or(0.0);
        let by = match (said.as_str(), said.ends_with('%'), how.as_str()) {
            ("twice", ..) => 2.0,
            ("half", ..) => 0.5,
            (_, true, "smaller") => 1.0 - n / 100.0,
            (_, true, "bigger" | "larger") => 1.0 + n / 100.0,
            (_, true, _) => n / 100.0,
            (_, _, "smaller") => 1.0 / n,
            _ => n,
        };
        return if by.is_finite() && by > 0.0 { change(&m[1], format!("scale={by}")) } else { None };
    }
    let m = RENAME.captures(t)?;
    change(&m[1], format!("name={}", m[2].trim().trim_matches(['"', '\''])))
}

fn is_color(word: &str) -> bool {
    COLORS.iter().any(|(n, _)| *n == word.to_lowercase())
}

/// "red ball with a radius of 1 m on the cube": each piece in turn.
fn add(rest: &str) -> Option<String> {
    static FILL: LazyLock<Regex> = LazyLock::new(|| re(r"[,\s]+|(?:with|and|of|having|has|a|an|the|its|in)\b"));
    static PLACE: LazyLock<Regex> = LazyLock::new(|| re(r"({ON})\s+(.+?)(\s+(?:with|called|named|at|and)\s.*)?$"));
    static PIECES: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| {
        [
            ("kind", r"(box|cube|ball|sphere|cylinder|cone|ring|torus|donut)\b"),
            ("name", r"(?:called|named)\s+([\w-]+)"),
            ("size", r"(?:size\s+(?:of\s+)?)?({N}\s*(?:,|x|by)\s*{N}\s*(?:,|x|by)\s*{N})\b"),
            ("at", r"at\s+({N}\s*,\s*{N}\s*,\s*{N})\b"),
            ("r", r"radius\s+(?:of\s+|=\s*)?({N})\b"),
            ("r", r"({N})\s+radius\b"),
            ("d", r"diameter\s+(?:of\s+|=\s*)?({N})\b"),
            ("d", r"({N})\s+diameter\b"),
            ("h", r"height\s+(?:of\s+|=\s*)?({N})\b"),
            ("h", r"({N})\s+(?:high|tall|height)\b"),
            ("thick", r"thickness\s+(?:of\s+|=\s*)?({N})\b"),
            ("size", r"(?:size\s+(?:of\s+)?)?({N})(?:\s+(?:in size|big|large))?(?:\s|$)"),
        ].map(|(k, p)| (k, re(p))).into()
    });
    let (mut s, mut kind, mut name) = (rest.trim(), None, String::new());
    let mut out: Vec<(&str, String)> = Vec::new();
    'next: while !s.is_empty() {
        if let Some(m) = PLACE.captures(s) {
            out.push(("at", format!("{} {}", &m[1], part(&m[2])?)));
            s = m.get(3).map_or("", |r| r.as_str()).trim();
            continue;
        }
        if let Some(m) = FILL.find(s) {
            s = &s[m.end()..];
            continue;
        }
        let word = s.split(|c: char| !c.is_alphanumeric()).next()?;
        if is_color(word) {
            out.push(("color", word.to_lowercase()));
            s = &s[word.len()..];
            continue;
        }
        for (key, p) in PIECES.iter() {
            let Some(m) = p.captures(s) else { continue };
            match *key {
                "kind" if kind.is_some() => return None,
                "kind" => kind = Some(m[1].to_lowercase()),
                "name" => name = format!(" {}", &m[1]),
                k => out.push((k, m[1].to_string())),
            }
            s = &s[m.get(0)?.end()..];
            continue 'next;
        }
        return None;
    }
    let mut keys: Vec<&str> = out.iter().map(|o| o.0).collect();
    keys.sort_unstable();
    let twice = keys.windows(2).any(|w| w[0] == w[1]);
    // "a ball of 1 m" may mean its radius or how wide it is: not for guessing.
    let kind = kind.filter(|k| !twice && (["box", "cube"].contains(&k.as_str()) || !keys.contains(&"size")))?;
    Some(format!("add {kind}{name}{}", out.iter().map(|(k, v)| format!(" {k}={v}")).collect::<String>()))
}
