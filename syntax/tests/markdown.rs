//! Markdown, blocks and inlines: the forms the Markdown component reads,
//! every Markdown file of the worktree and the external clones (each
//! inline node parsed with the inline grammar too), and the incremental
//! and parallel oracles.

mod common;
use common::*;
use craft_syntax::langs::{markdown, markdown_inline};
use craft_syntax::{Document, Tree};

const SAMPLE: &str = "# Title ##

Some *text* here
and more.

- item one
- [ ] task
  continued

  second para
- [x] done
  ```rust
  fn x() {}
  ```
1. first
2) second

> quote line
> [!NOTE]
lazy

| a | b |
|---|:-:|
| 1 | `2` |
more | row

```
code
# not a heading
```

~~~~ toml
[a]
~~~
~~~~

Setext
======

---
***
    indented code
    more

[^1]: a footnote
";

const INLINE: &str = "Some *text*, **bold**, _under_ and __strong__, ~~struck~~ and ~one~,
[a link](https://x.dev \"title\") and [ref][label] and [short] and [^1],
![an image](pic.png) `code` ``a ` b`` snake_case_name 2 * 3 * 4,
<https://y.dev> <me@x.dev> <span class=\"x\">tag</span> <!-- c -->
\\*escaped\\* &amp; &#123; hard
break\\
and *nested **strong** in em* and **bold *em***";

/// Each node of `kinds` in `tree`, by range.
fn nodes_of(tree: &Tree, kinds: &[&str]) -> Vec<std::ops::Range<usize>> {
    let mut out = Vec::new();
    let mut stack = vec![tree.root()];
    while let Some(n) = stack.pop() {
        if kinds.contains(&n.kind()) { out.push(n.range()); }
        stack.extend(n.children().map(|(c, _)| c));
    }
    out.sort_by_key(|r| r.start);
    out
}

#[test]
fn block_forms_parse() {
    let doc = Document::parse(markdown::language(), SAMPLE);
    let t = doc.tree().to_sexp();
    assert_eq!(first_error(doc.tree(), SAMPLE), None, "{t}");
    for k in ["atx_heading", "atx_h1_marker", "paragraph", "inline", "list", "list_item", "list_marker_minus", "list_marker_dot",
        "list_marker_parenthesis", "task_list_marker_unchecked", "task_list_marker_checked", "fenced_code_block",
        "fenced_code_block_delimiter", "info_string", "language", "code_fence_content", "block_quote", "block_quote_marker",
        "pipe_table", "pipe_table_header", "pipe_table_delimiter_row", "pipe_table_row", "pipe_table_cell", "setext_heading",
        "setext_h1_underline", "thematic_break", "indented_code_block"] {
        assert!(t.contains(&format!("({k} ")) || t.contains(&format!("(\"{k}\" ")), "no {k} in {t}");
    }
    // The code is its fence's own: the heading-like line inside is code,
    // and the shorter tilde fence does not close the longer one.
    let code: Vec<&str> = nodes_of(doc.tree(), &["code_fence_content"]).into_iter().map(|r| &SAMPLE[r]).collect();
    assert_eq!(code, ["\n  fn x() {}\n", "\ncode\n# not a heading\n", "\n[a]\n~~~\n"]);
    let langs: Vec<&str> = nodes_of(doc.tree(), &["language"]).into_iter().map(|r| &SAMPLE[r]).collect();
    assert_eq!(langs, ["rust", "toml"]);
    // A list's items: the nested blocks stay in theirs.
    let items = nodes_of(doc.tree(), &["list_item"]);
    assert_eq!(items.len(), 5);
    assert!(SAMPLE[items[1].clone()].contains("second para"));
    assert!(SAMPLE[items[2].clone()].contains("fn x()"));
}

#[test]
fn unclosed_fence_runs_to_the_end() {
    let text = "a\n\n```js\nlet x = 1;\n";
    let doc = Document::parse(markdown::language(), text);
    assert_eq!(first_error(doc.tree(), text), None, "{}", doc.tree().to_sexp());
    let code: Vec<&str> = nodes_of(doc.tree(), &["code_fence_content"]).into_iter().map(|r| &text[r]).collect();
    assert_eq!(code, ["\nlet x = 1;\n"]);
}

