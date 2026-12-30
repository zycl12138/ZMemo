/// <reference types="svelte" />
/// <reference types="vite/client" />

interface BundledReleaseNoteGlobal {
  version: string;
  date: string | null;
  body: string;
}

declare const __APP_VERSION__: string;
declare const __RELEASE_NOTES__: readonly BundledReleaseNoteGlobal[];
