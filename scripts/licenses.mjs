// Menyusun licenses/rust.txt dari library yang ikut di hasil build.
// Jalankan `node scripts/licenses.mjs` setiap kali dependensi berubah. Perlu Node.js dan Rust.
import { execFileSync } from 'node:child_process'
import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'

const TARGETS = ['x86_64-unknown-linux-gnu', 'x86_64-pc-windows-msvc']

// Teks lisensi untuk paket yang tidak menyertakan filenya sendiri, satu file per nama paket.
const EXTRA = 'scripts/license-texts'

const cargo = (...args) =>
  execFileSync('cargo', [...args, '--locked'], {
    encoding: 'utf8',
    maxBuffer: 2 ** 28,
  })

const clean = (path) => readFileSync(path, 'utf8').replace(/^\uFEFF/, '').replace(/\r\n?/g, '\n').replace(/[ \t]+$/gm, '').trim()

function texts({ name, dir, license }) {
  let files = readdirSync(dir, { withFileTypes: true })
    .filter((f) => f.isFile() && /^(licen[sc]e|copying|copyright|notice|unlicense)/i.test(f.name))
    .map((f) => f.name)
    .sort()
  // Untuk lisensi pilihan ("MIT OR Apache-2.0"), teks MIT saja sudah cukup.
  if (/\bMIT\b/.test(license) && !/\bAND\b/.test(license) && files.some((f) => /mit$|mit\./i.test(f)))
    files = files.filter((f) => /mit$|mit\.|copyright|notice/i.test(f))
  const extra = join(EXTRA, `${name}.txt`)
  if (!files.length && existsSync(extra)) return [clean(extra)]
  return files.map((f) => clean(join(dir, f)))
}

// Paket dengan teks lisensi yang sama persis digabung supaya filenya tetap ringkas.
function write(file, intro, packages) {
  const groups = new Map()
  const missing = []
  for (const p of packages) {
    const line = `${p.name} ${p.version} (${p.license}) ${p.url}`
    const found = texts(p)
    if (!found.length) missing.push(line)
    for (const t of found) groups.set(t, [...(groups.get(t) ?? []), line])
  }
  if (missing.length)
    throw new Error(`Paket tanpa teks lisensi. Tambahkan ke ${EXTRA}/<nama paket>.txt:\n${missing.join('\n')}`)
  const rule = '='.repeat(80)
  const parts = [intro]
  for (const [text, lines] of groups) parts.push(`${lines.join('\n')}\n\n${text}`)
  writeFileSync(file, parts.join(`\n\n${rule}\n\n`) + '\n')
  console.log(`${file}: ${packages.length} paket`)
}

const used = new Set()
for (const target of TARGETS)
  for (const line of cargo('tree', '-e', 'normal', '--target', target, '--prefix', 'none').split('\n')) {
    const [, name, version] = line.match(/^(\S+) v(\S+)/) ?? []
    if (name) used.add(`${name} ${version}`)
  }

write(
  'licenses/rust.txt',
  'Library Rust yang disertakan di Kilat.\n' +
    'Kode sumber setiap library, termasuk yang berlisensi MPL-2.0, tersedia di alamat yang tercantum.',
  JSON.parse(cargo('metadata', '--format-version', '1')).packages
    .filter((p) => p.source && used.has(`${p.name} ${p.version}`))
    .map((p) => ({
      name: p.name,
      version: p.version,
      license: p.license ?? 'lihat teks lisensi',
      dir: dirname(p.manifest_path),
      url: `https://crates.io/crates/${p.name}/${p.version}`,
    }))
    .sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0)),
)
