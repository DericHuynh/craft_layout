//! Compile complete source snapshots into data. Re-read before publishing:
//! a save that arrived while parsing invalidates the whole candidate.
use super::{Edit, HUB, Table, compatibility, syntax};
use proc_macro2::{TokenStream, TokenTree};
use quote::ToTokens;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::prelude::v1::*;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;
use std::{format, fs};

type Sites = BTreeMap<(String, usize), Edit>;

fn lower(source: &str) -> Result<(String, Sites), String> {
    // proc_macro2 lexes iteratively. Reject extreme nesting and long
    // operator chains before handing editor buffers to the recursive parser.
    let tokens = source.parse::<TokenStream>().map_err(|e| e.to_string())?;
    let mut stack = std::vec![(tokens.clone(), 0usize)];
    while let Some((group, depth)) = stack.pop() {
        if depth > 96 {
            return Err("excessive token nesting".into());
        }
        let mut chain = 0;
        for token in group {
            chain += 1;
            if chain > 512 {
                return Err("excessive expression length".into());
            }
            match token {
                TokenTree::Group(g) => stack.push((g.stream(), depth + 1)),
                TokenTree::Punct(p) if matches!(p.as_char(), ';' | ',') => chain = 0,
                _ => {}
            }
        }
    }
    let mut file = syn::parse2::<syn::File>(tokens).map_err(|e| e.to_string())?;
    // A file can contain inline modules and local functions. Reject
    // duplicate names, including associated functions, before emitting
    // changes keyed by (file, view name, ordinal).
    #[derive(Default)]
    struct Views {
        names: BTreeSet<String>,
        ambiguous: bool,
        sites: Sites,
    }
    fn is_view(attrs: &[syn::Attribute]) -> bool {
        attrs
            .iter()
            .any(|a| a.path().segments.last().is_some_and(|s| s.ident == "view"))
    }
    impl syn::visit_mut::VisitMut for Views {
        fn visit_item_fn_mut(&mut self, f: &mut syn::ItemFn) {
            syn::visit_mut::visit_item_fn_mut(self, f);
            if is_view(&f.attrs) {
                let name = f.sig.ident.to_string();
                self.ambiguous |= !self.names.insert(name.clone());
                for (i, edit) in syntax::lower(f).into_iter().enumerate() {
                    self.sites.insert((name.clone(), i), edit);
                }
            }
        }
        fn visit_impl_item_fn_mut(&mut self, f: &mut syn::ImplItemFn) {
            syn::visit_mut::visit_impl_item_fn_mut(self, f);
            if is_view(&f.attrs) {
                self.ambiguous |= !self.names.insert(f.sig.ident.to_string());
            }
        }
    }
    let mut views = Views::default();
    syn::visit_mut::VisitMut::visit_file_mut(&mut views, &mut file);
    if views.ambiguous {
        return Err("ambiguous view identity".into());
    }
    Ok((file.to_token_stream().to_string(), views.sites))
}

fn schema(sites: &Sites) -> Vec<u8> {
    let mut out = Vec::new();
    for ((name, index), edit) in sites {
        let tag = match edit {
            Edit::Predicate(_) => 0,
            Edit::Uppercase(_) => 1,
            Edit::Affine { .. } => 2,
            Edit::Layout { .. } => 3,
        };
        compatibility::push_site(&mut out, name.as_bytes(), *index, tag);
    }
    out
}

fn patch(path: &Path, source: &str, edited: &str, table: &mut Table) -> Result<(), String> {
    let (code, mut original) = lower(source)?;
    let (next, sites) = lower(edited)?;
    if !compatibility::compatible(
        code.as_bytes(),
        next.as_bytes(),
        &schema(&original),
        &schema(&sites),
    ) {
        return Err("captures, Rust logic or unsupported structure changed".into());
    }
    for (key, after) in sites {
        let before = original.remove(&key).ok_or("missing compiled site")?;
        if before != after {
            table.insert((path.to_owned(), key.0, key.1), (before, after));
        }
    }
    Ok(())
}

// Read the complete source set from the executable, even when an editor
// preserves a file timestamp. Unchanged files are not parsed.
type Sources = BTreeMap<PathBuf, &'static str>;
type Snapshot = BTreeMap<PathBuf, String>;

fn read(sources: &Sources) -> Result<Snapshot, String> {
    let mut changed = Snapshot::new();
    for (path, source) in sources {
        let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        if &text != source {
            changed.insert(path.clone(), text);
        }
    }
    Ok(changed)
}

fn compile(sources: &Sources, files: &Snapshot) -> Result<Table, String> {
    // Bound the lifetime of proc-macro2's thread-local span storage.
    thread::scope(|scope| {
        thread::Builder::new()
            .stack_size(32 * 1024 * 1024)
            .spawn_scoped(scope, || {
                let mut table = Table::new();
                for (path, text) in files {
                    patch(path, sources[path], text, &mut table)
                        .map_err(|e| format!("{}: {e}. Rebuild required", path.display()))?;
                }
                Ok(table)
            })
            .map_err(|e| e.to_string())?
            .join()
            .map_err(|_| String::from("source parser failed"))?
    })
}

/// One watcher per process. Dropping it joins the reader and restores the
/// executable's original values at the next safe boundary in each graph.
pub struct AutoWatcher {
    stop: mpsc::Sender<()>,
    reader: Option<thread::JoinHandle<()>>,
    reports: mpsc::Receiver<Result<u64, String>>,
}

