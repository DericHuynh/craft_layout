//! The commands of the `sheet` binary, without its terminal.

use crate::csv;
use crate::formula::{Anchor, Formula, Ref, Value, col_name, range};
use crate::sheet::{Edit, Sheet};
use std::fmt::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

pub const HELP: &str = "\
  A1 = 5              put a number, text or =formula in a cell
  A1 =                clear it
  fill A1 B1:B9       copy a cell, moving its relative references
  get A1              a cell's formula and value
  show [A1:F20]       the sheet, or a part of it
  why A1              what a cell's value comes from
  uses A1             which formulas read a cell
  watch A1            report a cell whenever it changes (unwatch A1)
  undo, redo
  open F, save [F]    read or write CSV with its formulas
  export F            write CSV with values
  stats               formulas evaluated by the last edit
  help, quit
Edits joined by `;` are made as one: A1 = 1; A2 = =A1+1
Functions: SUM AVG MIN MAX COUNT AND OR NOT IF IFERROR ABS ROUND MOD LEN INDEX SUMIF";

/// The most cells one `show` or `fill` covers.
const MOST: u64 = 1_000_000;

#[derive(Default)]
pub struct Repl {
    pub sheet: Sheet,
    path: Option<PathBuf>,
    /// Formulas evaluated by the last line, and how long it took.
    last: (u64, std::time::Duration),
    pub done: bool,
}

type Out = Result<String, String>;

impl Repl {
    /// Runs a line; what to print. An edit's commands before a failing one
    /// have been made.
    pub fn run(&mut self, line: &str) -> Out {
        let (before, start) = (self.sheet.evaluated(), Instant::now());
        let mut out = String::new();
        let mut edits = Vec::new();
        let mut failed = None;
        for command in split(line) {
            match self.command(command, &mut edits) {
                Ok(text) => out.push_str(&text),
                Err(why) => {
                    failed = Some(why);
                    break;
                }
            }
        }
        self.commit(&mut edits);
        for (at, v) in self.sheet.changes() {
            let _ = writeln!(out, "~ {at} = {v}");
        }
        if !line.trim().starts_with("stats") {
            self.last = (self.sheet.evaluated() - before, start.elapsed());
        }
        match failed {
            None => Ok(out),
            Some(why) => Err(out + &why),
        }
    }

    fn commit(&mut self, edits: &mut Vec<Edit>) {
        if !edits.is_empty() {
            self.sheet.edit(std::mem::take(edits));
        }
    }

    fn command(&mut self, command: &str, edits: &mut Vec<Edit>) -> Out {
        let command = command.trim();
        if command.is_empty() || command.starts_with("--") {
            return Ok(String::new());
        }
        // `A1 = text`: an edit waits for the line's others.
        if let Some((left, text)) = command.split_once('=')
            && let Some(at) = Ref::parse(left.trim())
        {
            let formula = Formula::parse(text);
            let note = match &formula {
                Some(Formula::Broken(_, why)) => format!("{at}: {why}\n"),
                _ => String::new(),
            };
            edits.push((at, formula.map(Arc::new)));
            return Ok(note);
        }
        self.commit(edits);
        let (name, rest) = command.split_once(char::is_whitespace).unwrap_or((command, ""));
        let rest = rest.trim();
        let cell = || Ref::parse(rest).ok_or_else(|| format!("{name}: expected a cell, such as {name} B2"));
        match name {
            "help" => return Ok(format!("{HELP}\n")),
            "quit" | "exit" => self.done = true,
            "get" => {
                let at = cell()?;
                let formula = self.sheet.formula(at).map(|f| f.to_string()).unwrap_or_default();
                let value = self.sheet.value(at).to_string();
                return Ok(if formula == value { format!("{at} = {value}\n") } else { format!("{at} = {value}   {formula}\n") });
            }
            "show" => return self.show(rest),
            "why" => return Ok(self.why(cell()?)),
            "uses" => {
                let at = cell()?;
                let mut out = String::new();
                for r in self.sheet.dependents(at) {
                    let _ = writeln!(out, "{r} = {}   {}", self.sheet.value(r), self.sheet.formula(r).unwrap());
                }
                return Ok(if out.is_empty() { format!("nothing reads {at}\n") } else { out });
            }
            "watch" => self.sheet.watch(cell()?),
            "unwatch" => {
                let at = cell()?;
                if !self.sheet.unwatch(at) {
                    return Err(format!("{at} is not watched"));
                }
            }
            "fill" => self.fill(rest)?,
            "undo" if !self.sheet.undo() => return Err("nothing to undo".into()),
            "redo" if !self.sheet.redo() => return Err("nothing to redo".into()),
            "undo" | "redo" => {}
            "open" => self.open(rest.into())?,
            "save" => {
                let path = if rest.is_empty() { self.path.clone().ok_or("save where?")? } else { rest.into() };
                self.write(&path, |s, r| s.formula(r).map(|f| f.to_string()).unwrap_or_default())?;
                self.path = Some(path);
            }
            "export" if rest.is_empty() => return Err("export where?".into()),
            "export" => self.write(&rest.into(), |s, r| s.value(r).to_string())?,
            "stats" => return Ok(format!("{} formulas evaluated in {:.3?}\n", self.last.0, self.last.1)),
            _ => return Err(format!("unknown command `{name}` (try help)")),
        }
        Ok(String::new())
    }

