/**
 * 100% original, ultra-lightweight inline SVG artwork for ZMemo built-in skins.
 * Zero external URLs, zero third-party IP assets.
 */

export const CREAMY_PUPPY_SVG = `
<svg class="mascot-puppy-svg" viewBox="0 0 92 40" width="78" height="34" fill="none" xmlns="http://www.w3.org/2000/svg" aria-hidden="true">
  <!-- Floating celebration heart on left-upper side (clear of top-right buttons) -->
  <g class="puppy-heart">
    <path d="M13 11.4 C13 9.2 15.6 8.3 17 10 C18.4 8.3 21 9.2 21 11.4 C21 14 17 16.4 17 16.4 C17 16.4 13 14 13 11.4 Z" fill="#EE8A9B"/>
  </g>
  <!-- Subtle hand-drawn sketchbook ledge line -->
  <path d="M14 38.2 Q46 37 78 38.2" stroke="#856A50" stroke-opacity="0.34" stroke-width="1.35" stroke-linecap="round"/>
  <!-- Wagging tail peeking up on right -->
  <g class="puppy-tail">
    <path d="M66 33.5 C73 31.2 77.5 25.5 75.2 20.5 C73.6 17.6 70 19.2 70.6 22.4 C71.1 25.4 68.4 28.8 63.8 30.8" stroke="#43362B" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round" fill="#FFFDF7"/>
  </g>
  <!-- Compact peeking head & floppy ears -->
  <g class="puppy-body">
    <g class="puppy-ear-l">
      <path d="M31.5 20.5 C24.5 21.5 20.8 28.2 23.4 33.6 C25.6 36.8 31.5 34.6 33.2 28.6" fill="#F4E2C6" stroke="#43362B" stroke-width="2.05" stroke-linecap="round" stroke-linejoin="round"/>
    </g>
    <g class="puppy-ear-r">
      <path d="M60.5 20.5 C67.5 21.5 71.2 28.2 68.6 33.6 C66.4 36.8 60.5 34.6 58.8 28.6" fill="#F4E2C6" stroke="#43362B" stroke-width="2.05" stroke-linecap="round" stroke-linejoin="round"/>
    </g>
    <path d="M30 35.5 C29.5 21.2 35.8 12.2 46 12.2 C56.2 12.2 62.5 21.2 62 35.5 Z" fill="#FFFDF7" stroke="#43362B" stroke-width="2.15" stroke-linejoin="round"/>
    <!-- Eyes with highlight -->
    <circle cx="39.6" cy="23.5" r="2.05" fill="#43362B"/>
    <circle cx="52.4" cy="23.5" r="2.05" fill="#43362B"/>
    <circle cx="38.9" cy="22.8" r="0.65" fill="#FFFDF7"/>
    <circle cx="51.7" cy="22.8" r="0.65" fill="#FFFDF7"/>
    <!-- Rosy cheeks -->
    <ellipse cx="35" cy="27.2" rx="2.9" ry="1.6" fill="#F7B3C0" opacity="0.82"/>
    <ellipse cx="57" cy="27.2" rx="2.9" ry="1.6" fill="#F7B3C0" opacity="0.82"/>
    <!-- Tiny nose & gentle smile -->
    <path d="M44 25.4 C44 24.3 48 24.3 48 25.4 C48 26.5 46 27.6 46 27.6 C46 27.6 44 26.5 44 25.4 Z" fill="#43362B"/>
    <path d="M42.6 29.3 C43.8 30.7 45.3 30.2 46 28.8 C46.7 30.2 48.2 30.7 49.4 29.3" stroke="#43362B" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round"/>
    <!-- Little paws resting on the ledge -->
    <ellipse cx="33.5" cy="35.8" rx="4.7" ry="2.9" fill="#FFFDF7" stroke="#43362B" stroke-width="1.95"/>
    <ellipse cx="58.5" cy="35.8" rx="4.7" ry="2.9" fill="#FFFDF7" stroke="#43362B" stroke-width="1.95"/>
  </g>
</svg>
`;

