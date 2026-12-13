//! Isolated slot evaluation (`docs/history/PARALLEL.md`, R2): a slot evaluates against
//! the frame by shared reference and writes only what it owns.
//!
//! A `SlotHost` reads the links, parameters and records of the frame as
//! they stand, measures through a service on shared reference
//! (`SlotMeasure`), and keeps its own frame data (scratch, memo caches, the
//! published grid tracks it reads). What it writes lands in its own
//! output: working copies of the records it changes (`Overlay`), its
//! warnings and placement mark (`SlotOutput`), the grid tracks it resolves
//! (in its frame data). `isolated` builds one from the frame's host, runs
//! a slot on it and commits: the changed words and bits merge into the
//! records, the tracks and the warned flag land in the frame's data, and
//! the frame's host applies the mark and forwards the warnings.
//!
//! The verified finishers run on it unchanged: it implements the solver's
//! tree interface (`Kernel`), as the frame's host does.

use super::*;
use core::cell::RefCell;

/// Measurement on shared reference: what an isolated slot asks the host
/// for. Sequentially it is the frame's source behind a cell
/// (`SourceMeasure`); a parallel solve gives each worker one that is `Sync`.
pub(super) trait SlotMeasure {
    fn text_width(&self, id: usize) -> Lu;
    fn text_min_width(&self, id: usize) -> Lu;
    fn text_height(&self, id: usize, width: Option<Lu>) -> Lu;
    fn content(&self, id: usize, input: ContentMeasureInput) -> Xy<Lu>;
}

/// The frame's source behind a cell, with the row text-width cache the
/// frame's host keeps: the same measurements, in the same order.
pub(super) struct SourceMeasure<'a, A> {
    source: RefCell<&'a mut A>,
    nodes: &'a [Option<Node>],
    text_widths: Option<RefCell<(&'a mut [u64], &'a mut bool)>>,
}

impl<A: Kernel<NodeId = NodeKey>> SlotMeasure for SourceMeasure<'_, A> {
    fn text_width(&self, id: usize) -> Lu {
        let Some(node) = self.nodes.get(id).copied().flatten() else { return Lu::ZERO };
        if let Some(cache) = &self.text_widths {
            let mut cache = cache.borrow_mut();
            let (widths, cached) = &mut *cache;
            if widths[id] == UNMEASURED {
                widths[id] = self.source.borrow_mut().measure_text_width(node.key).to_bits();
            }
            **cached = true;
            return Lu::from_bits(widths[id]);
        }
        self.source.borrow_mut().measure_text_width(node.key)
    }

    fn text_min_width(&self, id: usize) -> Lu {
        self.nodes.get(id).copied().flatten().map_or(Lu::ZERO, |node| self.source.borrow_mut().measure_text_min_width(node.key))
    }

    fn text_height(&self, id: usize, width: Option<Lu>) -> Lu {
        self.nodes.get(id).copied().flatten().map_or(Lu::ZERO, |node| self.source.borrow_mut().measure_text_height(node.key, width))
    }

    fn content(&self, id: usize, input: ContentMeasureInput) -> Xy<Lu> {
        self.nodes.get(id).copied().flatten().map_or(Xy::new_symm(Lu::ZERO), |node| self.source.borrow_mut().measure_content(node.key, input))
    }
}

/// The host of one isolated slot (module docs).
pub(super) struct SlotHost<'a, M> {
    nodes: &'a [Option<Node>],
    params: &'a ParamsColumn,
    records: &'a [NodeLayoutData],
    chain_previous: &'a [u32],
    root: usize,
    prepare_wrap_output: bool,
    measure: &'a M,
    data: &'a mut LayoutData<usize>,
    overlay: Overlay,
    output: SlotOutput,
}

impl<M> SlotHost<'_, M> {
    #[inline(always)]
    fn node(&self, id: usize) -> Option<Node> {
        self.nodes.get(id).copied().flatten()
    }
}

