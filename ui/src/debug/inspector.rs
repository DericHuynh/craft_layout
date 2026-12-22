//! An offline, inspectable frame. Only the debug harness opts in to collecting
//! reads. A rule writes its own record without borrowing the window graph.
use crate::graph::{self, El, Frame, Graph, Work};
use crate::rx::Ctx;
use alloc::{rc::Rc, string::String, vec::Vec};
use core::{cell::{Cell, RefCell}, fmt::Write};

#[derive(Default)]
pub(crate) struct Observation {
    property: &'static str,
    runs: Cell<u64>,
    sources: RefCell<Vec<(u32, u32)>>,
}

impl Observation {
    pub(crate) fn snapshot(&self, element: u64) -> crate::testing::BindingUpdate {
        crate::testing::BindingUpdate {
            element,
            property: self.property,
            runs: self.runs.get(),
            sources: self.sources.borrow().clone(),
        }
    }

    pub(crate) fn capture(&self, cx: &Ctx<'_>) {
        self.runs.set(self.runs.get() + 1);
        self.sources.replace(cx.running_sources());
    }
}

pub(crate) fn observe(el: El, property: &'static str) -> Option<Rc<Observation>> {
    graph::peek(|g| {
        let table = g.tools.bindings.as_mut()?;
        let record = Rc::new(Observation { property, ..Default::default() });
        table.entry(el).or_default().push(record.clone());
        Some(record)
    }).flatten()
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

pub(crate) fn report(g: &Graph<'_>, w: f32, h: f32, svg: &str, frame: &Frame, work: Work) -> String {
    let mut out = String::from(include_str!("inspector.html"));
    write!(out, "<header><b>Craft inspector</b><span>{} layout evaluations</span><span>{} painted</span><span>{} reused</span><span>{} damage rectangles</span></header>",
        work.layout, work.painted, work.reused, frame.damage.len()).unwrap();
    // A data image isolates SVG from the host document, including app-supplied text.
    out.push_str("<main><section><div id=preview><img alt='Application snapshot' src='data:image/svg+xml,");
    for byte in svg.bytes() {
        if byte.is_ascii_alphanumeric() { out.push(byte as char); }
        else { write!(out, "%{byte:02X}").unwrap(); }
    }
    write!(out, "'><svg viewBox='0 0 {w} {h}' aria-hidden='true'><g id=damage>").unwrap();
    for r in frame.damage.iter().chain(&frame.composite) {
        write!(out, "<rect x='{}' y='{}' width='{}' height='{}'/>",
            r.x0 as f32/g.scale, r.y0 as f32/g.scale,
            (r.x1-r.x0) as f32/g.scale, (r.y1-r.y0) as f32/g.scale).unwrap();
    }
    out.push_str("</g><rect id=selected /></svg></div><p><label><input type=checkbox id=toggle> Show paint damage</label></p><h2>Selection</h2><div id=sources></div><pre id=details></pre></section><aside><h2>Elements</h2><input id=search type=search placeholder='Filter by text, id, file or cell' aria-label='Filter elements'><nav>");
    let mut stack = vec![(g.elements().root(), 0usize)];
    while let Some((el, depth)) = stack.pop() {
        stack.extend(g.children(el).into_iter().rev().map(|child| (child, depth + 1)));
        let Some(b) = g.bounds(el) else { continue };
        let mut details = String::new();
        g.describe_nodes(&mut details, [el]);
        if let Some(node) = g.data(el) {
            let t = node.text_style();
            writeln!(details, "   inherited text size {} line height {} weight {} color {:?}", t.size, t.line_height, t.weight, t.color).unwrap();
        }
        let mut sources = String::new();
        if let Some(entries) = g.tools.bindings.as_ref().and_then(|m| m.get(&el)) {
            details.push_str("\nDirect dependencies (family.slot)\n");
            for record in entries {
                write!(details, "{} · {} runs", record.property, record.runs.get()).unwrap();
                for (family, slot) in record.sources.borrow().iter() {
                    write!(details, "  {family}.{slot}").unwrap();
                    write!(sources, " {family}.{slot}").unwrap();
                }
                details.push('\n');
            }
        }
        write!(out, "<button data-sources='{sources}' style='padding-left:{}px' data-box='{} {} {} {}'>{}</button><template>{}</template>",
            10 + depth.min(24)*12, b.x, b.y, b.width, b.height, escape(&g.describe(el)), escape(&details)).unwrap();
    }
    out.push_str("</nav></aside></main>");
    out
}
