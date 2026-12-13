export type Values = Record<string, string>
export type Language =
  | 'en'
  | 'zh-CN'
  | 'zh-TW'
  | 'es'
  | 'pt-BR'
  | 'fr'
  | 'de'
  | 'ru'
  | 'it'
  | 'pl'
  | 'tr'
  | 'ko'
export type Page =
  | 'Dashboard'
  | 'Play'
  | 'Graphics'
  | 'PC Setup'
  | 'Profiles'
  | 'Save Games'
  | 'Mods'
  | 'Runtimes'
  | 'Diagnostics'
  | 'Keybinds'
  | 'Updates'
  | 'Settings'
export type ProcessKind = 'play' | 'shaders' | 'inspect'
export interface Paths {
  gameDir: string
  gameExe: string
  larpExe: string
  dataDir: string
  cacheDir: string
  controls: string
  shaderReplace: string
  pipelineCache: string
  dlssDir: string
  fsrDir: string
  streamlineDir: string
  sdlDir: string
}
export interface LaunchOptions {
  profile: string
  console: string
  skipIntro: boolean
  autoMinimize: boolean
  hidePipelineBanner: boolean
  gameLanguage: string
  keptMipsMb: number | null
  streamBudget: number | null
  cardBudget: number | null
  perfOverlay: string
  dred: boolean
  noMods: boolean
  displayMode: string
  fgBackend: string
  dlssPreset: string
  logLevel: string
  recordingMode: string
  preparationMode?: string
  collectTelemetry: boolean
  titleArgs: string[]
}
export interface Config {
  paths: Paths
  launch: LaunchOptions
  preferences: {
    language: Language
    theme: string
    scale: number
    closeBehavior: string
    diskLogging: boolean
    accent: string
    motion: 'system' | 'reduced' | 'off'
    background: 'ambient' | 'grid' | 'solid'
    panelOpacity: number
  }
  compatibility: Values
  shortcuts: Values
  graphicsProfiles: GraphicsProfile[]
}
export interface GraphicsProfile {
  id: string
  name: string
  values: Values
}
export interface Definition {
  key: string
  label: string
  description: string
  choices: string[]
  defaultDetail: string | null
  advanced: boolean
  launchOnly: boolean
  runtimeEffect: string
  restartReason: string | null
}
export interface ProcessStatus {
  phase?: string
  kind: ProcessKind | null
  active: boolean
  message: string
  done: number | null
  total: number | null
  failed: boolean
  pid: number | null
  exitCode: number | null
  imagePath?: string | null
  parentPid?: number | null
  startedUnixMs?: number | null
  milestonesMs?: Record<string, number>
}
export interface Bootstrap {
  wrapperRequest: boolean
  legacyConfigs: string[]
  appVersion: string
  config: Config
  configPath: string
  definitions: Definition[]
  inheritedDefinitions: InheritedDefinition[]
  defaultShortcuts: Values
  notice: string | null
  process: ProcessStatus
}
export interface Hardware {
  adapters: {
    name: string
    dedicatedBytes: number
    sharedBytes: number
    vendorId: number
    driver: string | null
    d3d12: boolean
    shaderModel: string | null
    bindingTier: number | null
    raytracingTier: string | null
  }[]
  logicalCores: number
  os: string
  cpu: string
  memoryBytes: number | null
}
export interface Installation {
  ready: boolean
  message: string
  missingFiles: string[]
  paths: { key: keyof Paths; valid: boolean; message: string }[]
}
export interface SettingsSnapshot {
  path: string
  values: Values
  revision: string
  warnings: string[]
}
export interface Diagnostics {
  runtimeIdentity?: {
    executable: string
    manifestPath: string
    manifest: {
      runtime_provider: string
      runtime_version: string
      runtime_commit: string
      runtime_sha256: string
      build_id: string
      origin: string
    }
  } | null
  runtimeIdentityError?: string | null
  components: {
    name: string
    present: boolean
    required: boolean
    files: string[]
    path: string | null
    version: string | null
    overridden: boolean
  }[]
  cache: { exists: boolean; sampledFiles: number; sampledBytes: number; truncated: boolean }
  caches: {
    label: string
    path: string
    source: string
    sample: { exists: boolean; sampledFiles: number; sampledBytes: number; truncated: boolean }
  }[]
  logPath: string
  logBytes: number
  settingsPath: string
}
export interface LogLine {
  source: string
  text: string
  at?: string
}
export interface Activity {
  at: string
  text: string
  error: boolean
}
export interface Preview {
  executable: string
  arguments: string[]
  workingDirectory: string
  environment: [string, string][]
  settingsPath: string
  notices: { key: string; status: string; message: string; blocking: boolean }[]
}
export interface InheritedDefinition {
  key: string
  label: string
  choices: string[]
  control: 'select' | 'integer' | 'decimal' | 'path'
  originalDefault: string
  explanation: string
}
export interface RuntimePackage {
  id: string
  title: string
  detail: string
  folder: string
  status: 'Verified' | 'Installed' | 'Missing'
  missing: string[]
  mismatched: string[]
  compatible: boolean
  compatibility: string
  source?: string
  license?: string
  members?: [string, string][]
  versions?: [string, string][]
}
export interface RuntimeProgress {
  id: string
  message: string
  bytes: number
  total: number | null
}
export interface RuntimeBackup {
  id: string
  files: string[]
}
export interface Setup {
  hardware: Hardware
  checks: {
    id: string
    title: string
    status: 'OK' | 'WARNING' | 'RECOMMENDED' | 'MISSING' | 'UNSUPPORTED'
    detail: string
  }[]
  storage: {
    label: string
    path: string
    freeBytes: number | null
    totalBytes: number | null
    writable: boolean | null
  }[]
  physicalCores: number | null
  instructions: string[]
  commitLimit: number | null
  commitAvailable: number | null
  pagefile: string | null
  hags: number | null
  capturedAt: number
}
export interface HistoryEntry {
  id: string
  kind: ProcessKind
  executable: string
  console: string
  started: number
  ended: number | null
  exitCode: number | null
  failed: boolean
}
export interface ConfigBackup {
  id: string
  created: number
  settingsPath: string
}
export interface ReleaseAsset {
  id: number
  name: string
  bytes: number
  sha256: string | null
}
export interface Release {
  id: number
  tag: string
  name: string
  notes: string
  prerelease: boolean
  published: string
  assets: ReleaseAsset[]
}

