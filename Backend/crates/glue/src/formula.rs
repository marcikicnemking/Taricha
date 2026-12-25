//! Formulas: one sheet of `name = expression` lines that every app gets in its
//! own language.
//!
//! ```text
//! arm_length = 500 mm
//! angle      = 60 deg
//! reach      = arm_length * cos(angle) in mm   # shown in millimetres
//! weight     = 2 L * steel.density in kg
//! swing      = angle * sin(t * 2)              # t: seconds
//! ```
//!
//! Numbers carry their unit, so adding metres to kilograms is an error here
//! and not a wrong number in the other app. What goes out is in SI units,
//! angles in radians, unless the app works in others.

use crate::{material::material, unit, Dim, NONE};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

const MAX_LINES: usize = 500;
const MAX_DEPTH: usize = 100;
/// Numbers, names and signs in one line: working it out goes that deep.
const MAX_TOKENS: usize = 400;
/// The same through all lines that need each other. More could use up the stack, which ends the app.
const MAX_NESTED: usize = 1000;

#[derive(Debug, Clone, PartialEq)]
enum E {
    /// The value in SI; as it was typed; whether it is an angle.
    Num { si: f64, dim: Dim, typed: Option<(f64, String)>, angle: bool },
    Var(String),
    Neg(Box<E>),
    Op(char, Box<E>, Box<E>),
    Call(&'static str, Vec<E>),
}

/// Name and how many numbers it takes.
const FUNCTIONS: &[(&str, usize)] = &[
    ("sin", 1), ("cos", 1), ("tan", 1), ("asin", 1), ("acos", 1), ("atan", 1), ("atan2", 2), ("sqrt", 1), ("exp", 1),
    ("log", 1), ("log10", 1), ("abs", 1), ("floor", 1), ("ceil", 1), ("min", 2), ("max", 2),
];

/// One line of the sheet, worked out.
#[derive(Debug, Clone, Serialize)]
pub struct Row {
    /// From 1.
    pub line: usize,
    pub name: String,
    /// In `unit`.
    pub value: f64,
    pub unit: String,
    pub si: f64,
    /// A plain number the user (or another app) may change.
    pub input: bool,
    pub angle: bool,
    pub length: bool,
    /// Follows the time.
    pub moves: bool,
    pub error: Option<String>,
}

/*──────────────── Reading ────────────────*/

#[derive(Debug, Clone, PartialEq)]
enum T {
    Num(f64),
    Id(String),
    Sym(char),
}

fn tokens(text: &str) -> Result<Vec<T>, String> {
    let c: Vec<char> = text.chars().collect();
    let (mut i, mut out) = (0, Vec::new());
    while i < c.len() {
        if out.len() == MAX_TOKENS {
            return Err("this formula is too long. Split it over two lines".into());
        }
        let ch = c[i];
        let from = i;
        if ch.is_whitespace() {
            i += 1;
        } else if ch.is_ascii_digit() || (ch == '.' && c.get(i + 1).is_some_and(char::is_ascii_digit)) {
            while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.') {
                i += 1;
            }
            // 1e-3, but not the start of a name as in "2 eV".
            let sign = usize::from(matches!(c.get(i + 1), Some('+' | '-')));
            if matches!(c.get(i), Some('e' | 'E')) && c.get(i + 1 + sign).is_some_and(char::is_ascii_digit) {
                i += 1 + sign;
                while i < c.len() && c[i].is_ascii_digit() {
                    i += 1;
                }
            }
            let n: String = c[from..i].iter().collect();
            out.push(T::Num(n.parse().map_err(|_| format!("{n} isn't a number"))?));
        } else if ch.is_alphabetic() || matches!(ch, '_' | '°' | '%') {
            i += 1;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_' || (c[i] == '.' && c.get(i + 1).is_some_and(|n| n.is_alphabetic() || *n == '_'))) {
                i += 1;
            }
            out.push(T::Id(c[from..i].iter().collect()));
        } else if ch == '*' && c.get(i + 1) == Some(&'*') {
            out.push(T::Sym('^'));
            i += 2;
        } else {
            let sym = match ch {
                '×' | '·' => '*',
                '÷' => '/',
                '−' => '-',
                '+' | '-' | '*' | '/' | '^' | '(' | ')' | ',' => ch,
                _ => return Err(format!("{ch} can't be used here")),
            };
            out.push(T::Sym(sym));
            i += 1;
        }
    }
    Ok(out)
}

struct Parser<'a> {
    t: Vec<T>,
    at: usize,
    depth: usize,
    names: &'a dyn Fn(&str) -> bool,
}

/// A unit such as `kg/m^3` or `W/(m*K)`: factor, offset, powers, as text.
struct Units {
    factor: f64,
    offset: f64,
    dim: Dim,
    text: String,
    angle: bool,
}

fn times(a: Dim, b: Dim, n: f64) -> Dim {
    std::array::from_fn(|i| a[i] + b[i] * n)
}
fn same(a: Dim, b: Dim) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9)
}

