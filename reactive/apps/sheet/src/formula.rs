//! The formula language: references, values, parsing, printing, evaluation.

use std::fmt;
use std::sync::Arc;

pub const MAX_COLS: u32 = 18_278; // ZZZ
pub const MAX_ROWS: u32 = 1_048_576;
/// Nesting and operators a formula may have: the parser and the evaluator
/// recurse, and `1+1+1+…` nests as deep as it is long.
const MAX_DEPTH: u32 = 64;
const MAX_OPERATORS: u32 = 500;

/// A cell's address, from zero. Ordered by row, then column.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Ref {
    pub row: u32,
    pub col: u32,
}

impl Ref {
    pub fn new(col: u32, row: u32) -> Ref {
        Ref { row, col }
    }

    /// `B7`, in either case, with `$` allowed before each part.
    pub fn parse(text: &str) -> Option<Ref> {
        parse_anchor(text).map(|a| a.at)
    }
}

impl fmt::Display for Ref {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", col_name(self.col), self.row + 1)
    }
}

pub fn col_name(mut col: u32) -> String {
    let mut name = Vec::new();
    loop {
        name.push(b'A' + (col % 26) as u8);
        if col < 26 {
            break;
        }
        col = col / 26 - 1;
    }
    name.reverse();
    String::from_utf8(name).unwrap()
}

/// A reference as written: `$` keeps that part when a formula is copied.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Anchor {
    pub at: Ref,
    pub fixed_col: bool,
    pub fixed_row: bool,
}

impl Anchor {
    fn shift(self, cols: i64, rows: i64) -> Option<Anchor> {
        let move_by = |v: u32, by: i64, fixed: bool, max: u32| {
            let v = if fixed { v as i64 } else { v as i64 + by };
            (0..max as i64).contains(&v).then_some(v as u32)
        };
        let col = move_by(self.at.col, cols, self.fixed_col, MAX_COLS)?;
        let row = move_by(self.at.row, rows, self.fixed_row, MAX_ROWS)?;
        Some(Anchor { at: Ref { row, col }, ..self })
    }
}

impl fmt::Display for Anchor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mark = |fixed| if fixed { "$" } else { "" };
        write!(f, "{}{}{}{}", mark(self.fixed_col), col_name(self.at.col), mark(self.fixed_row), self.at.row + 1)
    }
}

fn parse_anchor(text: &str) -> Option<Anchor> {
    let (fixed_col, rest) = text.strip_prefix('$').map_or((false, text), |r| (true, r));
    let letters = rest.bytes().take_while(u8::is_ascii_alphabetic).count();
    if letters == 0 || letters > 3 {
        return None;
    }
    let (name, rest) = rest.split_at(letters);
    let (fixed_row, digits) = rest.strip_prefix('$').map_or((false, rest), |r| (true, r));
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let col = name.bytes().fold(0u32, |n, b| n * 26 + (b.to_ascii_uppercase() - b'A') as u32 + 1) - 1;
    let row: u32 = digits.parse().ok()?;
    (1..=MAX_ROWS).contains(&row).then(|| Anchor { at: Ref { row: row - 1, col }, fixed_col, fixed_row })
}

/// Why a cell has no value. An error passes through whatever reads it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault {
    Div0,
    Value,
    Ref,
    Num,
    Cycle,
    Syntax,
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Fault::Div0 => "#DIV/0!",
            Fault::Value => "#VALUE!",
            Fault::Ref => "#REF!",
            Fault::Num => "#NUM!",
            Fault::Cycle => "#CYCLE!",
            Fault::Syntax => "#SYNTAX!",
        })
    }
}

/// What a cell shows. Numbers are always finite (see [`number`]), so equal
/// values compare equal and the graph's equality cutoff applies.
#[derive(Clone, PartialEq, Debug)]
pub enum Value {
    Empty,
    Number(f64),
    Text(Arc<str>),
    Bool(bool),
    Error(Fault),
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Empty => Ok(()),
            // Fifteen significant digits: 0.1 + 0.2 shows as 0.3.
            Value::Number(n) => match format!("{n:.14e}").parse::<f64>() {
                Ok(n) if n != 0.0 && !(1e-6..1e15).contains(&n.abs()) => write!(f, "{n:e}"),
                Ok(n) => write!(f, "{}", n + 0.0),
                Err(_) => write!(f, "{n}"),
            },
            Value::Text(t) => f.write_str(t),
            Value::Bool(b) => f.write_str(if *b { "TRUE" } else { "FALSE" }),
            Value::Error(e) => e.fmt(f),
        }
    }
}