export const WASHI_TAPE_SVG = `
<svg class="washi-tape-svg" viewBox="0 0 100 17" width="96" height="16" fill="none" xmlns="http://www.w3.org/2000/svg" aria-hidden="true">
  <path d="M3.5 2 L96.5 1 L94.5 4.8 L97.5 8.5 L94.8 12.2 L97 15.5 L3 16 L5.5 12.4 L2.2 8.6 L5.2 4.9 Z" fill="rgba(255, 168, 196, 0.56)" stroke="rgba(240, 106, 142, 0.24)" stroke-width="0.85"/>
  <circle cx="17" cy="8.6" r="1.6" fill="rgba(255, 255, 255, 0.8)"/>
  <circle cx="33" cy="6.6" r="1.4" fill="rgba(255, 238, 168, 0.92)"/>
  <circle cx="50" cy="9.8" r="1.6" fill="rgba(255, 255, 255, 0.8)"/>
  <circle cx="67" cy="6.8" r="1.5" fill="rgba(214, 190, 246, 0.92)"/>
  <circle cx="83" cy="9.4" r="1.5" fill="rgba(255, 255, 255, 0.8)"/>
  <path d="M24.5 11.2 L25.8 9.2 L27.1 11.2 L25.8 13.2 Z" fill="rgba(255, 255, 255, 0.65)"/>
  <path d="M74.5 10.8 L75.8 8.8 L77.1 10.8 L75.8 12.8 Z" fill="rgba(255, 238, 168, 0.8)"/>
</svg>
`;

export const PIXEL_CLOUD_SVG = `
<svg class="pixel-cloud-svg" viewBox="0 0 36 14" width="32" height="12" shape-rendering="crispEdges" xmlns="http://www.w3.org/2000/svg" aria-hidden="true">
  <rect x="10" y="2" width="12" height="3" fill="#FFFFFF"/>
  <rect x="6" y="5" width="22" height="3" fill="#FFFFFF"/>
  <rect x="3" y="8" width="30" height="4" fill="#FFFFFF"/>
  <rect x="6" y="12" width="24" height="2" fill="#BCE3CF"/>
</svg>
`;

export const PIXEL_PET_SVG = `
<svg class="pixel-pet-svg" viewBox="0 0 24 24" width="24" height="24" shape-rendering="crispEdges" xmlns="http://www.w3.org/2000/svg" aria-hidden="true">
  <!-- Tiny sprout -->
  <rect x="11" y="2" width="2" height="3" fill="#3FA877"/>
  <rect x="13" y="2" width="3" height="2" fill="#63D29E"/>
  <rect x="8" y="3" width="3" height="2" fill="#63D29E"/>
  <!-- Mochi critter outline -->
  <rect x="7" y="5" width="10" height="2" fill="#3C4E48"/>
  <rect x="5" y="7" width="2" height="2" fill="#3C4E48"/>
  <rect x="17" y="7" width="2" height="2" fill="#3C4E48"/>
  <rect x="4" y="9" width="2" height="8" fill="#3C4E48"/>
  <rect x="18" y="9" width="2" height="8" fill="#3C4E48"/>
  <rect x="6" y="17" width="12" height="2" fill="#3C4E48"/>
  <!-- Mochi body -->
  <rect x="7" y="7" width="10" height="10" fill="#FFFDF7"/>
  <rect x="6" y="9" width="12" height="8" fill="#FFFDF7"/>
  <rect x="7" y="15" width="10" height="2" fill="#DDF5E8"/>
  <!-- Eyes & rosy cheeks -->
  <rect x="8" y="11" width="2" height="2" fill="#2A3934"/>
  <rect x="14" y="11" width="2" height="2" fill="#2A3934"/>
  <rect x="6" y="13" width="2" height="1" fill="#FF84AA"/>
  <rect x="16" y="13" width="2" height="1" fill="#FF84AA"/>
  <rect x="11" y="13" width="2" height="1" fill="#3C4E48"/>
  <!-- Little feet -->
  <rect x="7" y="19" width="3" height="2" fill="#FF7EA7"/>
  <rect x="14" y="19" width="3" height="2" fill="#FF7EA7"/>
</svg>
`;