impl Parser<'_> {
    fn is(&self, c: char) -> bool {
        self.t.get(self.at) == Some(&T::Sym(c))
    }
    fn take(&mut self, c: char) -> bool {
        let hit = self.is(c);
        self.at += usize::from(hit);
        hit
    }
    fn expect(&mut self, c: char) -> Result<(), String> {
        if self.take(c) { Ok(()) } else { Err(if c == ')' { "a closing bracket is missing".into() } else { format!("a {c} is missing") }) }
    }

    /// One unit with its power, if that is what comes next.
    /// `first`: right after a number, where a name could only be a unit.
    fn unit(&mut self, first: bool) -> Option<Units> {
        let Some(T::Id(name)) = self.t.get(self.at) else { return None };
        if !first && (self.names)(name) {
            return None;
        }
        let u = unit(name)?;
        self.at += 1;
        let (mut power, mut text) = (1.0, u.name.to_string());
        if self.is('^') {
            let minus = self.t.get(self.at + 1) == Some(&T::Sym('-'));
            if let Some(T::Num(n)) = self.t.get(self.at + 1 + usize::from(minus)) {
                power = if minus { -n } else { *n };
                text += &format!("^{power}");
                self.at += 2 + usize::from(minus);
            }
        }
        Some(Units { factor: u.factor.powf(power), offset: if power == 1.0 { u.offset } else { 0.0 }, dim: times(NONE, u.dim, power), text, angle: u.kind == "angle" && power == 1.0 })
    }

    fn units(&mut self, first: bool) -> Option<Units> {
        let mut all = self.unit(first)?;
        loop {
            let from = self.at;
            let Some(sign) = ['*', '/'].into_iter().find(|c| self.take(*c)) else { break };
            let next = if self.take('(') {
                self.units(true).filter(|_| self.take(')')).map(|u| Units { text: format!("({})", u.text), ..u })
            } else {
                self.unit(false)
            };
            let Some(next) = next else {
                self.at = from;
                break;
            };
            let n = if sign == '*' { 1.0 } else { -1.0 };
            all = Units { factor: all.factor * next.factor.powf(n), offset: 0.0, dim: times(all.dim, next.dim, n), text: format!("{}{sign}{}", all.text, next.text), angle: false };
        }
        Some(all)
    }

    fn sum(&mut self) -> Result<E, String> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err("this has too many brackets".into());
        }
        let mut left = self.product()?;
        while let Some(op) = ['+', '-'].into_iter().find(|c| self.take(*c)) {
            left = E::Op(op, Box::new(left), Box::new(self.product()?));
        }
        self.depth -= 1;
        Ok(left)
    }

    fn product(&mut self) -> Result<E, String> {
        let mut left = self.signed()?;
        while let Some(op) = ['*', '/'].into_iter().find(|c| self.take(*c)) {
            left = E::Op(op, Box::new(left), Box::new(self.signed()?));
        }
        Ok(left)
    }

    fn signed(&mut self) -> Result<E, String> {
        let mut minus = false;
        while let Some(op) = ['+', '-'].into_iter().find(|c| self.take(*c)) {
            minus ^= op == '-';
        }
        let e = self.power()?;
        Ok(if minus { E::Neg(Box::new(e)) } else { e })
    }

    fn power(&mut self) -> Result<E, String> {
        let base = self.atom()?;
        if !self.take('^') {
            return Ok(base);
        }
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err("this has too many powers".into());
        }
        let e = E::Op('^', Box::new(base), Box::new(self.signed()?));
        self.depth -= 1;
        Ok(e)
    }

    fn atom(&mut self) -> Result<E, String> {
        let next = self.t.get(self.at).cloned();
        self.at += 1;
        match next {
            Some(T::Num(n)) => Ok(match self.units(true) {
                None => E::Num { si: n, dim: NONE, typed: None, angle: false },
                Some(u) => E::Num { si: (n + u.offset) * u.factor, dim: u.dim, angle: u.angle, typed: Some((n, u.text)) },
            }),
            Some(T::Sym('(')) => {
                let e = self.sum()?;
                self.expect(')')?;
                Ok(e)
            }
            Some(T::Id(name)) if self.is('(') => {
                self.at += 1;
                let mut args = vec![self.sum()?];
                while self.take(',') {
                    args.push(self.sum()?);
                }
                self.expect(')')?;
                call(&name, args)
            }
            Some(T::Id(name)) => Ok(E::Var(name)),
            Some(T::Sym(c)) => Err(format!("a number or name is missing before {c}")),
            None => Err("something is missing at the end".into()),
        }
    }
}

fn call(name: &str, mut args: Vec<E>) -> Result<E, String> {
    let deg = |v: f64| E::Num { si: v.to_radians(), dim: NONE, typed: Some((v, "deg".into())), angle: true };
    let name = match name {
        "ln" => "log",
        "fabs" => "abs",
        "arcsin" => "asin",
        "arccos" => "acos",
        "arctan" => "atan",
        "arctan2" => "atan2",
        "pow" if args.len() == 2 => {
            let to = args.remove(1);
            return Ok(E::Op('^', Box::new(args.remove(0)), Box::new(to)));
        }
        "radians" | "deg2rad" if args.len() == 1 => {
            return Ok(match args.remove(0) {
                E::Num { si, dim, typed: None, .. } if dim == NONE => deg(si),
                e => E::Op('*', Box::new(e), Box::new(deg(1.0))),
            })
        }
        "degrees" | "rad2deg" if args.len() == 1 => return Ok(E::Op('/', Box::new(args.remove(0)), Box::new(deg(1.0)))),
        n => n,
    };
    let (name, takes) = FUNCTIONS.iter().find(|(n, _)| *n == name).ok_or_else(|| format!("{name}() isn't known here"))?;
    if args.len() != *takes {
        return Err(format!("{name}() takes {takes} number{}", if *takes == 1 { "" } else { "s" }));
    }
    Ok(E::Call(name, args))
}

struct Line {
    line: usize,
    name: String,
    parsed: Result<(E, Option<Units>), String>,
}

/// `(before the sign, after it)` of a line with one `=`.
fn halves(line: &str) -> Option<(&str, &str)> {
    let (name, right) = line.split_once('=')?;
    (!right.starts_with('=') && !name.ends_with(['!', '<', '>', '+', '-', '*', '/'])).then_some((name.trim(), right.trim()))
}

