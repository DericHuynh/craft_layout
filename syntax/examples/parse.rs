//! Parses a file and prints its tree: `parse <json|rust> <file> [named]`.
use craft_syntax::{langs, Document};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let lang = if args[1] == "json" { langs::json::language() } else { langs::rust::language() };
    let text = std::fs::read_to_string(&args[2]).unwrap();
    let doc = Document::parse(lang, &text);
    if args.get(3).is_some_and(|a| a == "named") { println!("{}", doc.tree().to_named_sexp()); } else { println!("{}", doc.tree().to_sexp()); }
    eprintln!("has_error {}", doc.tree().has_error());
}
