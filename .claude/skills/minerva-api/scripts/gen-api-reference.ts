#!/usr/bin/env bun
// Regenerates the minerva-api skill's reference files and the endpoint index
// inside SKILL.md from the OpenAPI document. The OpenAPI doc is the source of
// truth; this script only reformats it, never invents details.
//
// Usage:
//   bun scripts/gen-api-reference.ts [source] [--check]
//     source   URL or local file path (default http://localhost:3010/api-docs/openapi.json)
//     --check  regenerate in memory and exit non-zero if committed files differ
//
// No dependencies beyond Bun itself.

import { readFileSync, writeFileSync, readdirSync, mkdirSync } from 'node:fs';
import { join } from 'node:path';

const SKILL_DIR = join(import.meta.dir, '..');
const REFS_DIR = join(SKILL_DIR, 'references');
const SKILL_MD = join(SKILL_DIR, 'SKILL.md');
const DEFAULT_SOURCE = 'http://localhost:3010/api-docs/openapi.json';
const BEGIN_MARKER = '<!-- BEGIN GENERATED INDEX -->';
const END_MARKER = '<!-- END GENERATED INDEX -->';

type Schema = any;
interface Operation {
  method: string; // GET, POST, ...
  path: string;
  tag: string;
  op: any;
}

// ---------------------------------------------------------------- loading

async function loadDoc(source: string): Promise<any> {
  if (source.startsWith('http://') || source.startsWith('https://')) {
    const res = await fetch(source);
    if (!res.ok) throw new Error(`failed to fetch ${source}: HTTP ${res.status}`);
    return await res.json();
  }
  return JSON.parse(readFileSync(source, 'utf8'));
}

// ------------------------------------------------------------- rendering

function squash(text: string | undefined): string {
  return (text ?? '').replace(/\s+/g, ' ').trim();
}

function cell(text: string): string {
  return squash(text).replace(/\|/g, '\\|');
}

/** GitHub-style heading anchor for `METHOD /path`. */
function slug(s: string): string {
  return s
    .toLowerCase()
    .replace(/\{(\w+)\}/g, '$1')
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '');
}

function refName(ref: string): string {
  return ref.split('/').pop() ?? ref;
}

/** Resolve a `#/components/schemas/X` reference against the document. */
function resolve(doc: any, schema: Schema): Schema | null {
  if (!schema || typeof schema !== 'object') return null;
  if (schema.$ref) return doc.components?.schemas?.[refName(schema.$ref)] ?? null;
  return schema;
}

/** True when the schema (or a oneOf member besides the ref) allows null. */
function isNullable(schema: Schema): boolean {
  if (!schema) return false;
  if (Array.isArray(schema.type) && schema.type.includes('null')) return true;
  if (Array.isArray(schema.oneOf)) {
    const nonNull = schema.oneOf.filter((m: Schema) => m !== null && m.type !== 'null');
    return schema.oneOf.length > nonNull.length || isNullable(nonNull[0]);
  }
  return false;
}

/** The non-null branch of a oneOf, or the schema itself. */
function unwrap(schema: Schema): Schema {
  if (Array.isArray(schema?.oneOf)) {
    const m = schema.oneOf.find((x: Schema) => x !== null && x.type !== 'null');
    return m ?? schema;
  }
  return schema;
}

/** Compact type string for a schema, e.g. `string | null`, `uuid`, `TaskResponse[]`. */
function typeOf(doc: any, schema: Schema): string {
  const s = unwrap(schema);
  let base: string;
  if (s.$ref) {
    const target = resolve(doc, s);
    base = target?.enum ? target.enum.join(' | ') : refName(s.$ref);
  } else if (Array.isArray(s.enum)) {
    base = s.enum.join(' | ');
  } else if (s.type === 'array') {
    base = `${typeOf(doc, s.items)}[]`;
  } else if (s.type === 'object' || s.properties) {
    base = 'object';
  } else if (Array.isArray(s.type)) {
    base = s.type.filter((t: string) => t !== 'null').join(' | ') || 'null';
  } else {
    base = s.format === 'uuid' ? 'uuid' : s.format === 'date-time' ? 'datetime' : s.format === 'date' ? 'date (YYYY-MM-DD)' : (s.type ?? 'value');
  }
  return isNullable(schema) && !base.endsWith('| null') ? `${base} | null` : base;
}

