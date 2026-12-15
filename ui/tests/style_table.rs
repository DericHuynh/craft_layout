//! The table the Tailwind helpers come from (`src/style/tailwind.rs`, the
//! `tailwind` feature): each family (`p`, `mx`, `w`, `rounded_t`, ..) is a
//! prefix, the core call it stands for, and a scale of suffixes (`4`,
//! `1_2`, `auto`, `lg`). The helpers are written out (rustdoc, go-to-
//! definition and `#[inline(always)]` see plain methods); this file is
//! where they are edited.
//!
//! - `generated_code_is_current` renders the helpers into the
//!   `@generated` region of each trait in `tailwind.rs`, and every
//!   helper's call against its core call into `style_table/calls.rs`, and
//!   fails when either differs. `STYLE_TABLE_WRITE=1 cargo test --test
//!   style_table` rewrites both.
//! - `each_helper_is_its_core_call` calls every helper in the table and
//!   checks it sets what its core call sets (`p_4` is
//!   `padding(Sides::ALL, space(4.0))`), and that it sets something.

#[path = "style_table/calls.rs"]
mod calls;

use craft_ui::prelude::*;

// The scales.

/// One step of a scale: its suffix, the value as the helper's body writes
/// it, and as a user writes it in the core call.
struct Step {
    suffix: String,
    kind: Kind,
}

#[derive(Clone, Copy)]
enum Kind {
    /// A multiple of 4 px (`4` is 16 px), or 1 px (`px`); negated when `neg`.
    Px { px: f32, space: Option<f32>, neg: bool },
    /// A fraction of the parent (`1_2`, `full`); negated when `neg`.
    Frac { num: u8, den: u8, neg: bool },
    Auto,
    /// The theme's radius.
    Theme,
}

/// Tailwind's spacing scale: `px`, then quarter-rem steps (`4` is 16 px).
const SPACING: [&str; 37] = [
    "0", "px", "0p5", "1", "1p5", "2", "2p5", "3", "3p5", "4", "5", "6", "7", "8", "9", "10", "11", "12", "14", "16", "20", "24", "28",
    "32", "36", "40", "44", "48", "52", "56", "60", "64", "72", "80", "96", "112", "128",
];

/// Fractions of the parent, as `num_den`; then `full`.
const FRACTIONS: [(u8, u8); 13] = [(1, 2), (1, 3), (2, 3), (1, 4), (2, 4), (3, 4), (1, 5), (2, 5), (3, 5), (4, 5), (1, 6), (5, 6), (1, 12)];

/// Corner radii by name, in px.
const RADII: [(&str, f32); 9] = [("none", 0.0), ("xs", 2.0), ("sm", 4.0), ("md", 6.0), ("lg", 8.0), ("xl", 12.0), ("2xl", 16.0), ("3xl", 24.0), ("full", 9999.0)];

/// Border widths, in px.
const BORDER_WIDTHS: [u8; 9] = [0, 1, 2, 3, 4, 5, 6, 7, 8];

fn spacing(neg: bool) -> Vec<Step> {
    SPACING
        .iter()
        .map(|&s| {
            let (px, space) = if s == "px" { (1.0, None) } else { let n: f32 = s.replace('p', ".").parse().unwrap(); (n * 4.0, Some(n)) };
            Step { suffix: if neg { format!("neg_{s}") } else { s.to_string() }, kind: Kind::Px { px, space, neg } }
        })
        .collect()
}

fn fractions(neg: bool) -> Vec<Step> {
    let pre = if neg { "neg_" } else { "" };
    FRACTIONS
        .iter()
        .map(|&(num, den)| Step { suffix: format!("{pre}{num}_{den}"), kind: Kind::Frac { num, den, neg } })
        .chain([Step { suffix: format!("{pre}full"), kind: Kind::Frac { num: 1, den: 1, neg } }])
        .collect()
}

fn auto() -> Step { Step { suffix: "auto".into(), kind: Kind::Auto } }

/// Widths and heights: spacing, fractions, `full`, `auto`.
fn sizes() -> Vec<Step> { spacing(false).into_iter().chain(fractions(false)).chain([auto()]).collect() }

/// Margins: spacing, each negated, `auto`.
fn margins() -> Vec<Step> { spacing(false).into_iter().zip(spacing(true)).flat_map(|(a, b)| [a, b]).chain([auto()]).collect() }

