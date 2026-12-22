"""Run the native gallery control with the same edits in a small binary crate.

Use python3 -B hot_reload/split.py from ui/gallery on a trusted development
machine with dx 0.7.10. Each edit still loads native code into the live app.
"""
from pathlib import Path
import shutil
import tempfile

import test as baseline


def replace_once(source, old, new):
    if source.count(old) != 1:
        raise RuntimeError(f"Update split-gallery edit for {old}")
    return source.replace(old, new)


def stage(host, app):
    # The tests and build script rely on the adjacent UI crate and its tests.
    # A separate workspace keeps their object files out of the patch.
    gallery = baseline.GALLERY
    for folder in ("src", "locales", "tests"):
        shutil.copytree(gallery / folder, host / folder)
    for name in ("build.rs", "Cargo.lock"):
        shutil.copy2(gallery / name, host / name)
    baseline.instrument(host)
    manifest = (gallery / "Cargo.toml").read_text()
    manifest = replace_once(manifest, 'crate-type = ["cdylib", "rlib"]',
                            'crate-type = ["rlib"]')
    manifest = replace_once(manifest, 'name = "craft_ui_gallery"',
                            'name = "craft_gallery_host"')
    (host / "Cargo.toml").write_text(manifest)
    tasks = host / "src/pages/tasks.rs"
    source = replace_once(tasks.read_text(), baseline.ORIGINAL,
                          "let done = (crate::RULES.get().unwrap().count)(cx, tasks);")
    source = replace_once(source, baseline.TITLE,
                          "let title = (crate::RULES.get().unwrap().title)(cx, draft);")
    tasks.write_text(source)

    driver = (baseline.HERE / "driver.rs").read_text()
    driver = replace_once(driver, "fn main() {\n    craft_ui::hot::watch_sources!();", """
pub use pages::Task;
use craft_ui::rx;

pub struct Rules {
    pub count: for<'b> fn(&mut rx::Ui<'b>, rx::Input<'b, Vec<Task>>) -> rx::Derived<'b, usize>,
    pub title: for<'b> fn(&rx::Ctx<'b>, rx::Input<'b, String>) -> String,
}
static RULES: std::sync::OnceLock<Rules> = std::sync::OnceLock::new();

pub fn run(rules: Rules) {
    assert!(RULES.set(rules).is_ok());""")
    with (host / "src/lib.rs").open("a") as lib:
        lib.write("\n" + driver)

    # The tip only contains the two edited sites. Inject function pointers,
    # so its dependency graph never includes a generic copy of the runner.
    (app / "src/pages").mkdir(parents=True)
    (app / "src/main.rs").write_text("""
mod pages { pub mod tasks; }

fn main() {
    craft_ui::hot::watch_sources!();
    craft_gallery_host::run(craft_gallery_host::Rules {
        count: pages::tasks::count,
        title: pages::tasks::title,
    });
}
""")
    (app / "src/pages/tasks.rs").write_text(f"""
use craft_ui::rx;
use craft_gallery_host::Task;

#[inline(never)]
pub fn count<'b>(cx: &mut rx::Ui<'b>, tasks: rx::Input<'b, Vec<Task>>) -> rx::Derived<'b, usize> {{
    {baseline.ORIGINAL}
    done
}}

#[inline(never)]
pub fn title<'b>(cx: &rx::Ctx<'b>, draft: rx::Input<'b, String>) -> String {{
    craft_ui::hot::call(move || {{
        {baseline.TITLE}
        title
    }})
}}
""")
    shutil.copy2(gallery / "Cargo.lock", app / "Cargo.lock")
    (app / "Cargo.toml").write_text(f"""
[package]
name = "craft_ui_gallery"
version = "0.1.0"
edition = "2024"
publish = false

[workspace]

[features]
hot-reload = ["craft_ui/hot-reload", "craft_gallery_host/hot-reload"]

[dependencies]
craft_ui = {{ path = "..", default-features = false }}
craft_gallery_host = {{ path = "../{host.name}" }}
""")


def run():
    parent = baseline.GALLERY.parent
    with tempfile.TemporaryDirectory(prefix="craft-resident-", dir=parent) as host, \
         tempfile.TemporaryDirectory(prefix="craft-edit-", dir=parent) as app:
        stage(Path(host), Path(app))
        baseline.serve(Path(app))


if __name__ == "__main__":
    run()