fn number(n: f64) -> Value {
    if n.is_finite() { Value::Number(n) } else { Value::Error(Fault::Num) }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
    Join,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

impl Op {
    /// How tightly it binds, and its spelling.
    fn info(self) -> (u8, &'static str) {
        match self {
            Op::Eq => (1, "="),
            Op::Ne => (1, "<>"),
            Op::Lt => (1, "<"),
            Op::Le => (1, "<="),
            Op::Gt => (1, ">"),
            Op::Ge => (1, ">="),
            Op::Join => (2, "&"),
            Op::Add => (3, "+"),
            Op::Sub => (3, "-"),
            Op::Mul => (4, "*"),
            Op::Div => (4, "/"),
            Op::Pow => (6, "^"),
        }
    }
}
const NEGATE: u8 = 5;

macro_rules! functions {
    ($($name:ident $text:literal $least:literal $most:expr;)*) => {
        #[derive(Clone, Copy, PartialEq, Debug)]
        pub enum Func { $($name),* }
        impl Func {
            fn parse(name: &str) -> Option<Func> {
                $(if name.eq_ignore_ascii_case($text) { return Some(Func::$name) })*
                None
            }
            fn name(self) -> &'static str { match self { $(Func::$name => $text),* } }
            fn arity(self) -> (usize, usize) { match self { $(Func::$name => ($least, $most)),* } }
        }
    };
}
functions! {
    Sum "SUM" 1 usize::MAX;
    Avg "AVG" 1 usize::MAX;
    Min "MIN" 1 usize::MAX;
    Max "MAX" 1 usize::MAX;
    Count "COUNT" 1 usize::MAX;
    And "AND" 1 usize::MAX;
    Or "OR" 1 usize::MAX;
    Not "NOT" 1 1;
    If "IF" 2 3;
    IfError "IFERROR" 2 2;
    Abs "ABS" 1 1;
    Round "ROUND" 1 2;
    Mod "MOD" 2 2;
    Len "LEN" 1 1;
    Index "INDEX" 2 2;
    SumIf "SUMIF" 3 3;
}

#[derive(Clone, PartialEq, Debug)]
pub enum Expr {
    Value(Value),
    Cell(Anchor),
    Range(Anchor, Anchor),
    Negate(Box<Expr>),
    Binary(Op, Box<Expr>, Box<Expr>),
    Call(Func, Vec<Expr>),
}

/// What was typed in a cell: a constant or `=` and an expression.
#[derive(Clone, PartialEq, Debug)]
pub enum Formula {
    Constant(Value),
    Expr(Expr),
    /// Text that starts with `=` and does not parse, kept as typed.
    Broken(Arc<str>, String),
}

impl Formula {
    /// Reads a cell's text. Empty text is `None`: the cell is cleared.
    pub fn parse(text: &str) -> Option<Formula> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return None;
        }
        if let Some(body) = trimmed.strip_prefix('=') {
            return Some(match Parser::run(body) {
                Ok(e) => Formula::Expr(e),
                Err(why) => Formula::Broken(trimmed.into(), why),
            });
        }
        // A leading quote is text whatever follows it.
        if let Some(rest) = trimmed.strip_prefix('\'') {
            return Some(Formula::Constant(Value::Text(rest.into())));
        }
        Some(Formula::Constant(match trimmed.parse::<f64>() {
            Ok(n) if n.is_finite() && trimmed.bytes().any(|b| b.is_ascii_digit()) => Value::Number(n),
            _ if trimmed.eq_ignore_ascii_case("true") => Value::Bool(true),
            _ if trimmed.eq_ignore_ascii_case("false") => Value::Bool(false),
            _ => Value::Text(trimmed.into()),
        }))
    }

    /// Calls `f` with every cell the formula can read, whichever branches
    /// it takes. Cells of a range one by one.
    pub fn each_ref(&self, f: &mut impl FnMut(Ref)) {
        fn walk(e: &Expr, f: &mut impl FnMut(Ref)) {
            match e {
                Expr::Value(_) => {}
                Expr::Cell(a) => f(a.at),
                Expr::Range(a, b) => range(*a, *b).for_each(f),
                Expr::Negate(e) => walk(e, f),
                Expr::Binary(_, a, b) => {
                    walk(a, f);
                    walk(b, f);
                }
                Expr::Call(_, args) => args.iter().for_each(|e| walk(e, f)),
            }
        }
        if let Formula::Expr(e) = self {
            walk(e, f)
        }
    }

    /// The formula copied by an offset: relative references move with it.
    pub fn shifted(&self, cols: i64, rows: i64) -> Formula {
        fn go(e: &Expr, c: i64, r: i64) -> Expr {
            let lost = Expr::Value(Value::Error(Fault::Ref));
            match e {
                Expr::Value(_) => e.clone(),
                Expr::Cell(a) => a.shift(c, r).map_or(lost, Expr::Cell),
                Expr::Range(a, b) => a.shift(c, r).zip(b.shift(c, r)).map_or(lost, |(a, b)| Expr::Range(a, b)),
                Expr::Negate(e) => Expr::Negate(Box::new(go(e, c, r))),
                Expr::Binary(op, a, b) => Expr::Binary(*op, Box::new(go(a, c, r)), Box::new(go(b, c, r))),
                Expr::Call(f, args) => Expr::Call(*f, args.iter().map(|e| go(e, c, r)).collect()),
            }
        }
        match self {
            Formula::Expr(e) => Formula::Expr(go(e, cols, rows)),
            other => other.clone(),
        }
    }

    /// The value, reading other cells through `read`.
    pub fn eval(&self, read: &impl Fn(Ref) -> Value) -> Value {
        match self {
            Formula::Constant(v) => v.clone(),
            Formula::Expr(e) => match eval(e, read) {
                // A formula over an empty cell shows zero, as elsewhere.
                Ok(Value::Empty) => Value::Number(0.0),
                Ok(v) => v,
                Err(e) => Value::Error(e),
            },
            Formula::Broken(..) => Value::Error(Fault::Syntax),
        }
    }
}