impl<M: SlotMeasure> Kernel for SlotHost<'_, M> {
    type NodeId = usize;

    #[inline(always)]
    fn root(&self) -> usize {
        self.root
    }
    #[inline(always)]
    fn parent(&self, id: usize) -> Option<usize> {
        self.node(id)?.parent()
    }
    #[inline(always)]
    fn first_child(&self, id: usize) -> Option<usize> {
        self.node(id)?.first()
    }
    #[inline(always)]
    fn next_sibling(&self, id: usize) -> Option<usize> {
        self.node(id)?.next()
    }
    fn previous_sibling(&self, id: usize) -> Option<usize> {
        // The children of chaining nodes are linked backward (`link_chains`).
        match self.chain_previous.get(id).copied() {
            Some(1) => None,
            Some(link) if link >= 2 => Some(link as usize - 2),
            _ => {
                let mut previous = None;
                let mut next = self.first_child(self.parent(id)?);
                while let Some(child) = next {
                    if child == id { return previous; }
                    previous = Some(child);
                    next = self.next_sibling(child);
                }
                None
            }
        }
    }
    #[inline(always)]
    fn node_layout_params(&self, id: usize) -> &LayoutParams {
        self.params.get(id).unwrap_or(&ABSENT)
    }
    #[inline(always)]
    fn node_layout_data(&self, id: usize) -> &NodeLayoutData {
        SlotEval::record(self, id)
    }
    #[inline(always)]
    fn node_layout_data_mut(&mut self, id: usize) -> &mut NodeLayoutData {
        SlotEval::record_mut(self, id)
    }
    #[inline(always)]
    fn layout_data(&mut self) -> &mut LayoutData<usize> {
        self.data
    }
    fn measure_text_width(&mut self, id: usize) -> Lu {
        self.measure.text_width(id)
    }
    fn measure_text_min_width(&mut self, id: usize) -> Lu {
        self.measure.text_min_width(id)
    }
    fn measure_text_height(&mut self, id: usize, width: Option<Lu>) -> Lu {
        self.measure.text_height(id, width)
    }
    fn measure_content(&mut self, id: usize, input: ContentMeasureInput) -> Xy<Lu> {
        self.measure.content(id, input)
    }
    /// Sizing writes no rectangles.
    fn write_output_rect(&mut self, _id: usize, _absolute: XyRect, _local: XyRect) {
        debug_assert!(false, "an isolated slot placed a node");
    }
    fn layout_warning(&mut self, warning: LayoutWarning<usize>) {
        self.output.warnings.push(warning);
    }
}

impl<M: SlotMeasure> SlotEval for SlotHost<'_, M> {
    #[inline(always)]
    fn record(&self, id: usize) -> &NodeLayoutData {
        match self.overlay.touched.iter().find(|(node, _, _)| *node == id) {
            Some((_, _, working)) => working,
            None => &self.records[id],
        }
    }
    #[inline(always)]
    fn record_mut(&mut self, id: usize) -> &mut NodeLayoutData {
        let index = match self.overlay.touched.iter().position(|(node, _, _)| *node == id) {
            Some(index) => index,
            None => {
                self.overlay.touched.push((id, self.records[id], self.records[id]));
                self.overlay.touched.len() - 1
            }
        };
        &mut self.overlay.touched[index].2
    }
    #[inline(always)]
    fn window_size(&self) -> Xy<Lu> {
        self.data.window_size
    }
    #[inline(always)]
    fn frame_links(&self) -> (&[Option<Node>], &ParamsColumn) {
        (self.nodes, self.params)
    }
    #[inline(always)]
    fn mark_slot(&mut self, node: usize, mark: PlacementMark) {
        self.output.mark = Some((node, mark));
    }
    fn reset_wrap_output(&mut self, node: usize) {
        crate::sizing_pass::reset_wrap_items(self, node);
        if self.prepare_wrap_output {
            SlotEval::record_mut(self, node).prepared_placement &= !NodeLayoutData::PREPARED_WRAP;
        }
    }
    fn finish_wrap_output(&mut self, node: usize, axis: Axis, kind: Kind) {
        if self.prepare_wrap_output
            && kind == Kind::Flow
            && SlotEval::record(self, node).prepared_placement & NodeLayoutData::PREPARED_WRAP_START != 0
            && crate::arrangement::wrap(&self.params[node].layout.arrangement).is_some_and(|wrap| wrap.axis != axis)
        {
            SlotEval::record_mut(self, node).prepared_placement |= NodeLayoutData::PREPARED_WRAP;
        }
    }
}

