import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import ts from 'typescript';

const repoRoot = path.resolve(import.meta.dirname, '..');
const srcPath = path.join(repoRoot, 'src/lib/utils/inlineCalc.ts');
const tsCode = fs.readFileSync(srcPath, 'utf8');

// Static security check: strip comments then ensure zero eval / Function usage in inlineCalc.ts
const codeWithoutComments = tsCode
  .replace(/\/\*[\s\S]*?\*\//g, '')
  .replace(/\/\/[^\n]*/g, '');
assert.equal(/\beval\s*\(/.test(codeWithoutComments), false, 'inlineCalc.ts must not use eval()');
assert.equal(/\bnew\s+Function\b/.test(codeWithoutComments), false, 'inlineCalc.ts must not use new Function');
// Safari 15 check: no RegExp lookbehind
assert.equal(/\(\?<[=!]/.test(codeWithoutComments), false, 'inlineCalc.ts must not use Safari-15-unsupported lookbehind');

const transpiled = ts.transpileModule(tsCode, {
  compilerOptions: {
    module: ts.ModuleKind.ESNext,
    target: ts.ScriptTarget.ES2022
  }
}).outputText;

const modUrl = `data:text/javascript;base64,${Buffer.from(transpiled, 'utf8').toString('base64')}`;
const { evaluateMathExpression, detectInlineCalc } = await import(modUrl);

// 1. Basic arithmetic & operator precedence
{
  assert.deepEqual(evaluateMathExpression('1 + 2'), { value: 3, formatted: '3' });
  assert.deepEqual(evaluateMathExpression('2 + 3 * 4'), { value: 14, formatted: '14' });
  assert.deepEqual(evaluateMathExpression('20 - 6 / 3'), { value: 18, formatted: '18' });
  assert.deepEqual(evaluateMathExpression('100 - 30 - 20'), { value: 50, formatted: '50' });
  assert.deepEqual(evaluateMathExpression('24 / 4 / 2'), { value: 3, formatted: '3' });
  assert.deepEqual(evaluateMathExpression('128 * 3.5'), { value: 448, formatted: '448' });
}

// 2. Nested parentheses & unary operators
{
  assert.deepEqual(evaluateMathExpression('(2 + 3) * 4'), { value: 20, formatted: '20' });
  assert.deepEqual(evaluateMathExpression('((10 + 5) * (6 - 2)) / 3'), { value: 20, formatted: '20' });
  assert.deepEqual(evaluateMathExpression('-5 + 12'), { value: 7, formatted: '7' });
  assert.deepEqual(evaluateMathExpression('-(3 + 4) * 2'), { value: -14, formatted: '-14' });
  assert.deepEqual(evaluateMathExpression('+10 * -2.5'), { value: -25, formatted: '-25' });
  assert.deepEqual(evaluateMathExpression('--8'), { value: 8, formatted: '8' });
  assert.deepEqual(evaluateMathExpression('.5 + .25'), { value: 0.75, formatted: '0.75' });
}

// 3. Full-width Chinese operators, parentheses, thousands commas & percentages
{
  assert.deepEqual(evaluateMathExpression('（120 ＋ 80） ÷ 4'), { value: 50, formatted: '50' });
  assert.deepEqual(evaluateMathExpression('128 × 3.5'), { value: 448, formatted: '448' });
  assert.deepEqual(evaluateMathExpression('50 － 18.5'), { value: 31.5, formatted: '31.5' });
  assert.deepEqual(evaluateMathExpression('1,200 + 350'), { value: 1550, formatted: '1550' });
  assert.deepEqual(evaluateMathExpression('1,234,567.5 - 567.5'), { value: 1234000, formatted: '1234000' });
  // Standard postfix percentage: x% = x * 0.01
  assert.deepEqual(evaluateMathExpression('200 * 15%'), { value: 30, formatted: '30' });
  assert.deepEqual(evaluateMathExpression('100 + 10%'), { value: 100.1, formatted: '100.1' });
  assert.deepEqual(evaluateMathExpression('(100 + 20)％'), { value: 1.2, formatted: '1.2' });
  assert.deepEqual(evaluateMathExpression('500 × 8.5％'), { value: 42.5, formatted: '42.5' });
}

// 4. IEEE-754 float precision & formatting cleanup
{
  assert.deepEqual(evaluateMathExpression('0.1 + 0.2'), { value: 0.3, formatted: '0.3' });
  assert.deepEqual(evaluateMathExpression('0.1 + 0.2 - 0.3'), { value: 0, formatted: '0' });
  assert.deepEqual(evaluateMathExpression('19.9 * 3'), { value: 59.7, formatted: '59.7' });
  assert.equal(evaluateMathExpression('10 / 3')?.formatted, '3.333333');
  assert.equal(evaluateMathExpression('2 / 3')?.formatted, '0.666667');
  assert.equal(evaluateMathExpression('-0 * 5')?.formatted, '0');
  assert.equal(Object.is(evaluateMathExpression('-0 * 5')?.value, -0), false);
}

// 5. Prefix detection (`= ...` / `＝ ...`)
{
  const m1 = detectInlineCalc('= 128 * 3.5');
  assert.deepEqual(m1, {
    mode: 'prefix',
    rawExpr: '128 * 3.5',
    value: 448,
    formatted: '448',
    equationText: '128 * 3.5 = 448'
  });

  const m2 = detectInlineCalc('＝ (120 + 80) / 4');
  assert.deepEqual(m2, {
    mode: 'prefix',
    rawExpr: '(120 + 80) / 4',
    value: 50,
    formatted: '50',
    equationText: '(120 + 80) / 4 = 50'
  });

  const m3 = detectInlineCalc('= 15%');
  assert.equal(m3?.formatted, '0.15');
  assert.equal(m3?.equationText, '15% = 0.15');
}

// 6. Suffix detection (`... =` / `... ＝`), including embedded prefix text
{
  const s1 = detectInlineCalc('128 + 56 =');
  assert.deepEqual(s1, {
    mode: 'suffix',
    rawExpr: '128 + 56',
    value: 184,
    formatted: '184',
    equationText: '128 + 56 = 184'
  });

  const s2 = detectInlineCalc('午饭 35 + 18 =');
  assert.deepEqual(s2, {
    mode: 'suffix',
    rawExpr: '35 + 18',
    value: 53,
    formatted: '53',
    equationText: '午饭 35 + 18 = 53'
  });

  const s3 = detectInlineCalc('总额：1,200 × 15% ＝');
  assert.deepEqual(s3, {
    mode: 'suffix',
    rawExpr: '1,200 × 15%',
    value: 180,
    formatted: '180',
    equationText: '总额：1,200 × 15% = 180'
  });

  const s4 = detectInlineCalc('打车(28+15)=');
  assert.equal(s4?.formatted, '43');
  assert.equal(s4?.equationText, '打车(28+15) = 43');

  // Numbered list prefix should still allow trailing calculation
  const s5 = detectInlineCalc('1. 35 + 18 =');
  assert.equal(s5?.rawExpr, '35 + 18');
  assert.equal(s5?.formatted, '53');
  assert.equal(s5?.equationText, '1. 35 + 18 = 53');

  const s6 = detectInlineCalc('(1) 20 + 30 =');
  assert.equal(s6?.rawExpr, '20 + 30');
  assert.equal(s6?.formatted, '50');
  assert.equal(s6?.equationText, '(1) 20 + 30 = 50');
}

// 7. False-positive, syntax, and safety guards
{
  // Plain numbers / unary numbers must NOT trigger
  assert.equal(detectInlineCalc('= 5'), null);
  assert.equal(detectInlineCalc('= -5'), null);
  assert.equal(detectInlineCalc('= (42)'), null);
  assert.equal(detectInlineCalc('123='), null);
  assert.equal(detectInlineCalc('123 ='), null);
  assert.equal(detectInlineCalc('价格 99 ='), null);

  // URLs & code assignments & comparisons must NOT trigger
  assert.equal(detectInlineCalc('https://a.com?x=1'), null);
  assert.equal(detectInlineCalc('https://a.com?x=1+2='), null);
  assert.equal(detectInlineCalc('foo=bar'), null);
  assert.equal(detectInlineCalc('=abc'), null);
  assert.equal(detectInlineCalc('== 1 + 2'), null);
  assert.equal(detectInlineCalc('1 + 2 =='), null);
  assert.equal(detectInlineCalc('1 + 2 !='), null);
  assert.equal(detectInlineCalc('1 + 2 <='), null);
  assert.equal(detectInlineCalc('v2+3='), null);
  assert.equal(detectInlineCalc('a + 1 + 2 ='), null);
  assert.equal(detectInlineCalc('x * 2 + 3 ='), null);
  assert.equal(detectInlineCalc('10 / (2 + 3 ='), null);

  // Already-completed equations must NOT trigger
  assert.equal(detectInlineCalc('午饭 35 + 18 = 53'), null);
  assert.equal(detectInlineCalc('128 * 3.5 = 448'), null);

  // Divide by zero, invalid syntax, malformed commas, empty string
  assert.equal(evaluateMathExpression('10 / 0'), null);
  assert.equal(evaluateMathExpression('10 / (5 - 5)'), null);
  assert.equal(detectInlineCalc('= 10 / 0'), null);
  assert.equal(evaluateMathExpression(''), null);
  assert.equal(detectInlineCalc(''), null);
  assert.equal(evaluateMathExpression('1 + * 2'), null);
  assert.equal(evaluateMathExpression('(1 + 2'), null);
  assert.equal(evaluateMathExpression('1 + 2)'), null);
  assert.equal(evaluateMathExpression('1,2 + 3'), null);
  assert.equal(evaluateMathExpression('2(3)'), null);

  // Depth guard (> 16 parens) & length guard (> 120 chars)
  const deep17 = '('.repeat(17) + '1 + 1' + ')'.repeat(17);
  assert.equal(evaluateMathExpression(deep17), null);
  const deep16 = '('.repeat(16) + '1 + 1' + ')'.repeat(16);
  assert.deepEqual(evaluateMathExpression(deep16), { value: 2, formatted: '2' });

  const tooLong = '1 + '.repeat(40) + '1'; // > 120 chars
  assert.ok(tooLong.length > 120);
  assert.equal(evaluateMathExpression(tooLong), null);
  assert.equal(detectInlineCalc(`= ${tooLong}`), null);
}

console.log('[inlineCalc-regressions] ALL PASS (7 suites)');