fn is_name(s: &str) -> bool {
    !s.is_empty() && !s.starts_with(|c: char| c.is_ascii_digit()) && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn uncommented(line: &str) -> &str {
    line.split('#').next().unwrap_or_default()
}

fn read(text: &str) -> Vec<Line> {
    let found: Vec<(usize, &str)> = text.lines().enumerate().map(|(i, l)| (i + 1, uncommented(l).trim())).filter(|(_, l)| !l.is_empty()).take(MAX_LINES + 1).collect();
    let names: Vec<&str> = found.iter().filter_map(|(_, l)| halves(l)).map(|(n, _)| n).collect();
    let known = |n: &str| names.contains(&n);
    found
        .iter()
        .enumerate()
        .map(|(n, (line, l))| {
            let (name, right) = halves(l).unwrap_or(("", l));
            let parsed = if n == MAX_LINES {
                Err(format!("the sheet takes up to {MAX_LINES} lines: this one and those after it are left out"))
            } else if name.is_empty() {
                Err("write it as name = formula".into())
            } else if !is_name(name) {
                Err(format!("{name} can't be a name: use letters, digits and _"))
            } else if name == "pi" || FUNCTIONS.iter().any(|(f, _)| *f == name) {
                Err(format!("{name} already means something, choose another name"))
            } else if found.iter().any(|(n, o)| n < line && halves(o).is_some_and(|(o, _)| o == name)) {
                Err(format!("{name} is there twice"))
            } else {
                parse(right, &known)
            };
            Line { line: *line, name: name.into(), parsed }
        })
        .collect()
}

fn parse(text: &str, names: &dyn Fn(&str) -> bool) -> Result<(E, Option<Units>), String> {
    let t = tokens(text)?;
    let split = t.iter().rposition(|t| *t == T::Id("in".into()));
    let mut p = Parser { t: t[..split.unwrap_or(t.len())].to_vec(), at: 0, depth: 0, names };
    let e = p.sum()?;
    match p.t.get(p.at) {
        None => {}
        Some(T::Id(n)) => return Err(format!("{n} isn't a unit Taricha knows. To multiply, write *")),
        Some(_) => return Err("a sign is missing or there is a bracket too many".into()),
    }
    let shown = match split {
        None => None,
        Some(at) => {
            let mut p = Parser { t: t[at + 1..].to_vec(), at: 0, depth: 0, names: &|_| false };
            let u = p.units(true).filter(|_| p.at == p.t.len()).ok_or("after \"in\" comes a unit, such as mm")?;
            Some(u)
        }
    };
    Ok((e, shown))
}

/*──────────────── Working out ────────────────*/

type Value = (f64, Dim);

struct Work<'a> {
    lines: &'a [Line],
    t: f64,
    done: HashMap<&'a str, Result<Value, String>>,
    /// Names in the order they can be worked out.
    order: Vec<usize>,
    busy: Vec<&'a str>,
    nested: usize,
}

const GRAVITY: f64 = 9.80665;

impl<'a> Work<'a> {
    fn name(&mut self, name: &str) -> Result<Value, String> {
        if let Some(i) = self.lines.iter().position(|l| l.name == name) {
            return self.line(i).map_err(|e| if e.ends_with("needs itself") { e } else { format!("{name} has a mistake") });
        }
        if let Some((m, p)) = name.split_once('.') {
            let m = material(m).ok_or_else(|| format!("{m} isn't a material Taricha knows"))?;
            return m.property(p).ok_or_else(|| format!("{} has no {p} here", m.name));
        }
        match name {
            "pi" => Ok((std::f64::consts::PI, NONE)),
            "t" => Ok((self.t, [0.0, 0.0, 1.0, 0.0, 0.0])),
            "g0" => Ok((GRAVITY, [1.0, 0.0, -2.0, 0.0, 0.0])),
            _ => Err(format!("{name} isn't there. Add a line {name} = ...")),
        }
    }

    fn line(&mut self, i: usize) -> Result<Value, String> {
        let lines = self.lines;
        let l = &lines[i];
        if let Some(r) = self.done.get(l.name.as_str()) {
            return r.clone();
        }
        if self.busy.contains(&l.name.as_str()) {
            return Err(format!("{} needs itself", l.name));
        }
        if self.busy.len() > MAX_DEPTH {
            return Err("too many formulas depend on each other".into());
        }
        self.busy.push(&l.name);
        let r = match &l.parsed {
            Err(e) => Err(e.clone()),
            Ok((e, shown)) => self.value(e).and_then(|v| match shown {
                Some(u) if !same(u.dim, v.1) => Err(format!("this is in {}, it can't be shown in {}", words(v.1), u.text)),
                _ if !v.0.is_finite() => Err("this has no answer (a division by zero, or a root of a negative number)".into()),
                _ => Ok(v),
            }),
        };
        self.busy.pop();
        self.done.insert(&l.name, r.clone());
        if r.is_ok() {
            self.order.push(i);
        }
        r
    }

    fn value(&mut self, e: &E) -> Result<Value, String> {
        if self.nested == MAX_NESTED {
            return Err("too many formulas depend on each other".into());
        }
        self.nested += 1;
        let r = self.value_of(e);
        self.nested -= 1;
        r
    }

    fn value_of(&mut self, e: &E) -> Result<Value, String> {
        Ok(match e {
            E::Num { si, dim, .. } => (*si, *dim),
            E::Var(n) => self.name(n)?,
            E::Neg(e) => {
                let v = self.value(e)?;
                (-v.0, v.1)
            }
            E::Op(op, a, b) => {
                let (a, b) = (self.value(a)?, self.value(b)?);
                match op {
                    '*' => (a.0 * b.0, times(a.1, b.1, 1.0)),
                    '/' => (a.0 / b.0, times(a.1, b.1, -1.0)),
                    '^' if !same(b.1, NONE) => return Err(format!("a power is a plain number, not {}", words(b.1))),
                    '^' => (a.0.powf(b.0), times(NONE, a.1, b.0)),
                    _ => (if *op == '+' { a.0 + b.0 } else { a.0 - b.0 }, alike(a.1, b.1, if *op == '+' { "added to" } else { "taken from" })?),
                }
            }
            E::Call(f, args) => {
                let v = args.iter().map(|a| self.value(a)).collect::<Result<Vec<_>, _>>()?;
                let (x, dim) = v[0];
                // sin(t * 2): t counts seconds.
                let time = [0.0, 0.0, 1.0, 0.0, 0.0];
                let plain = same(dim, NONE) || (matches!(*f, "sin" | "cos" | "tan") && same(dim, time));
                match *f {
                    "sqrt" => (x.sqrt(), times(NONE, dim, 0.5)),
                    "abs" => (x.abs(), dim),
                    "min" => (x.min(v[1].0), alike(dim, v[1].1, "compared with")?),
                    "max" => (x.max(v[1].0), alike(dim, v[1].1, "compared with")?),
                    "atan2" => {
                        alike(dim, v[1].1, "compared with")?;
                        (x.atan2(v[1].0), NONE)
                    }
                    _ if !plain => return Err(format!("{f}() takes a plain number, not {}", words(dim))),
                    "sin" => (x.sin(), NONE),
                    "cos" => (x.cos(), NONE),
                    "tan" => (x.tan(), NONE),
                    "asin" => (x.asin(), NONE),
                    "acos" => (x.acos(), NONE),
                    "atan" => (x.atan(), NONE),
                    "exp" => (x.exp(), NONE),
                    "log" => (x.ln(), NONE),
                    "log10" => (x.log10(), NONE),
                    "floor" => (x.floor(), NONE),
                    _ => (x.ceil(), NONE),
                }
            }
        })
    }
}

fn alike(a: Dim, b: Dim, verb: &str) -> Result<Dim, String> {
    if same(a, b) { Ok(a) } else { Err(format!("{} can't be {verb} {}", words(b), words(a))) }
}

