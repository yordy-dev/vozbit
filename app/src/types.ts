export interface AudioDevice {
  id: string;
  name: string;
  is_default: boolean;
  sample_rate: number;
  channels: number;
  sample_format: string;
}

export interface MicLevel {
  rms: number;
  peak: number;
}

export interface AudioTestResult {
  device_name: string;
  input_sample_rate: number;
  output_sample_rate: number;
  channels: number;
  sample_format: string;
  input_frames: number;
  output_frames: number;
  duration_seconds: number;
  rms: number;
  peak: number;
  dropped_chunks: number;
  saved_path: string | null;
}

export interface ModelStatus {
  name: string;
  available: boolean;
  sha256_ok: boolean;
  engine_available: boolean;
  size_bytes: number;
  vad_available: boolean;
  vad_sha256_ok: boolean;
  parakeet_available: boolean;
  parakeet_sha256_ok: boolean;
  parakeet_engine_available: boolean;
  parakeet_vad_sha256_ok: boolean;
  parakeet_size_bytes: number;
}

export interface TranscriptionResult {
  text: string;
  requested_language: string;
  audio_seconds: number;
  inference_ms: number;
  model_name: string;
}

export interface DictationResult {
  transcript: TranscriptionResult;
  captured_seconds: number;
  dropped_chunks: number;
  dictionary_changes: number;
  dictionary_warning: string | null;
  delivery: { sent: boolean; verified?: boolean; enter_sent?: boolean; reason: string | null; code: string | null };
  post_release_ms: number;
  prefetched_segments: number;
  streaming_used: boolean;
  timing?: {
    capture_ms: number;
    recognition_ms: number;
    dictionary_ms: number;
    delivery_ms: number;
    fallback: string | null;
  } | null;
}

export interface HistoryItem {
  id: number;
  created_at_ms: number;
  text: string;
  language: string;
  audio_seconds: number;
  favorite: boolean;
}

export interface ShortcutStatus {
  shortcut: string;
  registered: boolean;
  error: string | null;
}

export type ShortcutAction = "transcription" | "cancel" | "reprocess" | "learn_selected" | "literal";

export interface ShortcutBindings {
  transcription: ShortcutStatus;
  cancel: ShortcutStatus;
  reprocess: ShortcutStatus;
  learn_selected: ShortcutStatus;
  literal: ShortcutStatus;
}

export interface DictionaryEntry {
  term: string;
  replacement: string;
  source: string;
  enabled: boolean;
}

export interface DictionaryPreview {
  text: string;
  changes: number;
}

export interface DiagnosticReport {
  app_version: string;
  architecture: string;
  os_version: string;
  logical_processors: number;
  total_memory_bytes: number;
  available_memory_bytes: number;
  data_available_space_bytes: number | null;
  cache_available_space_bytes: number | null;
  cpu_features: string[];
  stale_files_removed: number;
  checks: Array<{ id: string; status: "ok" | "warning" | "error"; detail: string }>;
}

export interface BackupResult {
  path: string;
  history_entries: number;
  dictionary_entries: number;
}

export interface AppSettings {
  tutorial_version: number;
  theme: "system" | "light" | "dark";
  appearance_style: "default" | "solid" | "gradient";
  appearance_color: string;
  appearance_color_end: string;
  learn_corrections: boolean;
  language: "auto" | "es" | "en";
  transcription_engine: "whisper" | "parakeet_ultra";
  preferred_device_id: string;
  auto_insert: boolean;
  auto_save: boolean;
  private_mode: boolean;
  append_trailing_space: boolean;
  transcription_to_clipboard: boolean;
  send_enter_after_paste: boolean;
  text_correction: boolean;
  format_numbers: boolean;
  math_symbols: boolean;
  push_to_talk: boolean;
  limit_warning: boolean;
  overlay_position: "top_center" | "center" | "bottom_center";
  overlay_opacity: number;
  start_hidden: boolean;
  launch_at_startup: boolean;
  history_limit: number;
}
