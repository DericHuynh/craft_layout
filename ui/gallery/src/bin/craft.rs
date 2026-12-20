//! Run ./craft i18n from the gallery. Catalog validity belongs to the same
//! message root used by the application. Only review metadata is handled here.
use craft_ui::{
    intl::Language,
    strings::{Schema, stamp},
};
use craft_ui_gallery::GalleryMessage;
use std::{
    collections::BTreeMap,
    env, fs,
    io::{self, Write},
    path::Path,
    process::ExitCode,
};

#[path = "craft/history.rs"]
mod history;

#[path = "craft/preview.rs"]
mod preview;

const USAGE: &str = r#"Usage: ./craft i18n COMMAND
  add TAG      Create a translation in locales/TAG.txt with English seeds
  extract      Print the English reference catalog with notes and source stamps
  check [TAG]  Check all catalogs or just TAG, including pending translations
  stamp [TAG]  Record today's English for reviewed entries without a stamp
  diff TAG     Compare previous English, current English and translations offline
  preview TAG [Family::Key]  Inspect messages on phone and desktop renders

Replace each English seed, or remove its TODO comment if identical text is intentional.
For changed English, review the translation and remove its old #stamp before stamping."#;

fn main() -> ExitCode {
    match run(&env::args().skip(1).collect::<Vec<_>>()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[String]) -> io::Result<()> {
    env::set_current_dir(env!("CARGO_MANIFEST_DIR"))?;
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["i18n"] | ["i18n", "--help"] | ["--help"] => println!("{USAGE}"),
        ["i18n", "extract"] => extract(&mut io::stdout().lock(), "en")?,
        ["i18n", "add", tag] => {
            let tag = locale(tag)?;
            fs::create_dir_all("locales")?;
            let path = format!("locales/{tag}.txt");
            let mut source = Vec::new();
            extract(&mut source, &tag)?;
            history::remember()?;
            create(Path::new(&path), &source)?;
            println!(
                "Created {path}. Replace the English seeds, then run ./craft i18n check {tag}"
            );
        }
        ["i18n", command @ ("check" | "stamp"), tags @ ..] if tags.len() <= 1 => {
            let mut failed = false;
            for tag in catalogs(tags.first().copied())? {
                failed |= !check(&tag, *command == "stamp")?;
            }
            if failed {
                return Err(io::Error::other("Catalog review required."));
            }
        }
        ["i18n", "diff", tag] => preview::diff(&locale(tag)?)?,
        ["i18n", "preview", tag, key @ ..] if key.len() <= 1 => {
            let tag = locale(tag)?;
            if !Path::new(&format!("locales/{tag}.txt")).is_file() {
                return Err(io::Error::other(format!(
                    "Run ./craft i18n add {tag} first."
                )));
            }
            preview::render(&tag, key.first().copied())?;
        }
        _ => return Err(io::Error::other(USAGE)),
    }
    Ok(())
}

fn locale(tag: &str) -> io::Result<String> {
    let tag = Language::parse(tag)
        .map_err(|_| io::Error::other(format!("Invalid locale {tag:?}")))?
        .tag();
    if tag == "en" {
        return Err(io::Error::other("English is the source language."));
    }
    Ok(tag)
}

fn catalogs(tag: Option<&str>) -> io::Result<Vec<String>> {
    if let Some(tag) = tag {
        return Ok(vec![locale(tag)?]);
    }
    let mut tags = Vec::new();
    for file in fs::read_dir("locales")? {
        let path = file?.path();
        if path.extension().is_some_and(|ext| ext == "txt") {
            let tag = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            if locale(tag)? != tag {
                return Err(io::Error::other(format!(
                    "Noncanonical locale filename {}",
                    path.display()
                )));
            }
            tags.push(tag.to_owned());
        }
    }
    if tags.is_empty() {
        return Err(io::Error::other("No locales/*.txt catalogs."));
    }
    tags.sort();
    Ok(tags)
}

// Match Catalog::embedded. A final space needs an escape because the parser
// trims the line ending. Escaping the last space protects any preceding ones.
fn escape(text: &str) -> String {
    let mut text = text.replace('\\', "\\\\").replace('\n', "\\n");
    if text.ends_with(' ') {
        text.pop();
        text.push_str("\\s");
    }
    text
}

