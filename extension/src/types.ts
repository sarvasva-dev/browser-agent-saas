export interface Settings {
  daemonUrl: string;
  token: string;
  maxSteps: number;
  useCdp: boolean;
  overlay: boolean;
  notifications: boolean;
}

export const DEFAULT_SETTINGS: Settings = {
  daemonUrl: 'http://127.0.0.1:8787',
  token: '',
  maxSteps: 30,
  useCdp: true,
  overlay: true,
  notifications: true,
};

export interface LogLine {
  seq: number;
  text: string;
  state: string; // running | done | failed | approval | denied | waiting
}

export interface SessionUi {
  id: string;
  goal: string;
  tabId?: number;
  status: string;
  message: string;
  step: number;
  maxSteps: number;
  logs: LogLine[];
  startedAt: number;
  approval?: { stepId: string; category: string; host: string; preview: string };
  question?: { requestId: string; question: string };
  done?: { status: string; summary: string; stepsUsed: number; durationMs: number };
}

export interface HistoryItem {
  id: string;
  goal: string;
  status: string;
  siteHost?: string;
  createdAt: string;
  summary?: string;
}

export interface UiState {
  conn: 'disconnected' | 'connecting' | 'connected' | 'error';
  connError?: string;
  lastError?: string;
  health?: { llmConfigured: boolean; visionConfigured: boolean; localOcr: boolean; version: string };
  session: SessionUi | null;
  history: HistoryItem[];
}

export type Decision = 'ONCE' | 'TASK' | 'SITE' | 'ALWAYS' | 'DENY';

export type PanelMsg =
  | { type: 'getState' }
  | { type: 'connect' }
  | { type: 'saveSettings'; settings: Partial<Settings> }
  | { type: 'start'; goal: string }
  | { type: 'stop' }
  | { type: 'takeover' }
  | { type: 'approval'; decision: Decision }
  | { type: 'answer'; text: string }
  | { type: 'clear' }
  | { type: 'openDashboard' }
  | { type: 'refreshHistory' };
