// node knowledge/update.mjs                     shows what changed at the sources, writes nothing
// node knowledge/update.mjs --accept <id> ...   takes over these sources
import { createHash } from 'node:crypto'
import { readFile, writeFile } from 'node:fs/promises'

const here = (name) => new URL(name, import.meta.url)
const json = async (name) => JSON.parse(await readFile(here(name), 'utf8'))
const sha = (data) => createHash('sha256').update(data).digest('hex')

async function get(url) {
  const res = await fetch(url, { headers: { 'User-Agent': 'node' }, signal: AbortSignal.timeout(60_000) })
  if (!res.ok) throw new Error(`${res.status} ${url}`)
  return res
}

// citizenfx/fivem ext/natives/codegen_out_lua.lua:13
const luaName = (name) =>
  name.toLowerCase().replaceAll('0x', 'n_0x').replace(/_([a-z])/g, (_, c) => c.toUpperCase()).replace(/[a-zA-Z]/, (c) => c.toUpperCase())

/** `"GetEntityCoords": "client Vector3 Entity BOOL"`: side, result, parameters. */
function natives(list, cfx) {
  const out = {}
  for (const source of [list, cfx]) {
    for (const [hash, n] of Object.values(source).flatMap(Object.entries)) {
      const side = n.apiset ?? 'client'
      const types = [n.results || 'void', ...n.params.map((p) => p.type)].map((t) => t.replaceAll(' ', ''))
      for (const name of [n.name || hash, ...(n.aliases ?? [])].map(luaName)) {
        const known = out[name]?.split(' ')
        out[name] = known ? [known[0] === side ? side : 'shared', ...known.slice(1)].join(' ') : [side, ...types].join(' ')
      }
    }
  }
  return Object.fromEntries(Object.entries(out).sort(([a], [b]) => (a < b ? -1 : 1)))
}

function differences(old, now) {
  const all = [...new Set([...Object.keys(old), ...Object.keys(now)])].filter((k) => old[k] !== now[k])
  const line = (k) => (!(k in old) ? `+ ${k}: ${now[k]}` : !(k in now) ? `- ${k}` : `~ ${k}: ${old[k]} -> ${now[k]}`)
  return [...all.slice(0, 40).map(line), ...(all.length > 40 ? [`… and ${all.length - 40} more`] : [])]
}

async function look(s) {
  if (!s.repo) {
    const res = await get(s.url)
    const data = Buffer.from(await res.arrayBuffer())
    const date = new Date(res.headers.get('last-modified') ?? Date.now()).toISOString().slice(0, 10)
    return { hash: sha(data), version: date, data: JSON.parse(data) }
  }
  const api = `https://api.github.com/repos/${s.repo}`
  const found = await (await get(`${api}/contents/${s.path.split('/').map(encodeURIComponent).join('/')}`)).json()
  const hash = Array.isArray(found) ? sha(found.map((f) => `${f.name} ${f.sha}`).join('\n')) : found.sha
  if (hash === s.hash) return { hash, version: s.version }
  const [commit] = await (await get(`${api}/commits?per_page=1&path=${encodeURIComponent(s.path)}`)).json()
  return { hash, version: commit.sha, repo: commit.html_url.match(/github\.com\/([^/]+\/[^/]+)/)[1] }
}

const args = process.argv.slice(2)
const accept = args.slice(1)
const sources = await json('sources.json')
if (args.length && (args[0] !== '--accept' || !accept.length || accept.some((id) => !sources.some((s) => s.id === id)))) {
  throw new Error(`usage: --accept <id> ..., one of ${sources.map((s) => s.id).join(', ')}`)
}

const raw = {}
let open = 0
for (const s of sources) {
  const now = await look(s).catch((e) => ({ error: e.message }))
  if (now.error) {
    console.log(`${s.id}: not reachable, ${now.error}`)
    open++
    continue
  }
  if (now.hash !== s.hash) {
    console.log(`${s.id}: changed, ${s.version} -> ${now.version}`)
    if (now.repo && now.repo !== s.repo) console.log(`  the repository is now ${now.repo}`)
    if (s.repo) console.log(`  https://github.com/${now.repo}/compare/${s.version}...${now.version}`)
    if (!accept.includes(s.id)) open++
  }
  if (accept.includes(s.id)) Object.assign(s, { version: now.version, hash: now.hash, checked: new Date().toISOString().slice(0, 10) }, now.repo && { repo: now.repo })
  if (now.data) raw[s.id] = { list: now.data, taken: s.hash === now.hash }
}
if (raw.natives && raw.natives_cfx) {
  const now = natives(raw.natives.list, raw.natives_cfx.list)
  const changes = differences(await json('natives.json').catch(() => ({})), now)
  if (changes.length) console.log(['natives.json:', ...changes].join('\n  '))
  if (accept.length && raw.natives.taken && raw.natives_cfx.taken) await writeFile(here('natives.json'), JSON.stringify(now).replaceAll('","', '",\n"') + '\n')
}
if (accept.length) await writeFile(here('sources.json'), JSON.stringify(sources, null, 2) + '\n')
console.log(open ? `${open} open. Read the changes, then: node knowledge/update.mjs --accept <id>` : 'Nothing left to look at.')