impl fmt::Display for Formula {
    /// The text that parses back to this formula.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Formula::Constant(Value::Number(n)) => write!(f, "{n}"),
            Formula::Constant(Value::Text(t)) => match Formula::parse(t) {
                Some(Formula::Constant(Value::Text(back))) if back == *t => f.write_str(t),
                _ => write!(f, "'{t}"),
            },
            Formula::Constant(v) => v.fmt(f),
            Formula::Expr(e) => write!(f, "={}", Shown(e, 0)),
            Formula::Broken(text, _) => f.write_str(text),
        }
    }
}

/// An expression inside an operator binding with strength `.1`.
struct Shown<'a>(&'a Expr, u8);

impl fmt::Display for Shown<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let paren = |f: &mut fmt::Formatter<'_>, strength: u8, body: &dyn Fn(&mut fmt::Formatter<'_>) -> fmt::Result| {
            if strength >= self.1 {
                return body(f);
            }
            f.write_str("(")?;
            body(f)?;
            f.write_str(")")
        };
        match self.0 {
            Expr::Value(Value::Text(t)) => write!(f, "\"{}\"", t.replace('"', "\"\"")),
            Expr::Value(Value::Number(n)) => write!(f, "{n}"),
            Expr::Value(v) => v.fmt(f),
            Expr::Cell(a) => a.fmt(f),
            Expr::Range(a, b) => write!(f, "{a}:{b}"),
            Expr::Negate(e) => paren(f, NEGATE, &|f| write!(f, "-{}", Shown(e, NEGATE))),
            Expr::Binary(op, a, b) => {
                let (p, text) = op.info();
                paren(f, p, &|f| write!(f, "{}{text}{}", Shown(a, p), Shown(b, p + 1)))
            }
            Expr::Call(func, args) => {
                write!(f, "{}(", func.name())?;
                for (i, a) in args.iter().enumerate() {
                    write!(f, "{}{}", if i > 0 { "," } else { "" }, Shown(a, 0))?;
                }
                f.write_str(")")
            }
        }
    }
}

