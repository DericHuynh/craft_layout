//! JavaScript and TypeScript: the forms the grammar covers, every `.js`
//! file of the worktree and the external clones (the exceptions listed),
//! TypeScript files as a measure, and the incremental and parallel
//! oracles.

mod common;
use common::*;
use craft_syntax::langs::{javascript, tsx, typescript};
use craft_syntax::{Document, Language};
use std::sync::Arc;

pub const JS: &str = r#"#!/usr/bin/env node
'use strict';
import React, { useState as useS, default as d } from 'react';
import * as path from "path";
import "side-effect";
export const a = 1, b = [1, , 3], [c, ...rest] = xs, { d: e = 2, ...others } = obj;
export default function main(x = 1, { y, z: [w] }, ...args) { return x + y * 2 ** 3; }
export { a as b, c };
export * from './x.js';
let re = /ab+c[/]\//gi, div = a / b / c, t = `x ${a + `inner ${b}`} y`;
async function* gen() { yield* other(); await sleep(10); for await (const x of xs) {} }
class Foo extends Bar.Baz { #priv = 1; static count = 0; static { init(); }
  constructor(a) { super(a); this.#priv = a; }
  get value() { return this.#priv; } set value(v) { this.#priv = v; }
  async *items() {} static of() {} get() {} }
const o = { a, b: 2, [k]: 3, 'q': 4, 5: 5, get x() { return 1; }, set x(v) {}, async m() {}, *g() {}, ...spread,
  get: 1, set: 2, of: 3, class: 4, default: 5, new: 6, type: 7 };
const f = async (a, b) => a + b, g = x => ({ x }), h = async x => { await x; };
label: for (let i = 0, j = 10; i < j; i++, j--) { if (i % 2) continue label; else break; }
for (const k in obj) delete obj[k];
while (x--) { do { x ??= 1; y ||= 2; z &&= 3; } while (false) }
switch (v) { case 1: case 2: f(); break; default: g(); }
try { throw new Error(`bad ${x}`); } catch ({ message }) { console.log(message); } finally { done(); }
try { risky() } catch { }
x = a ? b : c ? d : e;
y = a?.b?.[c]?.(d) ?? new Foo.Bar(1).baz;
z = typeof a === 'string' && !b || void 0 instanceof Object;
tag`hello ${world}`;
new.target; import.meta.url; import('./lazy.js').then(m => m.default);
const el = <div className="a" aria-label="b" {...props} data-x={1}>
  Hello, {name}! Don't <b>panic</b> &amp; <br/> <Foo.Bar x="1" /> <></>
  {items.map(i => <li key={i}>{i}</li>)}
</div>;
var noSemi = 1
let after = noSemi
  + 2
function f2() { return }
"#;

const TS: &str = r#"
import type { A, B } from './types';
import { type C, D } from './d';
export type { E } from './e';
interface Point<T extends number = number> extends Base, Other<T> { x: T; y?: T; readonly z: string; [key: string]: unknown; m(a: number): void; new (x: T): Point<T>; (y: T): T }
type U = A | B & C | 'lit' | 1 | -1 | null | undefined | keyof T | typeof x | T[K] | T[] | [a: string, b?: number, ...rest: boolean[]];
type F = (a: number, ...b: string[]) => void;
type Ctor = abstract new () => object;
type Cond<T> = T extends string ? 'yes' : T extends infer U extends number ? U : never;
type Mapped<T> = { readonly [K in keyof T as `get${K & string}`]-?: T[K] };
type Tpl = `prefix-${string}`;
enum Color { Red, Green = 2, 'Blue' = 4 }
const enum E2 { A }
declare module 'foo' { export function f(): void; }
declare global { interface Window { x: number } }
namespace NS.Inner { export const a = 1; }
abstract class Shape<T> implements Drawable, Sized<T> {
  private readonly name: string;
  protected abstract area(): number;
  public static create?(): Shape<any>;
  declare foo: number;
  constructor(private x: number, public readonly y?: string) { super(); }
  @decorator() method<U>(this: Shape<T>, a: U): a is U { return true; }
}
function assertIsString(val: any): asserts val is string {}
function over(a: string): string;
function over(a: number): number;
function over(a: any) { return a; }
let v = <T,>(x: T): T => x;
let w = obj as unknown as Record<string, Array<Map<string, number>>>;
let s = { a: 1 } satisfies Partial<X>;
let n = maybe!.value!;
const f = async <T>(a: T[]): Promise<T> => a[0];
let call = fn<string>('x'), cmp = a < b && c > d;
let opt = (a?: number, b: string = 'x') => a;
export default class {}
export = foo;
"#;

fn check_sample(lang: &Arc<Language>, src: &str) {
    let doc = Document::parse(lang.clone(), src);
    assert_eq!(first_error(doc.tree(), src), None, "{}", doc.tree().to_sexp());
}

#[test]
fn javascript_forms_parse() {
    check_sample(&javascript::language(), JS);
    let t = Document::parse(javascript::language(), JS).tree().to_sexp();
    for k in ["regex", "template_substitution", "jsx_text", "jsx_self_closing_element", "arrow_function", "class_static_block", "private_property_identifier", "meta_property", "hash_bang_line"] {
        assert!(t.contains(k), "no {k}");
    }
}

#[test]
fn typescript_forms_parse() {
    check_sample(&typescript::language(), TS);
    let tsx_src = format!("{TS}\nconst el = <div a={{1}}>text {{x as string}}</div>;\nconst g = <T,>(x: T) => x;\n");
    check_sample(&tsx::language(), &tsx_src);
}

#[test]
fn keywords_read_as_names_where_they_must() {
    let lang = javascript::language();
    for src in [
        "x.default = y.class + z.new;", "let of = 1; for (of of ofs) {}", "async(x);", "async = 1;",
        "const { get, set, static: s } = o;", "obj.get('a').set('b', 1);", "let from = 1; import x from 'y';",
        "class A { get; set = 1; static; async; static async *gen() {} }",
    ] {
        let doc = Document::parse(lang.clone(), src);
        assert_eq!(first_error(doc.tree(), src), None, "{src}: {}", doc.tree().to_sexp());
    }
}

/// Each text parses without an error, into a tree that has `part`.
fn check_forms(lang: &Arc<Language>, forms: &[(&str, &str)]) {
    for (src, part) in forms {
        let doc = Document::parse(lang.clone(), *src);
        let shape = doc.tree().to_named_sexp();
        assert_eq!(first_error(doc.tree(), src), None, "{src}: {shape}");
        assert!(shape.contains(part), "{src}: no {part} in {shape}");
    }
}

#[test]
fn a_line_break_ends_what_may_not_go_on_after_it() {
    let two = "(expression_statement (identifier)) (expression_statement";
    check_forms(&javascript::language(), &[
        ("for (;;) { if (a) break\n b = 1 }", "(break_statement))"),
        ("for (;;) { if (a) continue\n b(c) }", "(continue_statement))"),
        ("function f() { if (a) return\n b() }", "(return_statement))"),
        ("a\n++b", two),
        ("x: for (;;) break x", "label: (statement_identifier)"),
        ("a++\nb", "(update_expression argument:"),
    ]);
    check_forms(&typescript::language(), &[
        ("a\n!b && c()", two),
        ("a! + b![0]", "(non_null_expression"),
        ("type A = {\n a: boolean\n [B.c]?: T[]\n [k: string]: U\n}", "(type_identifier))) (property_signature name: (computed_property_name"),
        ("let a: A[]\nlet b: A['c'][]", "(array_type (lookup_type"),
    ]);
}

#[test]
fn a_shift_operator_also_closes_two_type_lists() {
    check_forms(&typescript::language(), &[
        ("a.b<A.C<B>>()", "(call_expression function: (member_expression"),
        ("a.b<A.C<B.D<E>>>()", "(call_expression function: (member_expression"),
        ("x = a < b.c >> d", "right: (binary_expression left: (identifier) right: (binary_expression"),
        ("a >>> b.c >> d.e", "(binary_expression left: (binary_expression"),
    ]);
}

#[test]
fn an_object_may_be_the_default_export() {
    check_forms(&javascript::language(), &[("export default { a: 1 }\nlet b", "(export_statement value: (object (pair")]);
    check_forms(&typescript::language(), &[
        ("export default { a } satisfies A<B>;", "value: (satisfies_expression (object"),
        ("export default { a } as unknown as B;", "value: (as_expression (as_expression (object"),
        ("export default { a } as const", "value: (as_expression (object"),
    ]);
}

#[test]
fn tokens_read_as_the_language_reads_them() {
    check_forms(&javascript::language(), &[
        ("a._0 + 1_0", "(member_expression object: (identifier) property: (property_identifier)) right: (number)"),
        ("a = 'b\\\r\nc'", "right: (string)"),
        // An attribute's string: line breaks, and no escapes.
        ("<a b='c\n d' e=\"\\\" />", "(jsx_attribute (property_identifier) (string)) attribute: (jsx_attribute (property_identifier) (string))"),
        ("<a data-1p-ignore={b} />", "(jsx_attribute (property_identifier (identifier) (identifier) (identifier)) (jsx_expression"),
    ]);
}

/// Vendored bundles whose syntax the subset does not cover.
const JS_EXCEPTIONS: &[&str] = &[];

#[test]
fn corpus_parses_without_errors() {
    let files = corpus_files(&["js", "mjs", "cjs"], &[".min.js"]);
    assert!(files.len() > 100, "the corpus is missing ({} files)", files.len());
    let t = std::time::Instant::now();
    let (n, bytes, failed) = parse_corpus(&javascript::language(), &files);
    println!("{n} files, {bytes} bytes in {:?}", t.elapsed());
    assert_failures(&failed, JS_EXCEPTIONS);
}

/// TypeScript files that fail, with the reason. The old `<T>x` cast is
/// left out of the grammar: it is ambiguous with JSX and deprecated.
const TS_EXCEPTIONS: &[&str] = &["BitChartLegacy.ts"];

#[test]
fn typescript_corpus_parses_without_errors() {
    let files = corpus_files(&["ts", "mts", "cts"], &[".d.ts"]);
    assert!(files.len() > 100, "the corpus is missing ({} files)", files.len());
    let (n, bytes, failed) = parse_corpus(&typescript::language(), &files);
    println!("ts: {n} files, {bytes} bytes");
    assert_failures(&failed, TS_EXCEPTIONS);
    let files = corpus_files(&["tsx"], &[]);
    let (n, bytes, failed) = parse_corpus(&tsx::language(), &files);
    println!("tsx: {n} files, {bytes} bytes");
    assert_failures(&failed, &[]);
}

#[test]
fn reparses_equal_fresh_parses() {
    let lang = javascript::language();
    for seed in 0..seeds(4) {
        check_random_edits(&lang, JS, &["/", "`", "${", "}", "{", "<div>", "</div>", "'", "\n", ";", "of", "get", "=>", "(", ")", "x"], seed, 60);
    }
    let lang = typescript::language();
    for seed in 0..seeds(2) {
        check_random_edits(&lang, TS, &["<", ">", ":", "type", "|", "?", "\n", ";", "{", "}", "x", "!", "[", "]", "break ", "A.B<C.D<E>>(", ">>"], seed, 60);
    }
}

#[test]
fn parallel_equals_one_thread() {
    let files = corpus_files(&["js"], &[".min.js"]);
    let text = joined(&files, 3 << 20);
    for threads in [2, 4] { assert_parallel_same(&javascript::language(), &text, threads); }
    let files = corpus_files(&["ts"], &[".d.ts"]);
    let text = joined(&files, 2 << 20);
    assert_parallel_same(&typescript::language(), &text, 4);
}
