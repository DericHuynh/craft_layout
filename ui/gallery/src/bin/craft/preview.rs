//! Reuse the render tests so a translator sees exactly the scenes CI checked.
use std::{
    collections::BTreeSet, env, fmt::Write as _, fs, io, path::Path, process::Command,
    time::SystemTime,
};

use super::history::{self, Entry};

fn directory(tag: &str) -> io::Result<std::path::PathBuf> {
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_err(io::Error::other)?;
    let root = Path::new("target/i18n");
    fs::create_dir_all(root)?;
    let dir = root.join(format!("{tag}-{}", now.as_millis()));
    fs::create_dir(&dir)?;
    Ok(dir)
}

pub fn diff(tag: &str) -> io::Result<()> {
    let entries = history::entries(tag)?;
    let count = entries.iter().filter(|e| e.state != "Current").count();
    let path = directory(tag)?.join("index.html");
    fs::write(&path, report(tag, &entries, None, None)?)?;
    println!(
        "Entries needing review: {count}. Source comparison: {}",
        path.canonicalize()?.display()
    );
    Ok(())
}

pub fn render(tag: &str, key: Option<&str>) -> io::Result<()> {
    let entries = history::entries(tag)?;
    if let Some(key) = key
        && !entries.iter().any(|e| e.key == key)
    {
        return Err(io::Error::other(format!(
            "Unknown message {key}. Use Family::Key."
        )));
    }
    // Never show stale screenshots from a previous, partially failed run.
    let dir = directory(tag)?;
    let status = Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .args(["test", "--test", "localized", "render_"])
        .env("GALLERY_PREVIEW_LOCALE", tag)
        .env("GALLERY_SCREENSHOTS", dir.canonicalize()?)
        .status()?;
    let path = dir.join("index.html");
    let mut html = report(tag, &entries, Some(&dir), key)?;
    html.push_str(&index(&dir, tag, status.success())?);
    fs::write(&path, html)?;
    println!("Preview: {}", path.canonicalize()?.display());
    if !status.success() {
        return Err(io::Error::other(
            "Render checks failed. The index includes any completed screenshots.",
        ));
    }
    Ok(())
}

fn html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