// ------------------------------------------------------------------ parsing

struct Parser<'a> {
    text: &'a str,
    at: usize,
    depth: u32,
    operators: u32,
}

impl<'a> Parser<'a> {
    fn run(text: &'a str) -> Result<Expr, String> {
        let mut p = Parser { text, at: 0, depth: 0, operators: 0 };
        let e = p.expr(0)?;
        match p.peek() {
            None => Ok(e),
            Some(c) => Err(format!("unexpected `{c}`")),
        }
    }

    fn rest(&self) -> &'a str {
        &self.text[self.at..]
    }

    fn peek(&mut self) -> Option<char> {
        self.at += self.rest().len() - self.rest().trim_start().len();
        self.rest().chars().next()
    }

    fn eat(&mut self, token: &str) -> bool {
        self.peek();
        let hit = self.rest().starts_with(token);
        if hit {
            self.at += token.len();
        }
        hit
    }

    fn need(&mut self, token: &str) -> Result<(), String> {
        if self.eat(token) { Ok(()) } else { Err(format!("expected `{token}`")) }
    }

    fn operator(&mut self) -> Option<Op> {
        self.peek();
        // Longest spellings first.
        [Op::Ne, Op::Le, Op::Ge, Op::Eq, Op::Lt, Op::Gt, Op::Join, Op::Add, Op::Sub, Op::Mul, Op::Div, Op::Pow]
            .into_iter()
            .find(|op| self.rest().starts_with(op.info().1))
    }

    /// An expression of operators binding at least as tightly as `least`.
    fn expr(&mut self, least: u8) -> Result<Expr, String> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err("nested too deeply".into());
        }
        let mut left = if self.eat("-") {
            Expr::Negate(Box::new(self.expr(NEGATE)?))
        } else if self.eat("+") {
            self.expr(NEGATE)?
        } else {
            self.atom()?
        };
        while let Some(op) = self.operator() {
            let (strength, text) = op.info();
            if strength < least {
                break;
            }
            self.operators += 1;
            if self.operators > MAX_OPERATORS {
                return Err("too many operators".into());
            }
            self.at += text.len();
            let right = self.expr(strength + 1)?;
            left = Expr::Binary(op, Box::new(left), Box::new(right));
        }
        self.depth -= 1;
        Ok(left)
    }

    fn atom(&mut self) -> Result<Expr, String> {
        let Some(c) = self.peek() else { return Err("unexpected end".into()) };
        if self.eat("(") {
            let e = self.expr(0)?;
            self.need(")")?;
            return Ok(e);
        }
        if c == '"' {
            return self.string();
        }
        if c == '#' {
            for fault in [Fault::Div0, Fault::Value, Fault::Ref, Fault::Num] {
                if self.eat(&fault.to_string()) {
                    return Ok(Expr::Value(Value::Error(fault)));
                }
            }
        }
        if c.is_ascii_digit() || c == '.' {
            return self.number();
        }
        let word = self.word();
        if word.is_empty() {
            return Err(format!("unexpected `{c}`"));
        }
        if self.eat("(") {
            return self.call(word);
        }
        if let Some(from) = parse_anchor(word) {
            if !self.eat(":") {
                return Ok(Expr::Cell(from));
            }
            self.peek();
            let word = self.word();
            let to = parse_anchor(word).ok_or("expected a cell after `:`")?;
            return Ok(Expr::Range(from, to));
        }
        match word {
            w if w.eq_ignore_ascii_case("true") => Ok(Expr::Value(Value::Bool(true))),
            w if w.eq_ignore_ascii_case("false") => Ok(Expr::Value(Value::Bool(false))),
            w => Err(format!("unknown name `{w}`")),
        }
    }

    fn word(&mut self) -> &'a str {
        let n = self.rest().bytes().take_while(|b| b.is_ascii_alphanumeric() || *b == b'$' || *b == b'_').count();
        let word = &self.rest()[..n];
        self.at += n;
        word
    }

    fn string(&mut self) -> Result<Expr, String> {
        let mut out = String::new();
        self.at += 1;
        loop {
            let end = self.rest().find('"').ok_or("a string without its closing quote")?;
            out.push_str(&self.rest()[..end]);
            self.at += end + 1;
            if !self.rest().starts_with('"') {
                return Ok(Expr::Value(Value::Text(out.into())));
            }
            out.push('"');
            self.at += 1;
        }
    }

    fn number(&mut self) -> Result<Expr, String> {
        let text = self.rest();
        let b = text.as_bytes();
        let digits = |mut i: usize| {
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            i
        };
        let mut end = digits(0);
        if b.get(end) == Some(&b'.') {
            end = digits(end + 1);
        }
        if matches!(b.get(end), Some(b'e' | b'E')) {
            let sign = end + 1 + matches!(b.get(end + 1), Some(b'+' | b'-')) as usize;
            if digits(sign) > sign {
                end = digits(sign);
            }
        }
        let n: f64 = text[..end].parse().map_err(|_| format!("bad number `{}`", &text[..end]))?;
        self.at += end;
        if n.is_finite() { Ok(Expr::Value(Value::Number(n))) } else { Err("number too large".into()) }
    }

    fn call(&mut self, name: &str) -> Result<Expr, String> {
        let func = Func::parse(name).ok_or_else(|| format!("unknown function `{name}`"))?;
        let mut args = Vec::new();
        if !self.eat(")") {
            loop {
                args.push(self.expr(0)?);
                if !self.eat(",") {
                    break;
                }
            }
            self.need(")")?;
        }
        let (least, most) = func.arity();
        if args.len() < least || args.len() > most {
            return Err(format!("{} does not take {} arguments", func.name(), args.len()));
        }
        Ok(Expr::Call(func, args))
    }
}

