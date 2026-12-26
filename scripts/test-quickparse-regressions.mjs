import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import ts from 'typescript';

const repoRoot = path.resolve(import.meta.dirname, '..');
const srcPath = path.join(repoRoot, 'src/lib/utils/quickParse.ts');
const tsCode = fs.readFileSync(srcPath, 'utf8');
const transpiled = ts.transpileModule(tsCode, {
  compilerOptions: {
    module: ts.ModuleKind.ESNext,
    target: ts.ScriptTarget.ES2022
  }
}).outputText;

const modUrl = `data:text/javascript;base64,${Buffer.from(transpiled, 'utf8').toString('base64')}`;
const { parseQuickNoteInput } = await import(modUrl);

const groups = [
  { id: 'g-work', name: '工作', color: '#5AC8FA' },
  { id: 'g-life', name: '生活', color: '#FF7A90' },
  { id: 'g-idea', name: '灵感', color: '#FFCC00' }
];

// Fixed local anchor: Saturday 2026-12-26 14:00:00
const now = new Date(2026, 11, 26, 14, 0, 0, 0).getTime();

// 1. Date + time + #group
{
  const r = parseQuickNoteInput('明天 9:30 开需求评审 #工作', groups, now);
  assert.equal(r.hasParsedMeta, true);
  assert.equal(r.title, '开需求评审');
  assert.equal(r.groupId, 'g-work');
  assert.equal(r.remindRepeat, null);
  const d = new Date(r.remindAt);
  assert.equal(d.getDate(), 27);
  assert.equal(d.getHours(), 9);
  assert.equal(d.getMinutes(), 30);
}

// 2. Relative duration: 30分钟后 & 半小时后
{
  const r1 = parseQuickNoteInput('30分钟后 看下发版流水线', groups, now);
  assert.equal(r1.title, '看下发版流水线');
  assert.equal(r1.remindAt, now + 30 * 60_000);

  const r2 = parseQuickNoteInput('半小时后 喝水 #生活', groups, now);
  assert.equal(r2.title, '喝水');
  assert.equal(r2.groupId, 'g-life');
  assert.equal(r2.remindAt, now + 30 * 60_000);
}

// 3. Repeat: 每天 17:30, 工作日 9:30 (from Saturday -> Monday!), 每周五 16:00, 每月1号 10:00
{
  const rDaily = parseQuickNoteInput('每天 17:30 写日报 #工作', groups, now);
  assert.equal(rDaily.title, '写日报');
  assert.equal(rDaily.remindRepeat, 'daily');
  assert.equal(rDaily.groupId, 'g-work');
  assert.equal(new Date(rDaily.remindAt).getDate(), 26); // today 17:30 is > 14:00!
  assert.equal(new Date(rDaily.remindAt).getHours(), 17);

  const rWd = parseQuickNoteInput('工作日 9:30 站会', groups, now);
  assert.equal(rWd.title, '站会');
  assert.equal(rWd.remindRepeat, 'weekdays');
  // 2026-12-26 is Saturday -> next weekday is Monday 2026-12-28!
  assert.equal(new Date(rWd.remindAt).getDate(), 28);
  assert.equal(new Date(rWd.remindAt).getHours(), 9);
  assert.equal(new Date(rWd.remindAt).getMinutes(), 30);

  const rWeekly = parseQuickNoteInput('每周五 16:00 发周报', groups, now);
  assert.equal(rWeekly.title, '发周报');
  assert.equal(rWeekly.remindRepeat, 'weekly');
  assert.equal(new Date(rWeekly.remindAt).getFullYear(), 2027);
  assert.equal(new Date(rWeekly.remindAt).getMonth(), 0);
  assert.equal(new Date(rWeekly.remindAt).getDate(), 1);

  const rMonthly = parseQuickNoteInput('每月1号 10:00 交房租', groups, now);
  assert.equal(rMonthly.title, '交房租');
  assert.equal(rMonthly.remindRepeat, 'monthly');
  assert.equal(new Date(rMonthly.remindAt).getFullYear(), 2027);
  assert.equal(new Date(rMonthly.remindAt).getMonth(), 0);
  assert.equal(new Date(rMonthly.remindAt).getDate(), 1);
}

// 4. Evening period disambiguation ("今晚 8点半" -> 20:30)
{
  const r = parseQuickNoteInput('今晚 8点半 跑步', groups, now);
  assert.equal(r.title, '跑步');
  assert.equal(new Date(r.remindAt).getHours(), 20);
  assert.equal(new Date(r.remindAt).getMinutes(), 30);
}

// 5. No false positives on ordinary mid-sentence phrases or unknown #tags
{
  const r1 = parseQuickNoteInput('讨论每天的指标口径 #1234', groups, now);
  assert.equal(r1.hasParsedMeta, false);
  assert.equal(r1.title, '讨论每天的指标口径 #1234');
  assert.equal(r1.remindAt, null);
  assert.equal(r1.groupId, null);

  // Bare time without a note title must NOT strip title to empty
  const r2 = parseQuickNoteInput('明天 9:00', groups, now);
  assert.equal(r2.hasParsedMeta, false);
  assert.equal(r2.title, '明天 9:00');
}

console.log('[quickParse-regressions] ALL PASS (5 suites)');