/// Insets: spacing, fractions and `full`, each negated, `auto`.
fn insets() -> Vec<Step> {
    let plain = spacing(false).into_iter().chain(fractions(false));
    let neg = spacing(true).into_iter().chain(fractions(true));
    plain.zip(neg).flat_map(|(a, b)| [a, b]).chain([auto()]).collect()
}

fn radii() -> Vec<Step> {
    RADII
        .iter()
        .map(|&(name, px)| Step { suffix: name.into(), kind: Kind::Px { px, space: None, neg: false } })
        .chain([Step { suffix: "theme".into(), kind: Kind::Theme }])
        .collect()
}

fn border_widths() -> Vec<Step> {
    BORDER_WIDTHS.iter().map(|&w| Step { suffix: w.to_string(), kind: Kind::Px { px: w as f32, space: None, neg: false } }).collect()
}

// How a step is written.

fn float(v: f32) -> String { format!("{v:?}") }

impl Kind {
    /// The value in the helper's body (`16.0`, `1.0 / 3.0`).
    fn raw(self) -> String {
        match self {
            Kind::Px { px, neg, .. } => float(if neg { -px } else { px }),
            Kind::Frac { num, den, neg } => {
                let sign = if neg { "-" } else { "" };
                if den == 1 { format!("{sign}1.0") } else { format!("{sign}{num}.0 / {den}.0") }
            }
            Kind::Auto | Kind::Theme => unreachable!("no number"),
        }
    }

    /// The value in the core call (`space(4.0)`, `-px(1.0)`, `relative(1.0 / 3.0)`).
    fn core(self) -> String {
        match self {
            Kind::Px { px, space, neg } => {
                let sign = if neg { "-" } else { "" };
                match space {
                    Some(n) => format!("{sign}space({})", float(n)),
                    None => format!("{sign}px({})", float(px)),
                }
            }
            Kind::Frac { .. } => format!("relative({})", self.raw()),
            Kind::Auto | Kind::Theme => unreachable!("written by the family"),
        }
    }

    /// The value in a doc comment (`16 px`, `−1/3 of the parent's`).
    fn doc(self) -> String {
        match self {
            Kind::Px { px, neg, .. } => format!("{}{} px", if neg { "-" } else { "" }, px),
            Kind::Frac { num, den, neg } => {
                let sign = if neg { "-" } else { "" };
                if den == 1 { format!("{sign}the parent's") } else { format!("{sign}{num}/{den} of the parent's") }
            }
            Kind::Auto => "auto".into(),
            Kind::Theme => "the theme's".into(),
        }
    }
}

// The families.

/// The trait a family's helpers are on, as `tailwind.rs` names it.
#[derive(Clone, Copy, PartialEq)]
enum Trait {
    Tailwind,
    Container,
    Margins,
    Insets,
}

const TRAITS: [(Trait, &str); 4] = [(Trait::Tailwind, "Tailwind"), (Trait::Container, "TailwindContainer"), (Trait::Margins, "TailwindMargins"), (Trait::Insets, "TailwindInsets")];

struct Family {
    on: Trait,
    prefix: &'static str,
    /// What it sets, for the doc comment ("Width").
    what: &'static str,
    steps: Vec<Step>,
    /// The helper's body for a step.
    body: Box<dyn Fn(Kind) -> String>,
    /// The core call for a step, on `r()`.
    core: Box<dyn Fn(Kind) -> String>,
}

fn length(k: Kind) -> String {
    match k {
        Kind::Px { .. } => format!("Length::Px({})", k.raw()),
        Kind::Frac { .. } => format!("Length::Frac({})", k.raw()),
        Kind::Auto => "Length::Auto".into(),
        Kind::Theme => unreachable!(),
    }
}

fn length_core(k: Kind) -> String {
    if let Kind::Auto = k { "Length::Auto".into() } else { k.core() }
}

