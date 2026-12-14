import { extraLocales, zhCNExtra } from './locales/extra.ts'
import { zhCN } from './locales/zh-CN.ts'
import type { Language } from './types'

export const LAUNCHER_LANGUAGES: readonly [Language, string][] = [
  ['en', 'English'],
  ['zh-CN', '简体中文'],
  ['zh-TW', '繁體中文'],
  ['es', 'Español'],
  ['pt-BR', 'Português (Brasil)'],
  ['fr', 'Français'],
  ['de', 'Deutsch'],
  ['ru', 'Русский'],
  ['it', 'Italiano'],
  ['pl', 'Polski'],
  ['tr', 'Türkçe'],
  ['ko', '한국어'],
]

const SUPPORTED = new Set<string>(LAUNCHER_LANGUAGES.map(([code]) => code))
const ZH_CN_MERGED: Record<string, string> = { ...zhCN, ...zhCNExtra }

let language: Language = 'en'

export function setLanguage(value: unknown): Language {
  language = typeof value === 'string' && SUPPORTED.has(value) ? (value as Language) : 'en'
  if (typeof document !== 'undefined') document.documentElement.lang = language
  return language
}

export function getLanguage(): Language {
  return language
}

function lookup(source: string): string {
  if (language === 'en') return source
  if (language === 'zh-CN') {
    return Object.hasOwn(ZH_CN_MERGED, source) ? ZH_CN_MERGED[source] : source
  }
  const table = extraLocales[language]
  return table && Object.hasOwn(table, source) ? table[source] : source
}

/** Translates `source` into the active launcher language, falling back to English. */
export function t(source: string, ...args: (string | number)[]): string {
  const text = lookup(source)
  return args.length ? text.replace(/\{(\d+)\}/g, (key, index) => String(args[Number(index)] ?? key)) : text
}

const originals = new WeakMap<Text, string>()

/** Translate static control labels without changing values, paths or runtime output. */
export function translateTree(root: ParentNode): void {
  for (const element of root.querySelectorAll(
    'nav button span, label, h1, h2, h3, button[data-action], option',
  )) {
    if (element.closest('pre, code, textarea, #log-output, [data-no-translate]')) continue
    for (const child of element.childNodes) {
      if (child.nodeType !== Node.TEXT_NODE) continue
      const node = child as Text
      const source = originals.get(node) ?? node.data
      originals.set(node, source)
      const text = source.trim()
      node.data = source.replace(text, t(text))
    }
  }
}
