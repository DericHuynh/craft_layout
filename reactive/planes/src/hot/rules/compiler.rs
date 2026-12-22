//! Producer and loader for a trusted local, dependency-free Rust module.
//!
//! The host supplies the contract. Only generated code exports symbols. Build
//! from a snapshot in a fresh directory so an editor's next save cannot
//! change the input between validation and rustc. Rules must be pure and
//! panic-free. In particular no threads, TLS destructors or retained state
//! may outlive a call. Source validation catches accidental API drift. It
//! cannot sandbox native code or prove its behavior.

use super::Rule;
use libloading::{Library, os::unix};
use sha2::{Digest, Sha256};
use std::fmt::Write;
use std::prelude::v1::*;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use std::{env, format, fs};
use syn::{FnArg, Item, Pat, ReturnType, Type, Visibility};

type Entry = extern "C" fn(u64, u64) -> u64;

pub(super) struct Build {
    // The parent stores the library and entries in one pinned generation.
    pub(super) library: Library,
    pub(super) functions: Vec<Entry>,
    pub(super) bytes: u64,
    pub(super) build: Duration,
    pub(super) load: Duration,
}

fn scalar(ty: &Type) -> bool {
    matches!(ty, Type::Path(t) if t.qself.is_none() && t.path.is_ident("u64"))
}

// proc_macro2 keeps source buffers for the lifetime of the parsing thread.
// A long-lived watcher must not accumulate every edit. Never invalidate
// existing spans belonging to other users of syn on the calling thread.
pub(super) fn validate(rules: &[&Rule], source: &str) -> Result<(), String> {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(8 * 1024 * 1024)
            .spawn_scoped(scope, || check_module(rules, source))
            .map_err(|err| err.to_string())?
            .join()
            .map_err(|_| String::from("rule parser panicked"))?
    })
}

fn documentation(a: &syn::Attribute) -> bool {
    a.path().is_ident("doc")
        && matches!(&a.meta, syn::Meta::NameValue(nv) if matches!(nv.value, syn::Expr::Lit(_)))
}

fn check_module(rules: &[&Rule], source: &str) -> Result<(), String> {
    if rules.is_empty() {
        return Err("empty rule module".into());
    }
    let file = syn::parse_file(source).map_err(|err| err.to_string())?;
    if file.shebang.is_some() || !file.attrs.iter().all(documentation) {
        return Err("unsupported rule file header".into());
    }
    let mut exports = std::collections::BTreeMap::new();
    for item in &file.items {
        match item {
            Item::Fn(f) if matches!(f.vis, Visibility::Public(_)) => {
                let name = f.sig.ident.to_string();
                if exports.insert(name.clone(), f).is_some() {
                    return Err(format!("duplicate export {name}"));
                }
            }
            Item::Fn(f) => {
                if !f
                    .attrs
                    .iter()
                    .all(|a| documentation(a) || a.path().is_ident("inline"))
                {
                    return Err(format!("unsupported attributes on helper {}", f.sig.ident));
                }
            }
            Item::Const(c) if matches!(c.vis, Visibility::Inherited) => {
                if !c.attrs.iter().all(documentation) {
                    return Err(format!("unsupported attributes on constant {}", c.ident));
                }
            }
            _ => return Err("rule files contain functions and private constants only".into()),
        }
    }
    for rule in rules {
        let Some(f) = exports.remove(rule.name) else {
            return Err(format!("missing or duplicate rule {}", rule.name));
        };
        let sig = &f.sig;
        let arguments_match = sig.inputs.len() == 2
            && sig.inputs.iter().zip(rule.args).all(|(arg, name)| {
                matches!(arg, FnArg::Typed(p)
                    if p.attrs.is_empty() && scalar(&p.ty)
                    && matches!(&*p.pat, Pat::Ident(p)
                        if p.by_ref.is_none() && p.subpat.is_none() && p.ident == name))
            });
        if !arguments_match
            || !matches!(&sig.output, ReturnType::Type(_, ty) if scalar(ty))
            || !sig.generics.params.is_empty()
            || sig.generics.where_clause.is_some()
            || sig.abi.is_some()
            || sig.asyncness.is_some()
            || sig.unsafety.is_some()
            || sig.variadic.is_some()
            || !f.attrs.iter().all(documentation)
        {
            return Err(format!(
                "incompatible rule {}: expected pub fn {}({}: u64, {}: u64) -> u64",
                rule.id, rule.name, rule.args[0], rule.args[1]
            ));
        }
    }
    if let Some(name) = exports.keys().next() {
        return Err(format!("unexpected public rule {name}"));
    }
    Ok(())
}