/**
 * Render an object schema's fields as indented bullets, resolving $refs
 * inline. `chain` guards against (unexpected) recursive schemas.
 */
function renderFields(doc: any, schema: Schema, indent: string, chain: Set<string>): string[] {
  const lines: string[] = [];
  const s = unwrap(schema);
  if (!s || !s.properties) return lines;
  const required: string[] = s.required ?? [];
  for (const [name, raw] of Object.entries<any>(s.properties)) {
    const prop = raw;
    const target = prop.$ref ? resolve(doc, prop) : null;
    const inChain = prop.$ref ? chain.has(refName(prop.$ref)) : false;
    const enumVals = target?.enum ?? (prop && !prop.$ref ? prop.enum : undefined);
    let type: string;
    if (enumVals) {
      type = 'one of ' + enumVals.map((v: string) => '`' + v + '`').join(', ');
    } else if (inChain) {
      type = refName(prop.$ref);
    } else {
      type = typeOf(doc, prop);
    }
    const desc = squash(prop.description ?? target?.description);
    const req = required.includes(name) ? ' *(required)*' : '';
    lines.push(`${indent}- \`${name}\` — ${type}${req}${desc ? ` — ${desc}` : ''}`);
    if (!inChain && !enumVals) {
      const base: Schema | null = prop.$ref ? target : unwrap(prop);
      let expand: Schema | null = null;
      let extraChain: string[] = [];
      if (base?.properties) {
        expand = base;
        if (prop.$ref) extraChain = [refName(prop.$ref)];
      } else if (base?.$ref) {
        const t = resolve(doc, base);
        if (t?.properties) {
          expand = t;
          extraChain = [refName(base.$ref)];
        }
      } else if (base?.items) {
        const it: Schema = resolve(doc, base.items) ?? base.items;
        if (it.properties) expand = it;
        else if (it.$ref) {
          const t = resolve(doc, it);
          if (t?.properties) {
            expand = t;
            extraChain = [refName(it.$ref)];
          }
        }
      }
      if (expand && !extraChain.some((r) => chain.has(r))) {
        lines.push(...renderFields(doc, expand, indent + '  ', new Set([...chain, ...extraChain])));
      }
    }
  }
  return lines;
}

/** Render a full schema (response body / request body) as bullet lines. */
function renderSchema(doc: any, schema: Schema): string[] {
  if (schema?.$ref && refName(schema.$ref) === 'ApiError') {
    return ['- standard error envelope: `{"error": {"code", "message"}}`'];
  }
  const s = unwrap(resolve(doc, schema) ?? schema);
  if (!s) return [];
  if (s.type === 'array' || s.items) {
    const item = resolve(doc, s.items) ?? s.items;
    const lines = [`- array of ${typeOf(doc, s.items)}`];
    if (item?.properties) lines.push(...renderFields(doc, item, '  ', new Set()));
    else if (item?.$ref) {
      const t = resolve(doc, item);
      if (t?.properties) lines.push(...renderFields(doc, t, '  ', new Set([refName(item.$ref)])));
    }
    return lines;
  }
  if (s.properties) return renderFields(doc, s, '', new Set());
  return [`- ${typeOf(doc, s)}`];
}

// ------------------------------------------------------- role derivation

/**
 * The OpenAPI security requirement is just `session_cookie` for every
 * protected operation; the actual role lives in the description text. Derive
 * a short label from it (phrases verified against interface/src/access.rs).
 */
function roleOf(op: any): string {
  if (!op.security) return 'public';
  const text = squash(`${op.description ?? ''} ${op.summary ?? ''}`);
  if (/requires the admin role/i.test(text)) return 'Admin';
  if (/staff or admin/i.test(text)) return 'Staff or Admin';
  return 'any signed-in user';
}

// ------------------------------------------------------- document walk

