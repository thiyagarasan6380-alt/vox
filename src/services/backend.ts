// Typed wrappers for every Rust command. UI code never calls `invoke` directly.
import { invoke } from "@tauri-apps/api/core";

export type AiMode = "local" | "online" | "hybrid";
export type Provider = "gemini" | "openai";

export interface Settings {
  shortcut: string;
  aiMode: AiMode;
  ollamaUrl: string;
  ollamaModel: string;
  whisperModel: "tiny" | "base";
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
  getSettings: () => invoke<Settings>("get_settings"),
  saveSettings: (settings: Settings) => invoke<ShortcutStatus>("save_settings", { settings }),
  shortcutStatus: () => invoke<ShortcutStatus>("shortcut_status"),
  setupGnomeShortcut: () => invoke<ShortcutStatus>("setup_gnome_shortcut"),
  hasApiKey: (provider: Provider) => invoke<boolean>("has_api_key", { provider }),
  setApiKey: (provider: Provider, key: string) => invoke<void>("set_api_key", { provider, key }),
  deleteApiKey: (provider: Provider) => invoke<void>("delete_api_key", { provider }),
  clearData: () => invoke<ShortcutStatus>("clear_data"),
};
