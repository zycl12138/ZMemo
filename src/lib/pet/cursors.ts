/**
 * Cute 32x32 inline SVG custom cursors for pet interaction (hover, active stroking, gentle drag).
 *
 * Design guarantees:
 * - Strictly 32x32 viewport (optimal crisp size across macOS WKWebView and Windows WebView2 DPI).
 * - Warm cream-peach hand with dark-brown ink outline AND crisp outer white halo so it remains
 *   clear and legible over both pure-black and pure-white wallpapers.
 * - Zero SVG `<filter>` / `blur` primitives (100% perf-redline and CSP `img-src data:` compliant).
 */

function encodeCursorSvg(svg: string, hotX: number, hotY: number, fallback: string): string {
  const compact = svg.replace(/\s+/g, ' ').trim();
  return `url("data:image/svg+xml,${encodeURIComponent(compact)}") ${hotX} ${hotY}, ${fallback}`;
}

// 1. Hover: cute plump petting hand + pastel pink heart floating beside the fingertips
const HOVER_HAND_SVG = `<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none">
  <g stroke-linecap="round" stroke-linejoin="round">
    <path d="M12.2 15.2V8.7a1.75 1.75 0 0 1 3.5 0v4.4V7.5a1.75 1.75 0 0 1 3.5 0v5.7V8.9a1.7 1.7 0 0 1 3.4 0v5.3V11.3a1.65 1.65 0 0 1 3.3 0v7.8c0 4.8-3.4 8.3-8.1 8.3h-2c-3.2 0-5.4-1.8-7.1-4.8l-2.5-4.1a1.75 1.75 0 0 1 2.9-1.9l2.1 2.6v-4Z" stroke="#FFFFFF" stroke-width="3.6"/>
    <path d="M12.2 15.2V8.7a1.75 1.75 0 0 1 3.5 0v4.4V7.5a1.75 1.75 0 0 1 3.5 0v5.7V8.9a1.7 1.7 0 0 1 3.4 0v5.3V11.3a1.65 1.65 0 0 1 3.3 0v7.8c0 4.8-3.4 8.3-8.1 8.3h-2c-3.2 0-5.4-1.8-7.1-4.8l-2.5-4.1a1.75 1.75 0 0 1 2.9-1.9l2.1 2.6v-4Z" fill="#FFE4D0" stroke="#7A4934" stroke-width="1.6"/>
    <ellipse cx="17.8" cy="21.2" rx="3.4" ry="2.2" fill="#FFC5AE" opacity="0.65"/>
    <path d="M7.3 9.7C7.3 9.7 3.6 7.4 3.6 4.9a2.15 2.15 0 0 1 3.7-1.45A2.15 2.15 0 0 1 11 4.9c0 2.5-3.7 4.8-3.7 4.8Z" stroke="#FFFFFF" stroke-width="2.6"/>
    <path d="M7.3 9.7C7.3 9.7 3.6 7.4 3.6 4.9a2.15 2.15 0 0 1 3.7-1.45A2.15 2.15 0 0 1 11 4.9c0 2.5-3.7 4.8-3.7 4.8Z" fill="#FF7CA6" stroke="#BA3F6B" stroke-width="1.15"/>
  </g>
</svg>`;