// Read the harness's typed locations. A visible label takes priority over
// its enclosing control's accessible name. Keep repeated visible instances.
fn locations(dir: &Path, tag: &str) -> io::Result<String> {
    let mut boxes = BTreeSet::new();
    for item in fs::read_dir(dir)? {
        let path = item?.path();
        if path.extension().is_none_or(|s| s != "messages") || !path.with_extension("svg").is_file()
        {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let Some((w, name)) = stem
            .strip_prefix(tag)
            .and_then(|s| s.strip_prefix('-'))
            .and_then(|s| s.split_once('-'))
        else {
            continue;
        };
        if !matches!(w, "390" | "1280")
            || !name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
        {
            continue;
        }
        let width = w.parse::<f32>().unwrap();
        let input = fs::read_to_string(&path)?;
        let mut visible = BTreeSet::new();
        for line in input.lines() {
            let mut fields = line.split_ascii_whitespace();
            let (Some(key), Some(kind)) = (fields.next(), fields.next()) else {
                continue;
            };
            let mut next = || {
                fields
                    .next()
                    .and_then(|n| n.parse::<f32>().ok())
                    .filter(|f| f.is_finite())
            };
            let (Some(x), Some(y), Some(dx), Some(dy)) = (next(), next(), next(), next()) else {
                continue;
            };
            let (right, bottom) = ((x + dx).min(width), (y + dy).min(1400.0));
            let (x, y) = (x.max(0.0), y.max(0.0));
            if x >= right || y >= bottom {
                continue;
            }
            if kind == "ink" {
                visible.insert(key);
            } else if kind != "label" || visible.contains(key) {
                continue;
            }
            boxes.insert(format!(
                "{key} {name} {w} {kind} {x} {y} {:.2} {:.2}",
                right - x,
                bottom - y
            ));
        }
    }
    Ok(boxes.into_iter().collect::<Vec<_>>().join("\n"))
}

// No caption, default value or user-supplied argument is invented for a
// missing scene. Show the catalog template with the real bundled faces.
fn samples(dir: &Path, tag: &str, entries: &[Entry], boxes: &str) -> io::Result<()> {
    use craft_ui::{prelude::*, style::Dir};
    let located = boxes
        .lines()
        .filter_map(|row| row.split_once(' ').map(|p| p.0))
        .collect::<BTreeSet<_>>();
    let dir = dir.join("samples");
    fs::create_dir_all(&dir)?;
    let direction = if craft_ui::strings::right_to_left(tag) {
        Dir::Rtl
    } else {
        Dir::Ltr
    };
    let value = HostCell::new(String::new());
    let read = value.clone();
    let mut app = Harness::rx(360.0, 120.0, move |_| {
        column()
            .dir(direction)
            .p_4()
            .bg(rgb(0x242424))
            .text_color(rgb(0xfafafa))
            .child(
                div()
                    .text_sm()
                    .child(text(move |cx| Text::data(read.get(cx)))),
            )
            .into()
    });
    for e in entries {
        if located.contains(e.key.as_str()) || e.translation.is_empty() {
            continue;
        }
        let template = e
            .translation
            .split(r"\\")
            .map(|part| part.replace(r"\n", "\n").replace(r"\s", " "))
            .collect::<Vec<_>>()
            .join("\\");
        // Reserve at most one row per character, including explicit breaks,
        // then fit the proof to the measured ink and the card padding.
        let max_height = 32.0 + (template.chars().count() + 1) as f32 * 24.0;
        value.set(template);
        app.resize(360.0, max_height);
        let bottom = app
            .text_inks()
            .iter()
            .map(|(_, b)| b.bottom())
            .fold(0.0, f32::max);
        app.resize(360.0, (bottom + 16.0).ceil().max(52.0));
        fs::write(dir.join(format!("{}.svg", e.line)), app.svg())?;
    }
    Ok(())
}

fn report(
    tag: &str,
    entries: &[Entry],
    dir: Option<&Path>,
    key: Option<&str>,
) -> io::Result<String> {
    let mut rows = String::new();
    for e in entries {
        writeln!(rows, r#"<option data-state="{}" data-line="{}" data-old="{}" data-current="{}" data-translation="{}">{}</option>"#,
            e.state, e.line, html(&e.old), html(&e.current), html(&e.translation), html(&e.key)).unwrap();
    }
    let boxes = dir
        .map(|path| locations(path, tag))
        .transpose()?
        .unwrap_or_default();
    if let Some(dir) = dir {
        samples(dir, tag, entries, &boxes)?;
    }
    // Substitute translator content last. Never interpolate it into script.
    Ok(include_str!("review.html")
        .replace("@TAG@", &html(tag))
        .replace("@MODE@", if dir.is_some() { "preview" } else { "diff" })
        .replace("@KEY@", &html(key.unwrap_or_default()))
        .replace("@LOCATIONS@", &html(&boxes))
        .replace("@ENTRIES@", &rows))
}

fn index(dir: &Path, tag: &str, passed: bool) -> io::Result<String> {
    let mut names = BTreeSet::new();
    for file in fs::read_dir(dir)? {
        let path = file?.path();
        if path.extension().is_none_or(|s| s != "svg") {
            continue;
        }
        let Some((width, name)) = path
            .file_stem()
            .and_then(|s| s.to_str())
            .and_then(|s| s.strip_prefix(tag))
            .and_then(|s| s.strip_prefix('-'))
            .and_then(|s| s.split_once('-'))
        else {
            continue;
        };
        if matches!(width, "390" | "1280")
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            names.insert(name.to_owned());
        }
    }
    if names.is_empty() {
        return Err(io::Error::other(format!("No {tag} screenshots produced.")));
    }
    let mut html = String::from("<details id=gallery><summary>Browse all views</summary>");
    if !passed {
        html.push_str("<p><strong>Render checks failed.</strong> Some views may be missing.</p>");
    }
    writeln!(
        html,
        "<p>{} views. Select a screenshot to inspect it at full size.</p><nav>",
        names.len()
    )
    .unwrap();
    for name in &names {
        writeln!(html, r##"<a href="#{name}">{name}</a>"##).unwrap();
    }
    html.push_str("</nav>");
    for name in names {
        writeln!(
            html,
            r##"<h2 id="{name}">{name} <a href="#top">Back to views</a></h2><div>"##
        )
        .unwrap();
        for width in [390, 1280] {
            let svg = format!("{tag}-{width}-{name}.svg");
            if dir.join(&svg).is_file() {
                writeln!(html, r#"<a href="{svg}">{width} px<img loading="lazy" alt="{name} in {tag}" width="{width}" height="1400" src="{svg}"></a>"#).unwrap();
            } else {
                writeln!(html, "<p>{width} px unavailable</p>").unwrap();
            }
        }
        html.push_str("</div>");
    }
    html.push_str("</details>");
    Ok(html)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paired_views_include_partial_failures_and_exclude_other_locales() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("target/index-test-{}", std::process::id()));
        fs::create_dir_all(dir.parent().unwrap()).unwrap();
        fs::create_dir(&dir).unwrap();
        assert!(index(&dir, "fr", true).is_err());
        for name in [
            "fr-390-Button.svg",
            "fr-1280-Button.svg",
            "fr-390-Form-invalid.svg",
            "fr-1280-page-Controls-dialog.svg",
            "fr-CA-390-Checkbox.svg",
            "es-390-Button.svg",
        ] {
            fs::write(dir.join(name), "<svg/>").unwrap();
        }
        let html = index(&dir, "fr", false).unwrap();
        fs::remove_dir_all(&dir).unwrap();
        assert!(html.contains("Render checks failed"));
        assert!(html.contains("3 views."));
        assert_eq!(html.matches("<img ").count(), 4);
        assert!(html.contains("Form-invalid"));
        assert!(html.contains("page-Controls-dialog"));
        assert!(html.contains("1280 px unavailable"));
        assert!(!html.contains("fr-CA"));
        assert!(!html.contains("es-390"));
    }
}