declare global {
  interface Window {
    __ARGENLARP_TEST_HOOKS__?: {
      calls: { command: string; args: unknown }[]
      failCommands?: string[]
      events?: string[]
    }
  }
}

export interface AppState {
  boot: Bootstrap
  config: Config
  page: Page
  hardware?: Hardware
  installation?: Installation
  snapshot?: SettingsSnapshot
  diagnostics?: Diagnostics
  process: ProcessStatus
  runtimeVersion?: string
  versionError?: string
  busy: string | null
  dirtyConfig: boolean
  notice?: { text: string; error: boolean }
  activity: Activity[]
  logs: LogLine[]
  logFilter: string
  search: string
  lastMetric?: { text: string; at: string }
  startedAt?: number
  packages?: RuntimePackage[]
  backups?: RuntimeBackup[]
  runtimeProgress?: RuntimeProgress
  setup?: Setup
  setupFilter?: string
  history?: HistoryEntry[]
  configBackups?: ConfigBackup[]
  saves?: {
    titleId: string
    destination: string
    files: { path: string; bytes: number }[]
    containers: string[]
    recoveryRequired: boolean
  }
  recordingShortcut?: string
  releases?: Release[]
  includePrereleases?: boolean
  updateProgress?: RuntimeProgress
  updatePath?: string
  checkedUpdatesAt?: string
}
