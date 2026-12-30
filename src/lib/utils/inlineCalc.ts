/**
 * Safe, zero-dependency recursive-descent arithmetic parser and inline calculator detector.
 *
 * Security & performance guarantees:
 * - Zero eval() / new Function() / dynamic code execution.
 * - Strictly bounded expression length (<= 120 chars) and recursion/parenthesis depth (<= 16).
 * - Standard postfix percentage semantics: `x%` evaluates to `x * 0.01`
 *   (e.g. `200 * 15% = 30`, `100 + 10% = 100.1`, `(100 + 20)% = 1.2`).
 * - Safari 15 compatible (no RegExp lookbehind).
 */

export interface InlineCalcMatch {
  mode: 'prefix' | 'suffix';
  rawExpr: string;
  value: number;
  formatted: string;
  equationText: string;
}

const MAX_EXPR_LENGTH = 120;
const MAX_PAREN_DEPTH = 16;
const MAX_UNARY_DEPTH = 16;
const MAX_FRACTION_DIGITS = 6;

type Token =
  | { type: 'num'; value: number }
  | { type: 'op'; value: '+' | '-' | '*' | '/' }
  | { type: 'lparen' }
  | { type: 'rparen' }
  | { type: 'percent' };

interface ParseOutcome {
  value: number;
  hasBinaryOp: boolean;
  hasPercent: boolean;
}

function normalizeCalcChar(ch: string): string {
  switch (ch) {
    case '＋':
      return '+';
    case '－':
    case '−':
      return '-';
    case '×':
    case '＊':
      return '*';
    case '÷':
    case '／':
      return '/';
    case '（':
      return '(';
    case '）':
      return ')';
    case '％':
      return '%';
    case '．':
      return '.';
    default: {
      const code = ch.charCodeAt(0);
      // Full-width digits ０-９ (U+FF10..U+FF19)
      if (code >= 0xff10 && code <= 0xff19) {
        return String.fromCharCode(code - 0xff10 + 0x30);
      }
      return ch;
    }
  }
}

function isAsciiDigit(ch: string): boolean {
  const code = ch.charCodeAt(0);
  return code >= 0x30 && code <= 0x39;
}

function isCalcWhitespace(ch: string): boolean {
  return ch === ' ' || ch === '\t' || ch === '\u00a0' || ch === '\u3000';
}

function isMathChar(ch: string): boolean {
  if (isCalcWhitespace(ch)) return true;
  const norm = normalizeCalcChar(ch);
  return (
    isAsciiDigit(norm) ||
    norm === '.' ||
    norm === ',' ||
    norm === '+' ||
    norm === '-' ||
    norm === '*' ||
    norm === '/' ||
    norm === '(' ||
    norm === ')' ||
    norm === '%'
  );
}

function isBinaryOpChar(ch: string): boolean {
  const norm = normalizeCalcChar(ch);
  return norm === '+' || norm === '-' || norm === '*' || norm === '/';
}

function tokenizeExpression(expr: string): Token[] | null {
  if (expr.length === 0 || expr.length > MAX_EXPR_LENGTH) return null;

  const tokens: Token[] = [];
  let i = 0;
  const len = expr.length;

  while (i < len) {
    const rawCh = expr[i];
    if (isCalcWhitespace(rawCh)) {
      i += 1;
      continue;
    }

    const ch = normalizeCalcChar(rawCh);

    if (ch === '+' || ch === '-' || ch === '*' || ch === '/') {
      tokens.push({ type: 'op', value: ch });
      i += 1;
      continue;
    }
    if (ch === '(') {
      tokens.push({ type: 'lparen' });
      i += 1;
      continue;
    }
    if (ch === ')') {
      tokens.push({ type: 'rparen' });
      i += 1;
      continue;
    }
    if (ch === '%') {
      tokens.push({ type: 'percent' });
      i += 1;
      continue;
    }

    if (isAsciiDigit(ch) || ch === '.') {
      let numStr = '';
      while (i < len) {
        const nextNorm = normalizeCalcChar(expr[i]);
        if (isAsciiDigit(nextNorm) || nextNorm === '.' || nextNorm === ',') {
          numStr += nextNorm;
          i += 1;
        } else {
          break;
        }
      }

      // Validate strict numeric form:
      // - Optional thousands grouping: 1,200 or 1,234,567.89 (strict 3-digit groups)
      // - Plain integer / decimal: 123, 3.5, .5
      const validNumber = numStr.includes(',')
        ? /^\d{1,3}(?:,\d{3})+(?:\.\d+)?$/.test(numStr)
        : /^(?:\d+(?:\.\d+)?|\.\d+)$/.test(numStr);

      if (!validNumber) return null;

      const parsed = Number(numStr.replace(/,/g, ''));
      if (!Number.isFinite(parsed)) return null;
      tokens.push({ type: 'num', value: parsed });
      continue;
    }

    // Any unexpected character fails tokenization
    return null;
  }

  return tokens.length > 0 ? tokens : null;
}

