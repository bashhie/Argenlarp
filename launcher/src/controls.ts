import type { LaunchOptions, Paths } from './types'
export const pathFields: {
  key: keyof Paths
  label: string
  help: string
  directory?: boolean
  ext?: string
  optional?: boolean
}[] = [
  {
    key: 'gameDir',
    label: 'Game installation',
    help: 'Folder containing game_scarlett_master.exe and the original archives.',
    directory: true,
  },
  {
    key: 'larpExe',
    label: 'ArgenLARP runtime',
    help: 'Select the ArgenLARP installation containing runtime/argenlarp.exe and runtime-manifest.json.',
    directory: true,
  },
  {
    key: 'gameExe',
    label: 'Game executable override',
    help: 'Optional x64 executable in the selected game folder.',
    ext: 'exe',
    optional: true,
  },
  {
    key: 'dataDir',
    label: 'Runtime data',
    help: 'Existing saves and settings. Defaults to the established larp user folder.',
    directory: true,
  },
  {
    key: 'cacheDir',
    label: 'Runtime cache',
    help: 'Existing derived shader and pipeline data. Kept separate from saves.',
    directory: true,
  },
  {
    key: 'controls',
    label: 'Controls file',
    help: 'Optional VODKA bindings.ini. Blank creates native bindings in the selected data directory. Edit live in VODKA F10 → Controls.',
    ext: 'ini',
    optional: true,
  },
  {
    key: 'shaderReplace',
    label: 'Compiled shader replacements',
    help: 'Legacy path retained for recovery. Clear to use the verified upstream VODKA shader-replace folder.',
    directory: true,
    optional: true,
  },
  {
    key: 'pipelineCache',
    label: 'Pipeline cache override',
    help: 'LARP_PIPELINE_CACHE_DIR · blank respects the runtime menu or <cache>/pipelines. Existing caches are kept.',
    directory: true,
    optional: true,
  },
  {
    key: 'dlssDir',
    label: 'DLSS library directory',
    help: 'LARP_DLSS_PATH · directory containing nvngx_dlss.dll. Blank uses the selected runtime folder.',
    directory: true,
    optional: true,
  },
  {
    key: 'fsrDir',
    label: 'FSR library directory',
    help: 'LARP_FSR_PATH · directory containing amd_fidelityfx_loader_dx12.dll.',
    directory: true,
    optional: true,
  },
  {
    key: 'streamlineDir',
    label: 'Streamline directory',
    help: 'LARP_STREAMLINE_DIR · directory containing sl.interposer.dll.',
    directory: true,
    optional: true,
  },
  {
    key: 'sdlDir',
    label: 'SDL3 directory',
    help: 'LARP_SDL_PATH · directory containing SDL3.dll.',
    directory: true,
    optional: true,
  },
]
export const launchSelects: {
  key: keyof LaunchOptions
  label: string
  help: string
  options: [string, string][]
}[] = [
  {
    key: 'preparationMode',
    label: 'Pipeline preparation',
    help: 'Full prepares the maximum useful workload; Balanced prioritizes compute and previously drawn graphics; Fast translates only. Memory limits still apply.',
    options: [
      ['balanced', 'Balanced'],
      ['full', 'Full'],
      ['fast', 'Fast'],
    ],
  },
  {
    key: 'recordingMode',
    label: 'Command recording',
    help: 'Choose the runtime default, record directly, or prepare command lists on worker threads.',
    options: [
      ['default', 'Runtime default'],
      ['immediate', 'Immediate'],
      ['deferred', 'Deferred (experimental)'],
    ],
  },
  {
    key: 'profile',
    label: 'Launcher profile',
    help: 'Input preset and console override. Choose Custom to use individual console settings.',
    options: [
      ['default', 'Custom / runtime defaults'],
      ['performance', 'Performance · Series S'],
      ['quality', 'Quality · Series X'],
      ['series-s-kbm', 'Series S · Keyboard + Mouse'],
      ['series-x-kbm', 'Series X · Keyboard + Mouse'],
      ['series-s-xbox', 'Series S · Xbox gamepad'],
      ['series-x-xbox', 'Series X · Xbox gamepad'],
      ['series-s-playstation', 'Series S · PlayStation gamepad'],
      ['series-x-playstation', 'Series X · PlayStation gamepad'],
    ],
  },
  {
    key: 'console',
    label: 'Console profile',
    help: '--console · default respects the runtime settings.',
    options: [
      ['default', 'Runtime default'],
      ['series-s', 'Series S'],
      ['series-x', 'Series X'],
    ],
  },
  {
    key: 'displayMode',
    label: 'Window mode',
    help: 'LARP_DISPLAY_MODE · applies at the next launch.',
    options: [
      ['default', 'Runtime default'],
      ['windowed', 'Windowed'],
      ['borderless', 'Borderless'],
    ],
  },
  {
    key: 'fgBackend',
    label: 'DLSS generation backend',
    help: 'Choose Runtime default for VODKA. Legacy ArgenLARP backend overrides are unavailable.',
    options: [
      ['default', 'Runtime default'],
      ['ngx', 'NGX'],
      ['streamline', 'Streamline'],
    ],
  },
  {
    key: 'dlssPreset',
    label: 'DLSS model preset',
    help: 'LARP_DLSS_PRESET · supported runtime presets.',
    options: [
      ['default', 'Runtime default'],
      ...['J', 'K', 'L', 'M', 'E', 'D', 'C', 'B', 'A'].map((v) => [v, v] as [string, string]),
    ],
  },
  {
    key: 'perfOverlay',
    label: 'In-game performance overlay',
    help: 'LARP_PERF_OVERLAY · runtime overlay, separate from launcher diagnostics.',
    options: [
      ['default', 'Runtime default'],
      ['0', 'Off'],
      ['mini', 'Compact'],
      ['1', 'Medium'],
    ],
  },
  {
    key: 'logLevel',
    label: 'Runtime log level',
    help: 'LARP_LOG · debug output requires a diagnostics runtime build.',
    options: [
      ['warn', 'Warnings and errors'],
      ['info', 'Information'],
      ['debug', 'Debug'],
    ],
  },
  {
    key: 'gameLanguage',
    label: 'Game Language',
    help: 'Choose the game text and subtitle language. System Default follows Windows.',
    options: [
      ['auto', 'System Default'],
      ['en-US', 'English'],
      ['fr-FR', 'Français'],
      ['de-DE', 'Deutsch'],
      ['it-IT', 'Italiano'],
      ['es-ES', 'Español (España)'],
      ['es-MX', 'Español (Latinoamérica)'],
      ['pt-BR', 'Português (Brasil)'],
      ['pt-PT', 'Português (Portugal)'],
      ['ru-RU', 'Русский'],
      ['pl-PL', 'Polski'],
      ['ko-KR', '한국어'],
      ['zh-CN', '简体中文'],
      ['zh-TW', '繁體中文'],
    ],
  },
]
export const launchToggles: { key: keyof LaunchOptions; label: string; help: string }[] = [
  {
    key: 'autoMinimize',
    label: 'Minimize Launcher While Playing',
    help: 'Minimize after the game window starts; restore when the game exits.',
  },
  {
    key: 'hidePipelineBanner',
    label: 'Hide Compiling Pipelines Banner',
    help: 'Hide compilation progress while background preparation continues.',
  },
  {
    key: 'collectTelemetry',
    label: 'Collect runtime CSV telemetry',
    help: 'Record source frames and memory in a new session folder. GPU profiling stays off.',
  },
  {
    key: 'skipIntro',
    label: 'Skip intro videos',
    help: 'LARP_SKIP_INTRO · runtime-supported startup option.',
  },
  {
    key: 'noMods',
    label: 'Disable runtime mods',
    help: 'LARP_NO_MODS · useful for a clean diagnostic session.',
  },
  {
    key: 'dred',
    label: 'Device removal diagnostics',
    help: 'LARP_D3D12_DRED · opt in before reproducing a GPU failure.',
  },
]
