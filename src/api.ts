import { invoke } from '@tauri-apps/api/core'

export type Action =
  | 'state'
  | 'check_update'
  | 'install_update'
  | 'explore'
  | 'town'
  | 'loading'
  | 'death'
  | 'pending'
  | 'collected'
  | 'skip'
  | 'unsure'
  | 'hint'
  | 'more'
  | 'answer'
  | 'quiet'
  | 'resume'
  | 'mute'
  | 'unmute'
  | 'reset'
  | 'stop'
  | 'note'
  | 'say'
  | 'clear_context'
  | 'voice'
  | 'watch'
  | 'overlay'
  | 'overlay_demo'
  | 'overlay_priority'
  | 'clue'
  | 'mark'
  | 'profile'
  | 'delete_profile'
  | 'allow_profile_creation'
  | 'auto_switch'
  | 'bind_profile'
  | 'auto_check'
  | 'model'
  | 'model_auto'
  | 'model_startup'
export type Provider = 'deepseek' | 'ollama'
export type Counts = {
  success: number
  failed: number
  incomplete: number
  unknown: number
  missing: number
  input: number
  output: number
  total: number
}
export type ModelUsage = { total: Counts; days: (Counts & { date: string })[] }
export type Usage = Record<Provider, ModelUsage> & { saveError: boolean }
export type Line = { at: number; kind: 'coach' | 'user' | 'alert' | 'event' | 'evidence'; text: string }
export type ChatHit = { id: number; title: string; preview: string; at: number }
export type ChatCommand =
  | { op: 'new' | 'hint' | 'more' | 'answer' }
  | { op: 'open'; id: number }
  | { op: 'say' | 'find'; text: string }
  | { op: 'typed' | 'review' | 'external'; scope: string; text: string }
  | { op: 'local'; scope: string; action: LocalIntent }
export type LocalIntent =
  | { type: 'map_todo' | 'read_item' | 'build_next' | 'build_attributes' }
  | { type: 'pin'; side?: 'left' | 'right'; count?: 1 | 2 | 3 }
  | { type: 'hide_pins'; target: 'last' | 'all' }
  | { type: 'memo'; text: string }
export const chat = (revision: number, operation: ChatCommand) =>
  invoke<Session>('dispatch', { action: { type: 'chat', value: { revision, operation } } })
export type PriorityPrefs = { recommended: boolean; optional: boolean; exploration: boolean }
export type Character = { name: string; class: string; level: number }
export type Session = {
  chat?: { active: number; revision: number; empty: boolean; results?: ChatHit[]; feedback?: string; local_command?: boolean } | null
  perception?: import('./features/perception').PerceptionSignal | null
  tacticsOpen?: number
  deepseek?: {
    enabled: boolean
    saved: boolean
    status: string
    context?: boolean
    contextTurns?: number
    contextHint?: string
    contextSaveError?: boolean
  } | null
  modelSettings?: { startup: Provider | 'off'; saveError: boolean } | null
  usage?: Usage | null
  update?: string
  overlay?: {
    enabled: boolean
    reason: 'off' | 'unavailable' | 'paused' | 'waiting' | 'loading' | 'town' | 'empty' | 'ready' | 'undo' | 'filtered' | 'identity' | 'unlisted' | 'quiet' | 'unrecognized' | 'restricted'
    pending: number
    priorities?: PriorityPrefs
    filtered?: number
    demo: 'off' | 'starting' | 'on' | 'stopping' | 'missing' | 'failed'
    saveError: boolean
  } | null
  campaign: {
    profile: number
    profiles?: (Character & { id: number; marks?: number })[]
    candidates?: Character[]
    autoSwitch: boolean
    identity: 'manual' | 'waiting' | 'matched'
    identitySource?: string
    canDelete?: boolean
    deleteError?: boolean
    toolsReady?: boolean
    cleanupPending?: boolean
    explicitCreation?: boolean
    revision: number
    locked: boolean
    autoCheck: boolean
    saveError: boolean
    marks: Record<string, 'done' | 'pending' | 'skipped' | undefined>
    visited: string[]
    area: string
    focus: string
    next: string
  }
  sensing: {
    status: 'watching' | 'paused' | 'missing' | 'unavailable' | 'reopening' | ''
    area: string
    areaLevel: number
    areaAt: string
    historical: boolean
    restored?: boolean
    manual: boolean
    lastLevel: string
    loading: boolean
    events: number
    recent: { at: string; label: string }[]
  }
  session: number
  game: string
  elapsed: number
  location: 'unknown' | 'field' | 'town'
  reward: 'pending' | 'unsure' | 'done' | 'skipped'
  note: string
  deaths: number
  quietLeft: number
  muted: boolean
  waiting: number | null
  reason: string
  decision: string
  voice: boolean
  model: string
  thinking: boolean
  history: Line[]
  trace: Line[]
  topic: 'death' | 'reward' | 'gear'
  level: number
}
export const oldCoreHint = '请从托盘完全退出旧版篝火，再打开新版以启用分类和勾选。'
export const attach = () => invoke<Session>('attach')
// Mirror Engine::scene_scope. A late image, utterance or press belongs only to
// the local character and chat revision that originally requested it.
export const sceneScope = (s: Session) =>
  [s.session, s.campaign.profile, s.campaign.revision, s.chat?.revision ?? 0].join(':')
export type KeyOperation = 'test' | 'enable' | 'enable_auto' | 'enable_context' | 'enable_auto_context' | 'delete'
export const configureDeepSeek = (operation: KeyOperation, key: string) =>
  invoke<Session>('deepseek', { operation, key })
export const dispatch = (type: Action, value?: string) =>
  invoke<Session>('dispatch', {
    action:
      value === undefined
        ? { type }
        : { type, value: ['voice', 'watch', 'auto_check', 'auto_switch', 'overlay', 'overlay_demo'].includes(type) ? value === 'on' : value },
  })
export const clock = (secs: number) =>
  [Math.floor(secs / 60), secs % 60].map((n) => String(n).padStart(2, '0')).join(':')
