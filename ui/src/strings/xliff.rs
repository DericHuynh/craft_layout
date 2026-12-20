//! A language's catalog to and from XLIFF 2.0, for a translation vendor
//! (`ui/docs/design/REDESIGN.md` 3.10, fix 2): each message a unit, its English the
//! source, the language's text the target, its doc comment the
//! translator's note. Vendors never see Rust; their work comes back as a
//! catalog ([`import`](crate::strings::xliff::import)), loaded and checked as any other.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::Catalog;
use super::catalog::{part_name, part_of_variant};
use crate::name::Message;
use alloc::string::String;
use core::fmt::Write as _;

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

/// `M`'s messages as XLIFF for `language`, with the targets `translated`
/// has (none for a language not started yet).
pub fn export<M: Message>(translated: Option<&Catalog<M>>, language: &str) -> String {
    let file = core::any::type_name::<M>().rsplit("::").next().unwrap_or("messages");
    let mut out = String::new();
    let _ = writeln!(out, r#"<?xml version="1.0" encoding="UTF-8"?>"#);
    let _ = writeln!(out, r#"<xliff xmlns="urn:oasis:names:tc:xliff:document:2.0" version="2.0" srcLang="en" trgLang="{}">"#, escape(language));
    let _ = writeln!(out, r#"  <file id="{}">"#, escape(file));
    for message in M::schema() {
        let texts = core::iter::once((String::from(message.name), message.english, None))
            .chain(message.parts.iter().filter_map(|(part, english)| part_of_variant(part).map(|p| (alloc::format!("{}.{}", message.name, part_name(p)), *english, Some(p)))));
        for (id, english, part) in texts {
            let _ = writeln!(out, r#"    <unit id="{}">"#, escape(&id));
            let note = message.note();
            if !note.is_empty() && part.is_none() { let _ = writeln!(out, "      <notes><note>{}</note></notes>", escape(&note)); }
            let target = translated.and_then(|c| c.entry(message.name, part));
            match target {
                Some(target) => { let _ = writeln!(out, "      <segment><source>{}</source><target>{}</target></segment>", escape(english), escape(&target)); }
                None => { let _ = writeln!(out, "      <segment><source>{}</source></segment>", escape(english)); }
            }
            let _ = writeln!(out, "    </unit>");
        }
    }
    let _ = writeln!(out, "  </file>");
    let _ = writeln!(out, "</xliff>");
    out
}

/// A vendor's XLIFF back as a catalog's text for `M` at schema `version`:
/// each unit with a target becomes an entry; load it with
/// [`Catalog::load`], which checks it.
pub fn import<M: Message>(xliff: &str, version: u32) -> String {
    let language = xliff.split("trgLang=\"").nth(1).and_then(|r| r.split('"').next()).unwrap_or("en");
    let file = core::any::type_name::<M>().rsplit("::").next().unwrap_or("messages");
    let mut out = alloc::format!("# catalog {file} {} version {version}\n", unescape(language));
    for unit in xliff.split("<unit id=\"").skip(1) {
        let Some((id, rest)) = unit.split_once('"') else { continue };
        let Some(target) = rest.split("<target>").nth(1).and_then(|t| t.split("</target>").next()) else { continue };
        let _ = writeln!(out, "{} = {}", unescape(id), unescape(target));
    }
    out
}