function collectOperations(doc: any): Operation[] {
  const ops: Operation[] = [];
  for (const [path, item] of Object.entries<any>(doc.paths)) {
    for (const method of ['get', 'post', 'put', 'patch', 'delete']) {
      if (item[method]) {
        ops.push({ method: method.toUpperCase(), path, tag: item[method].tags?.[0] ?? 'untagged', op: item[method] });
      }
    }
  }
  const METHOD_ORDER = { GET: 0, POST: 1, PUT: 2, PATCH: 3, DELETE: 4 };
  return ops.sort((a, b) => a.path.localeCompare(b.path) || METHOD_ORDER[a.method] - METHOD_ORDER[b.method]);
}

function tagDescription(doc: any, tag: string): string {
  return squash(doc.tags?.find((t: any) => t.name === tag)?.description ?? '');
}

function renderOperation(doc: any, op: Operation): string {
  const o = op.op;
  const lines: string[] = [];
  lines.push(`## ${op.method} \`${op.path}\``);
  lines.push('');
  if (o.summary) lines.push(`**${squash(o.summary)}.**`);
  lines.push(`**Role:** ${roleOf(o)}${o.security ? '' : ' (no session required)'}`);
  lines.push('');
  if (o.description) {
    lines.push(squash(o.description));
    lines.push('');
  }
  const params = o.parameters ?? [];
  if (params.length) {
    lines.push('### Parameters');
    lines.push('');
    lines.push('| name | in | type | required | description |');
    lines.push('|---|---|---|---|---|');
    for (const p of params) {
      lines.push(
        `| \`${p.name}\` | ${p.in} | ${cell(typeOf(doc, p.schema))} | ${p.required ? 'yes' : 'no'} | ${cell(p.description)} |`,
      );
    }
    lines.push('');
  }
  const body = o.requestBody?.content?.['application/json']?.schema;
  if (body) {
    lines.push('### Request body');
    lines.push('');
    const name = body.$ref ? refName(body.$ref) : null;
    lines.push(name ? `Schema \`${name}\`${o.requestBody.required === false ? ' (optional)' : ' (required)'}:` : 'Schema:');
    lines.push(...renderSchema(doc, body));
    lines.push('');
  }
  const responses = Object.entries<any>(o.responses ?? {});
  if (responses.length) {
    lines.push('### Responses');
    lines.push('');
    for (const [code, resp] of responses.sort((a, b) => Number(a[0]) - Number(b[0]))) {
      lines.push(`**${code}** — ${squash(resp.description) || '(no description)'}`);
      const schema = resp.content?.['application/json']?.schema;
      if (schema) lines.push(...renderSchema(doc, schema).map((l) => `  ${l}`));
      lines.push('');
    }
  }
  return lines.join('\n');
}

function renderTagFile(doc: any, tag: string, ops: Operation[]): string {
  const title = tag.replace(/-/g, ' ').replace(/^\w/, (c) => c.toUpperCase());
  const lines: string[] = [];
  lines.push('<!-- GENERATED by scripts/gen-api-reference.ts from the OpenAPI document — do not edit by hand. -->');
  lines.push('');
  lines.push(`# ${title} API reference`);
  lines.push('');
  if (tagDescription(doc, tag)) {
    lines.push(`> ${tagDescription(doc, tag)}`);
    lines.push('');
  }
  for (const op of ops) lines.push(renderOperation(doc, op));
  return lines.join('\n').replace(/\n{3,}/g, '\n\n') + '\n';
}

function renderIndex(ops: Operation[]): string {
  const lines: string[] = [];
  lines.push('| Method | Path | Role | Purpose | Reference |');
  lines.push('|---|---|---|---|---|');
  for (const op of ops) {
    const anchor = slug(`${op.method} ${op.path}`);
    lines.push(
      `| ${op.method} | \`${op.path}\` | ${roleOf(op.op)} | ${cell(op.op.summary ?? '')} | [${op.tag}](references/${op.tag}.md#${anchor}) |`,
    );
  }
  return lines.join('\n');
}

// ------------------------------------------------------------ assertions

