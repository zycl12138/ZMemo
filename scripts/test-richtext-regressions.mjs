import assert from 'node:assert/strict';

import {
  combineNoteBodyAndAttachments,
  escapePlainTextToHtml,
  extractAttachmentsFromHtml,
  extractFirstUrl,
  hasRichHtmlMarkup,
  linkifyPlainTextToHtml,
  normalizeNoteHtml,
  richHtmlToPlainText,
  sanitizeAttachmentFilename,
  sanitizeExternalHref,
  sanitizeRichHtml,
  serializeEditorHtml,
  splitTextWithLinks,
  stripAttachmentTagsFromHtml
} from '../src/lib/utils/richtext.ts';

/**
 * Minimal browser-faithful DOM / DOMParser implementation so we test BOTH:
 * 1. The Node fallback path (when `globalThis.DOMParser` is undefined)
 * 2. The exact browser/WebKit DOMParser path used in Tauri WebView
 *
 * Importantly, browser `el.innerHTML` escapes `&`, `<`, `>`, and `\u00A0` (`&nbsp;`)
 * in text nodes while leaving `"` and `'` unescaped in text nodes (escaping `"` in attributes).
 */
function createBrowserDomShim() {
  const VOID_TAGS = new Set(['br', 'hr', 'img', 'input', 'meta', 'link']);

  function decodeEntities(raw) {
    return raw.replace(
      /&(?:nbsp|lt|gt|quot|apos|amp|#\d+|#x[0-9a-fA-F]+);/gi,
      (entity) => {
        const lower = entity.toLowerCase();
        if (lower === '&nbsp;') return '\u00A0';
        if (lower === '&lt;') return '<';
        if (lower === '&gt;') return '>';
        if (lower === '&quot;') return '"';
        if (lower === '&apos;' || lower === '&#39;' || lower === '&#x27;') return "'";
        if (lower === '&amp;') return '&';
        if (lower.startsWith('&#x')) {
          const cp = Number.parseInt(lower.slice(3, -1), 16);
          return Number.isFinite(cp) ? String.fromCodePoint(cp) : entity;
        }
        if (lower.startsWith('&#')) {
          const cp = Number.parseInt(lower.slice(2, -1), 10);
          return Number.isFinite(cp) ? String.fromCodePoint(cp) : entity;
        }
        return entity;
      }
    );
  }

  function serializeTextNode(text) {
    return text
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/\u00A0/g, '&nbsp;');
  }

  function serializeAttrValue(val) {
    return val.replace(/&/g, '&amp;').replace(/"/g, '&quot;');
  }

  class MockNode {
    constructor(nodeType) {
      this.nodeType = nodeType;
      this.childNodes = [];
      this.parentNode = null;
    }

    get firstChild() {
      return this.childNodes.length > 0 ? this.childNodes[0] : null;
    }

    get nextSibling() {
      if (!this.parentNode) return null;
      const idx = this.parentNode.childNodes.indexOf(this);
      return idx >= 0 && idx + 1 < this.parentNode.childNodes.length
        ? this.parentNode.childNodes[idx + 1]
        : null;
    }

    appendChild(child) {
      if (child.nodeType === 11) {
        for (const grand of [...child.childNodes]) {
          this.appendChild(grand);
        }
        child.childNodes = [];
        return child;
      }
      if (child.parentNode) {
        const idx = child.parentNode.childNodes.indexOf(child);
        if (idx >= 0) child.parentNode.childNodes.splice(idx, 1);
      }
      child.parentNode = this;
      this.childNodes.push(child);
      return child;
    }
  }

  class MockText extends MockNode {
    constructor(text) {
      super(3);
      this.textContent = text;
    }
  }

  class MockFragment extends MockNode {
    constructor() {
      super(11);
    }
  }

  class MockElement extends MockNode {
    constructor(tagName) {
      super(1);
      this.tagName = tagName.toUpperCase();
      this._attrs = new Map();
    }

    getAttribute(name) {
      return this._attrs.has(name.toLowerCase()) ? this._attrs.get(name.toLowerCase()) : null;
    }

    setAttribute(name, value) {
      this._attrs.set(name.toLowerCase(), String(value));
    }

    get textContent() {
      return this.childNodes.map((c) => c.textContent ?? '').join('');
    }

    get innerHTML() {
      return this.childNodes.map(serializeNode).join('');
    }

    set innerHTML(html) {
      this.childNodes = [];
      parseHtmlInto(html, this);
    }
  }

  function serializeNode(node) {
    if (node.nodeType === 3) {
      return serializeTextNode(node.textContent ?? '');
    }
    if (node.nodeType === 1) {
      const tag = node.tagName.toLowerCase();
      let attrs = '';
      for (const [k, v] of node._attrs.entries()) {
        attrs += ` ${k}="${serializeAttrValue(v)}"`;
      }
      if (VOID_TAGS.has(tag)) {
        return `<${tag}${attrs}>`;
      }
      return `<${tag}${attrs}>${node.innerHTML}</${tag}>`;
    }
    return '';
  }

  function parseAttributes(attrStr) {
    const attrs = new Map();
    const attrRe = /([a-zA-Z_:][a-zA-Z0-9_.:-]*)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+)))?/g;
    let m;
    while ((m = attrRe.exec(attrStr)) !== null) {
      const name = m[1].toLowerCase();
      const rawVal = m[2] ?? m[3] ?? m[4] ?? '';
      attrs.set(name, decodeEntities(rawVal));
    }
    return attrs;
  }

  function parseHtmlInto(html, root) {
    const stack = [root];
    const tokenRe = /(<\/?[a-zA-Z][a-zA-Z0-9-]*(?:\s+[^<>]*)?\s*\/?>)/g;
    let lastIndex = 0;
    let match;

    const appendText = (chunk) => {
      if (!chunk) return;
      const decoded = decodeEntities(chunk);
      if (decoded) {
        stack[stack.length - 1].appendChild(new MockText(decoded));
      }
    };

    while ((match = tokenRe.exec(html)) !== null) {
      if (match.index > lastIndex) {
        appendText(html.slice(lastIndex, match.index));
      }
      const token = match[1];
      lastIndex = match.index + token.length;

      if (token.startsWith('</')) {
        const name = token.slice(2, -1).trim().toLowerCase();
        for (let i = stack.length - 1; i >= 1; i -= 1) {
          if (stack[i].tagName.toLowerCase() === name) {
            stack.length = i;
            break;
          }
        }
        continue;
      }

      const selfClosing = token.endsWith('/>');
      const inner = token.slice(1, selfClosing ? -2 : -1).trim();
      const spaceIdx = inner.search(/\s/);
      const tagName = (spaceIdx >= 0 ? inner.slice(0, spaceIdx) : inner).toLowerCase();
      const attrStr = spaceIdx >= 0 ? inner.slice(spaceIdx + 1) : '';
      const el = new MockElement(tagName);
      for (const [k, v] of parseAttributes(attrStr)) {
        el.setAttribute(k, v);
      }
      stack[stack.length - 1].appendChild(el);
      if (!selfClosing && !VOID_TAGS.has(tagName)) {
        stack.push(el);
      }
    }

    if (lastIndex < html.length) {
      appendText(html.slice(lastIndex));
    }
  }

  class MockDocument {
    constructor() {
      this.body = new MockElement('body');
    }
    createElement(tag) {
      return new MockElement(tag);
    }
    createTextNode(text) {
      return new MockText(text);
    }
    createDocumentFragment() {
      return new MockFragment();
    }
  }

  class MockDOMParser {
    parseFromString(raw) {
      const doc = new MockDocument();
      if (raw) {
        parseHtmlInto(raw, doc.body);
      }
      return doc;
    }
  }

  return { MockDOMParser, MockElement };
}