/// Sizing: `(prefix, what, ops, axes)`; `ops` writes the body's op for
/// each axis it sets.
fn sizing(prefix: &'static str, what: &'static str, ops: &'static [&'static str], call: &'static str, axes: &'static str) -> Family {
    Family {
        on: Trait::Tailwind,
        prefix,
        what,
        steps: sizes(),
        body: Box::new(move |k| {
            let value = length(k);
            let wrapped = |op: &str| if op.starts_with("Min") || op.starts_with("Max") { format!("Op::{op}(Some({value}))") } else { format!("Op::{op}({value})") };
            let chain: String = ops.iter().map(|op| format!(".op({})", wrapped(op))).collect();
            format!("self{chain}")
        }),
        core: Box::new(move |k| format!("{call}(Axes::{axes}, {})", length_core(k))),
    }
}

fn sided(on: Trait, prefix: &'static str, what: &'static str, steps: Vec<Step>, mask: &'static str, sides: &'static str, kind: &'static str) -> Family {
    Family {
        on,
        prefix,
        what,
        steps,
        body: Box::new(move |k| match kind {
            "padding" => format!("self.op(Op::Padding({mask}, {}))", k.raw()),
            "border" => format!("self.op(Op::BorderWidth({mask}, {}))", k.raw()),
            "margin" => match k {
                Kind::Auto => format!("self.item_op(Op::Margin({mask}, MarginValue::Auto))"),
                _ => format!("self.item_op(Op::Margin({mask}, MarginValue::Px({})))", k.raw()),
            },
            "inset" => match k {
                Kind::Auto => format!("self.item_op(Op::Inset({mask}, InsetValue::Auto))"),
                Kind::Frac { .. } => format!("self.item_op(Op::Inset({mask}, InsetValue::Frac({})))", k.raw()),
                _ => format!("self.item_op(Op::Inset({mask}, InsetValue::Px({})))", k.raw()),
            },
            _ => unreachable!(),
        }),
        core: Box::new(move |k| match (kind, k) {
            ("margin", Kind::Auto) => format!("margin(Sides::{sides}, MarginValue::Auto)"),
            ("inset", Kind::Auto) => format!("inset(Sides::{sides}, InsetValue::Auto)"),
            _ => format!("{kind}(Sides::{sides}, {})", k.core()),
        }),
    }
}

fn gap(prefix: &'static str, what: &'static str, axis: u8, axes: &'static str) -> Family {
    Family {
        on: Trait::Container,
        prefix,
        what,
        steps: spacing(false),
        body: Box::new(move |k| format!("self.op(Op::Gap({axis}, {}))", k.raw())),
        core: Box::new(move |k| format!("gap(Axes::{axes}, {})", k.core())),
    }
}

fn rounded(prefix: &'static str, what: &'static str, mask: &'static str, corners: &'static str) -> Family {
    Family {
        on: Trait::Tailwind,
        prefix,
        what,
        steps: radii(),
        body: Box::new(move |k| match k {
            Kind::Theme => format!("self.op(Op::ThemeRadius({mask}))"),
            _ => format!("self.op(Op::Radius({mask}, {}))", k.raw()),
        }),
        core: Box::new(move |k| match k {
            Kind::Theme => format!("radius(Corners::{corners}, Radius::Theme)"),
            _ => format!("radius(Corners::{corners}, {})", k.core()),
        }),
    }
}

