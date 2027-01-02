// Typed wrappers for every Rust command. UI code never calls `invoke` directly.
import { invoke } from "@tauri-apps/api/core";

export type AiMode = "local" | "online" | "hybrid";
export type Provider = "gemini" | "openai" | "tavily";

export interface Settings {
  shortcut: string;
  aiMode: AiMode;
  ollamaUrl: string;
  ollamaModel: string;
  onlineProvider: "gemini" | "openai";
  geminiModel: string;
  openaiModel: string;
  voiceReplies: boolean;
  saveHistory: boolean;
  startAtLogin: boolean;
  shareNotesOnline: boolean;
  cloudSpeech: boolean;
  automationEnabled: boolean;
  whisperModel: "tiny" | "base" | "small";
  microphone: string | null;
  approvedFolders: string[];
  language: "auto" | "en" | "ta" | "hi" | "te" | "ml" | "kn";
}

export interface Microphone {
  id: string;
  name: string;
}

export interface ListeningStatus {
  listening: boolean;
  message: string;
  transcript: string | null;
  confirm: Prompt | null;
}

export type SpeechModel = Settings["whisperModel"];

export interface HistoryEntry {
  id: number;
  heard: string;
  result: string;
  source: string;
  /** UTC, as "YYYY-MM-DD HH:MM:SS". */
  createdAt: string;
}

export interface SystemStats {
  cpuPercent: number;
  memoryUsed: number;
  memoryTotal: number;
  diskFree: number;
  diskTotal: number;
  uptime: number;
}

export interface Note {
  id: number;
  text: string;
  createdAt: string;
}

export interface ModelStatus {
  installed: boolean;
  downloading: boolean;
}

export interface Prompt {
  id: number;
  summary: string;
}

export interface ShortcutStatus {
  method: "builtin" | "gnome" | "manual" | "error";
  message: string;
  command: string;
}

export interface AppInfo {
  version: string;
  os: string;
  session: string;
}

export const backend = {
  appInfo: () => invoke<AppInfo>("app_info"),
  listMicrophones: () => invoke<Microphone[]>("list_microphones"),
  listeningStatus: () => invoke<ListeningStatus>("listening_status"),
  startListening: () => invoke<void>("start_listening"),
  stopListening: () => invoke<void>("stop_listening"),
  speechModelStatus: (model: SpeechModel) => invoke<ModelStatus>("speech_model_status", { model }),
  localAiStatus: () => invoke<string>("local_ai_status"),
  onlineAiStatus: () => invoke<string>("online_ai_status"),
  askImage: (question: string, jpeg: string) => invoke<void>("ask_image", { question, jpeg }),
  setHandsFree: (on: boolean) => invoke<void>("set_hands_free", { on }),
  runText: (text: string) => invoke<void>("run_text", { text }),
  listNotes: () => invoke<Note[]>("list_notes"),
  deleteNote: (id: number) => invoke<void>("delete_note", { id }),
  systemStats: () => invoke<SystemStats>("system_stats"),
  listHistory: () => invoke<HistoryEntry[]>("list_history"),
  requestClearHistory: () => invoke<Prompt>("request_clear_history"),
  testVoice: () => invoke<string>("test_voice"),
  downloadSpeechModel: (model: SpeechModel) => invoke<void>("download_speech_model", { model }),
  deleteSpeechModel: (model: SpeechModel) => invoke<void>("delete_speech_model", { model }),
  getSettings: () => invoke<Settings>("get_settings"),
  saveSettings: (settings: Settings) => invoke<ShortcutStatus>("save_settings", { settings }),
  shortcutStatus: () => invoke<ShortcutStatus>("shortcut_status"),
  setupGnomeShortcut: () => invoke<ShortcutStatus>("setup_gnome_shortcut"),
  hasApiKey: (provider: Provider) => invoke<boolean>("has_api_key", { provider }),
  setApiKey: (provider: Provider, key: string) => invoke<void>("set_api_key", { provider, key }),
  deleteApiKey: (provider: Provider) => invoke<void>("delete_api_key", { provider }),
  requestClearData: () => invoke<Prompt>("request_clear_data"),
  confirmAction: (id: number) => invoke<string>("confirm_action", { id }),
  cancelAction: (id: number) => invoke<void>("cancel_action", { id }),
};