// 2. Active stroking: softly tilted soothing hand + twin joyful hearts & golden sparkle
const STROKE_HAND_SVG = `<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none">
  <g stroke-linecap="round" stroke-linejoin="round">
    <g transform="rotate(-11 17 19)">
      <path d="M12.3 16.2V9.8a1.75 1.75 0 0 1 3.5 0v4.1V8.6a1.75 1.75 0 0 1 3.5 0v5.4V10a1.7 1.7 0 0 1 3.4 0v5.1V12.2a1.65 1.65 0 0 1 3.3 0v7.3c0 4.6-3.3 8-7.9 8h-2c-3.1 0-5.3-1.7-6.9-4.6l-2.3-3.9a1.75 1.75 0 0 1 2.9-1.9l1.9 2.4v-3.3Z" stroke="#FFFFFF" stroke-width="3.6"/>
      <path d="M12.3 16.2V9.8a1.75 1.75 0 0 1 3.5 0v4.1V8.6a1.75 1.75 0 0 1 3.5 0v5.4V10a1.7 1.7 0 0 1 3.4 0v5.1V12.2a1.65 1.65 0 0 1 3.3 0v7.3c0 4.6-3.3 8-7.9 8h-2c-3.1 0-5.3-1.7-6.9-4.6l-2.3-3.9a1.75 1.75 0 0 1 2.9-1.9l1.9 2.4v-3.3Z" fill="#FFE0CA" stroke="#7A4934" stroke-width="1.6"/>
      <ellipse cx="17.8" cy="21.6" rx="3.7" ry="2.3" fill="#FFAAB8" opacity="0.58"/>
    </g>
    <path d="M7.6 10.6C7.6 10.6 3.5 8 3.5 5.2a2.35 2.35 0 0 1 4.1-1.58A2.35 2.35 0 0 1 11.7 5.2c0 2.8-4.1 5.4-4.1 5.4Z" stroke="#FFFFFF" stroke-width="2.5"/>
    <path d="M7.6 10.6C7.6 10.6 3.5 8 3.5 5.2a2.35 2.35 0 0 1 4.1-1.58A2.35 2.35 0 0 1 11.7 5.2c0 2.8-4.1 5.4-4.1 5.4Z" fill="#FF6698" stroke="#B63663" stroke-width="1.15"/>
    <path d="M25.6 8.3C25.6 8.3 23 6.7 23 4.9a1.5 1.5 0 0 1 2.6-1 1.5 1.5 0 0 1 2.6 1c0 1.8-2.6 3.4-2.6 3.4Z" stroke="#FFFFFF" stroke-width="2.2"/>
    <path d="M25.6 8.3C25.6 8.3 23 6.7 23 4.9a1.5 1.5 0 0 1 2.6-1 1.5 1.5 0 0 1 2.6 1c0 1.8-2.6 3.4-2.6 3.4Z" fill="#FF8DB4" stroke="#B63663" stroke-width="1"/>
    <path d="M15.4 2.1l.65 1.45 1.45.65-1.45.65-.65 1.45-.65-1.45-1.45-.65 1.45-.65.65-1.45Z" fill="#FFD166" stroke="#FFFFFF" stroke-width="0.9"/>
  </g>
</svg>`;

// 3. Gentle grab: cute chubby curled little hand lifting softly
const GRAB_HAND_SVG = `<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none">
  <g stroke-linecap="round" stroke-linejoin="round">
    <path d="M10.4 15.2v-1.9a2.1 2.1 0 0 1 4.1-.3v-.9a2.1 2.1 0 0 1 4.2 0v.4a2.05 2.05 0 0 1 4 .4v.9a1.9 1.9 0 0 1 3.4 1.2v4.8c0 4.6-3.4 8-8.1 8h-2.4c-3.9 0-6.8-2.3-8.1-6l-1.1-3.3a2.1 2.1 0 0 1 3.7-1.9l.3.5v-1.9Z" stroke="#FFFFFF" stroke-width="3.6"/>
    <path d="M10.4 15.2v-1.9a2.1 2.1 0 0 1 4.1-.3v-.9a2.1 2.1 0 0 1 4.2 0v.4a2.05 2.05 0 0 1 4 .4v.9a1.9 1.9 0 0 1 3.4 1.2v4.8c0 4.6-3.4 8-8.1 8h-2.4c-3.9 0-6.8-2.3-8.1-6l-1.1-3.3a2.1 2.1 0 0 1 3.7-1.9l.3.5v-1.9Z" fill="#FFE2CD" stroke="#7A4934" stroke-width="1.6"/>
    <path d="M14.5 13.6v3.2M18.7 13v3.5M22.7 14v3.1" stroke="#7A4934" stroke-width="1.4"/>
    <ellipse cx="17.2" cy="21.9" rx="3.6" ry="2.2" fill="#FFBEA8" opacity="0.62"/>
  </g>
</svg>`;

export const PET_CURSOR_HOVER = encodeCursorSvg(HOVER_HAND_SVG, 14, 9, 'grab');
export const PET_CURSOR_STROKE = encodeCursorSvg(STROKE_HAND_SVG, 14, 10, 'grab');
export const PET_CURSOR_GRAB = encodeCursorSvg(GRAB_HAND_SVG, 16, 14, 'grabbing');

export const PET_CURSOR_VARS_STYLE = `--pet-cursor-hover:${PET_CURSOR_HOVER};--pet-cursor-stroke:${PET_CURSOR_STROKE};--pet-cursor-grab:${PET_CURSOR_GRAB};`;