function parseTokens(tokens: readonly Token[]): ParseOutcome | null {
  let pos = 0;
  let parenDepth = 0;
  let hasBinaryOp = false;
  let hasPercent = false;

  function peek(): Token | undefined {
    return tokens[pos];
  }

  function consume(): Token | undefined {
    const tok = tokens[pos];
    pos += 1;
    return tok;
  }

  function parseExpr(): number | null {
    let left = parseTerm();
    if (left === null) return null;

    while (true) {
      const tok = peek();
      if (tok && tok.type === 'op' && (tok.value === '+' || tok.value === '-')) {
        consume();
        hasBinaryOp = true;
        const right = parseTerm();
        if (right === null) return null;
        left = tok.value === '+' ? left + right : left - right;
        if (!Number.isFinite(left)) return null;
      } else {
        break;
      }
    }

    return left;
  }

  function parseTerm(): number | null {
    let left = parseUnary(0);
    if (left === null) return null;

    while (true) {
      const tok = peek();
      if (tok && tok.type === 'op' && (tok.value === '*' || tok.value === '/')) {
        consume();
        hasBinaryOp = true;
        const right = parseUnary(0);
        if (right === null) return null;
        if (tok.value === '/') {
          if (right === 0) return null;
          left = left / right;
        } else {
          left = left * right;
        }
        if (!Number.isFinite(left)) return null;
      } else {
        break;
      }
    }

    return left;
  }

  function parseUnary(unaryDepth: number): number | null {
    if (unaryDepth > MAX_UNARY_DEPTH) return null;
    const tok = peek();
    if (tok && tok.type === 'op' && (tok.value === '+' || tok.value === '-')) {
      consume();
      const operand = parseUnary(unaryDepth + 1);
      if (operand === null) return null;
      return tok.value === '-' ? -operand : operand;
    }
    return parsePostfix();
  }

  function parsePostfix(): number | null {
    let val = parsePrimary();
    if (val === null) return null;

    while (peek()?.type === 'percent') {
      consume();
      hasPercent = true;
      val = val * 0.01;
      if (!Number.isFinite(val)) return null;
    }

    return val;
  }

  function parsePrimary(): number | null {
    const tok = peek();
    if (!tok) return null;

    if (tok.type === 'num') {
      consume();
      return tok.value;
    }

    if (tok.type === 'lparen') {
      parenDepth += 1;
      if (parenDepth > MAX_PAREN_DEPTH) return null;
      consume();
      const inner = parseExpr();
      if (inner === null) return null;
      if (peek()?.type !== 'rparen') return null;
      consume();
      parenDepth -= 1;
      return inner;
    }

    return null;
  }

  const value = parseExpr();
  if (value === null || pos !== tokens.length || !Number.isFinite(value)) {
    return null;
  }

  return { value, hasBinaryOp, hasPercent };
}

function formatCalcResult(rawValue: number): { value: number; formatted: string } | null {
  if (!Number.isFinite(rawValue)) return null;

  // Snap IEEE-754 binary noise (e.g. 0.1 + 0.2 -> 0.3)
  const snapped = Number(rawValue.toPrecision(12));
  if (!Number.isFinite(snapped)) return null;

  const abs = Math.abs(snapped);
  if (abs === 0) {
    return { value: 0, formatted: '0' };
  }

  if (abs >= 1e15) {
    const formatted = String(snapped);
    return { value: snapped, formatted };
  }

  const fixed = snapped.toFixed(MAX_FRACTION_DIGITS);
  const trimmed = fixed.replace(/\.?0+$/, '');
  const formatted = trimmed === '-0' || trimmed === '' ? '0' : trimmed;
  const cleanValue = formatted === '0' ? 0 : snapped;

  return { value: cleanValue, formatted };
}