// --------------------------------------------------------------- evaluation

pub fn range(a: Anchor, b: Anchor) -> impl Iterator<Item = Ref> {
    let (rows, cols) = (order(a.at.row, b.at.row), order(a.at.col, b.at.col));
    (rows.0..=rows.1).flat_map(move |row| (cols.0..=cols.1).map(move |col| Ref { row, col }))
}

fn order(a: u32, b: u32) -> (u32, u32) {
    (a.min(b), a.max(b))
}

type Eval<T> = Result<T, Fault>;

fn as_number(v: Value) -> Eval<f64> {
    match v {
        Value::Empty => Ok(0.0),
        Value::Number(n) => Ok(n),
        Value::Bool(b) => Ok(b as u8 as f64),
        Value::Text(_) => Err(Fault::Value),
        Value::Error(e) => Err(e),
    }
}

fn as_bool(v: Value) -> Eval<bool> {
    match v {
        Value::Bool(b) => Ok(b),
        v => as_number(v).map(|n| n != 0.0),
    }
}

fn eval(e: &Expr, read: &impl Fn(Ref) -> Value) -> Eval<Value> {
    let ok = |v| match v {
        Value::Error(e) => Err(e),
        v => Ok(v),
    };
    match e {
        Expr::Value(v) => ok(v.clone()),
        Expr::Cell(a) => ok(read(a.at)),
        // A range where one value belongs.
        Expr::Range(..) => Err(Fault::Value),
        Expr::Negate(e) => ok(number(-as_number(eval(e, read)?)?)),
        Expr::Binary(op, a, b) => ok(binary(*op, eval(a, read)?, eval(b, read)?)?),
        Expr::Call(f, args) => call(*f, args, read).and_then(ok),
    }
}

fn binary(op: Op, a: Value, b: Value) -> Eval<Value> {
    use std::cmp::Ordering::*;
    Ok(match op {
        Op::Add => number(as_number(a)? + as_number(b)?),
        Op::Sub => number(as_number(a)? - as_number(b)?),
        Op::Mul => number(as_number(a)? * as_number(b)?),
        Op::Pow => number(as_number(a)?.powf(as_number(b)?)),
        Op::Div => match (as_number(a)?, as_number(b)?) {
            (_, 0.0) => return Err(Fault::Div0),
            (a, b) => number(a / b),
        },
        Op::Join => Value::Text(format!("{a}{b}").into()),
        _ => {
            let order = match (&a, &b) {
                (Value::Text(a), Value::Text(b)) => a.cmp(b),
                (Value::Text(t), Value::Empty) => t.as_ref().cmp(""),
                (Value::Empty, Value::Text(t)) => "".cmp(t.as_ref()),
                // Text sorts after every number.
                (Value::Text(_), _) => Greater,
                (_, Value::Text(_)) => Less,
                _ => as_number(a)?.partial_cmp(&as_number(b)?).ok_or(Fault::Num)?,
            };
            Value::Bool(match op {
                Op::Eq => order == Equal,
                Op::Ne => order != Equal,
                Op::Lt => order == Less,
                Op::Le => order != Greater,
                Op::Gt => order == Greater,
                _ => order != Less,
            })
        }
    })
}

