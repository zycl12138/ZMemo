export type ConcreteSkinId =
  | 'macos-native'
  | 'windows-native'
  | 'creamy-puppy'
  | 'strawberry-journal'
  | 'pixel-pet'
  | 'cloud-cat'
  | 'aurora-glass'
  | 'craft-paper'
  | 'cyber-neon';

export type SkinId = 'auto' | ConcreteSkinId;

export type SkinCategory = 'native' | 'cute' | 'vibe';

export type CheckboxStyle =
  | 'round'
  | 'paw'
  | 'strawberry'
  | 'pixel'
  | 'cloud'
  | 'ink'
  | 'terminal';

export type StrikeStyle = 'clean' | 'wavy' | 'ink' | 'laser';

export interface SkinManifest {
  id: ConcreteSkinId;
  name: string;
  subtitle: string;
  category: SkinCategory;
  isDark: boolean | 'auto';
  swatches: readonly [string, string, string];
  checkboxStyle: CheckboxStyle;
  strikeStyle: StrikeStyle;
  hasSpotlight?: boolean;
  hasWashiTape?: boolean;
  hasFoldCorner?: boolean;
  hasPixelProgress?: boolean;
  hasMascot?: boolean;
  quotes?: readonly string[];
}