// Length-prefix strings so that adjacent names cannot collide by splitting
// a field differently. Include the ordered export list, since the loader
// pairs entry points with graph IDs by index.
fn manifest(rules: &[&Rule], source: &str, generation: u64) -> [u8; 32] {
    fn field(hash: &mut Sha256, s: &str) {
        hash.update((s.len() as u64).to_le_bytes());
        hash.update(s.as_bytes());
    }
    let mut hash = Sha256::new();
    hash.update(b"craft.rules.v1:extern-C(u64,u64)->u64");
    field(&mut hash, env::consts::ARCH);
    field(&mut hash, env::consts::OS);
    hash.update(usize::BITS.to_le_bytes());
    hash.update(generation.to_le_bytes());
    hash.update((rules.len() as u64).to_le_bytes());
    for rule in rules {
        field(&mut hash, rule.id);
        hash.update(rule.schema.to_le_bytes());
        field(&mut hash, rule.name);
        for arg in rule.args {
            field(&mut hash, arg);
        }
    }
    field(&mut hash, source);
    hash.finalize().into()
}

fn adapters(rules: &[&Rule], digest: &[u8; 32]) -> String {
    let mut code = format!(
        r#"#[cfg(not(all(target_arch = "{arch}", target_os = "{os}", target_pointer_width = "{width}")))]
compile_error!("compiler and rule host targets differ");
#[forbid(unsafe_code)]
mod rules;
#[unsafe(no_mangle)]
pub static craft_rules_v1: [u8; 32] = {digest:?};
"#,
        arch = env::consts::ARCH,
        os = env::consts::OS,
        width = usize::BITS,
    );
    for (index, rule) in rules.iter().enumerate() {
        // validate matched this identifier against the parsed Rust function.
        // No user-supplied source or string literal is spliced into the shim.
        writeln!(
            code,
            r#"#[unsafe(no_mangle)]
pub extern "C" fn craft_rule_v1_{index}(x: u64, y: u64) -> u64 {{
    rules::{}(x, y)
}}"#,
            rule.name
        )
        .unwrap();
    }
    code
}

fn resolve(library: &Library, expected: &[u8; 32], count: usize) -> Result<Vec<Entry>, String> {
    // SAFETY: the private, generated adapter owns this immutable data symbol.
    // Read it with the library alive, before resolving any callable entries.
    let digest = unsafe {
        library
            .get::<*const [u8; 32]>(b"craft_rules_v1\0")
            .map_err(|err| err.to_string())?
    };
    // SAFETY: the generated symbol has the size and alignment of [u8; 32].
    if digest.is_null() || unsafe { &**digest } != expected {
        return Err("compiled rule manifest mismatch".into());
    }
    (0..count)
        .map(|index| {
            let symbol = format!("craft_rule_v1_{index}\0");
            // SAFETY: all exports are generated with exactly Entry's C ABI.
            // The parent retains the corresponding library through every call.
            unsafe { library.get::<Entry>(symbol.as_bytes()) }
                .map(|f| *f)
                .map_err(|err| err.to_string())
        })
        .collect()
}