/**
 * Mirrors RichNoteEditor.svelte's `$effect` + `emitCurrentHtml` state machine so we can
 * assert 0 unexpected `el.innerHTML` rewrites (= 0 caret jumps) during live typing!
 */
function createEditorHarness(initialValue, MockElement) {
  const el = new MockElement('div');
  let value = initialValue;
  let initialized = false;
  let lastExternalRaw = '';
  let lastEmittedValue = '';
  let focused = true;
  let domRewriteCount = 0;
  let onchangeCount = 0;

  function runEffect() {
    const incomingRaw = value;
    if (initialized && incomingRaw === lastExternalRaw) {
      return;
    }
    const incomingDom = normalizeNoteHtml(incomingRaw);
    const incomingCanonical = serializeEditorHtml(incomingDom);

    if (!initialized) {
      el.innerHTML = incomingDom;
      domRewriteCount += 1;
      lastExternalRaw = incomingRaw;
      lastEmittedValue = incomingCanonical;
      initialized = true;
      return;
    }

    if (incomingCanonical === lastEmittedValue) {
      lastExternalRaw = incomingRaw;
      return;
    }

    const currentCanonical = serializeEditorHtml(el.innerHTML);
    if (focused && incomingCanonical === currentCanonical) {
      lastExternalRaw = incomingRaw;
      lastEmittedValue = incomingCanonical;
      return;
    }

    el.innerHTML = incomingDom;
    domRewriteCount += 1;
    lastExternalRaw = incomingRaw;
    lastEmittedValue = incomingCanonical;
  }

  function emitCurrentHtml() {
    const serialized = serializeEditorHtml(el.innerHTML);
    if (serialized !== lastEmittedValue) {
      lastEmittedValue = serialized;
      lastExternalRaw = serialized;
      onchangeCount += 1;
      value = serialized;
      runEffect();
    }
  }

  // Initial mount
  runEffect();
  domRewriteCount = 0;

  return {
    el,
    getValue: () => value,
    getDomRewriteCount: () => domRewriteCount,
    getOnchangeCount: () => onchangeCount,
    setExternalValue: (next) => {
      value = next;
      runEffect();
    },
    simulateUserDomEdit: (nextInnerHtml) => {
      el.innerHTML = nextInnerHtml;
      emitCurrentHtml();
    },
    blur: () => {
      focused = false;
      emitCurrentHtml();
    }
  };
}