export const CLOUD_CAT_SVG = `
<svg class="cloud-cat-svg" viewBox="0 0 92 60" width="74" height="48" fill="none" xmlns="http://www.w3.org/2000/svg" aria-hidden="true">
  <!-- Fluffy marshmallow cloud pillow base -->
  <path d="M12 49 C12 41 18 37 25 38 C28 31 37 28 45 31 C52 26 64 28 68 36 C75 36 81 41 81 48 C81 53 76 56 70 56 L20 56 C15 56 12 53 12 49 Z" fill="#FFFFFF" stroke="#9BB9DE" stroke-width="1.8" stroke-linejoin="round"/>
  <!-- Round napping kitten head -->
  <path d="M30 27 L27 17 L37 22 C41 20 49 20 53 22 L63 17 L60 27 C64 31 65 38 61 43 C56 48 34 48 29 43 C25 38 26 31 30 27 Z" fill="#FFFFFF" stroke="#7B9CC4" stroke-width="1.9" stroke-linejoin="round"/>
  <!-- Inner pink ears -->
  <path d="M30.5 24 L29.5 20 L34 22.5 Z" fill="#FFD3DF"/>
  <path d="M59.5 24 L60.5 20 L56 22.5 Z" fill="#FFD3DF"/>
  <!-- Closed peaceful sleeping eyes -->
  <path d="M35 34 C36.6 36.2 39.4 36.2 41 34" stroke="#4D6686" stroke-width="1.8" stroke-linecap="round"/>
  <path d="M49 34 C50.6 36.2 53.4 36.2 55 34" stroke="#4D6686" stroke-width="1.8" stroke-linecap="round"/>
  <!-- Rosy cheeks & tiny pink nose -->
  <ellipse cx="33.5" cy="37.5" rx="3" ry="1.7" fill="#FFB8C9" opacity="0.82"/>
  <ellipse cx="56.5" cy="37.5" rx="3" ry="1.7" fill="#FFB8C9" opacity="0.82"/>
  <path d="M43.8 36.4 L46.2 36.4 L45 37.9 Z" fill="#F59AB0"/>
  <!-- Curled tail -->
  <path d="M68 47 C74 46 77 42 75 39" stroke="#7B9CC4" stroke-width="2" stroke-linecap="round"/>
  <!-- Soft floating zzz -->
  <text class="cloud-cat-zzz" x="67" y="19" fill="#84A7DC" font-size="10" font-weight="700" font-family="sans-serif">z</text>
  <text class="cloud-cat-zzz-sm" x="75" y="13" fill="#A5C2E8" font-size="8" font-weight="700" font-family="sans-serif">z</text>
</svg>
`;

/**
 * Compact 24x24 mini avatars for SettingsPopover desktop pet selector.
 */
export const PET_AVATAR_AUTO_SVG = `
<svg viewBox="0 0 24 24" width="22" height="22" fill="none" xmlns="http://www.w3.org/2000/svg" aria-hidden="true">
  <circle cx="12" cy="12" r="9.5" fill="var(--accent-soft, rgba(10,132,255,0.14))" stroke="var(--accent, #0a84ff)" stroke-width="1.4"/>
  <path d="M12 5.8 L13.4 9.7 L17.3 11.1 L13.4 12.5 L12 16.4 L10.6 12.5 L6.7 11.1 L10.6 9.7 Z" fill="var(--accent, #0a84ff)"/>
  <circle cx="16.8" cy="16.2" r="1.4" fill="var(--accent, #0a84ff)" opacity="0.72"/>
</svg>
`;

export const PET_AVATAR_PUPPY_SVG = `
<svg viewBox="0 0 24 24" width="22" height="22" fill="none" xmlns="http://www.w3.org/2000/svg" aria-hidden="true">
  <path d="M6.4 9.5 C3.4 10.2 2.4 14.3 4.2 16.5 C5.4 17.6 7.4 16.2 7.8 13.4" fill="#F4E2C6" stroke="#43362B" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>
  <path d="M17.6 9.5 C20.6 10.2 21.6 14.3 19.8 16.5 C18.6 17.6 16.6 16.2 16.2 13.4" fill="#F4E2C6" stroke="#43362B" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>
  <ellipse cx="12" cy="12.6" rx="6.6" ry="6.2" fill="#FFFDF7" stroke="#43362B" stroke-width="1.5"/>
  <circle cx="9.6" cy="11.8" r="1.15" fill="#43362B"/>
  <circle cx="14.4" cy="11.8" r="1.15" fill="#43362B"/>
  <ellipse cx="7.7" cy="13.8" rx="1.4" ry="0.8" fill="#F7B3C0"/>
  <ellipse cx="16.3" cy="13.8" rx="1.4" ry="0.8" fill="#F7B3C0"/>
  <path d="M11 13.1 C11 12.4 13 12.4 13 13.1 C13 13.8 12 14.4 12 14.4 C12 14.4 11 13.8 11 13.1 Z" fill="#43362B"/>
  <path d="M10.4 15.2 C11.1 16 11.7 15.7 12 14.9 C12.3 15.7 12.9 16 13.6 15.2" stroke="#43362B" stroke-width="1.15" stroke-linecap="round"/>
</svg>
`;