function assertComplete(doc: any, files: Map<string, string>, index: string): void {
  const ops = collectOperations(doc);
  const debugOps = ops.filter((o) => o.path.startsWith('/debug'));
  if (debugOps.length) fail(`/debug operations present in the document: ${debugOps.map((o) => `${o.method} ${o.path}`).join(', ')}`);

  // Every operation heading appears exactly once across the reference files.
  const seen = new Map<string, number>();
  for (const o of ops) {
    const heading = `## ${o.method} \`${o.path}\``;
    let count = 0;
    for (const content of files.values()) count += content.split(heading).length - 1;
    seen.set(`${o.method} ${o.path}`, count);
  }
  const bad = [...seen.entries()].filter(([, n]) => n !== 1);
  if (bad.length) fail(`operations not appearing exactly once: ${bad.map(([k, n]) => `${k} (${n}x)`).join(', ')}`);

  // The index has one row per operation.
  const rows = index.split('\n').filter((l) => l.startsWith('| ') && !l.startsWith('| Method') && !l.startsWith('|---'));
  if (rows.length !== ops.length) fail(`index has ${rows.length} rows but the document has ${ops.length} operations`);

  console.log(`${ops.length} operations across ${files.size} reference files; index rows: ${rows.length}. All accounted for exactly once.`);
}

function fail(msg: string): never {
  console.error(`generator: ${msg}`);
  process.exit(2);
}

// ------------------------------------------------------------------ main

async function main(): Promise<void> {
  const args = process.argv.slice(2);
  const check = args.includes('--check');
  const source = args.find((a) => !a.startsWith('--')) ?? DEFAULT_SOURCE;

  let doc: any;
  try {
    doc = await loadDoc(source);
  } catch (err) {
    fail(`${(err as Error).message} — is the compose stack running? (docker compose --env-file .env -f deploy/docker-compose.yml up --build)`);
  }

  const ops = collectOperations(doc);
  const byTag = new Map<string, Operation[]>();
  for (const op of ops) byTag.set(op.tag, [...(byTag.get(op.tag) ?? []), op]);

  const files = new Map<string, string>();
  for (const tag of byTag.keys()) files.set(`${tag}.md`, renderTagFile(doc, tag, byTag.get(tag)!));
  const index = renderIndex(ops);

  assertComplete(doc, files, index);

  if (check) {
    let drifted = false;
    for (const [name, content] of [...files.entries()].sort()) {
      const disk = join(REFS_DIR, name);
      let onDisk: string | null = null;
      try {
        onDisk = readFileSync(disk, 'utf8');
      } catch {
        /* missing */
      }
      if (onDisk !== content) {
        drifted = true;
        console.error(`drift: references/${name} ${onDisk === null ? 'is missing' : 'differs from the generated output'}`);
      }
    }
    const diskNames = readdirSync(REFS_DIR).filter((f) => f.endsWith('.md'));
    for (const name of diskNames) {
      if (!files.has(name)) {
        drifted = true;
        console.error(`drift: references/${name} is stale (no longer in the document)`);
      }
    }
    const skill = readFileSync(SKILL_MD, 'utf8');
    const start = skill.indexOf(BEGIN_MARKER);
    const end = skill.indexOf(END_MARKER);
    if (start === -1 || end === -1) {
      drifted = true;
      console.error('drift: SKILL.md is missing the GENERATED INDEX markers');
    } else {
      const region = skill.slice(start + BEGIN_MARKER.length, end).trim();
      if (region !== index.trim()) {
        drifted = true;
        console.error('drift: the SKILL.md index differs from the generated output');
      }
    }
    if (drifted) {
      console.error('run: bun .claude/skills/minerva-api/scripts/gen-api-reference.ts');
      process.exit(1);
    }
    console.log('--check: committed reference files and SKILL.md index are in sync.');
    return;
  }

  mkdirSync(REFS_DIR, { recursive: true });
  for (const [name, content] of [...files.entries()].sort()) writeFileSync(join(REFS_DIR, name), content);

  const skill = readFileSync(SKILL_MD, 'utf8');
  const start = skill.indexOf(BEGIN_MARKER);
  const end = skill.indexOf(END_MARKER);
  if (start === -1 || end === -1) fail('SKILL.md is missing the GENERATED INDEX markers; refusing to modify it');
  const next = `${skill.slice(0, start + BEGIN_MARKER.length)}\n\n${index}\n${skill.slice(end)}`;
  writeFileSync(SKILL_MD, next);
  console.log(`wrote ${files.size} reference files and the SKILL.md index (source: ${source}).`);
}

main();
