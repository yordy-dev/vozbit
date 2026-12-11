import type { AppSettings } from './types';

export function validColor(value: string): boolean { return /^#[0-9a-f]{6}$/i.test(value); }

export function appearanceStyle(settings: AppSettings): Record<string, string> {
  const start = validColor(settings.appearance_color) ? settings.appearance_color : '#16843b';
  const end = validColor(settings.appearance_color_end) ? settings.appearance_color_end : '#35bd58';
  if (settings.appearance_style === 'default') return {};
  return {
    '--vt-personal-color': start,
    '--vt-personal-fill': settings.appearance_style === 'gradient' ? `linear-gradient(115deg, ${start}, ${end})` : start,
  };
}