impl<M: SlotMeasure> crate::cycle_cut::SlotValues for SlotHost<'_, M> {
    #[inline]
    fn value(&self, slot: usize) -> Lu {
        SlotEval::record(self, slot / N_SLOTS).values[slot % N_SLOTS]
    }
    #[inline]
    fn set_value(&mut self, slot: usize, value: Lu) {
        SlotEval::record_mut(self, slot / N_SLOTS).values[slot % N_SLOTS] = value;
    }
    #[inline]
    fn provisional(&self, slot: usize) -> Lu {
        crate::node_data::EMPTY_VALUES[slot % N_SLOTS]
    }
}

/// Run `run` on an isolated slot host over `host`'s frame, between the
/// frame host's `begin_slot` and `commit_slot`, then commit what the slot
/// wrote (module docs). The slot's own frame data is the host's
/// worker (`Host::begin_isolated`): its scratch and caches carry over from
/// slot to slot, and it holds the pass's grid tracks.
pub(super) fn isolated<A: Kernel<NodeId = NodeKey>, R>(
    host: &mut Host<'_, A>,
    run: impl FnOnce(&mut SlotHost<'_, SourceMeasure<'_, A>>) -> R,
) -> R {
    let mut worker = host.worker.take().expect("an isolated pass has a worker");
    worker.sizing_warned = false;
    let (result, overlay, output) = {
        let measure = SourceMeasure {
            source: RefCell::new(&mut *host.source),
            nodes: host.nodes,
            text_widths: host.text_widths.as_mut().map(|(widths, cached)| RefCell::new((&mut **widths, &mut **cached))),
        };
        let mut slot = SlotHost {
            nodes: host.nodes,
            params: host.params,
            records: &*host.records,
            chain_previous: &host.data.chain_previous,
            root: host.root,
            prepare_wrap_output: host.prepare_wrap_output,
            measure: &measure,
            data: &mut worker,
            overlay: Overlay::default(),
            output: SlotOutput::default(),
        };
        let result = run(&mut slot);
        (result, slot.overlay, slot.output)
    };
    // Commit: the records' changed words and bits and the flag; the mark
    // and the warnings join the frame host's slot output, which its
    // `commit_slot` applies. The grid tracks a slot resolves stay in the
    // worker, which only slots read during a pass (`Host::end_isolated`
    // publishes them).
    let mut overlay = overlay;
    overlay.commit(host.records);
    host.data.sizing_warned |= worker.sizing_warned;
    host.worker = Some(worker);
    if output.mark.is_some() {
        host.output.mark = output.mark;
    }
    host.output.warnings.extend(output.warnings);
    result
}

impl<A> Host<'_, A> {
    /// An isolated pass starts: the worker that is each slot's frame data,
    /// holding the frame's grid tracks for the pass.
    pub(super) fn begin_isolated(&mut self) {
        let mut worker = alloc::boxed::Box::new(LayoutData::new());
        worker.window_size = self.data.window_size;
        worker.pixel_scale = self.data.pixel_scale;
        worker.content_tracks = core::mem::take(&mut self.data.content_tracks);
        self.worker = Some(worker);
    }

    /// The pass ends: the grid tracks its slots resolved are the frame's.
    pub(super) fn end_isolated(&mut self) {
        if let Some(mut worker) = self.worker.take() {
            self.data.content_tracks = core::mem::take(&mut worker.content_tracks);
        }
    }
}