/// "length", or the base units for something without a name.
fn words(d: Dim) -> String {
    if same(d, NONE) {
        return "a plain number".into();
    }
    crate::UNITS.iter().find(|u| same(u.dim, d)).map(|u| u.kind.to_string()).unwrap_or_else(|| base(d))
}

/// Powers as text: `kg/m^3`.
fn base(d: Dim) -> String {
    let part = |up: bool| {
        d.iter()
            .zip(["m", "kg", "s", "K", "A"])
            .filter(|(n, _)| if up { **n > 1e-9 } else { **n < -1e-9 })
            .map(|(n, u)| if (n.abs() - 1.0).abs() < 1e-9 { u.to_string() } else { format!("{u}^{}", n.abs()) })
            .collect::<Vec<_>>()
    };
    let (up, down) = (part(true).join("*"), part(false));
    let up = if up.is_empty() { "1".to_string() } else { up };
    down.into_iter().fold(up, |all, d| format!("{all}/{d}"))
}

/// A unit that suits the number, when the sheet names none.
fn suits(v: f64, d: Dim, angle: bool, name: &str) -> (f64, String) {
    if angle {
        return (v.to_degrees(), "deg".into());
    }
    if same(d, NONE) {
        return (v, String::new());
    }
    let a = v.abs();
    let energy = ["energy", "work", "heat"].iter().any(|w| name.to_lowercase().contains(w));
    let pick = match crate::UNITS.iter().find(|u| same(u.dim, d)).map(|u| u.kind) {
        Some("length") => if a < 1.0 { "mm" } else { "m" },
        Some("area") => if a < 0.01 { "mm2" } else { "m2" },
        Some("volume") => if a < 1e-6 { "mm3" } else if a < 1e-3 { "cm3" } else { "m3" },
        Some("mass") => if a < 1.0 { "g" } else { "kg" },
        Some("time") => "s",
        Some("force") => if a < 1e4 { "N" } else { "kN" },
        Some("torque" | "energy") => if energy { "J" } else { "Nm" },
        Some("pressure") => if a < 1e4 { "Pa" } else { "MPa" },
        Some("power") => if a < 1e4 { "W" } else { "kW" },
        Some("temperature") => "K",
        Some("voltage") => "V",
        Some("current") => "A",
        Some("resistance") => "ohm",
        _ => return (v, base(d)),
    };
    let u = unit(pick).expect("a unit of the table");
    (v / u.factor - if pick == "K" { 0.0 } else { u.offset }, u.name.into())
}

struct Sheet {
    lines: Vec<Line>,
    values: HashMap<String, Result<Value, String>>,
    order: Vec<usize>,
    /// Of each line: whether it is an angle, and whether it moves.
    kinds: HashMap<String, (bool, bool)>,
}

impl Sheet {
    fn new(text: &str, t: f64) -> Self {
        let lines = read(text);
        let mut w = Work { lines: &lines, t, done: HashMap::new(), order: Vec::new(), busy: Vec::new(), nested: 0 };
        for i in 0..lines.len() {
            let _ = w.line(i);
        }
        let values = w.done.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        let order = w.order;
        let mut sheet = Self { lines, values, order: Vec::new(), kinds: HashMap::new() };
        for i in order {
            // What it needs came before it.
            let (angle, moves) = (sheet.angle(sheet.expr(i)), sheet.moves(sheet.expr(i)));
            sheet.kinds.insert(sheet.lines[i].name.clone(), (angle, moves));
            sheet.order.push(i);
        }
        sheet
    }

    fn expr(&self, i: usize) -> &E {
        &self.lines[i].parsed.as_ref().expect("only lines that worked are in order").0
    }

    /// Whether it is an angle, by how it is made: radians have no unit.
    fn angle(&self, e: &E) -> bool {
        match e {
            E::Num { angle, .. } => *angle,
            E::Var(n) => self.kinds.get(n).is_some_and(|k| k.0),
            E::Neg(e) => self.angle(e),
            E::Op('+' | '-', a, b) => self.angle(a) || self.angle(b),
            E::Op('*', a, b) => self.angle(a) != self.angle(b) && self.plain(a) && self.plain(b),
            E::Op('/', a, b) => self.angle(a) && !self.angle(b) && self.plain(b),
            E::Call(f, args) => matches!(*f, "asin" | "acos" | "atan" | "atan2") || (matches!(*f, "abs" | "min" | "max") && self.angle(&args[0])),
            _ => false,
        }
    }

    fn plain(&self, e: &E) -> bool {
        match e {
            E::Num { dim, .. } => same(*dim, NONE),
            E::Var(n) => n == "pi" || matches!(self.values.get(n), Some(Ok((_, d))) if same(*d, NONE)) || n.ends_with(".poisson"),
            E::Neg(e) => self.plain(e),
            E::Op('^', a, _) => self.plain(a),
            E::Op(_, a, b) => self.plain(a) && self.plain(b),
            E::Call(f, args) => !matches!(*f, "sqrt" | "abs" | "min" | "max") || self.plain(&args[0]),
        }
    }

    fn moves(&self, e: &E) -> bool {
        match e {
            E::Num { .. } => false,
            E::Var(n) => self.kinds.get(n).map_or(n == "t", |k| k.1),
            E::Neg(e) => self.moves(e),
            E::Op(_, a, b) => self.moves(a) || self.moves(b),
            E::Call(_, args) => args.iter().any(|a| self.moves(a)),
        }
    }

    fn rows(&self) -> Vec<Row> {
        self.lines
            .iter()
            .enumerate()
            .map(|(i, l)| {
                let mut row = Row { line: l.line, name: l.name.clone(), value: 0.0, unit: String::new(), si: 0.0, input: false, angle: false, length: false, moves: false, error: None };
                // A second line of the same name has its own mistake, not the first one's value.
                let value = l.parsed.as_ref().map_err(Clone::clone).and_then(|p| self.values[&l.name].clone().map(|v| (p, v)));
                match value {
                    Err(e) => row.error = Some(e),
                    Ok(((e, shown), (v, d))) => {
                        row.si = v;
                        row.angle = self.angle(e);
                        row.length = same(d, [1.0, 0.0, 0.0, 0.0, 0.0]);
                        row.moves = self.moves(e);
                        row.input = typed(e).is_some();
                        debug_assert!(self.order.contains(&i));
                        (row.value, row.unit) = match (shown, typed(e)) {
                            (Some(u), _) => (v / u.factor - u.offset, u.text.clone()),
                            (None, Some((n, u))) => (n, u.to_string()),
                            _ => suits(v, d, row.angle, &l.name),
                        };
                    }
                }
                row
            })
            .collect()
    }

