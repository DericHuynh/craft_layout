// Served in place of web-platform-tests' check-layout-th.js (and with
// stubs for testharness.js) by tests/wpt/extract.mjs. Each `checkLayout`
// subtest becomes a case craft lays out: the boxes it checks, from the
// nearest ancestor in block flow, as the conformance translator's XML,
// with the test's expected values and Chrome's.
(function () {
  'use strict';
  const cases = (window.__craftCases = []);

  // testharness.js, as far as layout tests call it.
  const noop = () => {};
  for (const name of ['setup', 'done', 'add_completion_callback', 'add_result_callback', 'step_timeout']) window[name] = noop;
  window.test = (f) => { try { f({ step: (g) => g(), step_func: (g) => g, add_cleanup: noop }); } catch (e) {} };
  window.promise_test = noop;
  window.async_test = () => ({ step: noop, step_func: (g) => g, step_func_done: (g) => g, done: noop, add_cleanup: noop });
  for (const name of ['assert_equals', 'assert_true', 'assert_false', 'assert_approx_equals', 'assert_not_equals', 'assert_greater_than', 'assert_less_than']) window[name] = noop;

  // The data-* checks check-layout-th.js performs, by attribute.
  const CHECKS = {
    'data-expected-width': (e) => e.offsetWidth,
    'data-expected-height': (e) => e.offsetHeight,
    'data-offset-x': (e) => e.offsetLeft,
    'data-offset-y': (e) => e.offsetTop,
    'data-expected-client-width': (e) => e.clientWidth,
    'data-expected-client-height': (e) => e.clientHeight,
    'data-expected-scroll-width': (e) => e.scrollWidth,
    'data-expected-scroll-height': (e) => e.scrollHeight,
    'data-expected-bounding-client-rect-width': (e) => e.getBoundingClientRect().width,
    'data-expected-bounding-client-rect-height': (e) => e.getBoundingClientRect().height,
    'data-total-x': null, 'data-total-y': null, 'data-expected-display': null,
    'data-expected-padding-top': null, 'data-expected-padding-bottom': null,
    'data-expected-padding-left': null, 'data-expected-padding-right': null,
    'data-expected-margin-top': null, 'data-expected-margin-bottom': null,
    'data-expected-margin-left': null, 'data-expected-margin-right': null,
  };

  const xml = (s) => String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
  const value = (map, name) => { try { const v = map.get(name); return v == null ? null : v.toString(); } catch (e) { return null; } };
  const px = (s) => (s && s.endsWith('px') ? s : null);
  const BLOCKISH = new Set(['block', 'flow-root', 'list-item']);

  // The computed style in the translator's vocabulary (Taffy's fixture
  // attributes). Values at the defaults the translator assumes are left out.
  function attributes(e, reasons, root) {
    const m = e.computedStyleMap();
    const cs = getComputedStyle(e);
    const out = [];
    const put = (name, v, elide) => { if (v != null && v !== elide) out.push(`${name}="${xml(v)}"`); };
    const display = value(m, 'display');
    put('display', display === 'flex' ? null : display);
    put('box-sizing', value(m, 'box-sizing'), 'border-box');
    put('direction', value(m, 'direction'));
    put('writing-mode', value(m, 'writing-mode'), 'horizontal-tb');
    // A floated case root only places the case among its siblings: it is
    // shrink-to-fit in its containing block, as an absolute box is.
    const floated = root && value(m, 'float') !== 'none';
    const position = floated && value(m, 'position') === 'static' ? 'absolute' : value(m, 'position');
    put('position', position === 'static' ? null : position);
    if (!floated) put('float', value(m, 'float'), 'none');
    put('clear', value(m, 'clear'), 'none');
    put('contain', value(m, 'contain'), 'none');
    for (const name of ['flex-direction', 'flex-wrap']) put(name, value(m, name), name === 'flex-direction' ? 'row' : 'nowrap');
    const overflow = ['overflow-x', 'overflow-y'].map((name) => value(m, name));
    put('overflow-x', overflow[0], 'visible');
    put('overflow-y', overflow[1], 'visible');
    if (overflow.some((o) => o !== 'visible')) {
      // Space-taking scrollbars, as measured on a probe.
      put('scrollbar-width', String(window.__craftScrollbar));
    }
    for (const name of ['align-items', 'align-self', 'justify-items', 'justify-self', 'align-content', 'justify-content']) {
      const v = value(m, name);
      put(name, v === 'normal' || v === 'auto' || v === 'legacy' || v === 'normal legacy' ? null : v);
    }
    put('flex-grow', value(m, 'flex-grow'), '0');
    put('flex-shrink', value(m, 'flex-shrink'), '1');
    put('flex-basis', value(m, 'flex-basis'), 'auto');
    for (const name of ['width', 'height', 'min-width', 'min-height']) put(name, value(m, name), 'auto');
    for (const name of ['max-width', 'max-height']) put(name, value(m, name), 'none');
    const ratio = value(m, 'aspect-ratio');
    if (ratio && ratio !== 'auto') {
      const parts = ratio.match(/^([\d.]+)\s*\/\s*([\d.]+)$/);
      if (parts) put('aspect-ratio', String(Number(parts[1]) / Number(parts[2])));
      else reasons.add(`aspect-ratio=${ratio}`);
    }
    for (const name of ['row-gap', 'column-gap']) put(name, value(m, name), 'normal');
    for (const side of ['top', 'left', 'bottom', 'right']) {
      put(`margin-${side}`, value(m, `margin-${side}`), '0px');
      put(`padding-${side}`, value(m, `padding-${side}`), '0px');
      const style = value(m, `border-${side}-style`);
      put(`border-${side}`, style === 'none' || style === 'hidden' ? null : value(m, `border-${side}-width`), '0px');
      if (position !== 'static') put(side, value(m, side), 'auto');
    }
    put('grid-auto-flow', value(m, 'grid-auto-flow'), 'row');
    for (const name of ['grid-template-rows', 'grid-template-columns']) put(name, cs.display.includes('grid') ? e.style.getPropertyValue(name) || specified(e, name) : null, 'none');
    for (const name of ['grid-auto-rows', 'grid-auto-columns']) put(name, value(m, name), 'auto');
    for (const name of ['grid-row-start', 'grid-row-end', 'grid-column-start', 'grid-column-end']) put(name, value(m, name), 'auto');
    for (const name of ['transform', 'translate', 'rotate', 'scale']) { const v = value(m, name); if (v && v !== 'none') reasons.add(`${name}=${v}`); }
    for (const pseudo of ['::before', '::after']) {
      const content = getComputedStyle(e, pseudo).content;
      if (content && content !== 'none' && content !== 'normal') reasons.add(`${pseudo} content`);
    }
    return out.join(' ');
  }

  // A grid template as written: the computed value of a laid-out grid is
  // its resolved tracks, so read the declarations that apply.
  function specified(e, name) {
    let found = null;
    for (const sheet of document.styleSheets) {
      let rules; try { rules = sheet.cssRules; } catch (err) { continue; }
      for (const rule of rules) {
        if (rule.style && rule.selectorText && e.matches(rule.selectorText)) {
          const v = rule.style.getPropertyValue(name);
          if (v) found = v;
        }
      }
    }
    return found;
  }

  function text(e, reasons) {
    const cs = getComputedStyle(e);
    if (!/ahem/i.test(cs.fontFamily)) reasons.add(`text in ${cs.fontFamily}`);
    const lineHeight = cs.lineHeight === 'normal' ? cs.fontSize : cs.lineHeight;
    return `font-size="${parseFloat(cs.fontSize)}" line-height="${parseFloat(lineHeight)}" white-space="${xml(cs.whiteSpace)}" breaks="spaces"`;
  }

  // Serialize `e` and its subtree; number the elements in preorder.
  function serialize(e, nodes, reasons, depth) {
    const index = nodes.length;
    nodes.push(e);
    const display = getComputedStyle(e).display;
    if (display === 'contents') reasons.add('display=contents');
    if (display.startsWith('inline') && display !== 'inline-flex' && display !== 'inline-grid' && display !== 'inline-block' && depth > 1) reasons.add(`display=${display}`);
    const tag = e.tagName.toLowerCase();
    // Replaced elements and form controls: their own intrinsic sizes.
    if (['img', 'canvas', 'input', 'svg', 'iframe', 'video', 'object', 'embed', 'button', 'select', 'textarea', 'math', 'progress', 'meter'].includes(tag)) reasons.add(`<${tag}>`);
    const elements = [];
    let words = '';
    for (const child of e.childNodes) {
      if (child.nodeType === Node.ELEMENT_NODE) {
        const childDisplay = getComputedStyle(child).display;
        if (childDisplay !== 'none' || child.tagName !== 'SCRIPT' && child.tagName !== 'STYLE') {
          if (child.tagName !== 'SCRIPT' && child.tagName !== 'STYLE' && child.tagName !== 'BR') elements.push(child);
          else if (child.tagName === 'BR') reasons.add('<br>');
        }
      } else if (child.nodeType === Node.TEXT_NODE && child.textContent.trim() !== '') {
        words += child.textContent;
      }
    }
    if (words && elements.length) reasons.add('text beside elements (inline layout)');
    const indent = '  '.repeat(depth + 2);
    if (words) {
      return `${indent}<text ${attributes(e, reasons, depth === 1)} ${text(e, reasons)}>${xml(words.replace(/\s+/g, ' ').trim())}</text>\n`;
    }
    const inner = elements.map((child) => serialize(child, nodes, reasons, depth + 1)).join('');
    const own = attributes(e, reasons, depth === 1);
    return inner ? `${indent}<div ${own}>\n${inner}${indent}</div>\n` : `${indent}<div ${own}/>\n`;
  }

  // The ancestor a case starts at: the nearest one whose parent lays it
  // out in block flow, so its context is only its containing block's width.
  function rootOf(e) {
    let root = e;
    while (root.parentElement && root.parentElement !== document.documentElement) {
      const parent = root.parentElement;
      if (BLOCKISH.has(getComputedStyle(parent).display) && getComputedStyle(root).position !== 'absolute' && getComputedStyle(root).position !== 'fixed') break;
      root = parent;
    }
    return root;
  }

  function record(node, selector, ordinal) {
    const reasons = new Set();
    const container = node.parentElement || node;
    // The parent's own data-* are checked too, but it often holds the whole
    // test (the body, a wrapper of every container): start at the node
    // unless the parent carries expectations.
    const parentChecked = Object.keys(CHECKS).some((a) => container.hasAttribute(a));
    const root = rootOf(parentChecked ? container : node);
    const nodes = [];
    // Inside a block of its containing block's width, as in the page.
    const input = serialize(root, nodes, reasons, 1);
    const parent = root.parentElement;
    const pcs = getComputedStyle(parent);
    const box = parent.getBoundingClientRect();
    const contentLeft = box.left + parseFloat(pcs.borderLeftWidth) + parseFloat(pcs.paddingLeft);
    const contentTop = box.top + parseFloat(pcs.borderTopWidth) + parseFloat(pcs.paddingTop);
    const width = parent.clientWidth - parseFloat(pcs.paddingLeft) - parseFloat(pcs.paddingRight);
    // Its height too where the page gives it one (not \`auto\`): the case's
    // percentages of it resolve.
    const declaredHeight = value(parent.computedStyleMap(), 'height');
    const height = declaredHeight && declaredHeight !== 'auto' && parent !== document.body
      ? parent.clientHeight - parseFloat(pcs.paddingTop) - parseFloat(pcs.paddingBottom) : null;
    const checks = [];
    const check = (e) => {
      const at = nodes.indexOf(e);
      for (const [attribute, measure] of Object.entries(CHECKS)) {
        const expected = e.getAttribute && e.getAttribute(attribute);
        if (expected == null) continue;
        const name = attribute.replace(/^data-(expected-)?/, '');
        if (at < 0) { reasons.add(`checked element outside the case`); continue; }
        if (!measure) { checks.push(`    <check node="${at}" attribute="${name}" expected="${xml(expected)}"/>`); continue; }
        let extra = '';
        if (name === 'offset-x' || name === 'offset-y') {
          // From the offset parent's padding edge: inside the case, craft
          // measures it; outside, Chrome gives the anchor.
          const p = e.offsetParent;
          const inside = p ? nodes.indexOf(p) : -1;
          if (inside >= 0) extra = ` parent="${inside}"`;
          else {
            // From the case root's border box: where the root itself sits
            // (among floats, say) is not the case's layout.
            const r = e.getBoundingClientRect();
            const base = root.getBoundingClientRect();
            const relative = name === 'offset-x' ? r.left - base.left : r.top - base.top;
            extra = ` anchor="${measure(e) - relative}"`;
          }
        }
        checks.push(`    <check node="${at}" attribute="${name}" expected="${xml(expected)}" chrome="${measure(e)}"${extra}/>`);
      }
    };
    if (parentChecked) check(container);
    for (const e of [node, ...node.querySelectorAll('*')]) check(e);
    const why = reasons.size ? ` unsupported="${xml([...reasons].join('; '))}"` : '';
    cases.push(`  <case selector="${xml(selector)}" ordinal="${ordinal}" viewport-width="${width}"${why}>\n` +
      `    <input>\n      <div display="block" box-sizing="content-box" direction="ltr" position="absolute" width="${width}px"${height == null ? '' : ` height="${height}px"`}>\n${input}      </div>\n    </input>\n${checks.join('\n')}\n  </case>\n`);
  }

  window.checkLayout = function (selectorList) {
    if (window.__craftScrollbar == null) {
      const probe = document.createElement('div');
      probe.style.cssText = 'position:absolute;overflow:scroll;width:100px;height:100px;';
      document.body.appendChild(probe);
      window.__craftScrollbar = probe.offsetWidth - probe.clientWidth;
      probe.remove();
    }
    // A test may check the same selector after each of several changes:
    // the call's number keeps the cases apart.
    window.__craftCalls = (window.__craftCalls || 0) + 1;
    let ordinal = window.__craftCalls > 1 ? (window.__craftCalls - 1) * 1000 : 0;
    for (const node of document.querySelectorAll(selectorList)) {
      try { record(node, selectorList, ordinal); } catch (e) { cases.push(`  <case selector="${xml(selectorList)}" ordinal="${ordinal}" unsupported="${xml('extraction: ' + e)}"/>\n`); }
      ordinal += 1;
    }
  };
})();
