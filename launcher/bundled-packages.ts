import { readFileSync, writeFileSync } from 'node:fs'
import { basename, dirname, join, resolve } from 'node:path'
import type { Plugin, ResolvedConfig } from 'vite'

/** A package whose code the bundle holds, as its manifest names it. */
export interface BundledPackage {
  name: string
  version: string
  license: string
  /** Its directory, where the AppImage's build finds its licence texts. */
  dir: string
}

/**
 * The helpers that Vite and its Vue plugin put into a bundle as modules of no file, by the package
 * whose code they are. A helper named nowhere here stops the build, so that none goes unlisted.
 */
const HELPERS: [prefix: string, owner: string][] = [
  ['\0vite/', 'vite'],
  ['\0commonjsHelpers', 'vite'],
  ['\0plugin-vue:', '@vitejs/plugin-vue'],
]

/** The directory of the package a module of `id` belongs to, or null for a module of none. */
export function packageDir(id: string): string | null {
  const path = id.split('?')[0] ?? ''
  const marker = '/node_modules/'
  const at = path.lastIndexOf(marker)
  if (at < 0) return null
  const parts = path.slice(at + marker.length).split('/')
  const length = parts[0]?.startsWith('@') ? 2 : 1
  if (parts.length <= length) return null
  return path.slice(0, at + marker.length) + parts.slice(0, length).join('/')
}

/** A manifest's licence: its SPDX expression, from either of the forms npm has known. */
function licenseOf(manifest: Record<string, unknown>): string {
  const { license, licenses } = manifest
  if (typeof license === 'string') return license
  if (license && typeof (license as { type?: unknown }).type === 'string')
    return (license as { type: string }).type
  if (Array.isArray(licenses))
    return licenses
      .map((entry) => (typeof entry === 'string' ? entry : (entry as { type?: string }).type))
      .filter(Boolean)
      .join(' OR ')
  return ''
}

/**
 * Lists the packages whose code the bundle holds, from the modules each chunk was made of, into
 * `<outDir>-packages.json` beside the output (`docs/appimage.md`): what the AppImage's list of its
 * components and their licences names for the frontend. The build stops at a module whose package
 * names no licence.
 */
export function bundledPackages(): Plugin {
  let config: ResolvedConfig
  return {
    name: 'ya-line-bundled-packages',
    apply: 'build',
    configResolved(resolved) {
      config = resolved
    },
    generateBundle(_options, bundle) {
      const dirs = new Set<string>()
      for (const output of Object.values(bundle)) {
        if (output.type !== 'chunk') continue
        for (const id of Object.keys(output.modules)) {
          if (id.startsWith('\0')) {
            const helper = HELPERS.find(([prefix]) => id.startsWith(prefix))
            if (!helper) this.error(`the bundle holds ${JSON.stringify(id)}, of no known package`)
            dirs.add(join(config.root, 'node_modules', helper[1]))
            continue
          }
          const dir = packageDir(id)
          if (dir) dirs.add(dir)
        }
      }
      const packages: BundledPackage[] = [...dirs].sort().map((dir) => {
        const manifest = JSON.parse(readFileSync(join(dir, 'package.json'), 'utf8')) as Record<
          string,
          unknown
        >
        const pkg = {
          name: String(manifest.name ?? ''),
          version: String(manifest.version ?? ''),
          license: licenseOf(manifest),
          dir,
        }
        if (!pkg.name || !pkg.version || !pkg.license)
          this.error(`${dir}: its manifest names no name, version or licence`)
        return pkg
      })
      const out = resolve(config.root, config.build.outDir)
      writeFileSync(
        join(dirname(out), `${basename(out)}-packages.json`),
        `${JSON.stringify(packages, null, 2)}\n`,
      )
    },
  }
}