    /// The first mistake, as an error.
    fn good(&self) -> Result<(), String> {
        match self.rows().into_iter().find_map(|r| r.error.map(|e| (r.line, e))) {
            Some((line, e)) => Err(format!("line {line}: {e}")),
            None if self.lines.is_empty() => Err("there are no formulas yet".into()),
            None => Ok(()),
        }
    }
}

/// The number and unit of a line that is only a number.
fn typed(e: &E) -> Option<(f64, &str)> {
    match e {
        E::Num { typed: Some((n, u)), .. } => Some((*n, u)),
        E::Num { si, .. } => Some((*si, "")),
        E::Neg(e) if matches!(**e, E::Num { .. }) => typed(e).map(|(n, u)| (-n, u)),
        _ => None,
    }
}

/// Work out the sheet at `t` seconds.
pub fn work(text: &str, t: f64) -> Vec<Row> {
    Sheet::new(text, t).rows()
}

/// The sheet with other numbers (in SI) for the lines that are only a number.
/// None when nothing changes.
pub fn with_inputs(text: &str, new: &HashMap<String, f64>) -> Option<String> {
    let sheet = Sheet::new(text, 0.0);
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let mut changed = false;
    for l in &sheet.lines {
        let (Some(si), Ok((e, _)), Some(Ok((was, _)))) = (new.get(&l.name), &l.parsed, sheet.values.get(&l.name)) else { continue };
        let Some((_, u)) = typed(e) else { continue };
        // Apps keep some numbers with fewer digits.
        if !si.is_finite() || (si - was).abs() <= 1e-6 * was.abs().max(1e-9) {
            continue;
        }
        let units = tokens(u).ok().and_then(|t| Parser { t, at: 0, depth: 0, names: &|_| false }.units(true));
        let (factor, offset) = units.map(|u| (u.factor, u.offset)).unwrap_or((1.0, 0.0));
        let line = &mut lines[l.line - 1];
        let Some(eq) = line.find('=') else { continue };
        let rest = &line[eq + 1..];
        let end = rest.find(" in ").or_else(|| rest.find('#')).unwrap_or(rest.len());
        let gap = if end < rest.len() && !rest[end..].starts_with(' ') { " " } else { "" };
        let number = short(si / factor - offset);
        *line = format!("{}= {}{gap}{}", &line[..eq], format!("{number} {u}").trim_end(), &rest[end..]);
        changed = true;
    }
    changed.then(|| lines.join("\n") + if text.ends_with('\n') { "\n" } else { "" })
}

/// Seven digits, as much as any app shows.
fn short(v: f64) -> f64 {
    format!("{v:.6e}").parse().unwrap_or(v)
}

/*──────────────── Taking formulas from code ────────────────*/

/// The formulas in a script (Python, Octave, MATLAB, Scilab, OpenSCAD...): each
/// `name = expression` that needs nothing but numbers and the others.
pub fn from_code(text: &str, ending: &str) -> String {
    let comment: &[&str] = match ending {
        "py" => &["#"],
        "m" => &["%", "#"],
        _ => &["//"],
    };
    let mut kept: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        // Scilab's pi is %pi, which is no comment.
        let line = line.replace("%pi", "pi");
        let line = comment.iter().fold(line.as_str(), |l, c| l.split(c).next().unwrap_or_default());
        let Some((name, right)) = halves(line.trim().trim_end_matches(';')) else { continue };
        let name: String = name.chars().map(|c| if matches!(c, '.' | '[' | ']') { '_' } else { c }).collect();
        let name = name.trim_matches('_').to_string();
        let mut right = right.to_string();
        for module in ["math.", "np.", "numpy.", "cmath."] {
            right = right.replace(module, "");
        }
        // A slider of a connection: its number.
        if right.starts_with("control(") {
            right = right.split(',').nth(1).unwrap_or_default().trim().trim_end_matches(')').to_string();
        }
        // In code the only units are the numbers' own.
        let Ok((e, _)) = parse(&right, &|_| true) else { continue };
        if !is_name(&name) || name == "pi" || right.contains(" in ") {
            continue;
        }
        let e = if ending == "scad" { from_degrees(e) } else { e };
        kept.retain(|(n, _)| *n != name); // the last one counts
        kept.push((name, emit(&e, Lang::Sheet, 0, &|n| n.to_string()).unwrap_or_default()));
        if kept.len() == MAX_LINES {
            break;
        }
    }
    // What needs something the sheet doesn't have goes, and then what needs that.
    loop {
        let sheet = kept.iter().map(|(n, e)| format!("{n} = {e}\n")).collect::<String>();
        let bad: Vec<String> = work(&sheet, 0.0).into_iter().filter(|r| r.error.is_some()).map(|r| r.name).collect();
        if bad.is_empty() {
            return sheet;
        }
        kept.retain(|(n, _)| !bad.contains(n));
    }
}

/// A formula or a number the user made in an open app.
#[derive(Debug, Clone, Deserialize)]
pub struct Own {
    pub name: String,
    /// As it is written there, with the names of the others in it.
    pub text: Option<String>,
    /// What the app makes of it, in SI, and the base units: `kg/m^3`.
    pub value: f64,
    #[serde(default)]
    pub unit: String,
}