function evaluateDetailed(
  expr: string
): { value: number; formatted: string; hasBinaryOp: boolean; hasPercent: boolean } | null {
  const trimmed = expr.trim();
  if (!trimmed || trimmed.length > MAX_EXPR_LENGTH) return null;

  const tokens = tokenizeExpression(trimmed);
  if (!tokens) return null;

  const outcome = parseTokens(tokens);
  if (!outcome) return null;

  const result = formatCalcResult(outcome.value);
  if (!result) return null;

  return {
    ...result,
    hasBinaryOp: outcome.hasBinaryOp,
    hasPercent: outcome.hasPercent
  };
}

/**
 * Safely evaluate a standalone arithmetic expression string.
 * Returns `{ value, formatted }` or `null` when invalid, out-of-bounds, or non-finite.
 */
export function evaluateMathExpression(
  expr: string
): { value: number; formatted: string } | null {
  const detailed = evaluateDetailed(expr);
  if (!detailed) return null;
  return { value: detailed.value, formatted: detailed.formatted };
}

function isDisallowedBoundaryBeforeExpr(ch: string): boolean {
  return /[A-Za-z0-9_.$@/?&=\\]/.test(ch);
}

function hasBalancedParens(text: string): boolean {
  let depth = 0;
  for (let i = 0; i < text.length; i += 1) {
    const norm = normalizeCalcChar(text[i]);
    if (norm === '(') depth += 1;
    else if (norm === ')') {
      depth -= 1;
      if (depth < 0) return false;
    }
  }
  return depth === 0;
}

function endsWithOperator(text: string): boolean {
  const trimmed = text.trimEnd();
  if (!trimmed) return false;
  return isBinaryOpChar(trimmed[trimmed.length - 1]);
}

function detectPrefixCalc(trimmedStart: string): InlineCalcMatch | null {
  const first = trimmedStart[0];
  if (first !== '=' && first !== '＝') return null;

  const afterEq = trimmedStart.slice(1);
  // Reject comparison operators like `== 1 + 2` or `=== 3`
  if (afterEq.startsWith('=') || afterEq.startsWith('＝')) return null;

  const rawExpr = afterEq.trim();
  if (!rawExpr || rawExpr.length > MAX_EXPR_LENGTH) return null;

  const detailed = evaluateDetailed(rawExpr);
  if (!detailed) return null;
  // Prefix mode requires an actual operation (binary op or `%`) so `= 5` or `= -5` does not trigger
  if (!detailed.hasBinaryOp && !detailed.hasPercent) return null;

  return {
    mode: 'prefix',
    rawExpr,
    value: detailed.value,
    formatted: detailed.formatted,
    equationText: `${rawExpr} = ${detailed.formatted}`
  };
}