/// Calls `f` with each value of the arguments. A range's text and empty
/// cells are passed too; `f` decides.
fn each(args: &[Expr], read: &impl Fn(Ref) -> Value, f: &mut impl FnMut(Value, bool) -> Eval<()>) -> Eval<()> {
    for a in args {
        match a {
            Expr::Range(a, b) => {
                for r in range(*a, *b) {
                    match read(r) {
                        Value::Error(e) => return Err(e),
                        v => f(v, true)?,
                    }
                }
            }
            a => f(eval(a, read)?, false)?,
        }
    }
    Ok(())
}

fn call(func: Func, args: &[Expr], read: &impl Fn(Ref) -> Value) -> Eval<Value> {
    let value = |i: usize| eval(&args[i], read);
    let num = |i: usize| as_number(eval(&args[i], read)?);
    // Numbers of the arguments: a range's other cells are skipped.
    let numbers = |f: &mut dyn FnMut(f64)| {
        each(args, read, &mut |v, ranged| {
            match v {
                Value::Number(n) => f(n),
                _ if ranged => {}
                v => f(as_number(v)?),
            }
            Ok(())
        })
    };
    Ok(match func {
        Func::Sum => {
            let mut sum = 0.0;
            numbers(&mut |n| sum += n)?;
            number(sum)
        }
        Func::Avg => {
            let (mut sum, mut n) = (0.0, 0u32);
            numbers(&mut |x| (sum, n) = (sum + x, n + 1))?;
            if n == 0 {
                return Err(Fault::Div0);
            }
            number(sum / n as f64)
        }
        Func::Min | Func::Max => {
            let mut best: Option<f64> = None;
            let pick = if func == Func::Min { f64::min } else { f64::max };
            numbers(&mut |n| best = Some(best.map_or(n, |b| pick(b, n))))?;
            Value::Number(best.unwrap_or(0.0))
        }
        Func::Count => {
            let mut n = 0u32;
            numbers(&mut |_| n += 1)?;
            Value::Number(n as f64)
        }
        Func::And | Func::Or => {
            let any = func == Func::Or;
            let mut out = !any;
            each(args, read, &mut |v, ranged| {
                if !ranged || matches!(v, Value::Bool(_) | Value::Number(_)) {
                    let b = as_bool(v)?;
                    out = if any { out || b } else { out && b };
                }
                Ok(())
            })?;
            Value::Bool(out)
        }
        Func::Not => Value::Bool(!as_bool(value(0)?)?),
        // Only the branch taken is read: a dependency that comes and goes.
        Func::If => match (as_bool(value(0)?)?, args.len()) {
            (true, _) => value(1)?,
            (false, 3) => value(2)?,
            (false, _) => Value::Bool(false),
        },
        // A cycle is the sheet's fault, not the formula's: not caught.
        Func::IfError => match value(0) {
            Err(e) if e != Fault::Cycle => value(1)?,
            v => v?,
        },
        Func::Abs => number(num(0)?.abs()),
        Func::Round => {
            let places = if args.len() > 1 { num(1)?.clamp(-300.0, 300.0) } else { 0.0 };
            let scale = 10f64.powi(places as i32);
            let n = num(0)?;
            let scaled = n * scale;
            if scaled.is_finite() { number(scaled.round() / scale) } else { number(n) }
        }
        Func::Mod => match (num(0)?, num(1)?) {
            (_, 0.0) => return Err(Fault::Div0),
            (a, b) => number(a - b * (a / b).floor()),
        },
        Func::Len => Value::Number(value(0)?.to_string().chars().count() as f64),
        Func::Index => {
            let Expr::Range(a, b) = &args[0] else { return Err(Fault::Value) };
            let i = num(1)?;
            if i < 1.0 {
                return Err(Fault::Ref);
            }
            read(range(*a, *b).nth(i as usize - 1).ok_or(Fault::Ref)?)
        }
        Func::SumIf => {
            let (Expr::Range(a, b), Expr::Range(c, d)) = (&args[0], &args[2]) else { return Err(Fault::Value) };
            let want = value(1)?;
            let mut sum = 0.0;
            for (test, add) in range(*a, *b).zip(range(*c, *d)) {
                if binary(Op::Eq, read(test), want.clone())? == Value::Bool(true) && read(test) != Value::Empty {
                    sum += match read(add) {
                        Value::Number(n) => n,
                        Value::Error(e) => return Err(e),
                        _ => 0.0,
                    };
                }
            }
            number(sum)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str) -> String {
        Formula::parse(text).unwrap().eval(&|r| if r == Ref::new(0, 0) { Value::Number(4.0) } else { Value::Empty }).to_string()
    }

    #[test]
    fn names_and_addresses() {
        for (col, name) in [(0, "A"), (25, "Z"), (26, "AA"), (701, "ZZ"), (702, "AAA"), (MAX_COLS - 1, "ZZZ")] {
            assert_eq!(col_name(col), name);
            assert_eq!(Ref::parse(&format!("{name}10")), Some(Ref::new(col, 9)));
        }
        for bad in ["", "A", "1", "A0", "AAAA1", "A1B", "A1048577", "A99999999999"] {
            assert_eq!(Ref::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn arithmetic() {
        for (text, want) in [
            ("=1+2*3", "7"),
            ("=(1+2)*3", "9"),
            ("=2^3^2", "64"),
            ("=-2^2", "-4"),
            ("=10-3-2", "5"),
            ("=0.1+0.2", "0.3"),
            ("=1/0", "#DIV/0!"),
            ("=1e200*1e200", "#NUM!"),
            ("=A1*2", "8"),
            ("=B1", "0"),
            ("=\"a\"\"b\"&1", "a\"b1"),
            ("=\"x\"+1", "#VALUE!"),
            ("=IF(A1>3,\"big\",1/0)", "big"),
            ("=IFERROR(1/0,7)", "7"),
            ("=ROUND(2.345,2)", "2.35"),
            ("=MOD(-1,3)", "2"),
            ("=INDEX(A1:A3,1)", "4"),
            ("=INDEX(A1:A3,9)", "#REF!"),
            ("=AND(TRUE,A1=4)", "TRUE"),
            ("=NOPE(1)", "#SYNTAX!"),
            ("=1+", "#SYNTAX!"),
            ("'=1+1", "=1+1"),
        ] {
            assert_eq!(run(text), want, "{text}");
        }
    }

    #[test]
    fn printing_parses_back() {
        for text in ["=1-(2-3)", "=(1+2)*-A1", "=-(1+2)", "=2^(3^2)", "=(-2)^2", "=SUM($A$1:B2,\"q\"\"\")&#REF!", "=(1=2)=FALSE", "'12", "'=x", "hello", "''q", "1.5"] {
            let f = Formula::parse(text).unwrap();
            let shown = f.to_string();
            assert_eq!(Formula::parse(&shown).unwrap(), f, "{text} -> {shown}");
        }
    }

    #[test]
    fn copies_move_relative_references() {
        let f = Formula::parse("=A1+$A1+A$1+$A$1+SUM(A1:B$2)").unwrap();
        assert_eq!(f.shifted(1, 2).to_string(), "=B3+$A3+B$1+$A$1+SUM(B3:C$2)");
        assert_eq!(f.shifted(-1, 0).to_string(), "=#REF!+$A1+#REF!+$A$1+SUM(#REF!)");
    }

    #[test]
    fn deep_nesting_is_an_error_not_an_overflow() {
        let deep = format!("={}1{}", "(".repeat(100_000), ")".repeat(100_000));
        assert!(matches!(Formula::parse(&deep), Some(Formula::Broken(..))));
        let long = format!("=1{}", "+1".repeat(100_000));
        assert!(matches!(Formula::parse(&long), Some(Formula::Broken(..))));
    }
}