/// Every family, in the order `tailwind.rs` lists them.
fn families() -> Vec<Family> {
    let t = Trait::Tailwind;
    vec![
        sizing("w", "Width", &["Width"], "size", "X"),
        sizing("h", "Height", &["Height"], "size", "Y"),
        sizing("size", "Width and height", &["Width", "Height"], "size", "BOTH"),
        sizing("min_w", "Least width", &["MinW"], "min_size", "X"),
        sizing("min_h", "Least height", &["MinH"], "min_size", "Y"),
        sizing("min_size", "Least width and height", &["MinW", "MinH"], "min_size", "BOTH"),
        sizing("max_w", "Greatest width", &["MaxW"], "max_size", "X"),
        sizing("max_h", "Greatest height", &["MaxH"], "max_size", "Y"),
        sizing("max_size", "Greatest width and height", &["MaxW", "MaxH"], "max_size", "BOTH"),
        sided(t, "p", "Padding", spacing(false), "ALL", "ALL", "padding"),
        sided(t, "pt", "Top padding", spacing(false), "T", "TOP", "padding"),
        sided(t, "pr", "Right padding", spacing(false), "R", "RIGHT", "padding"),
        sided(t, "pb", "Bottom padding", spacing(false), "B", "BOTTOM", "padding"),
        sided(t, "pl", "Left padding", spacing(false), "L", "LEFT", "padding"),
        sided(t, "px", "Left and right padding", spacing(false), "L | R", "X", "padding"),
        sided(t, "py", "Top and bottom padding", spacing(false), "T | B", "Y", "padding"),
        rounded("rounded", "Corner radius", "TL | TR | BR | BL", "ALL"),
        rounded("rounded_t", "Top corners' radius", "TL | TR", "TOP"),
        rounded("rounded_r", "Right corners' radius", "TR | BR", "RIGHT"),
        rounded("rounded_b", "Bottom corners' radius", "BR | BL", "BOTTOM"),
        rounded("rounded_l", "Left corners' radius", "TL | BL", "LEFT"),
        rounded("rounded_tl", "Top left corner's radius", "TL", "TOP_LEFT"),
        rounded("rounded_tr", "Top right corner's radius", "TR", "TOP_RIGHT"),
        rounded("rounded_br", "Bottom right corner's radius", "BR", "BOTTOM_RIGHT"),
        rounded("rounded_bl", "Bottom left corner's radius", "BL", "BOTTOM_LEFT"),
        sided(t, "border", "Border width", border_widths(), "ALL", "ALL", "border"),
        sided(t, "border_t", "Top border width", border_widths(), "T", "TOP", "border"),
        sided(t, "border_r", "Right border width", border_widths(), "R", "RIGHT", "border"),
        sided(t, "border_b", "Bottom border width", border_widths(), "B", "BOTTOM", "border"),
        sided(t, "border_l", "Left border width", border_widths(), "L", "LEFT", "border"),
        sided(t, "border_x", "Left and right border width", border_widths(), "L | R", "X", "border"),
        sided(t, "border_y", "Top and bottom border width", border_widths(), "T | B", "Y", "border"),
        gap("gap", "Gap between children", 3, "BOTH"),
        gap("gap_x", "Gap between columns", 1, "X"),
        gap("gap_y", "Gap between rows", 2, "Y"),
        sided(Trait::Margins, "m", "Margin", margins(), "ALL", "ALL", "margin"),
        sided(Trait::Margins, "mt", "Top margin", margins(), "T", "TOP", "margin"),
        sided(Trait::Margins, "mr", "Right margin", margins(), "R", "RIGHT", "margin"),
        sided(Trait::Margins, "mb", "Bottom margin", margins(), "B", "BOTTOM", "margin"),
        sided(Trait::Margins, "ml", "Left margin", margins(), "L", "LEFT", "margin"),
        sided(Trait::Margins, "mx", "Left and right margin", margins(), "L | R", "X", "margin"),
        sided(Trait::Margins, "my", "Top and bottom margin", margins(), "T | B", "Y", "margin"),
        sided(Trait::Insets, "inset", "Every inset of a positioned element", insets(), "ALL", "ALL", "inset"),
        sided(Trait::Insets, "top", "Top inset of a positioned element", insets(), "T", "TOP", "inset"),
        sided(Trait::Insets, "right", "Right inset of a positioned element", insets(), "R", "RIGHT", "inset"),
        sided(Trait::Insets, "bottom", "Bottom inset of a positioned element", insets(), "B", "BOTTOM", "inset"),
        sided(Trait::Insets, "left", "Left inset of a positioned element", insets(), "L", "LEFT", "inset"),
    ]
}

// Rendering.

const BEGIN: &str = "    // @generated begin: from tests/style_table.rs, `STYLE_TABLE_WRITE=1 cargo test --test style_table`";
const END: &str = "    // @generated end";

/// The helpers of the families on `on`, as `tailwind.rs` holds them.
fn region(on: Trait) -> String {
    let mut out = String::new();
    for family in families().iter().filter(|f| f.on == on) {
        for step in &family.steps {
            out += &format!(
                "    /// {}: {}.\n    #[inline(always)]\n    fn {}_{}(self) -> Self {{ {} }}\n",
                family.what,
                step.kind.doc(),
                family.prefix,
                step.suffix,
                (family.body)(step.kind)
            );
        }
    }
    out
}