fn templates(message: &Schema) -> impl Iterator<Item = (String, &'static str, u32)> {
    let primary = (message.name.to_owned(), message.english, message.stamp);
    std::iter::once(primary).chain(message.parts.iter().map(move |&(part, english)| {
        let suffix = if part == "AccessKey" {
            "access-key".to_owned()
        } else {
            part.to_ascii_lowercase()
        };
        (
            format!("{}.{suffix}", message.name),
            english,
            stamp(english, message.arity, message.names),
        )
    }))
}

const TODO: &str = "# TODO review English: ";

fn extract(out: &mut impl Write, tag: &str) -> io::Result<()> {
    writeln!(
        out,
        r"# Preserve placeholders. Escapes: \n newline, \s space, \\ backslash."
    )?;
    if tag != "en" {
        writeln!(
            out,
            "# Replace English seeds. Delete a TODO if a translation must match English."
        )?;
    }
    for namespace in GalleryMessage::namespaces() {
        writeln!(out, "\n# catalog {} {tag} version 1", namespace.name)?;
        for message in namespace.messages {
            let note = message.note();
            if !note.is_empty() {
                writeln!(out, "# {}", escape(&note))?;
            }
            if message.arity > 0 {
                write!(out, "# Arguments:")?;
                for i in 0..message.arity {
                    let name = message
                        .names
                        .get(i)
                        .map_or_else(|| i.to_string(), |s| s.to_string());
                    write!(out, " {{{name}}}")?;
                }
                writeln!(out)?;
            }
            for (key, english, stamp) in templates(message) {
                let english = escape(english);
                if tag != "en" {
                    writeln!(out, "{TODO}{english}")?;
                }
                writeln!(out, "{key} #{stamp:08x} = {english}")?;
            }
        }
    }
    Ok(())
}

fn validate(tag: &str, source: &str) -> Vec<String> {
    let mut errors = GalleryMessage::check_catalog(tag, source);
    let mut missing: std::collections::BTreeSet<_> = craft_ui::text::missing_glyphs(source, &[])
        .into_iter()
        .collect();
    for (line, entry) in source.lines().enumerate() {
        if missing.is_empty() {
            break;
        }
        if entry.starts_with('#') {
            continue;
        }
        let Some((header, value)) = entry.split_once(" = ") else {
            continue;
        };
        let key = header.split_whitespace().next().unwrap_or_default();
        for ch in value.chars().filter(|ch| missing.remove(ch)) {
            errors.push(format!(
                "line {}: {key} needs a fallback font for {ch} (U+{:04X})",
                line + 1,
                ch as u32
            ));
        }
    }
    errors
}

fn check(tag: &str, write_stamps: bool) -> io::Result<bool> {
    let path = format!("locales/{tag}.txt");
    let source =
        fs::read_to_string(&path).map_err(|e| io::Error::new(e.kind(), format!("{path}: {e}")))?;
    let errors = validate(tag, &source);
    for error in &errors {
        eprintln!("{path}:{}", error.strip_prefix("line ").unwrap_or(error));
    }
    if !errors.is_empty() {
        eprintln!("Compare source changes with ./craft i18n diff {tag}.");
        return Ok(false);
    }

    let Review {
        pending,
        missing,
        updated,
        count,
    } = review(&source);
    if !pending.is_empty() {
        for problem in pending.iter().take(8) {
            eprintln!("{path}:{problem}");
        }
        eprintln!(
            "{path}: {} pending. Translate or remove the TODO for intentional matches.",
            pending.len()
        );
        return Ok(false);
    }
    if write_stamps {
        history::remember()?;
    } else if missing > 0 {
        eprintln!(
            "{path}: {missing} entries without a source stamp. Review and run ./craft i18n stamp {tag}."
        );
        return Ok(false);
    }
    if write_stamps && missing > 0 {
        let file = Path::new(&path);
        if !file.symlink_metadata()?.is_file() {
            return Err(io::Error::other(format!(
                "Expected a regular file at {path}"
            )));
        }
        let staging = file.with_extension("staging");
        create(&staging, updated.as_bytes())?;
        if fs::read_to_string(file)? != source {
            fs::remove_file(&staging)?;
            return Err(io::Error::other(format!(
                "{path} changed during review. Retry."
            )));
        }
        fs::rename(staging, file)?;
        println!("{path}: stamped {missing} entries.");
    } else {
        println!("{path}: {count} entries checked, {missing} without a source stamp.");
    }
    Ok(true)
}