pub(super) fn compile(
    rules: &[&'static Rule],
    source: &str,
    generation: u64,
) -> Result<Build, String> {
    let start = Instant::now();
    validate(rules, source)?;
    let digest = manifest(rules, source, generation);
    let dir = tempfile::tempdir().map_err(|err| err.to_string())?;
    fs::write(dir.path().join("rules.rs"), source).map_err(|err| err.to_string())?;
    fs::write(dir.path().join("adapter.rs"), adapters(rules, &digest))
        .map_err(|err| err.to_string())?;

    // dlopen caches by pathname even after unlink. Never overwrite or reuse
    // the name of a previous generation, including a stale concurrent build.
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let file = format!("craft_rules_{id}.so");
    let path = dir.path().join(&file);
    let output = Command::new("rustc")
        .current_dir(dir.path())
        .args([
            "--edition=2024",
            "--crate-type=cdylib",
            "-Cpanic=abort",
            "-Cstrip=symbols",
            "adapter.rs",
            "-o",
            &file,
        ])
        .output()
        .map_err(|err| format!("could not start rustc: {err}"))?;
    if !output.status.success() {
        return Err(format!(
            "rule compilation failed ({}): {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let bytes = fs::metadata(&path).map_err(|err| err.to_string())?.len();
    let build = start.elapsed();
    let start = Instant::now();
    // SAFETY: only our own local compiler output is loaded, from the private
    // directory above. Never accept a path supplied by a remote producer.
    // Eager binding keeps unresolved references out of the published table.
    let library: Library =
        unsafe { unix::Library::open(Some(&path), unix::RTLD_NOW | unix::RTLD_LOCAL) }
            .map_err(|err| err.to_string())?
            .into();
    let functions = resolve(&library, &digest, rules.len())?;
    // Linux keeps the mapped inode alive when the directory is removed.
    drop(dir);
    Ok(Build {
        library,
        functions,
        bytes,
        build,
        load: start.elapsed(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base(done: u64, present: u64) -> u64 {
        (done & present).count_ones() as u64
    }

    static COUNT: Rule = Rule::new("test.count", 1, "count", ["done", "present"], base);
    static NEXT_SCHEMA: Rule = Rule::new("test.count", 2, "count", ["done", "present"], base);
    static TOTAL: Rule = Rule::new("test.total", 1, "total", ["done", "present"], base);

    #[test]
    fn validate_rejects_misordered_parameters_and_changed_contracts() {
        for source in [
            "pub fn count(present:u64,done:u64)->u64{done}",
            "pub fn count(done:i64,present:u64)->u64{present}",
            "pub fn count(done:u64,present:u64)->i32{1}",
            "pub fn count<T>(done:u64,present:u64)->u64{present}",
            "pub async fn count(done:u64,present:u64)->u64{done}",
            "pub fn count(done:u64,present:u64)->u64{done} pub fn extra(){}",
            "pub fn count(done:u64,present:u64)->u64{done} pub fn count(){}",
            "fn count(done:u64,present:u64)->u64{done}",
            "#[unsafe(no_mangle)] pub fn count(done:u64,present:u64)->u64{done}",
            "#![cfg(test)] pub fn count(done:u64,present:u64)->u64{done}",
            "#[unsafe(no_mangle)] fn helper(){} pub fn count(done:u64,present:u64)->u64{done}",
            "#[cfg(test)] const MASK:u64=0; pub fn count(done:u64,present:u64)->u64{done}",
            "pub fn count(",
        ] {
            assert!(validate(&[&COUNT], source).is_err(), "{source}");
        }
    }

    #[test]
    fn real_symbols_follow_manifest_order_and_reject_incompatible_artifacts() {
        let source = r#"
            //! Example rule file.
            /// The first byte is active.
            const LIMIT: u64 = 0xff;
            #[inline]
            fn bits(x: u64) -> u64 { (x & LIMIT).count_ones() as u64 }
            /// Count both sets.
            pub fn total(done: u64, present: u64) -> u64 { bits(present | done) }
            pub fn count(done: u64, present: u64) -> u64 { bits(!done & present) }
        "#;
        let rules = [&COUNT, &TOTAL];
        let result = compile(&rules, source, 42).unwrap();
        assert_eq!(result.functions[0](1, 31), 4);
        assert_eq!(result.functions[1](1, 31), 5);
        for mismatch in [
            manifest(&rules, source, 43),
            manifest(&rules, "different source", 42),
            manifest(&[&NEXT_SCHEMA, &TOTAL], source, 42),
            manifest(&[&TOTAL, &COUNT], source, 42),
        ] {
            assert!(resolve(&result.library, &mismatch, 2).is_err());
        }
        assert!(resolve(&result.library, &manifest(&rules, source, 42), 3).is_err());
        assert_eq!(result.functions[0](0xff, 0x1ff), 0);
    }
}
