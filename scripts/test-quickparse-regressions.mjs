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

// 6. Leading spoken short countdowns (minutes, decimal hours, 半小时, 一刻钟, 分后)
{
  const cases = [
    ['15m 拿外卖', '拿外卖', 15],
    ['15min 拿外卖', '拿外卖', 15],
    ['15MIN 拿外卖', '拿外卖', 15],
    ['15分钟 拿外卖', '拿外卖', 15],
    ['15分钟后 拿外卖', '拿外卖', 15],
    ['15分后 拿外卖', '拿外卖', 15],
    ['1h 复盘', '复盘', 60],
    ['1.5h 跑步', '跑步', 90],
    ['0.5h 喝水', '喝水', 30],
    ['2小时 关火', '关火', 120],
    ['1.5小时后 开会', '开会', 90],
    ['半小时 喝水', '喝水', 30],
    ['半个小时 喝水', '喝水', 30],
    ['半小时后 喝水', '喝水', 30],
    ['一刻钟 拉伸', '拉伸', 15],
    ['一刻钟后 拉伸', '拉伸', 15],
    ['24h 续费提醒', '续费提醒', 1440],
    ['1440m 续费提醒', '续费提醒', 1440]
  ];
  for (const [input, expectedTitle, expectedMins] of cases) {
    const r = parseQuickNoteInput(input, groups, now);
    assert.equal(r.hasParsedMeta, true, `expected meta for: ${input}`);
    assert.equal(r.title, expectedTitle, `title mismatch for: ${input}`);
    assert.equal(r.remindAt, now + expectedMins * 60_000, `remindAt mismatch for: ${input}`);
    assert.ok(r.remindLabel, `remindLabel missing for: ${input}`);
  }

  // Multi-day offset still preserved
  const rDays = parseQuickNoteInput('3天后 复查', groups, now);
  assert.equal(rDays.title, '复查');
  assert.equal(rDays.remindAt, now + 3 * 86_400_000);
}

// 7. Trailing spoken short countdowns (including combined with #group)
{
  const cases = [
    ['拿外卖 15m', '拿外卖', 15, null],
    ['煮水 25分钟', '煮水', 25, null],
    ['开会 1小时后', '开会', 60, null],
    ['开会1小时后', '开会', 60, null],
    ['跑步 1.5h', '跑步', 90, null],
    ['喝水 半小时 #生活', '喝水', 30, 'g-life'],
    ['拉伸 一刻钟', '拉伸', 15, null],
    ['关火 15分后', '关火', 15, null]
  ];
  for (const [input, expectedTitle, expectedMins, expectedGroupId] of cases) {
    const r = parseQuickNoteInput(input, groups, now);
    assert.equal(r.hasParsedMeta, true, `expected meta for: ${input}`);
    assert.equal(r.title, expectedTitle, `title mismatch for: ${input}`);
    assert.equal(r.remindAt, now + expectedMins * 60_000, `remindAt mismatch for: ${input}`);
    assert.equal(r.groupId, expectedGroupId, `groupId mismatch for: ${input}`);
  }

  // When an explicit leading date/time already matched, trailing duration stays part of title
  const rMeeting = parseQuickNoteInput('明天 9:30 评审 1h', groups, now);
  assert.equal(rMeeting.title, '评审 1h');
  assert.equal(new Date(rMeeting.remindAt).getDate(), 27);
  assert.equal(new Date(rMeeting.remindAt).getHours(), 9);
}

// 8. Strict false-positive & range guards for spoken countdowns
{
  const nonMatches = [
    '15个苹果',
    '3分钟热度',
    '半小时车程',
    '2小时电影',
    '一刻钟而已',
    '100分满分',
    '5分好评',
    '99分 试卷',
    '试卷 99分',
    '15mb 文件',
    '文件 15mb',
    '延迟 15ms',
    '0m 拿外卖',
    '25h 拿外卖',
    '1441m 拿外卖',
    '拿外卖 0m',
    '拿外卖 25h',
    '15m',
    '半小时',
    '一刻钟'
  ];
  for (const input of nonMatches) {
    const r = parseQuickNoteInput(input, groups, now);
    assert.equal(r.remindAt, null, `must NOT parse countdown for: ${input}`);
    assert.equal(r.title, input, `title must remain untouched for: ${input}`);
  }
}

console.log('[quickParse-regressions] ALL PASS (8 suites)');