#[test]
fn inline_forms_parse() {
    let doc = Document::parse(markdown_inline::language(), INLINE);
    let t = doc.tree().to_sexp();
    assert_eq!(first_error(doc.tree(), INLINE), None, "{t}");
    for k in ["emphasis", "strong_emphasis", "strikethrough", "emphasis_delimiter", "inline_link", "link_text", "link_destination",
        "link_title", "full_reference_link", "link_label", "shortcut_link", "image", "image_description", "code_span",
        "uri_autolink", "email_autolink", "html_tag", "backslash_escape", "entity_reference", "numeric_character_reference",
        "hard_line_break"] {
        assert!(t.contains(&format!("({k} ")) || t.contains(&format!("(\"{k}\" ")), "no {k} in {t}");
    }
    let text_of = |k: &str| -> Vec<&str> { nodes_of(doc.tree(), &[k]).into_iter().map(|r| &INLINE[r]).collect() };
    assert_eq!(text_of("emphasis"), ["*text*", "_under_", "*nested **strong** in em*", "*em*"]);
    assert_eq!(text_of("strong_emphasis"), ["**bold**", "__strong__", "**strong**", "**bold *em***"]);
    assert_eq!(text_of("strikethrough"), ["~~struck~~", "~one~"]);
    assert_eq!(text_of("code_span"), ["`code`", "``a ` b``"]);
    assert_eq!(text_of("link_destination"), ["https://x.dev", "pic.png"]);
}

#[test]
fn reference_links_may_touch() {
    for (text, shape) in [
        ("[a][b][c][d] e", "(inline (full_reference_link (link_text) (link_label)) (full_reference_link (link_text) (link_label)))"),
        ("[a][b][c](d)", "(inline (full_reference_link (link_text) (link_label)) (inline_link (link_text) (link_destination)))"),
        ("[a][b][c", "(inline (full_reference_link (link_text) (link_label)))"),
    ] {
        assert_eq!(Document::parse(markdown_inline::language(), text).tree().to_named_sexp(), shape, "{text}");
    }
}

/// Each inline node's (and table cell's) first error under the inline
/// grammar, as "line N: kind text".
fn inline_error(tree: &Tree, text: &str) -> Option<String> {
    let lang = markdown_inline::language();
    for r in nodes_of(tree, &["inline", "pipe_table_cell"]) {
        let part = &text[r.clone()];
        let doc = Document::parse(lang.clone(), part);
        if let Some(e) = first_error(doc.tree(), part) {
            let line = text[..r.start].matches('\n').count();
            return Some(format!("inline at line {}: {e}", line + 1));
        }
    }
    None
}

#[test]
fn corpus_parses_without_errors() {
    let files = corpus_files(&["md"], &[]);
    assert!(files.len() > 100, "the corpus is missing ({} files)", files.len());
    let t = std::time::Instant::now();
    let (n, bytes, failed) = parse_corpus(&markdown::language(), &files);
    println!("{n} files, {bytes} bytes in {:?}", t.elapsed());
    assert_failures(&failed, &[]);
    let mut inline_failed = Vec::new();
    for f in &files {
        let Ok(text) = std::fs::read_to_string(f) else { continue };
        let doc = Document::parse(markdown::language(), text.as_str());
        if let Some(e) = inline_error(doc.tree(), &text) { inline_failed.push(format!("{}: {e}", f.display())); }
    }
    println!("inline: {} files with errors", inline_failed.len());
    assert_failures(&inline_failed, &[]);
}

#[test]
fn reparses_equal_fresh_parses() {
    let lang = markdown::language();
    for seed in 0..seeds(6) {
        check_random_edits(&lang, SAMPLE, &["\n", "\n\n", "# ", "- ", "1. ", "> ", "```", "~~~", "|", "---", "===", "    ", "[ ] ", "`", "*"], seed, 80);
    }
    let lang = markdown_inline::language();
    for seed in 0..seeds(6) {
        check_random_edits(&lang, INLINE, &["*", "**", "_", "~~", "`", "[", "]", "](", ")", "<", ">", "\\", "&", "!", "\n", " "], seed, 80);
    }
}

#[test]
fn parallel_equals_one_thread() {
    let files = corpus_files(&["md"], &[]);
    let mut text = joined(&files, 3 << 20);
    while text.len() < 600_000 { let t = text.clone(); text.push_str(&t); }
    for threads in [2, 4] { assert_parallel_same(&markdown::language(), &text, threads); }
    assert_parallel_same(&markdown::language(), SAMPLE, 4);
}
