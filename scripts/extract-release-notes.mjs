#!/usr/bin/env node
/**
 * Extract release notes for the current ZMemo version from CHANGELOG.md,
 * falling back to categorizing commits since the previous v* git tag if
 * the version section is missing. Cross-platform (macOS + Windows).
 */

import { execFileSync } from 'node:child_process';
import { appendFileSync, readFileSync } from 'node:fs';
import { randomBytes } from 'node:crypto';
import { resolve } from 'node:path';

function parseArgs(argv) {
  let version = '';
  let writeGithubOutput = false;
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === '--version' && argv[i + 1]) {
      version = argv[++i];
    } else if (arg === '--github-output') {
      writeGithubOutput = true;
    }
  }
  return { version, writeGithubOutput };
}

function readPackageVersion() {
  const pkg = JSON.parse(readFileSync(resolve('package.json'), 'utf8'));
  return String(pkg.version || '').trim();
}

function normalizeVersion(raw) {
  return String(raw || '')
    .trim()
    .replace(/^refs\/tags\//, '')
    .replace(/^v/i, '');
}

function extractFromChangelog(version) {
  let text = '';
  try {
    const changelogPath = resolve(process.env.CHANGELOG_PATH || 'CHANGELOG.md');
    text = readFileSync(changelogPath, 'utf8').replace(/\r\n?/g, '\n');
  } catch {
    return null;
  }

  const escaped = version.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const headerRe = new RegExp(`^##\\s+\\[${escaped}\\](?:\\s+-\\s+.*)?[ \\t]*$`, 'm');
  const match = headerRe.exec(text);
  if (!match) return null;

  const afterHeader = text.slice(match.index + match[0].length);
  const nextSection = /^##\s+\[/m.exec(afterHeader);
  const section = (nextSection ? afterHeader.slice(0, nextSection.index) : afterHeader).trim();
  return section.length > 0 ? section : null;
}

function runGit(args) {
  try {
    return execFileSync('git', args, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).trim();
  } catch {
    return '';
  }
}

function resolvePrevTag(currentTag) {
  const described = runGit(['describe', '--tags', '--abbrev=0', '--match', 'v*', 'HEAD^']);
  if (described && described !== currentTag) {
    return described;
  }

  const headTagsRaw = runGit(['tag', '--points-at', 'HEAD', '--list', 'v*']);
  const excluded = new Set(
    headTagsRaw
      ? headTagsRaw
          .split(/\r?\n/)
          .map((t) => t.trim())
          .filter(Boolean)
      : [],
  );
  excluded.add(currentTag);

  const tagsRaw = runGit(['tag', '--merged', 'HEAD', '--list', 'v*', '--sort=-version:refname']);
  const tags = tagsRaw
    ? tagsRaw
        .split(/\r?\n/)
        .map((t) => t.trim())
        .filter(Boolean)
    : [];
  return tags.find((t) => !excluded.has(t)) || '';
}

function buildFallbackNotes(version) {
  const currentTag = `v${version}`;
  const prevTag = resolvePrevTag(currentTag);

  const range = prevTag ? `${prevTag}..HEAD` : 'HEAD';
  const subjectsRaw = runGit(['log', '--no-merges', '--pretty=format:%s', range]);
  const subjects = subjectsRaw
    ? subjectsRaw
        .split(/\r?\n/)
        .map((s) => s.trim())
        .filter((s) => s && !/^chore:\s*release\s+v/i.test(s))
    : [];

  const features = [];
  const fixes = [];
  const others = [];

  for (const line of subjects) {
    if (/^feat(\([^)]+\))?:/i.test(line)) {
      features.push(line.replace(/^feat(\([^)]+\))?:\s*/i, ''));
    } else if (/^(fix|perf|refactor)(\([^)]+\))?:/i.test(line)) {
      fixes.push(line.replace(/^(fix|perf|refactor)(\([^)]+\))?:\s*/i, ''));
    } else {
      others.push(line);
    }
  }

  const parts = [];
  if (features.length > 0) {
    parts.push('### ✨ 新增功能\n' + features.map((x) => `- ${x}`).join('\n'));
  }
  if (fixes.length > 0) {
    parts.push('### 🛠 优化与修复\n' + fixes.map((x) => `- ${x}`).join('\n'));
  }
  if (others.length > 0 && features.length + fixes.length === 0) {
    parts.push('### 📦 变更清单\n' + others.map((x) => `- ${x}`).join('\n'));
  }

  if (parts.length === 0) {
    return `### ✨ ZMemo v${version}\n- 例行维护与稳定性优化`;
  }
  return parts.join('\n\n');
}

const { version: cliVersion, writeGithubOutput } = parseArgs(process.argv.slice(2));
const version = normalizeVersion(cliVersion || process.env.RELEASE_VERSION || readPackageVersion());

if (!version) {
  console.error('Unable to determine release version');
  process.exit(1);
}

const changelogSection = extractFromChangelog(version);
const body = changelogSection
  ? `## ZMemo v${version} 更新内容\n\n${changelogSection}`
  : `## ZMemo v${version} 更新内容\n\n${buildFallbackNotes(version)}`;

if (writeGithubOutput && process.env.GITHUB_OUTPUT) {
  const delimiter = `EOF_${randomBytes(8).toString('hex')}`;
  appendFileSync(process.env.GITHUB_OUTPUT, `body<<${delimiter}\n${body}\n${delimiter}\n`, 'utf8');
  appendFileSync(process.env.GITHUB_OUTPUT, `source=${changelogSection ? 'changelog' : 'git-log'}\n`, 'utf8');
} else {
  process.stdout.write(`${body}\n`);
}