/// `tailwind.rs` with each trait's region rendered.
fn tailwind_rs(current: &str) -> String {
    let mut out = String::new();
    let mut lines = current.lines();
    let mut trait_name = None;
    while let Some(line) = lines.next() {
        if let Some(rest) = line.strip_prefix("pub trait ") {
            trait_name = rest.split(':').next().map(str::to_string);
        }
        out += line;
        out += "\n";
        if line == BEGIN {
            let name = trait_name.as_deref().expect("a region inside a trait");
            let (on, _) = TRAITS.iter().find(|(_, n)| *n == name).unwrap_or_else(|| panic!("no families on {name}"));
            out += &region(*on);
            for skipped in lines.by_ref() {
                if skipped == END {
                    out += END;
                    out += "\n";
                    break;
                }
            }
        }
    }
    out
}

/// `style_table/calls.rs`: every helper beside its core call.
fn calls_rs() -> String {
    let mut out = String::from(
        "// @generated by tests/style_table.rs (`STYLE_TABLE_WRITE=1 cargo test --test style_table`).\n\
         // Every helper in the table, called beside the core call it stands for.\n\n\
         use craft_ui::prelude::*;\n\
         use craft_ui::style::{InsetValue, MarginValue};\n\n\
         /// `(name, the helper's style, the core call's style)` for every helper.\n\
         pub fn helpers() -> Vec<(&'static str, StyleRefinement, StyleRefinement)> {\n    \
         let r = StyleRefinement::default;\n    vec![\n",
    );
    for family in families() {
        for step in &family.steps {
            let name = format!("{}_{}", family.prefix, step.suffix);
            out += &format!("        (\"{name}\", r().{name}(), r().{}),\n", (family.core)(step.kind));
        }
    }
    out += "    ]\n}\n";
    out
}

fn path(rel: &str) -> std::path::PathBuf { std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(rel) }

#[test]
fn generated_code_is_current() {
    let write = std::env::var_os("STYLE_TABLE_WRITE").is_some();
    let tailwind = path("src/style/tailwind.rs");
    let current = std::fs::read_to_string(&tailwind).unwrap();
    for (_, name) in TRAITS {
        let at = current.find(&format!("pub trait {name}:")).unwrap_or_else(|| panic!("tailwind.rs has no trait {name}"));
        let body = &current[at..at + current[at..].find("\n}\n").unwrap()];
        assert!(body.contains(BEGIN) && body.contains(END), "trait {name} has no @generated region");
    }
    let calls = path("tests/style_table/calls.rs");
    let stale: Vec<_> = [(tailwind, tailwind_rs(&current)), (calls.clone(), calls_rs())]
        .into_iter()
        .filter(|(file, want)| std::fs::read_to_string(file).ok().as_deref() != Some(want.as_str()))
        .collect();
    if write {
        for (file, want) in &stale {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, want).unwrap();
        }
    } else {
        let names: Vec<_> = stale.iter().map(|(file, _)| file.display().to_string()).collect();
        assert!(names.is_empty(), "out of date with the table: {names:?}; run STYLE_TABLE_WRITE=1 cargo test --test style_table");
    }
}

#[test]
fn each_helper_is_its_core_call() {
    let helpers = calls::helpers();
    let listed: usize = families().iter().map(|f| f.steps.len()).sum();
    assert_eq!(helpers.len(), listed, "calls.rs lists every helper in the table");
    let mut names = std::collections::BTreeSet::new();
    for (name, helper, core) in helpers {
        assert!(names.insert(name), "{name} twice");
        assert_eq!(helper, core, "{name}");
        assert_ne!(helper, StyleRefinement::default(), "{name} sets nothing");
    }
}

/// The helpers are on every element and component: `Tailwind`, the
/// margins and the insets wherever `Styled` is, the gaps wherever children
/// are laid out.
#[test]
fn helpers_reach_every_element_type() {
    fn styled<T: Styled>(t: T) -> T { t.w_4().p_2().rounded_lg().border_1().m_neg_1().mx_auto().top_0().inset_1_2() }
    fn container<T: ContainerStyle>(t: T) -> T { styled(t).gap_2().gap_x_px() }
    let _ = container(div());
    let _ = styled(craft_ui::rx::components::Separator::horizontal());
    let _ = styled(craft_ui::recipe::Look::default());
    let _ = styled(StyleRefinement::default());
}