struct Review {
    pending: Vec<String>,
    count: usize,
    missing: usize,
    updated: String,
}

// Called only after the root has checked the syntax, keys, templates and
// existing source stamps. Preserve comments, whitespace and line endings.
fn review(source: &str) -> Review {
    let mut stamps = BTreeMap::new();
    for namespace in GalleryMessage::namespaces() {
        for message in namespace.messages {
            for (key, _, stamp) in templates(message) {
                stamps.insert((namespace.name, key), stamp);
            }
        }
    }
    let mut section = "";
    let mut original = None;
    let mut pending = Vec::new();
    let mut missing = 0;
    let mut updated = String::new();
    for (index, line) in source.split_inclusive('\n').enumerate() {
        if let Some(header) = line.strip_prefix("# catalog ") {
            section = header.split_whitespace().next().unwrap_or_default();
        }
        if !line.starts_with('#')
            && let Some((head, value)) = line.split_once(" = ")
        {
            let key = head.split_once(" #").map_or(head, |(key, _)| key).trim();
            if original.take() == Some(value.trim_end()) {
                pending.push(format!(
                    "{}: {section}::{key} still has its English seed",
                    index + 1
                ));
            }
            if !head.contains(" #")
                && let Some(stamp) = stamps.get(&(section, key.into()))
            {
                missing += 1;
                updated.push_str(&format!("{head} #{stamp:08x} = {value}"));
                continue;
            }
        }
        original = line.trim_end().strip_prefix(TODO);
        updated.push_str(line);
    }
    Review {
        pending,
        count: stamps.len(),
        missing,
        updated,
    }
}

fn create(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = fs::File::create_new(path)
        .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))?;
    if let Err(e) = file.write_all(bytes) {
        let _ = fs::remove_file(path);
        return Err(e);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracted_messages_round_trip_with_stamps_and_translator_context() {
        for tag in ["en", "fr"] {
            let mut bytes = Vec::new();
            extract(&mut bytes, tag).unwrap();
            let source = String::from_utf8(bytes).unwrap();
            let errors = validate(tag, &source);
            assert!(errors.is_empty(), "{errors:?}");
            assert!(source.contains("# Arguments: {0}"));
            let result = review(&source);
            assert_eq!(result.updated, source);
            assert_eq!(result.missing, 0);
            assert_eq!(
                result.pending.len(),
                if tag == "en" { 0 } else { result.count }
            );
        }
    }

    #[test]
    fn stamp_preserves_translation_bytes_and_existing_stamps() {
        let source = "# catalog KitMessage fr version 1\r\n# TODO review English: Close\r\nClose = Fermer\r\nClear #00000000 = Effacer";
        let result = review(source);
        assert!(result.pending.is_empty());
        assert_eq!(result.missing, 1);
        let stamp = stamp("Close", 0, &[]);
        assert_eq!(
            result.updated,
            source.replace("Close = ", &format!("Close #{stamp:08x} = "))
        );
        assert_eq!(review(&result.updated).updated, result.updated);
    }

    #[test]
    fn reject_paths_and_protect_existing_files() {
        assert!(locale("../fr").is_err());
        assert!(locale("en").is_err());
        assert_eq!(locale("fr_ca").unwrap(), "fr-CA");
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
        fs::create_dir_all(&root).unwrap();
        let path = root.join(format!("test-catalog-{}.txt", std::process::id()));
        create(&path, b"original").unwrap();
        assert_eq!(
            create(&path, b"replacement").unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(fs::read(&path).unwrap(), b"original");
        fs::remove_file(path).unwrap();
    }
}