function runSuite(modeLabel, MockElement = null) {
  // 1. Tightened WHITELISTED_HTML_TAG_RE must NOT misclassify code/math comparisons as HTML
  const plainFalsePositives = [
    'if (x<b && y>0)',
    'a<u && b>c',
    'if (x<b and y>0)',
    'if (a<s or b>0)',
    'x < 5 && y > 0',
    'a < b > c',
    'x<i + 1 && y>0',
    'x<p || y>0',
    'foo<bar>baz</bar>',
    '</b attr="1">'
  ];
  for (const sample of plainFalsePositives) {
    assert.equal(
      hasRichHtmlMarkup(sample),
      false,
      `[${modeLabel}] must NOT classify "${sample}" as HTML markup`
    );
  }

  const validMarkupSamples = [
    '<b>bold</b>',
    '<br>',
    '<br/>',
    '<br />',
    '<span style="color: #E5484D">red</span>',
    "<mark style='background-color: rgba(255, 224, 102, 0.42)'>hi</mark>",
    '<ul><li>one</li></ul>',
    '<div>line</div>',
    '<font color="#E5484D" size="3">legacy</font>',
    '<blockquote>quote</blockquote>'
  ];
  for (const sample of validMarkupSamples) {
    assert.equal(
      hasRichHtmlMarkup(sample),
      true,
      `[${modeLabel}] MUST classify "${sample}" as HTML markup`
    );
  }

  // 2. Plain-text round-trip idempotence (serializeEditorHtml(normalizeNoteHtml(s)) === s)
  const plainTextRoundTrips = [
    'A & B',
    'x < 5 && y > 0',
    'if (x<b && y>0)',
    'a<u && b>c',
    '"quoted"',
    "it's",
    'hello   world',
    'hello ',
    '  leading',
    'line1\nline2',
    'line1\n\nline2',
    'A & B\nx < 5 && y > 0\n"quoted" & it\'s'
  ];
  for (const text of plainTextRoundTrips) {
    const domHtml = normalizeNoteHtml(text);
    const serialized = serializeEditorHtml(domHtml);
    assert.equal(
      serialized,
      text,
      `[${modeLabel}] round-trip mismatch for ${JSON.stringify(text)} (domHtml=${JSON.stringify(domHtml)})`
    );
    // Second pass must be strictly idempotent
    assert.equal(serializeEditorHtml(normalizeNoteHtml(serialized)), text);
    // Collapsed preview must never show raw entities like &amp; or &quot;
    assert.equal(richHtmlToPlainText(serialized), text);
  }

  // 3. Browser contenteditable block/line-break DOM shapes serialize to clean plain text
  assert.equal(serializeEditorHtml('A &amp; B'), 'A & B');
  assert.equal(serializeEditorHtml('A &amp; B&nbsp;'), 'A & B ');
  assert.equal(serializeEditorHtml('hello&nbsp;'), 'hello ');
  assert.equal(serializeEditorHtml('hello &nbsp; world'), 'hello   world');
  assert.equal(serializeEditorHtml('line1<div>line2</div>'), 'line1\nline2');
  assert.equal(serializeEditorHtml('<div>line1</div><div>line2</div>'), 'line1\nline2');
  assert.equal(serializeEditorHtml('line1<div><br></div><div>line2</div>'), 'line1\n\nline2');
  assert.equal(serializeEditorHtml('<div>line1</div><div><br></div><div>line2</div>'), 'line1\n\nline2');
  assert.equal(serializeEditorHtml('line1<div><br></div>'), 'line1\n');
  assert.equal(serializeEditorHtml('<div>line1<br></div><div>line2</div>'), 'line1\nline2');
  assert.equal(serializeEditorHtml('<div>line1<br><br></div><div>line2</div>'), 'line1\n\nline2');
  assert.equal(serializeEditorHtml('<p>line1</p><p>line2</p>'), 'line1\nline2');
  assert.equal(serializeEditorHtml('line1<br>line2'), 'line1\nline2');

  // 4. Empty / whitespace-only DOM normalizes to ""
  for (const emptyDom of ['', '   ', '&nbsp;', '\u00A0', '<br>', '<div><br></div>', '<p></p>', '<b>   </b>']) {
    assert.equal(serializeEditorHtml(emptyDom), '', `[${modeLabel}] expected empty serializeEditorHtml for ${JSON.stringify(emptyDom)}`);
  }
  for (const emptyStored of ['', '   ', '\u00A0', '<br>', '<div><br></div>', '<p></p>', '<b>   </b>']) {
    assert.equal(normalizeNoteHtml(emptyStored), '', `[${modeLabel}] expected empty normalizeNoteHtml for ${JSON.stringify(emptyStored)}`);
  }
  // Literal HTML entity text written by a user in a plain-text note stays literal (never mangled)
  for (const literalEntityText of ['&nbsp;', 'A &amp; B', '&lt;div&gt;']) {
    const domHtml = normalizeNoteHtml(literalEntityText);
    assert.equal(serializeEditorHtml(domHtml), literalEntityText, `[${modeLabel}] literal entity plain text round-trip failed for ${literalEntityText}`);
    assert.equal(richHtmlToPlainText(literalEntityText), literalEntityText);
  }

  // 5. Formatted rich HTML round-trips cleanly without losing formatting or double-escaping entities
  const richCases = [
    {
      html: '<b>bold</b> &amp; text',
      plain: 'bold & text'
    },
    {
      html: '<ul><li>item 1</li><li>item 2</li></ul>',
      plain: 'item 1\nitem 2'
    },
    ...(MockElement
      ? [
          {
            html: '<mark style="background-color: rgba(255, 224, 102, 0.42)">hi</mark> <span style="color: #E5484D">red</span>',
            plain: 'hi red'
          }
        ]
      : [
          {
            html: '<mark>hi</mark> <b>red</b>',
            plain: 'hi red'
          }
        ]),
    {
      html: '<blockquote>quote &amp; note</blockquote>',
      plain: 'quote & note'
    },
    {
      html: '<code>x &lt; 5 &amp;&amp; y &gt; 0</code>',
      plain: 'x < 5 && y > 0'
    }
  ];
  for (const rc of richCases) {
    const serialized = serializeEditorHtml(rc.html);
    assert.equal(serialized, rc.html, `[${modeLabel}] rich HTML altered unexpectedly`);
    assert.equal(normalizeNoteHtml(serialized), rc.html);
    assert.equal(serializeEditorHtml(normalizeNoteHtml(serialized)), rc.html);
    assert.equal(richHtmlToPlainText(serialized), rc.plain);
  }

  // 6. Plain-text paste of literal HTML tags stays literal and NEVER executes/renders as HTML
  const literalTagPaste = escapePlainTextToHtml('<b>literal</b>');
  assert.equal(literalTagPaste, '&lt;b&gt;literal&lt;/b&gt;');
  const storedLiteral = serializeEditorHtml(literalTagPaste);
  assert.equal(hasRichHtmlMarkup(storedLiteral), true);
  assert.equal(richHtmlToPlainText(storedLiteral), '<b>literal</b>');
  // Re-opening stored literal HTML stays escaped (NOT bold!) and idempotent
  const reloadedDom = normalizeNoteHtml(storedLiteral);
  assert.equal(reloadedDom.includes('&lt;b&gt;literal&lt;/b&gt;'), true);
  assert.equal(serializeEditorHtml(reloadedDom), storedLiteral);

  // Multiline plain-text paste containing both literal HTML and code comparison
  const multiPaste = escapePlainTextToHtml('<b>literal</b>\nif (x<b && y>0)');
  assert.equal(multiPaste, '&lt;b&gt;literal&lt;/b&gt;<br>if (x&lt;b &amp;&amp; y&gt;0)');
  const storedMulti = serializeEditorHtml(multiPaste);
  assert.equal(richHtmlToPlainText(storedMulti), '<b>literal</b>\nif (x<b && y>0)');
  assert.equal(serializeEditorHtml(normalizeNoteHtml(storedMulti)), storedMulti);

  // 7. XSS payloads are stripped cleanly
  assert.equal(serializeEditorHtml('<script>alert(1)</script><b>ok</b>'), '<b>ok</b>');
  assert.equal(serializeEditorHtml('<img src=x onerror=alert(1)>safe'), 'safe');
  assert.equal(
    serializeEditorHtml('<a href="javascript:alert(1)">click</a> <a href="file:///etc/passwd">local</a>'),
    'click local'
  );
  assert.equal(
    serializeEditorHtml('<img data-zmemo-att="../secret.png" alt="bad"><img data-zmemo-att="01JABC123456.webp" alt="截图">'),
    '<img data-zmemo-att="01JABC123456.webp" alt="截图">'
  );
  assert.equal(
    richHtmlToPlainText('<img data-zmemo-att="01JABC123456.webp" alt="截图">'),
    '[图片]'
  );
  assert.equal(
    normalizeNoteHtml('<img data-zmemo-att="01JABC123456.webp" alt="截图">'),
    '<img data-zmemo-att="01JABC123456.webp" alt="截图">'
  );
  assert.deepEqual(
    extractAttachmentsFromHtml('hello<img data-zmemo-att="01JABC123456.webp" alt="截图"><img data-zmemo-att="../bad.png"><img data-zmemo-att="01JXYZ987654.png">'),
    ['01JABC123456.webp', '01JXYZ987654.png']
  );
  assert.equal(
    stripAttachmentTagsFromHtml('hello<img data-zmemo-att="01JABC123456.webp" alt="截图">'),
    'hello'
  );
  assert.equal(
    combineNoteBodyAndAttachments('hello', ['01JABC123456.webp']),
    'hello<img data-zmemo-att="01JABC123456.webp" alt="截图">'
  );
  assert.equal(
    combineNoteBodyAndAttachments('', ['01JABC123456.webp']),
    '<img data-zmemo-att="01JABC123456.webp" alt="截图">'
  );

  // 7b. Safe http(s) auto-linking + CJK boundary + strict protocol check
  assert.equal(sanitizeExternalHref('https://example.com/docs?a=1'), 'https://example.com/docs?a=1');
  assert.equal(sanitizeExternalHref('javascript:alert(1)'), null);
  assert.equal(sanitizeExternalHref('file:///tmp/a'), null);
  assert.equal(sanitizeAttachmentFilename('01JABC123456.webp'), '01JABC123456.webp');
  assert.equal(sanitizeAttachmentFilename('../evil.webp'), null);
  assert.equal(sanitizeAttachmentFilename('bad.svg'), null);

  const linkHtml = linkifyPlainTextToHtml('看下https://example.com/a?x=1&y=2这个文档，还有(https://github.com/zmemo)。');
  assert.equal(
    linkHtml,
    '看下<a href="https://example.com/a?x=1&amp;y=2" target="_blank" rel="noopener noreferrer">https://example.com/a?x=1&amp;y=2</a>这个文档，还有(<a href="https://github.com/zmemo" target="_blank" rel="noopener noreferrer">https://github.com/zmemo</a>)。'
  );
  assert.equal(serializeEditorHtml(linkHtml), linkHtml);
  assert.equal(extractFirstUrl('看下https://example.com/a这个文档'), 'https://example.com/a');
  assert.deepEqual(
    splitTextWithLinks('a https://foo.bar/1, b'),
    [
      { text: 'a ', href: null },
      { text: 'https://foo.bar/1', href: 'https://foo.bar/1' },
      { text: ', b', href: null }
    ]
  );
  if (MockElement) {
    assert.equal(
      sanitizeRichHtml('<span style="color: red; background-image: url(javascript:1)" onclick="evil()">hi</span>'),
      'hi'
    );
  } else {
    assert.equal(
      sanitizeRichHtml('<span style="color: red; background-image: url(javascript:1)" onclick="evil()">hi</span>'),
      '<span>hi</span>'
    );
  }

  // 8. Full live-typing simulation in DOM mode: 0 double-escaping, 0 caret-jumping DOM rewrites
  if (MockElement) {
    // 8a. Typing "A & B" + trailing space + "C" + multiline Enter + quotes
    const harness = createEditorHarness('', MockElement);
    const typingSteps = [
      { dom: 'A', expected: 'A' },
      { dom: 'A&nbsp;', expected: 'A ' },
      { dom: 'A &amp;', expected: 'A &' },
      { dom: 'A &amp;&nbsp;', expected: 'A & ' },
      { dom: 'A &amp; B', expected: 'A & B' },
      { dom: 'A &amp; B &quot;hi&quot;', expected: 'A & B "hi"' },
      { dom: 'A &amp; B "hi" it\'s', expected: 'A & B "hi" it\'s' },
      { dom: 'A &amp; B "hi" it\'s<div><br></div>', expected: 'A & B "hi" it\'s\n' },
      { dom: 'A &amp; B "hi" it\'s<div>line2</div>', expected: 'A & B "hi" it\'s\nline2' },
      { dom: 'A &amp; B "hi" it\'s<div>if (x&lt;b &amp;&amp; y&gt;0)</div>', expected: 'A & B "hi" it\'s\nif (x<b && y>0)' }
    ];
    for (const step of typingSteps) {
      harness.simulateUserDomEdit(step.dom);
      assert.equal(harness.getValue(), step.expected, `[${modeLabel}] live typing step failed`);
      assert.equal(
        harness.getDomRewriteCount(),
        0,
        `[${modeLabel}] el.innerHTML MUST NOT be rewritten during live typing (step=${step.dom})`
      );
    }

    // 8b. Typing "hello   world" with consecutive spaces & trailing space
    const spaceHarness = createEditorHarness('', MockElement);
    spaceHarness.simulateUserDomEdit('hello&nbsp;');
    assert.equal(spaceHarness.getValue(), 'hello ');
    spaceHarness.simulateUserDomEdit('hello &nbsp;&nbsp;');
    assert.equal(spaceHarness.getValue(), 'hello   ');
    spaceHarness.simulateUserDomEdit('hello &nbsp; world');
    assert.equal(spaceHarness.getValue(), 'hello   world');
    assert.equal(spaceHarness.getDomRewriteCount(), 0);

    // 8c. Typing formatted rich HTML with trailing space & entities
    const richHarness = createEditorHarness('<b>bold</b>', MockElement);
    richHarness.simulateUserDomEdit('<b>bold</b>&nbsp;');
    assert.equal(richHarness.getValue(), '<b>bold</b>&nbsp;');
    richHarness.simulateUserDomEdit('<b>bold</b> &amp; text');
    assert.equal(richHarness.getValue(), '<b>bold</b> &amp; text');
    assert.equal(richHarness.getDomRewriteCount(), 0);

    // 8d. Focus + blur on untouched plain-text or legacy `<br>` note does NOT emit dirty onchange
    for (const untouched of [
      'A & B',
      '"quoted" it\'s',
      'line1<br>line2',
      '<b>bold</b> &amp; text',
      '<div>&lt;b&gt;literal&lt;/b&gt;</div>'
    ]) {
      const cleanHarness = createEditorHarness(untouched, MockElement);
      cleanHarness.blur();
      assert.equal(
        cleanHarness.getOnchangeCount(),
        0,
        `[${modeLabel}] untouched note ${JSON.stringify(untouched)} must NOT trigger onchange on blur`
      );
      assert.equal(cleanHarness.getDomRewriteCount(), 0);
    }

    // 8e. External remote update DOES update DOM
    const remoteHarness = createEditorHarness('A & B', MockElement);
    remoteHarness.setExternalValue('A & B (remote)');
    assert.equal(remoteHarness.getDomRewriteCount(), 1);
    assert.equal(remoteHarness.el.innerHTML, 'A &amp; B (remote)');
  }
}

// Run 1: Fallback mode (Node without DOMParser)
const originalDOMParser = globalThis.DOMParser;
delete globalThis.DOMParser;
try {
  runSuite('fallback');
} finally {
  if (originalDOMParser !== undefined) {
    globalThis.DOMParser = originalDOMParser;
  }
}

// Run 2: Full browser DOMParser mode
const { MockDOMParser, MockElement } = createBrowserDomShim();
globalThis.DOMParser = MockDOMParser;
try {
  runSuite('DOMParser', MockElement);
} finally {
  if (originalDOMParser !== undefined) {
    globalThis.DOMParser = originalDOMParser;
  } else {
    delete globalThis.DOMParser;
  }
}

console.log('[richtext-regressions] PASS ALL (fallback + DOMParser)');