#[cfg(test)]
mod message_tests {
    use super::*;

    #[test]
    fn standalone_templates_render_without_claiming_a_gallery_location() {
        let dir = directory("proof").unwrap();
        let entries: Vec<_> = (1..=12)
            .map(|line| Entry {
                key: format!("Family::Key{line}"),
                state: "Current",
                line,
                old: String::new(),
                current: String::new(),
                translation: if line == 2 {
                    r"日本語\n{0}".into()
                } else {
                    format!("日本語{line}")
                },
            })
            .collect();
        samples(
            &dir,
            "ja",
            &entries,
            "Family::Key1 Button 390 ink 1 1 80 20",
        )
        .unwrap();
        assert!(!dir.join("samples/1.svg").exists());
        for line in 2..=12 {
            let svg = fs::read_to_string(dir.join(format!("samples/{line}.svg"))).unwrap();
            assert!(svg.contains("<path"), "no glyphs on line {line}");
            if line == 2 {
                assert!(!svg.contains("height=\"52\""));
            }
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn preview_keeps_instances_clips_bounds_and_escapes_catalog_text() {
        let dir = directory("test").unwrap();
        fs::write(dir.join("ja-390-Button.svg"), "<svg/>").unwrap();
        fs::write(dir.join("ja-390-Button.messages"),
            "StoryMsg::SaveChanges ink -1 20 30 40\nStoryMsg::SaveChanges ink 101 20 30 40\nStoryMsg::SaveChanges label 0 0 400 300\nKitMessage::Close label 360 10 60 40\nKitMessage::Close label 400 10 40 40\nKitMessage::Close label NaN 10 40 40").unwrap();
        let places = locations(&dir, "ja").unwrap();
        assert_eq!(places.lines().count(), 3);
        assert!(places.contains("StoryMsg::SaveChanges Button 390 ink 0 20 29.00 40.00"));
        assert!(places.contains("KitMessage::Close Button 390 label 360 10 30.00 40.00"));
        let entries = [Entry {
            key: "StoryMsg::SaveChanges".into(),
            state: "Changed",
            line: 3,
            old: "Save".into(),
            current: "Save changes".into(),
            translation: "変更を保存\"</option><script>alert(1)</script>".into(),
        }];
        let page = report("ja", &entries, Some(&dir), Some(&entries[0].key)).unwrap();
        fs::remove_dir_all(dir).unwrap();
        assert!(page.contains("変更を保存&quot;&lt;/option&gt;"));
        assert!(!page.contains("<script>alert"));
        assert!(page.contains("data-key=\"StoryMsg::SaveChanges\""));
        assert!(page.contains("data-old=\"Save\" data-current=\"Save changes\""));
    }
}