/// Lines for the sheet, and how many of them are the number in place of the
/// formula. A formula goes along only if Taricha comes to the same result as
/// the app: a sine of degrees there, or something the sheet doesn't have, would
/// be wrong here without anyone seeing it.
pub fn from_app(rows: &[Own], t: f64) -> (String, usize) {
    let one_line = |s: &str| !s.trim().is_empty() && !s.contains(['\n', '\r', '#', '=']);
    let mut kept: Vec<(&Own, bool)> = Vec::new();
    for r in rows.iter().filter(|r| is_name(&r.name) && r.value.is_finite() && !r.unit.contains(['\n', '\r', '#', '='])).take(MAX_LINES) {
        if !kept.iter().any(|(k, _)| k.name == r.name) {
            kept.push((r, r.text.as_deref().is_some_and(one_line)));
        }
    }
    loop {
        let sheet: String = kept
            .iter()
            .map(|(r, own)| match r.text.as_deref() {
                Some(text) if *own => format!("{} = {}\n", r.name, text.trim()),
                // The sheet has no unit such as 1/s, but it can divide by one.
                _ if r.unit.starts_with("1/") => format!("{} = {}{}\n", r.name, short(r.value), r.unit[1..].replace('/', " / 1 ")),
                _ => format!("{}\n", format!("{} = {} {}", r.name, short(r.value), r.unit).trim_end()),
            })
            .collect();
        // A result near zero has fewer digits in an app.
        let bad: Vec<String> = work(&sheet, t).into_iter().zip(&kept).filter(|(w, (r, _))| w.error.is_some() || !(agrees(w.si, r.value) || (w.si - r.value).abs() < 1e-7)).map(|(w, _)| w.name).collect();
        if bad.is_empty() {
            let plain = kept.iter().filter(|(r, own)| !own && r.text.is_some()).count();
            return (sheet, plain);
        }
        // Those that are wrong by themselves; the ones that use them may be right after that.
        let uses = |r: &Own, own: bool| own && r.text.as_deref().unwrap_or_default().split(|c: char| !c.is_ascii_alphanumeric() && c != '_').any(|w| w != r.name && bad.iter().any(|b| b == w));
        let first: Vec<String> = kept.iter().filter(|(r, own)| bad.contains(&r.name) && !uses(r, *own)).map(|(r, _)| r.name.clone()).collect();
        let first = if first.is_empty() { bad.clone() } else { first };
        kept = kept.into_iter().filter(|(r, own)| *own || !first.contains(&r.name)).map(|(r, own)| (r, own && !first.contains(&r.name))).collect();
    }
}

/// OpenSCAD counts angles in degrees.
fn from_degrees(e: E) -> E {
    let deg = || Box::new(E::Num { si: 1f64.to_radians(), dim: NONE, typed: Some((1.0, "deg".into())), angle: true });
    match e {
        E::Call(f, args) => {
            let args: Vec<E> = args.into_iter().map(from_degrees).collect();
            match f {
                "sin" | "cos" | "tan" => E::Call(f, args.into_iter().map(|a| E::Op('*', Box::new(a), deg())).collect()),
                "asin" | "acos" | "atan" | "atan2" => E::Op('/', Box::new(E::Call(f, args)), deg()),
                _ => E::Call(f, args),
            }
        }
        E::Neg(e) => E::Neg(Box::new(from_degrees(*e))),
        E::Op(o, a, b) => E::Op(o, Box::new(from_degrees(*a)), Box::new(from_degrees(*b))),
        e => e,
    }
}

/*──────────────── Writing for the apps ────────────────*/

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Lang {
    /// The sheet itself.
    Sheet,
    Python,
    /// Blender's driver expressions.
    Driver,
    /// A FreeCAD spreadsheet cell.
    FreeCad,
    /// Octave and MATLAB.
    Octave,
    Scilab,
    OpenScad,
    Spice,
    Modelica,
    Tcl,
    Lammps,
    Godot,
    Rust,
    // From here on the results, not the formulas.
    SolidWorks,
    Fusion,
    Lisp,
    Foam,
    CalculiX,
    Table,
}

/// How a tool gets the sheet: the language, the file's ending, and whether the
/// Taricha can run that file in the tool to test it.
pub fn target(tool: &str) -> (Lang, &'static str, bool) {
    match tool {
        "octave" => (Lang::Octave, "m", true),
        "matlab" => (Lang::Octave, "m", false),
        "scilab" => (Lang::Scilab, "sce", true),
        "openscad" => (Lang::OpenScad, "scad", true),
        "ngspice" | "qucs-s" => (Lang::Spice, "inc", false),
        "openmodelica" => (Lang::Modelica, "mos", true),
        "opensees" => (Lang::Tcl, "tcl", true),
        "lammps" => (Lang::Lammps, "lmp", true),
        "godot" => (Lang::Godot, "gd", false),
        "bevy" => (Lang::Rust, "rs", false),
        "solidworks" => (Lang::SolidWorks, "txt", false),
        "fusion360" => (Lang::Fusion, "csv", false),
        "autocad" => (Lang::Lisp, "lsp", false),
        "openfoam" => (Lang::Foam, "inc", false),
        "calculix" => (Lang::CalculiX, "inc", false),
        "python" | "numpy" | "scipy" | "pandas" | "matplotlib" | "sympy" | "scikit-learn" | "pytorch" | "opencv" | "networkx" | "cadquery"
        | "ifcopenshell" | "pytest" | "jupyter" | "cantera" | "sam" | "pypsa" | "openmc" => (Lang::Python, "py", true),
        "blender" | "freecad" | "kicad" | "qgis" | "krita" | "maya" | "natron" | "revit" | "ros2" | "o3de" | "code-aster" | "inkscape" | "scribus" | "gimp"
        | "resolve" | "vscode" | "su2" => (Lang::Python, "py", false),
        _ => (Lang::Table, "csv", false),
    }
}

const WORDS: &[&str] = &[
    "and", "as", "assert", "break", "case", "class", "const", "continue", "def", "del", "do", "elif", "else", "elseif", "end", "enum", "except", "false", "finally",
    "fn", "for", "from", "func", "function", "global", "if", "impl", "import", "in", "is", "lambda", "let", "loop", "match", "mod", "model", "module", "mut", "none",
    "nonlocal", "not", "or", "pass", "pub", "raise", "ref", "return", "self", "signal", "static", "struct", "switch", "then", "trait", "true", "try", "type", "unsafe",
    "use", "var", "when", "where", "while", "with", "yield", "ln", "pow", "print", "math", "time", "frame", "fps", "e", "i", "j",
];

/// A name that means nothing else in the app.
fn safe(name: &str, lang: Lang) -> String {
    let cell = lang == Lang::FreeCad && (unit(name).is_some() || name.len() < 7 && name.ends_with(|c: char| c.is_ascii_digit()) && name.trim_end_matches(|c: char| c.is_ascii_digit()).len() < 3);
    if cell || WORDS.contains(&name.to_lowercase().as_str()) { format!("{name}_") } else { name.to_string() }
}

