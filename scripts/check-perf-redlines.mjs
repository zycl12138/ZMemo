import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);

const scanRoot = process.argv[2]
  ? path.resolve(process.cwd(), process.argv[2])
  : path.resolve(__dirname, '../src');
const repoRoot = path.resolve(__dirname, '..');
const rustSrcRoot = path.resolve(repoRoot, 'src-tauri/src');

const ALLOWED_EXTS = new Set(['.css', '.svelte', '.ts', '.js']);
const INFINITE_ANIM_RE = /\banimation(?:-iteration-count)?\s*:[^;{}]*\binfinite\b/gi;
const PET_FILTER_RE = /(?:^|[^\w-])(?:-webkit-)?filter\s*:[^;{}]*\b(?:drop-shadow|blur)\s*\(/gi;
const PET_BACKDROP_RE = /\b(?:-webkit-)?backdrop-filter\s*:/gi;
const IDLE_SVG_ANIM_RE = /\b(?:is-breathing|is-blinking|zm-pet-breathe|zm-pet-blink)\b/g;
const SAFARI15_FORBIDDEN_RE = /\bcolor-mix\s*\(|:has\s*\(|@property\b/g;
const WILL_CHANGE_DECL_RE = /\bwill-change\s*:\s*([^;{}]+)/gi;
const FORBIDDEN_WILL_CHANGE_TARGET_RE = /(?:\.desktop-ball|\.pet-wool-ball|\.pet-svg|\.desktop-actor)\b/;
const TRANSIENT_STATE_CLASS_RE = /\.is-(?:morphing|moving|dragging|swinging)\b/;
const PARTMESH_CLIP_RE = /\bctx\.clip\s*\(/g;
const UNBOUNDED_TYPE_MICRO_RE = /microAnim\s*!==\s*['"]type['"]/g;

/**
 * Strip CSS block comments while keeping exact newline counts so line numbers stay accurate.
 */
function stripCssComments(text) {
  return text.replace(/\/\*[\s\S]*?\*\//g, (match) => match.replace(/[^\n]/g, ' '));
}

/**
 * Strip CSS/HTML/JS comments for whole-file token scans while preserving line numbers.
 */
function stripAllComments(text) {
  return text
    .replace(/\/\*[\s\S]*?\*\//g, (m) => m.replace(/[^\n]/g, ' '))
    .replace(/<!--[\s\S]*?-->/g, (m) => m.replace(/[^\n]/g, ' '))
    .replace(/(^|[^:\\])\/\/[^\n]*/g, (m, prefix) => prefix + ' '.repeat(m.length - prefix.length));
}

function lineNumberAt(text, index) {
  let line = 1;
  for (let i = 0; i < index; i += 1) {
    if (text.charCodeAt(i) === 10) line += 1;
  }
  return line;
}

function walkFiles(dir, out = []) {
  if (!fs.existsSync(dir)) return out;
  const entries = fs.readdirSync(dir, { withFileTypes: true });
  for (const entry of entries) {
    const fullPath = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      walkFiles(fullPath, out);
    } else if (entry.isFile() && ALLOWED_EXTS.has(path.extname(entry.name))) {
      out.push(fullPath);
    }
  }
  return out;
}

/**
 * Extract CSS segments with their 1-based starting line number in the source file.
 */
function extractCssBlocks(filePath, source) {
  if (filePath.endsWith('.css')) {
    return [{ css: source, baseLine: 1 }];
  }
  if (!filePath.endsWith('.svelte')) {
    return [];
  }
  const blocks = [];
  const styleRe = /<style\b[^>]*>([\s\S]*?)<\/style>/gi;
  let match;
  while ((match = styleRe.exec(source)) !== null) {
    const openTagEnd = source.indexOf('>', match.index) + 1;
    blocks.push({
      css: match[1],
      baseLine: lineNumberAt(source, openTagEnd)
    });
  }
  return blocks;
}

/**
 * Parse leaf CSS rule blocks (selector + body) inside comment-stripped CSS, handling nested @media blocks.
 */
function findUnconditionalWillChangeViolations(strippedCss, baseLine, relPath, violations) {
  let i = 0;
  const len = strippedCss.length;

  function scanBlock(startIdx, endIdx) {
    let cursor = startIdx;
    while (cursor < endIdx) {
      const openBrace = strippedCss.indexOf('{', cursor);
      if (openBrace === -1 || openBrace >= endIdx) break;

      const prelude = strippedCss.slice(cursor, openBrace).trim();
      let depth = 1;
      let j = openBrace + 1;
      while (j < endIdx && depth > 0) {
        const ch = strippedCss.charCodeAt(j);
        if (ch === 123) depth += 1; // {
        else if (ch === 125) depth -= 1; // }
        j += 1;
      }
      const closeBrace = j - 1;
      const bodyStart = openBrace + 1;
      const body = strippedCss.slice(bodyStart, closeBrace);

      if (prelude.startsWith('@')) {
        if (!prelude.startsWith('@keyframes') && !prelude.startsWith('@-webkit-keyframes')) {
          scanBlock(bodyStart, closeBrace);
        }
      } else {
        WILL_CHANGE_DECL_RE.lastIndex = 0;
        let wcMatch;
        while ((wcMatch = WILL_CHANGE_DECL_RE.exec(body)) !== null) {
          const val = wcMatch[1].trim().replace(/\s*!important\s*$/i, '').trim().toLowerCase();
          if (val === 'auto') continue;

          const selectors = prelude.split(',').map((s) => s.trim()).filter(Boolean);
          for (const sel of selectors) {
            if (FORBIDDEN_WILL_CHANGE_TARGET_RE.test(sel) && !TRANSIENT_STATE_CLASS_RE.test(sel)) {
              const line = baseLine + lineNumberAt(strippedCss, bodyStart + wcMatch.index) - 1;
              violations.push({
                rule: 'no-unconditional-will-change',
                file: relPath,
                line,
                detail: `Unconditional will-change on "${sel}" (${wcMatch[0].trim()})`
              });
            }
          }
        }
      }

      cursor = j;
    }
  }

  scanBlock(i, len);
}

function scanRegex(re, text, baseLine, rule, relPath, label, violations) {
  re.lastIndex = 0;
  let match;
  while ((match = re.exec(text)) !== null) {
    const line = baseLine + lineNumberAt(text, match.index) - 1;
    const snippet = match[0].replace(/\s+/g, ' ').trim();
    violations.push({
      rule,
      file: relPath,
      line,
      detail: `${label}: "${snippet}"`
    });
  }
}

const files = walkFiles(scanRoot);
const violations = [];

for (const filePath of files) {
  const relFromScan = path.relative(scanRoot, filePath).split(path.sep).join('/');
  const relDisplay = path.relative(process.cwd(), filePath).split(path.sep).join('/');
  const isPetFile =
    relFromScan.startsWith('entries/pet/') || relFromScan.startsWith('lib/pet/');
  const isPetLibFile = relFromScan.startsWith('lib/pet/');

  const source = fs.readFileSync(filePath, 'utf8');
  const cssBlocks = extractCssBlocks(filePath, source);

  for (const { css, baseLine } of cssBlocks) {
    const stripped = stripCssComments(css);

    // 1. ZERO infinite CSS animations across src/
    scanRegex(
      INFINITE_ANIM_RE,
      stripped,
      baseLine,
      'no-infinite-css-animation',
      relDisplay,
      'Forbidden infinite CSS animation',
      violations
    );

    // 2. ZERO filter: drop-shadow / filter: blur in pet files
    if (isPetFile) {
      scanRegex(
        PET_FILTER_RE,
        stripped,
        baseLine,
        'no-pet-css-filter',
        relDisplay,
        'Forbidden CSS filter in pet layer',
        violations
      );

      // 3. ZERO backdrop-filter / -webkit-backdrop-filter in pet files
      scanRegex(
        PET_BACKDROP_RE,
        stripped,
        baseLine,
        'no-pet-backdrop-filter',
        relDisplay,
        'Forbidden backdrop-filter in pet layer',
        violations
      );
    }

    // 5. ZERO Safari 15 forbidden CSS across src/
    scanRegex(
      SAFARI15_FORBIDDEN_RE,
      stripped,
      baseLine,
      'no-safari15-forbidden-css',
      relDisplay,
      'Forbidden Safari 15 CSS syntax',
      violations
    );

    // 6. ZERO unconditional will-change on pet/ball targets
    findUnconditionalWillChangeViolations(stripped, baseLine, relDisplay, violations);
  }

  // 4. ZERO idle-state SVG animations in src/lib/pet/
  if (isPetLibFile) {
    const commentFreeSource = stripAllComments(source);
    scanRegex(
      IDLE_SVG_ANIM_RE,
      commentFreeSource,
      1,
      'no-idle-svg-animation',
      relDisplay,
      'Forbidden idle SVG animation token',
      violations
    );
  }

  // 7. ZERO Canvas2D ctx.clip() loops in xiaoman/partMesh.ts & customPack/CustomPetSprite.svelte
  if (
    relFromScan === 'lib/pet/xiaoman/partMesh.ts' ||
    relFromScan === 'lib/pet/customPack/CustomPetSprite.svelte'
  ) {
    const commentFreeSource = stripAllComments(source);
    scanRegex(
      PARTMESH_CLIP_RE,
      commentFreeSource,
      1,
      'no-canvas2d-clip-mesh-loop',
      relDisplay,
      'Forbidden ctx.clip() in pet canvas renderer (must stay zero-clip)',
      violations
    );
  }

  // 8. ZERO unbounded `type` micro-motion loop & enforce idle/interactive FPS ceilings in Xiaoman
  if (relFromScan === 'lib/pet/xiaoman/XiaomanSprite.svelte') {
    const commentFreeSource = stripAllComments(source);
    scanRegex(
      UNBOUNDED_TYPE_MICRO_RE,
      commentFreeSource,
      1,
      'no-unbounded-type-micro-loop',
      relDisplay,
      'Forbidden unbounded type micro-animation loop exemption',
      violations
    );
    for (const [name, minMs] of [
      ['PET_STEP_MS', 33],
      ['LOOK_STEP_MS', 33]
    ]) {
      const m = new RegExp(`const\\s+${name}\\s*=\\s*(\\d+)`).exec(commentFreeSource);
      if (m && Number(m[1]) < minMs) {
        violations.push({
          rule: 'no-high-fps-pet-step',
          file: relDisplay,
          line: lineNumberAt(commentFreeSource, m.index),
          detail: `${name}=${m[1]}ms violates interactive <=30fps redline (must be >= ${minMs}ms)`
        });
      }
    }
  }

  if (relFromScan === 'lib/pet/xiaoman/clips.ts') {
    const commentFreeSource = stripAllComments(source);
    for (const [name, minMs, desc] of [
      ['MICRO_STEP_MS', 33, 'interactive <=30fps'],
      ['TWEEN_SUBSTEP_MS', 33, 'interactive <=30fps'],
      ['IDLE_PART_STEP_MS', 200, 'idle <=5fps']
    ]) {
      const m = new RegExp(`export\\s+const\\s+${name}\\s*=\\s*(\\d+)`).exec(commentFreeSource);
      if (!m || Number(m[1]) < minMs) {
        violations.push({
          rule: 'no-high-fps-pet-step',
          file: relDisplay,
          line: m ? lineNumberAt(commentFreeSource, m.index) : 1,
          detail: `${name}=${m ? m[1] + 'ms' : 'missing'} violates ${desc} redline (must be >= ${minMs}ms)`
        });
      }
    }
  }

  if (relFromScan === 'lib/pet/xiaoman/renderer.ts') {
    const commentFreeSource = stripAllComments(source);
    const m = /export\s+const\s+MAX_CACHED_ATLASES\s*=\s*(\d+)/.exec(commentFreeSource);
    if (!m || Number(m[1]) > 6) {
      violations.push({
        rule: 'atlas-cache-lru-cap',
        file: relDisplay,
        line: m ? lineNumberAt(commentFreeSource, m.index) : 1,
        detail: `MAX_CACHED_ATLASES=${m ? m[1] : 'missing'} violates <20MB decoded atlas cache redline (must be <= 6)`
      });
    }
  }

  if (relFromScan === 'lib/pet/customPack/cache.ts') {
    const commentFreeSource = stripAllComments(source);
    const m = /export\s+const\s+MAX_CUSTOM_PACK_IMAGES\s*=\s*(\d+)/.exec(commentFreeSource);
    if (!m || Number(m[1]) > 5) {
      violations.push({
        rule: 'custom-pack-cache-lru-cap',
        file: relDisplay,
        line: m ? lineNumberAt(commentFreeSource, m.index) : 1,
        detail: `MAX_CUSTOM_PACK_IMAGES=${m ? m[1] : 'missing'} violates <=5 decoded images (<10MB) redline`
      });
    }
  }

  if (relFromScan === 'lib/pet/customPack/resolver.ts') {
    const commentFreeSource = stripAllComments(source);
    for (const [name, minMs, desc] of [
      ['CUSTOM_IDLE_MIN_STEP_MS', 200, 'idle <=5fps'],
      ['CUSTOM_INTERACTIVE_MIN_STEP_MS', 33, 'interactive <=30fps'],
      ['CUSTOM_BRIDGE_STEP_MS', 33, 'optical bridge <=30fps']
    ]) {
      const m = new RegExp(`export\\s+const\\s+${name}\\s*=\\s*(\\d+)`).exec(commentFreeSource);
      if (!m || Number(m[1]) < minMs) {
        violations.push({
          rule: 'custom-pack-fps-redline',
          file: relDisplay,
          line: m ? lineNumberAt(commentFreeSource, m.index) : 1,
          detail: `${name}=${m ? m[1] + 'ms' : 'missing'} violates ${desc} redline (must be >= ${minMs}ms)`
        });
      }
    }
  }
}

// 9. Rust backend hard performance redlines (scanned whenever default repo check runs)
let rustFilesChecked = 0;
if (!process.argv[2] && fs.existsSync(rustSrcRoot)) {
  const checkRustFile = (relRustPath, fn) => {
    const full = path.join(rustSrcRoot, relRustPath);
    if (!fs.existsSync(full)) return;
    rustFilesChecked += 1;
    const raw = fs.readFileSync(full, 'utf8');
    const stripped = stripAllComments(raw);
    const relDisplay = path.relative(process.cwd(), full).split(path.sep).join('/');
    fn(stripped, relDisplay);
  };

  // 9a. macos.rs: forbid always-active vibrancy (state = None) on floating stickies/windows
  checkRustFile('platform/macos.rs', (src, rel) => {
    const re = /apply_vibrancy\s*\(\s*&win\s*,\s*NSVisualEffectMaterial::\w+\s*,\s*None\s*,/g;
    scanRegex(
      re,
      src,
      1,
      'no-always-active-vibrancy',
      rel,
      'apply_vibrancy must pass Some(NSVisualEffectState::FollowsWindowActiveState), not None',
      violations
    );
  });

  // 9b. pet.rs: forbid < 33ms (> 30fps) frame pacing in motion_frame_interval
  checkRustFile('window/pet.rs', (src, rel) => {
    const fnStart = src.indexOf('fn motion_frame_interval(');
    if (fnStart !== -1) {
      const fnEnd = src.indexOf('\n}\n', fnStart);
      const body = fnEnd !== -1 ? src.slice(fnStart, fnEnd + 2) : src.slice(fnStart, fnStart + 1800);
      const baseLine = lineNumberAt(src, fnStart);
      const re = /Duration::from_millis\(\s*(\d+)\s*\)/g;
      let m;
      while ((m = re.exec(body)) !== null) {
        if (Number(m[1]) < 33) {
          violations.push({
            rule: 'no-60fps-pet-motion',
            file: rel,
            line: baseLine + lineNumberAt(body, m.index) - 1,
            detail: `motion_frame_interval uses ${m[1]}ms (< 33ms violates <=30fps redline)`
          });
        }
      }
    }
  });

  // 9c. sticky_input.rs: forbid unthrottled ignoresMouseEvents bypass & require >=100ms far throttle
  checkRustFile('window/sticky_input.rs', (src, rel) => {
    const fnStart = src.indexOf('fn refresh_passthrough(');
    if (fnStart !== -1) {
      const fnEnd = src.indexOf('\n    pub fn apply(', fnStart);
      const body = fnEnd !== -1 ? src.slice(fnStart, fnEnd) : src.slice(fnStart, fnStart + 2000);
      const baseLine = lineNumberAt(src, fnStart);
      scanRegex(
        /surface\.window\.ignoresMouseEvents\s*\(\s*\)/g,
        body,
        baseLine,
        'no-unthrottled-sticky-ignores-bypass',
        rel,
        'refresh_passthrough must not bypass throttle via AppKit ignoresMouseEvents()',
        violations
      );
    }
    const m = /const\s+PASSTHROUGH_MOVE_THROTTLE\s*:\s*Duration\s*=\s*Duration::from_millis\(\s*(\d+)\s*\)/.exec(src);
    if (!m || Number(m[1]) < 100) {
      violations.push({
        rule: 'sticky-far-move-throttle',
        file: rel,
        line: m ? lineNumberAt(src, m.index) : 1,
        detail: `PASSTHROUGH_MOVE_THROTTLE=${m ? m[1] + 'ms' : 'missing'} must be >= 100ms`
      });
    }
  });

  // 9d. pet_input.rs: require FAR_MOVE_THROTTLE >= 100ms and PROXIMITY_EMIT_THROTTLE >= 45ms
  checkRustFile('window/pet_input.rs', (src, rel) => {
    for (const [name, minMs] of [
      ['FAR_MOVE_THROTTLE', 100],
      ['PROXIMITY_EMIT_THROTTLE', 45]
    ]) {
      const m = new RegExp(`const\\s+${name}\\s*:\\s*Duration\\s*=\\s*Duration::from_millis\\(\\s*(\\d+)\\s*\\)`).exec(src);
      if (!m || Number(m[1]) < minMs) {
        violations.push({
          rule: 'pet-input-throttle-redline',
          file: rel,
          line: m ? lineNumberAt(src, m.index) : 1,
          detail: `${name}=${m ? m[1] + 'ms' : 'missing'} must be >= ${minMs}ms`
        });
      }
    }
  });

  // 9e. reminder.rs: require MAX_SLEEP_SECS > 60 (< 1 wakeup/min idle redline)
  checkRustFile('reminder.rs', (src, rel) => {
    const m = /pub\s+const\s+MAX_SLEEP_SECS\s*:\s*u64\s*=\s*(\d+)/.exec(src);
    if (!m || Number(m[1]) <= 60) {
      violations.push({
        rule: 'reminder-idle-wakeup-redline',
        file: rel,
        line: m ? lineNumberAt(src, m.index) : 1,
        detail: `MAX_SLEEP_SECS=${m ? m[1] + 's' : 'missing'} must be > 60s (< 1 wakeup/min redline)`
      });
    }
  });
}

if (violations.length > 0) {
  console.error(`\n[perf-redlines] FAILED with ${violations.length} violation(s):\n`);
  for (const v of violations) {
    console.error(`  ${v.file}:${v.line} [${v.rule}] ${v.detail}`);
  }
  console.error('');
  process.exit(1);
}

console.log(
  `[perf-redlines] PASS (${files.length} frontend files + ${rustFilesChecked} Rust guard files scanned)`
);