export const PET_AVATAR_CAT_SVG = `
<svg viewBox="0 0 24 24" width="22" height="22" fill="none" xmlns="http://www.w3.org/2000/svg" aria-hidden="true">
  <path d="M6.4 9.6 L5.2 4.6 L9.6 7.3 C11.1 6.7 12.9 6.7 14.4 7.3 L18.8 4.6 L17.6 9.6 C19.1 11.4 19.3 14.6 17.6 16.9 C15.7 19.2 8.3 19.2 6.4 16.9 C4.7 14.6 4.9 11.4 6.4 9.6 Z" fill="#FFFFFF" stroke="#6285B0" stroke-width="1.5" stroke-linejoin="round"/>
  <path d="M6.9 8.5 L6.3 6.2 L8.7 7.6 Z" fill="#FFD3DF"/>
  <path d="M17.1 8.5 L17.7 6.2 L15.3 7.6 Z" fill="#FFD3DF"/>
  <circle cx="9.5" cy="12.5" r="1.1" fill="#3D5676"/>
  <circle cx="14.5" cy="12.5" r="1.1" fill="#3D5676"/>
  <ellipse cx="7.7" cy="14.4" rx="1.4" ry="0.8" fill="#FFB8C9"/>
  <ellipse cx="16.3" cy="14.4" rx="1.4" ry="0.8" fill="#FFB8C9"/>
  <path d="M11.2 13.6 L12.8 13.6 L12 14.7 Z" fill="#F291AA"/>
</svg>
`;

export const PET_AVATAR_PIXEL_SVG = `
<svg viewBox="0 0 24 24" width="22" height="22" shape-rendering="crispEdges" xmlns="http://www.w3.org/2000/svg" aria-hidden="true">
  <rect x="11" y="2" width="2" height="3" fill="#3FA877"/>
  <rect x="13" y="2" width="3" height="2" fill="#63D29E"/>
  <rect x="8" y="3" width="3" height="2" fill="#63D29E"/>
  <rect x="7" y="5" width="10" height="2" fill="#3C4E48"/>
  <rect x="5" y="7" width="2" height="2" fill="#3C4E48"/>
  <rect x="17" y="7" width="2" height="2" fill="#3C4E48"/>
  <rect x="4" y="9" width="2" height="8" fill="#3C4E48"/>
  <rect x="18" y="9" width="2" height="8" fill="#3C4E48"/>
  <rect x="6" y="17" width="12" height="2" fill="#3C4E48"/>
  <rect x="7" y="7" width="10" height="10" fill="#FFFDF7"/>
  <rect x="6" y="9" width="12" height="8" fill="#FFFDF7"/>
  <rect x="7" y="15" width="10" height="2" fill="#DDF5E8"/>
  <rect x="8" y="11" width="2" height="2" fill="#2A3934"/>
  <rect x="14" y="11" width="2" height="2" fill="#2A3934"/>
  <rect x="6" y="13" width="2" height="1" fill="#FF84AA"/>
  <rect x="16" y="13" width="2" height="1" fill="#FF84AA"/>
  <rect x="11" y="13" width="2" height="1" fill="#3C4E48"/>
  <rect x="7" y="19" width="3" height="2" fill="#FF7EA7"/>
  <rect x="14" y="19" width="3" height="2" fill="#FF7EA7"/>
</svg>
`;

export const PET_AVATAR_NONE_SVG = `
<svg viewBox="0 0 24 24" width="22" height="22" fill="none" xmlns="http://www.w3.org/2000/svg" aria-hidden="true">
  <circle cx="12" cy="12" r="8.5" stroke="var(--text-muted, #868a94)" stroke-width="1.5" stroke-dasharray="2.5 2"/>
  <path d="M8.5 8.5 L15.5 15.5" stroke="var(--text-muted, #868a94)" stroke-width="1.6" stroke-linecap="round"/>
</svg>
`;