    pub fn open(&mut self, path: PathBuf) -> Result<(), String> {
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let rows = csv::parse(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut cells = Vec::new();
        for (row, fields) in rows.iter().enumerate() {
            for (col, text) in fields.iter().enumerate() {
                if let Some(f) = Formula::parse(text) {
                    let at = Ref::parse(&format!("{}{}", col_name(col as u32), row + 1)).ok_or("the file is larger than a sheet")?;
                    cells.push((at, Some(Arc::new(f))));
                }
            }
        }
        self.sheet.load(cells);
        self.path = Some(path);
        Ok(())
    }

    fn write(&self, path: &PathBuf, text: impl Fn(&Sheet, Ref) -> String) -> Result<(), String> {
        let (rows, _) = self.sheet.extent();
        // A row is as wide as its last cell.
        let mut widths = vec![0; rows as usize];
        for (r, _) in self.sheet.cells() {
            widths[r.row as usize] = r.col + 1;
        }
        let mut out = String::new();
        for (row, width) in widths.into_iter().enumerate() {
            for col in 0..width {
                if col > 0 {
                    out.push(',');
                }
                out.push_str(&csv::field(&text(&self.sheet, Ref::new(col, row as u32))));
            }
            out.push('\n');
        }
        // Beside the file, then over it: a failed write loses nothing.
        let mut partial = path.clone().into_os_string();
        partial.push(".partial");
        std::fs::write(&partial, out).and_then(|()| std::fs::rename(&partial, path)).map_err(|e| format!("{}: {e}", path.display()))
    }

    fn fill(&mut self, rest: &str) -> Result<(), String> {
        let usage = "fill: expected a cell and a range, such as fill B1 B2:B9";
        let (from, to) = rest.split_once(char::is_whitespace).ok_or(usage)?;
        let from = Ref::parse(from).ok_or(usage)?;
        let (a, b) = area(to.trim()).ok_or(usage)?;
        too_big(a, b)?;
        let formula = self.sheet.formula(from).cloned();
        let edits = range(a, b).map(|at| {
            let copy = formula.as_ref().map(|f| f.shifted(at.col as i64 - from.col as i64, at.row as i64 - from.row as i64));
            (at, copy.map(Arc::new))
        });
        let edits = edits.collect();
        self.sheet.edit(edits);
        Ok(())
    }

    fn show(&self, rest: &str) -> Out {
        let (a, b) = if rest.is_empty() {
            let (rows, cols) = self.sheet.extent();
            if rows == 0 {
                return Ok("(empty)\n".into());
            }
            (Ref::new(0, 0), Ref::new(cols.min(12) - 1, rows.min(40) - 1))
        } else {
            let (a, b) = area(rest).ok_or("show: expected a range, such as show A1:F20")?;
            too_big(a, b)?;
            (Ref::new(a.at.col.min(b.at.col), a.at.row.min(b.at.row)), Ref::new(a.at.col.max(b.at.col), a.at.row.max(b.at.row)))
        };
        let table: Vec<Vec<Value>> = (a.row..=b.row).map(|row| (a.col..=b.col).map(|col| self.sheet.value(Ref { row, col })).collect()).collect();
        let shown = |v: &Value| {
            let line = v.to_string().replace(['\n', '\r', '\t'], " ");
            if line.chars().count() <= 24 { line } else { line.chars().take(23).chain(['…']).collect() }
        };
        let mut widths: Vec<usize> = (a.col..=b.col).map(|c| col_name(c).len()).collect();
        for row in &table {
            for (w, v) in widths.iter_mut().zip(row) {
                *w = (*w).max(shown(v).chars().count());
            }
        }
        let margin = (b.row + 1).to_string().len();
        let mut out = " ".repeat(margin);
        for (i, w) in widths.iter().enumerate() {
            let _ = write!(out, "  {:^w$}", col_name(a.col + i as u32));
        }
        out.truncate(out.trim_end().len());
        out.push('\n');
        for (i, row) in table.iter().enumerate() {
            let _ = write!(out, "{:>margin$}", a.row as usize + i + 1);
            for (w, v) in widths.iter().zip(row) {
                let _ = match v {
                    Value::Text(_) | Value::Empty => write!(out, "  {:<w$}", shown(v)),
                    _ => write!(out, "  {:>w$}", shown(v)),
                };
            }
            out.truncate(out.trim_end().len());
            out.push('\n');
        }
        let (rows, cols) = self.sheet.extent();
        if rest.is_empty() && (rows > 40 || cols > 12) {
            let _ = writeln!(out, "(the sheet goes on to {}: show A1:F20 shows a part)", Ref::new(cols - 1, rows - 1));
        }
        Ok(out)
    }

    /// A cell and, indented, what it reads, a few levels down.
    fn why(&self, at: Ref) -> String {
        let mut out = String::new();
        let mut stack = vec![(at, 0)];
        let mut lines = 0;
        while let Some((r, level)) = stack.pop() {
            if lines == 60 {
                out.push_str("…\n");
                break;
            }
            lines += 1;
            let formula = self.sheet.formula(r);
            let _ = write!(out, "{}{r} = {}", "  ".repeat(level), self.sheet.value(r));
            if let Some(f @ (Formula::Expr(_) | Formula::Broken(..))) = formula {
                let _ = write!(out, "   {f}");
            }
            if let Some(Formula::Broken(_, why)) = formula {
                let _ = write!(out, "   ({why})");
            }
            out.push('\n');
            if level < 4 && let Some(f) = formula {
                let mut reads = Vec::new();
                f.each_ref(&mut |r| {
                    if !reads.contains(&r) && reads.len() < 60 && self.sheet.formula(r).is_some() {
                        reads.push(r)
                    }
                });
                stack.extend(reads.into_iter().rev().map(|r| (r, level + 1)));
            }
        }
        out
    }
}

/// `A1:B2`, or one cell.
fn area(text: &str) -> Option<(Anchor, Anchor)> {
    let (a, b) = text.split_once(':').unwrap_or((text, text));
    let anchor = |t: &str| Some(Anchor { at: Ref::parse(t.trim())?, fixed_col: false, fixed_row: false });
    Some((anchor(a)?, anchor(b)?))
}

fn too_big(a: Anchor, b: Anchor) -> Result<(), String> {
    let cells = (a.at.row.abs_diff(b.at.row) as u64 + 1) * (a.at.col.abs_diff(b.at.col) as u64 + 1);
    if cells > MOST { Err(format!("{cells} cells is too many at once")) } else { Ok(()) }
}

/// A line's commands: cut at each `;` outside double quotes.
fn split(line: &str) -> impl Iterator<Item = &str> {
    let mut quoted = false;
    line.split(move |c| {
        quoted ^= c == '"';
        c == ';' && !quoted
    })
}