/// `level`: 0 anything, 1 a term, 2 a factor, 3 something with a sign, 4 a base.
fn emit(e: &E, lang: Lang, level: u8, var: &dyn Fn(&str) -> String) -> Result<String, String> {
    let of = |e: &E, l: u8| emit(e, lang, l, var);
    let (text, mine) = match e {
        E::Num { typed: Some((n, u)), .. } if lang == Lang::Sheet => (format!("{n} {u}"), 4),
        E::Num { si, dim, .. } if lang == Lang::FreeCad && !same(*dim, NONE) => (format!("{si:?} {}", base(*dim)), 2),
        E::Num { si, .. } if lang == Lang::Sheet => (format!("{si}"), 5),
        E::Num { si, .. } => (format!("{si:?}"), 5),
        E::Var(n) => (var(n), 5),
        E::Neg(e) => (format!("-{}", of(e, 3)?), 2),
        E::Op('^', a, b) => match lang {
            Lang::Python | Lang::Tcl | Lang::Spice => (format!("{}**{}", of(a, 5)?, of(b, 5)?), 4),
            Lang::Driver | Lang::OpenScad | Lang::Godot => (format!("pow({}, {})", of(a, 0)?, of(b, 0)?), 5),
            Lang::Rust => (format!("{}.powf({})", of(a, 5)?, of(b, 0)?), 5),
            _ => (format!("{}^{}", of(a, 5)?, of(b, 5)?), 4),
        },
        E::Op(op, a, b) => {
            let l = if matches!(op, '+' | '-') { 0 } else { 1 };
            (format!("{} {op} {}", of(a, l)?, of(b, l + 1)?), l)
        }
        E::Call(f, args) => {
            let mut a = args.iter().map(|a| of(a, 0)).collect::<Result<Vec<_>, _>>()?;
            let trig = matches!(*f, "sin" | "cos" | "tan");
            let arc = matches!(*f, "asin" | "acos" | "atan" | "atan2");
            let scad = lang == Lang::OpenScad;
            if trig && (scad || lang == Lang::FreeCad) {
                a[0] = format!("({}) * {}", a[0], if scad { "180 / PI" } else { "1 rad" });
            }
            let ln10 = std::f64::consts::LN_10;
            let text = match (lang, *f) {
                (Lang::Python, "abs" | "min" | "max") => format!("{f}({})", a.join(", ")),
                (Lang::Python, _) => format!("math.{f}({})", a.join(", ")),
                (Lang::Driver, "log10") => format!("(log({}) / {ln10:?})", a[0]),
                (Lang::Spice, "log" | "log10") => format!("(ln({}) / {:?})", a[0], if *f == "log" { 1.0 } else { ln10 }),
                (Lang::Spice, "atan2") => return Err("ngspice has no atan2()".into()),
                (Lang::Scilab, "atan2") => format!("atan({})", a.join(", ")),
                (Lang::OpenScad, "log") => format!("ln({})", a[0]),
                (Lang::OpenScad, "log10") => format!("log({})", a[0]),
                (Lang::Lammps, "log") => format!("ln({})", a[0]),
                (Lang::Lammps, "log10") => format!("log({})", a[0]),
                (Lang::Lammps, "abs") => format!("sqrt(({})^2)", a[0]),
                // LAMMPS has neither. It is written three times, so many in each other would never end.
                (Lang::Lammps, "min" | "max") if a[0].len() + a[1].len() > 5000 => return Err(format!("LAMMPS has no {f}(), and this formula is too long to write without it")),
                (Lang::Lammps, "min" | "max") => format!("((({0})+({1}){2}sqrt((({0})-({1}))^2))/2)", a[0], a[1], if *f == "max" { '+' } else { '-' }),
                (Lang::Godot, "log10") => format!("(log({}) / {ln10:?})", a[0]),
                (Lang::Rust, _) => {
                    let name = match *f { "log" => "ln", f => f };
                    format!("({}).{name}({})", a[0], a[1..].join(", "))
                }
                _ => format!("{f}({})", a.join(", ")),
            };
            match lang {
                Lang::OpenScad if arc => (format!("({text} * PI / 180)"), 5),
                Lang::FreeCad if arc => (format!("({text} / 1 rad)"), 5),
                _ => (text, 5),
            }
        }
    };
    // Rust reads -1.0.powf() as -(1.0.powf()), as mathematics does.
    Ok(if mine < level { format!("({text})") } else { text })
}

/// A formula with its result, for an app with a live link.
#[derive(Debug, Clone, Serialize)]
pub struct Live {
    pub name: String,
    /// The name it gets in the app.
    pub alias: String,
    pub value: f64,
    /// None for an input, or when the app can't work it out itself.
    pub formula: Option<String>,
    pub angle: bool,
    pub length: bool,
    pub unit: String,
}

/// The sheet for an app that works the formulas out itself, in order.
pub fn live(text: &str, t: f64, lang: Lang) -> Result<Vec<Live>, String> {
    let sheet = Sheet::new(text, t);
    sheet.good()?;
    let rows = sheet.rows();
    let var = |n: &str| constant(&sheet, n, lang).unwrap_or_else(|| if n == "t" && !rows.iter().any(|r| r.name == "t") { "(frame / fps)".into() } else { safe(n, lang) });
    Ok(sheet
        .order
        .iter()
        .map(|&i| {
            let (r, e) = (&rows[i], sheet.expr(i));
            // FreeCAD knows no time: it gets the value of this moment.
            let own = !r.input && !(lang == Lang::FreeCad && r.moves) && lang != Lang::Table;
            let dim = sheet.values[&r.name].as_ref().expect("good").1;
            Live {
                name: r.name.clone(),
                alias: safe(&r.name, lang),
                value: r.si,
                // Blender takes 255 characters.
                formula: if own { emit(e, lang, 0, &var).ok().filter(|f| lang != Lang::Driver || f.len() < 250) } else { None },
                angle: r.angle,
                length: r.length,
                unit: if same(dim, NONE) { String::new() } else { base(dim) },
            }
        })
        .collect())
}

/// A name that isn't a line of the sheet, as a number.
fn constant(sheet: &Sheet, n: &str, lang: Lang) -> Option<String> {
    if sheet.lines.iter().any(|l| l.name == n) || n == "t" {
        return None;
    }
    let mut w = Work { lines: &sheet.lines, t: 0.0, done: HashMap::new(), order: Vec::new(), busy: Vec::new(), nested: 0 };
    let (v, d) = w.name(n).ok()?;
    Some(if lang == Lang::FreeCad && !same(d, NONE) { format!("({v:?} {})", base(d)) } else { format!("{v:?}") })
}