impl AutoWatcher {
    #[doc(hidden)]
    pub fn start(root: &str, files: &[(&str, &'static str)]) -> Result<Self, String> {
        let sources: Sources = files
            .iter()
            .map(|(p, s)| (Path::new(root).join(p), *s))
            .collect();
        let (stop, done) = mpsc::channel();
        let (tx, reports) = mpsc::channel();
        let mut hub = HUB.lock().unwrap();
        if hub.active {
            return Err("an automatic source watcher is already active".into());
        }
        let reader = thread::Builder::new()
            .name("craft-live".into())
            .spawn(move || {
                let mut previous = Ok(Snapshot::new());
                while done.recv_timeout(Duration::from_millis(60)) == Err(RecvTimeoutError::Timeout)
                {
                    let current = read(&sources);
                    if current == previous {
                        continue;
                    }
                    let Some(ticket) = HUB.lock().unwrap().store.begin() else {
                        break;
                    };
                    let result = match &current {
                        Ok(snapshot) => compile(&sources, snapshot),
                        Err(error) => Err(error.clone()),
                    };
                    if read(&sources) != current {
                        continue;
                    }
                    previous = current;
                    let (candidate, error) = match result {
                        Ok(t) => (Some(t), None),
                        Err(e) => (None, Some(e)),
                    };
                    let update = HUB.lock().unwrap().finish(ticket, candidate);
                    if update.is_some() {
                        super::super::wake();
                    }
                    if let Some(e) = &error {
                        std::eprintln!("craft live: {e}");
                    }
                    if tx
                        .send(update.ok_or_else(|| error.unwrap_or_else(|| "superseded".into())))
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        hub.active = true;
        Ok(Self {
            stop,
            reader: Some(reader),
            reports,
        })
    }

    /// Receipt of a revision means it is available for the next outer flush.
    pub fn recv_timeout(&self, wait: Duration) -> Result<Result<u64, String>, RecvTimeoutError> {
        self.reports.recv_timeout(wait)
    }
}

impl Drop for AutoWatcher {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
        let mut hub = HUB.lock().unwrap();
        hub.active = false;
        if hub.store.data.as_ref().is_some_and(|t| !t.is_empty()) {
            if let Some(ticket) = hub.store.begin() {
                hub.finish(ticket, Some(Table::new()));
            }
            drop(hub);
            super::super::wake();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_modules_are_scanned_and_ambiguous_sites_cannot_publish() {
        let view = "#[view] fn panel(cx: &mut Ui) { rx::row() }";
        let module = format!("mod another {{ {view} }}");
        let (_, sites) = lower(&module).unwrap();
        assert_eq!(sites.len(), 1);
        assert!(lower(&format!("{view} {module}")).is_err());
        assert!(lower(&format!("{view} impl Foo {{ {view} }}")).is_err());
        assert!(lower(&format!("{view} fn outer() {{ {view} }}")).is_err());
    }

    #[test]
    fn supported_data_cannot_mask_a_new_rust_expression_or_an_extra_capture() {
        let view = r#"#[view] fn one(cx:&mut Ui) {
            let n = cx.derive(move |cx| cx[rows].iter().filter(|r| r.done).count());
            let save = move |cx: &mut rx::Ctx| String::from(cx[input].trim());
            let bar = rx::row().gap_2().child(content);
            rx::column().child(bar)
        }"#;
        let candidate = view
            .replace("r.done", "!r.done")
            .replace(
                "String::from(cx[input].trim())",
                "cx[input].trim().to_uppercase()",
            )
            .replace("row().gap_2()", "column().gap_4()");
        let mut table = Table::new();
        patch(Path::new("test.rs"), view, &candidate, &mut table).unwrap();
        assert_eq!(table.len(), 3);
        for bad in [
            candidate.replace("cx[rows]", "cx[others]"),
            candidate.replace("!r.done", "r.test()"),
            candidate.replace("cx[input]", "cx[extra]"),
            candidate.replace("child(content)", "child(new_handler())"),
            candidate.replace("child(bar)", "child(bar).child(rx::label(make_label()))"),
            format!("{candidate} fn different() {{}}"),
        ] {
            let mut pending = Table::new();
            assert!(patch(Path::new("test.rs"), view, &bad, &mut pending).is_err());
            assert!(pending.is_empty());
        }
    }

    #[test]
    fn ordinary_helpers_and_unfinished_builders_stay_in_rust() {
        let view = r#"#[view] fn app(cx:&mut Ui) {
            let helper = move |items:&[String]| String::from(items[i].trim());
            let panel=rx::column().gap_2();
            panel.flex_row().gap_4().child(live)
        }"#;
        assert!(lower(view).unwrap().1.is_empty());
        let finish = view.replace("panel.flex_row().gap_4().child(live)", "panel");
        assert_eq!(lower(&finish).unwrap().1.len(), 1);
    }

    #[test]
    fn malformed_and_excessively_nested_buffers_are_rejected() {
        assert!(lower("#[view] fn app(cx:&mut Ui) {").is_err());
        assert!(
            lower(&format!(
                "fn f(){{ {}true{} }}",
                "(".repeat(5000),
                ")".repeat(5000)
            ))
            .is_err()
        );
        assert!(lower(&format!("fn f(){{ {}true }}", "!".repeat(5000))).is_err());
    }
}