function detectSuffixCalc(trimmedEnd: string): InlineCalcMatch | null {
  if (trimmedEnd.length < 2) return null;
  const last = trimmedEnd[trimmedEnd.length - 1];
  if (last !== '=' && last !== '＝') return null;

  const beforeEq = trimmedEnd.slice(0, -1);
  if (!beforeEq.trim()) return null;

  // Reject compound/comparison operators immediately preceding `=` (e.g. `==`, `!=`, `<=`, `>=`, `:=`, `+=`)
  const charImmediatelyBeforeEq = beforeEq[beforeEq.length - 1];
  if (
    charImmediatelyBeforeEq === '=' ||
    charImmediatelyBeforeEq === '＝' ||
    charImmediatelyBeforeEq === '!' ||
    charImmediatelyBeforeEq === '<' ||
    charImmediatelyBeforeEq === '>' ||
    charImmediatelyBeforeEq === ':' ||
    isBinaryOpChar(charImmediatelyBeforeEq)
  ) {
    return null;
  }

  // Reject URLs ending with `=` (e.g. `https://a.com?q=1+2=`)
  const lastWhitespaceIdx = Math.max(
    beforeEq.lastIndexOf(' '),
    beforeEq.lastIndexOf('\t'),
    beforeEq.lastIndexOf('\u3000'),
    beforeEq.lastIndexOf('\u00a0')
  );
  const trailingToken = beforeEq.slice(lastWhitespaceIdx + 1);
  if (/https?:\/\//i.test(trailingToken)) return null;

  // Find maximal trailing run of math characters
  let runStart = beforeEq.length;
  while (runStart > 0 && isMathChar(beforeEq[runStart - 1])) {
    runStart -= 1;
  }

  const beforeRun = beforeEq.slice(0, runStart);
  const runText = beforeEq.slice(runStart);
  if (!runText.trim()) return null;

  // Candidate offsets inside `runText`: start at the first non-whitespace char, and if the full
  // run fails (e.g. `"1. 35 + 18 ="` or `"(1) 20 + 30 ="`), advance across safe whitespace boundaries.
  const candidateStarts: number[] = [];
  let idx = 0;
  while (idx < runText.length && isCalcWhitespace(runText[idx])) {
    idx += 1;
  }
  if (idx < runText.length) {
    candidateStarts.push(idx);
  }
  for (let i = idx + 1; i < runText.length; i += 1) {
    if (isCalcWhitespace(runText[i - 1]) && !isCalcWhitespace(runText[i])) {
      candidateStarts.push(i);
    }
  }

  // If the entire run starts with an operator after an ASCII identifier (e.g. `a + 1 + 2 =`, `x * 2 + 3 =`),
  // abort immediately so we never strip the variable and evaluate a partial sub-expression.
  const firstCandidateChar = candidateStarts.length > 0 ? runText[candidateStarts[0]] : '';
  const beforeRunTrimmed = beforeRun.trimEnd();
  const prevNonSpace = beforeRunTrimmed ? beforeRunTrimmed[beforeRunTrimmed.length - 1] : '';
  if (
    firstCandidateChar &&
    isBinaryOpChar(firstCandidateChar) &&
    prevNonSpace &&
    /[A-Za-z0-9_)\]]/.test(prevNonSpace)
  ) {
    return null;
  }

  for (const startInRun of candidateStarts) {
    const skipped = runText.slice(0, startInRun);
    // Never skip past an operator or unclosed parenthesis (e.g. `10 / (2 + 3 =` or `a + 1 + 2 =`)
    if (skipped.trim()) {
      if (endsWithOperator(skipped) || !hasBalancedParens(skipped)) {
        break;
      }
    }

    const absStart = runStart + startInRun;
    if (absStart > 0 && isDisallowedBoundaryBeforeExpr(beforeEq[absStart - 1])) {
      continue;
    }

    const rawExpr = runText.slice(startInRun).trim();
    if (!rawExpr || rawExpr.length > MAX_EXPR_LENGTH) continue;

    // Reject expressions starting with a dangling `+ ` or `- ` followed by whitespace when text precedes it
    if (
      beforeEq.slice(0, absStart).trim().length > 0 &&
      rawExpr.length >= 2 &&
      (normalizeCalcChar(rawExpr[0]) === '+' || normalizeCalcChar(rawExpr[0]) === '-') &&
      isCalcWhitespace(rawExpr[1])
    ) {
      continue;
    }

    const detailed = evaluateDetailed(rawExpr);
    if (!detailed) continue;
    if (!detailed.hasBinaryOp && !detailed.hasPercent) continue;

    const eqBase = beforeEq.trimEnd();
    return {
      mode: 'suffix',
      rawExpr,
      value: detailed.value,
      formatted: detailed.formatted,
      equationText: `${eqBase} = ${detailed.formatted}`
    };
  }

  return null;
}

/**
 * Detect an inline calculation in either prefix form (`= 128 * 3.5`) or suffix form
 * (`128 + 56 =`, `午饭 35 + 18 =`).
 * Returns `null` for plain numbers, URLs, code assignments, or invalid/unsafe math.
 */
export function detectInlineCalc(input: string): InlineCalcMatch | null {
  if (!input) return null;
  const trimmedStart = input.trimStart();
  if (!trimmedStart) return null;

  if (trimmedStart[0] === '=' || trimmedStart[0] === '＝') {
    return detectPrefixCalc(trimmedStart);
  }

  const trimmedEnd = input.trimEnd();
  if (trimmedEnd.endsWith('=') || trimmedEnd.endsWith('＝')) {
    return detectSuffixCalc(trimmedEnd);
  }

  return null;
}