/// The sheet as a file for an app. `t`: the moment it is worked out for.
pub fn write(text: &str, t: f64, lang: Lang) -> Result<String, String> {
    let sheet = Sheet::new(text, t);
    sheet.good()?;
    let rows = sheet.rows();
    let own_t = rows.iter().any(|r| r.name == "t");
    let uses_t = !own_t && rows.iter().any(|r| r.moves);
    let name = |n: &str| {
        let n = safe(n, lang);
        match lang {
            Lang::Tcl => format!("${n}"),
            Lang::Lammps => format!("v_{n}"),
            Lang::Rust if n != "t" || own_t => format!("{n}(t)"),
            _ => n,
        }
    };
    let var = |n: &str| constant(&sheet, n, lang).unwrap_or_else(|| name(n));
    let note = "Formulas from Taricha";
    let si = "in SI units: metres, kilograms, seconds, kelvins; angles in radians";
    let mm = "in N, mm, s, tonne and MPa, as a model in mm needs them; angles in radians";
    let mut out = match lang {
        Lang::Python => format!("# {note}, {si}.\nimport math\n\n"),
        Lang::Octave => format!("% {note}, {si}.\n1;\n"),
        Lang::Scilab | Lang::OpenScad | Lang::Rust | Lang::Modelica | Lang::Foam => format!("// {note}, {si}.\n"),
        Lang::Spice => format!("* {note}, {si}.\n"),
        Lang::Tcl | Lang::Lammps => format!("# {note}, {si}.\n"),
        Lang::Godot => format!("# {note}, {si}.\nextends Node\n\n"),
        Lang::Lisp => format!("; {note}, results {mm}.\n"),
        Lang::CalculiX => format!("** {note}, results {mm}.\n"),
        Lang::Table => "name,value,unit,value in SI units,formula\n".into(),
        _ => String::new(),
    };
    let set = |n: &str, v: &str, moves: bool| match lang {
        Lang::Octave | Lang::Scilab | Lang::OpenScad => format!("{n} = {v};\n"),
        Lang::Modelica => format!("{n} := {v};\n"),
        Lang::Spice => format!(".param {n}={{{v}}}\n"),
        Lang::Tcl => format!("set {n} [expr {{{v}}}]\n"),
        Lang::Lammps => format!("variable {n} equal {}\n", v.replace(' ', "")),
        Lang::Godot => format!("var {n} = {v}\n"),
        Lang::Rust => format!("pub fn {n}({}: f64) -> f64 {{ {v} }}\n", if moves { "t" } else { "_t" }),
        _ => format!("{n} = {v}\n"),
    };
    if uses_t && lang != Lang::Rust && (lang as u8) < (Lang::SolidWorks as u8) {
        out += &set("t", &format!("{t:?}"), true);
    }
    for &i in &sheet.order {
        let r = &rows[i];
        let dim = sheet.values[&r.name].as_ref().expect("good").1;
        let n = safe(&r.name, lang);
        // Millimetres and tonnes, as mechanical apps want them.
        let in_mm = r.si * 1000f64.powf(dim[0]) / 1000f64.powf(dim[1]);
        out += &match lang {
            Lang::SolidWorks if r.angle => format!("\"{n}\"= {:?}deg\n", short(r.si.to_degrees())),
            Lang::SolidWorks if r.length => format!("\"{n}\"= {:?}mm\n", short(in_mm)),
            Lang::SolidWorks => format!("\"{n}\"= {:?}\n", short(r.si)),
            Lang::Fusion => {
                let (v, u) = if r.angle { (r.si.to_degrees(), "deg") } else if r.length { (in_mm, "mm") } else { (r.si, "") };
                format!("{n},{u},{},{}\n", format!("{} {u}", short(v)).trim_end(), if u.is_empty() { base(dim) } else { String::new() })
            }
            Lang::Lisp => format!("(setq {n} {in_mm:?})\n"),
            Lang::Foam => format!("{n} {:?};\n", r.si),
            Lang::CalculiX => format!("** {n} = {in_mm:e}\n"),
            Lang::Table => format!("{},{},{},{:?},\"{}\"\n", r.name, short(r.value), r.unit, r.si, emit(sheet.expr(i), Lang::Sheet, 0, &|n| n.into())?),
            _ => {
                let needs = |v: &dyn Fn(&E) -> bool| v(sheet.expr(i));
                let calls_t = lang == Lang::Rust && !needs(&|e| matches!(e, E::Num { .. })) && !needs(&|e| typed(e).is_some());
                set(&n, &emit(sheet.expr(i), lang, 0, &var).map_err(|e| format!("line {}: {e}", r.line))?, calls_t)
            }
        };
    }
    // What it came to, for the test and for whoever runs the file.
    for &i in &sheet.order {
        let n = safe(&rows[i].name, lang);
        let tag = format!("taricha {}", rows[i].name);
        out += &match lang {
            Lang::Python => format!("{}print(\"{tag} %r\" % {n})\n", if i == sheet.order[0] { "\n" } else { "" }),
            Lang::Octave => format!("fprintf(\"{tag} %.17g\\n\", {n});\n"),
            Lang::Scilab => format!("mprintf(\"{tag} %.17g\\n\", {n});\n"),
            Lang::OpenScad => format!("echo(\"{tag}\", {n});\n"),
            Lang::Modelica => format!("print(\"{tag} \" + String({n}, significantDigits=16) + \"\\n\");\n"),
            Lang::Tcl => format!("puts \"{tag} ${n}\"\n"),
            Lang::Lammps => format!("print \"{tag} ${{{n}}}\"\n"),
            _ => String::new(),
        };
    }
    if lang == Lang::OpenScad {
        out += "cube(0.001); // OpenSCAD wants something to draw\n";
    }
    Ok(out)
}

/// What a test run printed: name and value in SI.
pub fn printed(out: &str) -> HashMap<String, f64> {
    out.lines()
        .filter_map(|l| {
            let mut w = l.split_once("taricha ")?.1.split([' ', '"', ',']).filter(|w| !w.is_empty());
            Some((w.next()?.to_string(), w.next()?.parse().ok()?))
        })
        .collect()
}

/// Whether two apps came to the same. OpenSCAD prints six digits.
pub fn agrees(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-5 * a.abs().max(b.abs()) + 1e-12
}

#[cfg(test)]
mod tests;
