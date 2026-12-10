import crypto from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { createRequire } from 'node:module';
import { pathToFileURL } from 'node:url';

const configPath = process.argv[2];
if (!configPath) throw new Error('usage: legacy-payload-materializer.mjs <config.json>');
const config = JSON.parse(fs.readFileSync(configPath, 'utf8'));
const sourceRoot = path.resolve(config.sourceRoot);
const outputParent = path.resolve(config.outputParent);
const requestedEntries = [...new Set(config.entries || [])].sort();
const materializerVersion = 7;

// Every filesystem read that decides the generation key is recorded so the
// launcher can skip this script while none of them changed. Paths below the
// output parent are generation outputs, not inputs; the TypeScript version
// they contribute is recorded explicitly.
const inputs = { files: new Map(), absent: new Set() };
let recordingInputs = true;
const fsRead = {
  existsSync: fs.existsSync,
  statSync: fs.statSync,
  readFileSync: fs.readFileSync,
  readdirSync: fs.readdirSync,
};
function recordInput(target) {
  if (!recordingInputs || typeof target !== 'string') return;
  const absolute = path.resolve(target);
  if (absolute === outputParent || absolute.startsWith(outputParent + path.sep)) return;
  if (inputs.files.has(absolute) || inputs.absent.has(absolute)) return;
  let stat;
  try {
    stat = fsRead.statSync(absolute, { bigint: true });
  } catch {
    // A missing or unreadable path is an absent probe: it must stay absent.
    inputs.absent.add(absolute);
    return;
  }
  inputs.files.set(absolute, [String(stat.size), String(stat.mtimeNs), String(stat.ctimeNs), String(stat.ino)]);
}
for (const name of Object.keys(fsRead)) {
  fs[name] = (target, ...rest) => {
    recordInput(target);
    return fsRead[name](target, ...rest);
  };
}
function recordTypescriptManifest() {
  const manifest = path.join(outputParent, '.build-tools/node_modules/typescript/package.json');
  const stat = fsRead.statSync(manifest, { bigint: true });
  inputs.files.set(manifest, [String(stat.size), String(stat.mtimeNs), String(stat.ctimeNs), String(stat.ino)]);
}
function writeInputs(key) {
  const record = {
    version: 1,
    config,
    key,
    files: [...inputs.files.entries()].sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0)),
    absent: [...inputs.absent].sort(),
  };
  const target = path.join(outputParent, '.dsh-payload-inputs.json');
  const staging = `${target}.${process.pid}.tmp`;
  fs.writeFileSync(staging, JSON.stringify(record));
  fs.renameSync(staging, target);
}

function packageRoot(specifier) {
  const parts = specifier.split('/');
  return specifier.startsWith('@') ? parts.slice(0, 2).join('/') : parts[0];
}

function readJson(file) {
  return JSON.parse(fs.readFileSync(file, 'utf8'));
}

function inventoryWorkspacePackages() {
  const packages = new Map();
  const addManifest = (file) => {
    try {
      const manifest = readJson(file);
      if (manifest?.name && !packages.has(manifest.name)) {
        packages.set(manifest.name, {
          name: manifest.name,
          dir: path.dirname(file),
          rel: path.relative(sourceRoot, path.dirname(file)),
          manifest,
        });
      }
    } catch {}
  };
  const scan = (base, depth) => {
    const absolute = path.join(sourceRoot, base);
    if (!fs.existsSync(absolute)) return;
    if (depth === 0) {
      const file = path.join(absolute, 'package.json');
      if (fs.existsSync(file)) addManifest(file);
      return;
    }
    for (const entry of fs.readdirSync(absolute, { withFileTypes: true })) {
      if (!entry.isDirectory() || entry.name.startsWith('.') || entry.name === 'node_modules') continue;
      scan(path.join(base, entry.name), depth - 1);
    }
  };
  scan('packages', 2);
  scan('vendor', 1);
  scan('apps', 1);
  scan('native/system/packages', 1);
  return packages;
}

const workspacePackages = inventoryWorkspacePackages();

function exportTarget(value) {
  if (typeof value === 'string') return value;
  if (!value || typeof value !== 'object' || Array.isArray(value)) return undefined;
  for (const key of ['node', 'import', 'default']) {
    const found = exportTarget(value[key]);
    if (found) return found;
  }
  return undefined;
}

function sourceCandidates(packageDir, target) {
  const normalized = target.replace(/^\.\//, '');
  const candidates = [];
  const add = (candidate) => {
    if (!candidates.includes(candidate)) candidates.push(candidate);
  };
  if (normalized.startsWith('lib/')) {
    const withoutLib = normalized.slice(4).replace(/\.mjs$/, '.ts').replace(/\.js$/, '.ts');
    add(path.join(packageDir, 'src', withoutLib));
  } else if (normalized.startsWith('src/')) {
    add(path.join(packageDir, normalized));
  }
  return candidates;
}

function resolveExisting(candidates) {
  for (const candidate of candidates) {
    if (fs.existsSync(candidate) && fs.statSync(candidate).isFile()) return candidate;
    for (const extension of ['.ts', '.tsx']) {
      if (fs.existsSync(candidate + extension)) return candidate + extension;
    }
    for (const extension of ['.ts', '.tsx']) {
      const index = path.join(candidate, `index${extension}`);
      if (fs.existsSync(index)) return index;
    }
  }
  return undefined;
}

function resolvePackageSource(specifier) {
  const root = packageRoot(specifier);
  const pkg = workspacePackages.get(root);
  if (!pkg) return undefined;
  const subpath = specifier === root ? '.' : `.${specifier.slice(root.length)}`;
  const candidates = [];
  const exportsField = pkg.manifest.exports;
  if (exportsField && typeof exportsField === 'object' && !Array.isArray(exportsField)) {
    const target = exportTarget(exportsField[subpath]);
    if (target) candidates.push(...sourceCandidates(pkg.dir, target));
  }
  if (subpath === '.') {
    if (typeof pkg.manifest.main === 'string') candidates.push(...sourceCandidates(pkg.dir, pkg.manifest.main));
    candidates.push(path.join(pkg.dir, 'src/index.ts'), path.join(pkg.dir, 'src/index.tsx'));
  } else {
    const relative = subpath.slice(2);
    candidates.push(
      path.join(pkg.dir, 'src', `${relative}.ts`),
      path.join(pkg.dir, 'src', `${relative}.tsx`),
      path.join(pkg.dir, 'src', relative, 'index.ts'),
      path.join(pkg.dir, 'src', relative, 'index.tsx'),
    );
  }
  const file = resolveExisting(candidates);
  return file ? { pkg, file } : undefined;
}

function resolveRelativeSource(importer, specifier) {
  const base = path.resolve(path.dirname(importer), specifier);
  const candidates = [base];
  if (base.endsWith('.js')) candidates.push(`${base.slice(0, -3)}.ts`);
  if (base.endsWith('.mjs')) candidates.push(`${base.slice(0, -4)}.ts`);
  return resolveExisting(candidates);
}

function ensureTypescript() {
  const toolsDir = path.join(outputParent, '.build-tools');
  const moduleDir = path.join(toolsDir, 'node_modules/typescript');
  if (!fs.existsSync(path.join(moduleDir, 'package.json'))) {
    fs.mkdirSync(toolsDir, { recursive: true });
    fs.writeFileSync(path.join(toolsDir, 'package.json'), JSON.stringify({ private: true, type: 'module' }));
    const rootManifest = readJson(path.join(sourceRoot, 'package.json'));
    const typescriptSpec = lockedVersion('.', 'typescript') || rootManifest.devDependencies?.typescript || rootManifest.dependencies?.typescript || '6.0.3';
    const npm = process.env.DSH_NPM_EXECUTABLE || 'npm';
    run(npm, ['install', '--omit=dev', '--ignore-scripts', '--no-audit', '--no-fund', `typescript@${typescriptSpec}`], { cwd: toolsDir });
  }
  return createRequire(import.meta.url)(moduleDir);
}

fs.mkdirSync(outputParent, { recursive: true });
const ts = ensureTypescript();

function moduleSpecifiers(text, file) {
  const source = ts.createSourceFile(
    file,
    text,
    ts.ScriptTarget.ES2024,
    true,
    file.endsWith('.tsx') ? ts.ScriptKind.TSX : ts.ScriptKind.TS,
  );
  const specs = [];
  const push = (node) => {
    if (node && (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node))) specs.push(node.text);
  };
  const visit = (node) => {
    if (ts.isImportDeclaration(node)) {
      if (!node.importClause?.isTypeOnly) push(node.moduleSpecifier);
    } else if (ts.isExportDeclaration(node)) {
      if (!node.isTypeOnly) push(node.moduleSpecifier);
    } else if (ts.isCallExpression(node)) {
      const first = node.arguments[0];
      if (node.expression.kind === ts.SyntaxKind.ImportKeyword) push(first);
      if (ts.isIdentifier(node.expression) && node.expression.text === 'require') push(first);
    }
    ts.forEachChild(node, visit);
  };
  visit(source);
  return specs;
}

const scannedFiles = new Set();
const neededPackages = new Map();
const externalDependencies = new Map();
const workerEntryRewrites = new Map();
const missing = [];

function noteExternal(specifier, importerPackage) {
  const root = packageRoot(specifier);
  if (!externalDependencies.has(root)) externalDependencies.set(root, new Set());
  if (importerPackage) externalDependencies.get(root).add(importerPackage.rel);
}

function packageForFile(file) {
  let best;
  for (const pkg of workspacePackages.values()) {
    const prefix = pkg.dir + path.sep;
    if (file.startsWith(prefix) && (!best || pkg.dir.length > best.dir.length)) best = pkg;
  }
  return best;
}

function scanFile(file) {
  const normalized = path.normalize(file);
  if (scannedFiles.has(normalized)) return;
  if (!normalized.startsWith(sourceRoot + path.sep) || !fs.existsSync(normalized)) return;
  scannedFiles.add(normalized);
  const importerPackage = packageForFile(normalized);
  if (importerPackage) neededPackages.set(importerPackage.name, importerPackage);
  let text;
  try {
    text = fs.readFileSync(normalized, 'utf8');
  } catch {
    return;
  }
  for (const specifier of moduleSpecifiers(text, normalized)) {
    if (specifier.startsWith('node:') || specifier.startsWith('data:')) continue;
    if (specifier.startsWith('./') || specifier.startsWith('../')) {
      const resolved = resolveRelativeSource(normalized, specifier);
      if (resolved) scanFile(resolved);
      continue;
    }
    const root = packageRoot(specifier);
    if (workspacePackages.has(root)) {
      const resolved = resolvePackageSource(specifier);
      if (resolved) {
        neededPackages.set(root, resolved.pkg);
        scanFile(resolved.file);
      } else {
        missing.push(`${specifier} imported from ${normalized}`);
      }
    } else {
      noteExternal(specifier, importerPackage);
    }
  }
  for (const match of text.matchAll(/new URL\((['"])(\.\.?\/[^'"]*worker(?:\/entry)?\.ts)\1, import\.meta\.url\)/g)) {
    const sourceSpecifier = match[2];
    const resolved = resolveRelativeSource(normalized, sourceSpecifier);
    if (!resolved) continue;
    scanFile(resolved);
    const transpiledSpecifier = sourceSpecifier.replace(/\.ts$/, '.js');
    const hasBuiltWorkerEntry = text.includes("new URL('./worker.js'") || text.includes('new URL("./worker.js"');
    if (hasBuiltWorkerEntry && transpiledSpecifier !== './worker.js') {
      workerEntryRewrites.set(normalized, transpiledSpecifier);
    }
  }
}

for (const entry of requestedEntries) {
  const resolved = resolvePackageSource(entry);
  if (resolved) {
    neededPackages.set(resolved.pkg.name, resolved.pkg);
    scanFile(resolved.file);
  } else if (!workspacePackages.has(packageRoot(entry))) {
    missing.push(`${entry}: not a workspace package`);
  } else {
    missing.push(`${entry}: no source entrypoint`);
  }
}

function packageDependencyNames(pkg) {
  return [
    ...Object.keys(pkg.manifest.dependencies ?? {}),
    ...Object.keys(pkg.manifest.peerDependencies ?? {}),
    ...Object.keys(pkg.manifest.optionalDependencies ?? {}),
  ];
}

// Mirror the oracle installation dependency closure in source checkouts. Peer
// dependencies are part of that closure because service packages are often
// peers of implementations while remaining direct imports of out-of-tree
// plugins. Binary-only workspace packages may have no TypeScript entrypoint;
// they are still copied into the payload, but there is no module graph to scan.
function scanInstallationDependencyClosure() {
  const installationName = config.installationPackage || '@deepseek-ai/dsh';
  const installation = workspacePackages.get(installationName);
  if (!installation) return;
  const queued = [installation];
  const visited = new Set([installation.name]);
  while (queued.length) {
    const pkg = queued.shift();
    for (const dependency of packageDependencyNames(pkg)) {
      const dependencyPackage = workspacePackages.get(dependency);
      if (!dependencyPackage) {
        noteExternal(dependency, pkg);
        continue;
      }
      if (visited.has(dependency)) continue;
      visited.add(dependency);
      neededPackages.set(dependency, dependencyPackage);
      queued.push(dependencyPackage);
      const resolved = resolvePackageSource(dependency);
      if (resolved) scanFile(resolved.file);
    }
  }
}

scanInstallationDependencyClosure();

function lockedVersion(importerRel, dependency) {
  const lockPath = path.join(sourceRoot, 'pnpm-lock.yaml');
  if (!fs.existsSync(lockPath)) return undefined;
  const lock = fs.readFileSync(lockPath, 'utf8');
  const importerMarker = `\n  ${importerRel}:\n`;
  const importerIndex = lock.indexOf(importerMarker);
  if (importerIndex < 0) return undefined;
  const rest = lock.slice(importerIndex + importerMarker.length);
  const nextImporter = rest.search(/\n  [^\s]/);
  const section = nextImporter >= 0 ? rest.slice(0, nextImporter) : rest;
  const quoted = dependency.includes('/') || dependency.includes('@') ? `'${dependency}'` : dependency;
  const escaped = quoted.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const match = section.match(new RegExp(`\\n      ${escaped}:\\n        specifier: [^\\n]+\\n        version: ([^\\n]+)`));
  if (!match) return undefined;
  return match[1].trim().replace(/\(.*\)$/, '');
}

function manifestSpec(pkg, dependency) {
  for (const section of ['dependencies', 'peerDependencies', 'optionalDependencies']) {
    const value = pkg?.manifest?.[section]?.[dependency];
    if (typeof value === 'string') return value;
  }
  return undefined;
}

const externalInstalls = new Map();
for (const [dependency, importers] of externalDependencies) {
  let version;
  let spec;
  for (const importerRel of importers) {
    version = lockedVersion(importerRel, dependency);
    if (version) break;
    const pkg = [...workspacePackages.values()].find((candidate) => candidate.rel === importerRel);
    spec ||= manifestSpec(pkg, dependency);
  }
  externalInstalls.set(dependency, version || spec || 'latest');
}

function clientBundleTargets(pkg) {
  if (!pkg.manifest.dsh || typeof pkg.manifest.dsh !== 'object' || pkg.manifest.dsh.client === undefined) return [];
  const exportsField = pkg.manifest.exports;
  if (!exportsField || typeof exportsField !== 'object' || Array.isArray(exportsField)) return [];
  const targets = new Set();
  const collect = (value) => {
    if (typeof value === 'string') { if (value.startsWith('./lib/') && value.endsWith('.js')) targets.add(value.slice(2)); return; }
    if (value && typeof value === 'object') for (const nested of Object.values(value)) collect(nested);
  };
  collect(exportsField['./client']);
  return [...targets];
}

function clientBundleArtifactFiles(pkg) {
  const files = new Set(clientBundleTargets(pkg));
  const queue = [...files];
  while (queue.length) {
    const current = queue.shift();
    const source = path.join(pkg.dir, current);
    if (!fs.existsSync(source)) continue;
    const text = fs.readFileSync(source, 'utf8');
    for (const match of text.matchAll(/['"](\.\/[^'"]+\.js)['"]/g)) {
      const resolved = path.posix.normalize(path.posix.join(path.posix.dirname(current), match[1]));
      if (!files.has(resolved)) {
        files.add(resolved);
        queue.push(resolved);
      }
    }
  }
  return [...files].sort();
}

function hashInputs() {
  const hash = crypto.createHash('sha256');
  hash.update(String(materializerVersion));
  hash.update(ts.version);
  hash.update(sourceRoot);
  for (const entry of requestedEntries) hash.update(`entry\0${entry}\0`);
  for (const file of [...scannedFiles].sort()) {
    hash.update(path.relative(sourceRoot, file));
    hash.update(fs.readFileSync(file));
  }
  for (const name of [...neededPackages.keys()].sort()) {
    const pkg = neededPackages.get(name);
    hash.update(`manifest\0${name}\0`);
    hash.update(fs.readFileSync(path.join(pkg.dir, 'package.json')));
    for (const target of clientBundleArtifactFiles(pkg)) {
      hash.update(`client\0${name}\0${target}\0`);
      const file = path.join(pkg.dir, target);
      hash.update(fs.existsSync(file) ? fs.readFileSync(file) : 'missing');
    }
  }
  for (const [dep, version] of [...externalInstalls.entries()].sort()) hash.update(`external\0${dep}\0${version}\0`);
  return hash.digest('hex').slice(0, 24);
}

const generationKey = hashInputs();
recordingInputs = false;
recordTypescriptManifest();
const outDir = path.join(outputParent, generationKey);
const markerPath = path.join(outDir, '.dsh-payload-complete.json');
if (fs.existsSync(markerPath)) {
  const existing = JSON.parse(fs.readFileSync(markerPath, 'utf8'));
  writeInputs(generationKey);
  await new Promise((resolve) => process.stdout.write(`${JSON.stringify({ ...existing, cached: true })}\n`, resolve));
  process.exit(0);
}

const tmpDir = fs.mkdtempSync(path.join(outputParent, `.tmp-${process.pid}-`));

function run(command, args, options = {}) {
  const result = spawnSync(command, args, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'], ...options });
  if (result.error) throw result.error;
  if (result.status !== 0) {
    throw new Error(`${command} ${args.join(' ')} failed (${result.status}): ${result.stderr || result.stdout}`);
  }
  return result;
}

function copyPackageAssets(pkg, destination) {
  fs.copyFileSync(path.join(pkg.dir, 'package.json'), path.join(destination, 'package.json'));
  for (const entry of fs.readdirSync(pkg.dir, { withFileTypes: true })) {
    if (['package.json', 'node_modules', 'lib', 'dist', 'tests', 'src'].includes(entry.name)) continue;
    if (entry.name.startsWith('.') || entry.name.startsWith('tsconfig')) continue;
    const source = path.join(pkg.dir, entry.name);
    const target = path.join(destination, entry.name);
    fs.cpSync(source, target, { recursive: true, dereference: false });
  }
  const sourceSrc = path.join(pkg.dir, 'src');
  if (fs.existsSync(sourceSrc)) {
    fs.cpSync(sourceSrc, path.join(destination, 'src'), {
      recursive: true,
      dereference: false,
      filter: (source) => !source.includes(`${path.sep}node_modules${path.sep}`),
    });
  }
}

try {
  fs.writeFileSync(path.join(tmpDir, 'package.json'), JSON.stringify({ private: true, type: 'module' }));
  const npm = process.env.DSH_NPM_EXECUTABLE || 'npm';
  const installs = [...externalInstalls.entries()].map(([dep, version]) => `${dep}@${version}`);
  if (installs.length) {
    run(npm, ['install', '--omit=dev', '--ignore-scripts', '--no-audit', '--no-fund', ...installs], { cwd: tmpDir });
  }

  const installedPackages = [];
  const installedRoot = path.join(tmpDir, 'node_modules');
  const addInstalledPackage = (dir) => {
    const file = path.join(dir, 'package.json');
    if (!fs.existsSync(file)) return;
    try {
      const manifest = readJson(file);
      if (manifest?.name && !workspacePackages.has(manifest.name)) {
        installedPackages.push({ name: manifest.name, dir, version: manifest.version });
      }
    } catch {}
  };
  if (fs.existsSync(installedRoot)) {
    for (const entry of fs.readdirSync(installedRoot, { withFileTypes: true })) {
      if (!entry.isDirectory() || entry.name.startsWith('.')) continue;
      const dir = path.join(installedRoot, entry.name);
      if (entry.name.startsWith('@')) {
        for (const scoped of fs.readdirSync(dir, { withFileTypes: true })) {
          if (scoped.isDirectory()) addInstalledPackage(path.join(dir, scoped.name));
        }
      } else {
        addInstalledPackage(dir);
      }
    }
  }

  const compiledFiles = [];
  for (const file of [...scannedFiles].sort()) {
    const pkg = packageForFile(file);
    if (!pkg || !/\.tsx?$/.test(file)) continue;
    const relative = path.relative(path.join(pkg.dir, 'src'), file);
    if (relative.startsWith('..')) continue;
    const outputRelative = relative.replace(/\.tsx?$/, '.js');
    let output = ts.transpileModule(fs.readFileSync(file, 'utf8'), {
      fileName: file,
      compilerOptions: {
        target: ts.ScriptTarget.ES2024,
        module: ts.ModuleKind.ESNext,
        moduleResolution: ts.ModuleResolutionKind.Bundler,
        jsx: ts.JsxEmit.ReactJSX,
        esModuleInterop: true,
        verbatimModuleSyntax: false,
        allowImportingTsExtensions: true,
        rewriteRelativeImportExtensions: true,
        sourceMap: false,
      },
    }).outputText
      // Directory-relative roots resolve from the source module, as in a source launch.
      .replace(/new URL\((['"])((?:\.\.\/?)+)\1, import\.meta\.url\)/g,
        (_match, quote, dots) => `new URL(${quote}${dots}${quote}, ${JSON.stringify(pathToFileURL(file).href)})`);
    const workerEntryRewrite = workerEntryRewrites.get(path.normalize(file));
    if (workerEntryRewrite) {
      for (const quote of ['\'', '"']) {
        output = output.replaceAll(
          `new URL(${quote}./worker.js${quote}, import.meta.url)`,
          `new URL(${quote}${workerEntryRewrite}${quote}, import.meta.url)`,
        );
      }
    }
    for (const target of [
      path.join(tmpDir, 'node_modules', ...pkg.name.split('/'), 'lib', outputRelative),
      path.join(tmpDir, 'node_modules', ...pkg.name.split('/'), 'lib/types', outputRelative),
    ]) {
      fs.mkdirSync(path.dirname(target), { recursive: true });
      fs.writeFileSync(target, output);
      compiledFiles.push(path.relative(tmpDir, target));
    }
  }

  const copyAliasedOutput = (pkg, target) => {
    if (typeof target !== 'string' || !target.startsWith('./lib/') || !/\.(mjs|js)$/.test(target)) return;
    const relative = target.slice('./lib/'.length).replace(/\.(mjs|js)$/, '.js');
    const candidates = [relative];
    if (relative.startsWith('types/')) candidates.push(`${relative.slice('types/'.length)}`);
    const destination = path.join(tmpDir, 'node_modules', ...pkg.name.split('/'), target.slice(2));
    for (const candidate of candidates) {
      const source = path.join(tmpDir, 'node_modules', ...pkg.name.split('/'), 'lib', candidate);
      if (fs.existsSync(source) && !fs.existsSync(destination)) {
        fs.mkdirSync(path.dirname(destination), { recursive: true });
        fs.copyFileSync(source, destination);
        break;
      }
    }
  };
  const walkExportTargets = (pkg, value) => {
    if (typeof value === 'string') copyAliasedOutput(pkg, value);
    else if (Array.isArray(value)) for (const item of value) walkExportTargets(pkg, item);
    else if (value && typeof value === 'object') for (const item of Object.values(value)) walkExportTargets(pkg, item);
  };

  // A `dsh.client` package's browser half is the checkout's built bundle
  // (`window.__ModuleLoader__.load` format), which transpiling sources cannot
  // produce; the client-modules registry serves it from the payload.
  const copyBuiltClientBundle = (pkg, destination) => {
    for (const file of clientBundleArtifactFiles(pkg).flatMap(target => [target, `${target}.map`])) {
      const source = path.join(pkg.dir, file);
      if (!fs.existsSync(source)) continue;
      const output = path.join(destination, file);
      fs.mkdirSync(path.dirname(output), { recursive: true });
      fs.copyFileSync(source, output);
    }
    const assets = path.join(pkg.dir, 'lib/assets');
    if (fs.existsSync(assets)) fs.cpSync(assets, path.join(destination, 'lib/assets'), { recursive: true });
  };

  const materializedPackages = [];
  for (const pkg of [...neededPackages.values()].sort((a, b) => a.name.localeCompare(b.name))) {
    const destination = path.join(tmpDir, 'node_modules', ...pkg.name.split('/'));
    fs.mkdirSync(destination, { recursive: true });
    copyPackageAssets(pkg, destination);
    walkExportTargets(pkg, pkg.manifest.exports);
    copyAliasedOutput(pkg, pkg.manifest.module);
    copyBuiltClientBundle(pkg, destination);
    materializedPackages.push({ name: pkg.name, dir: destination, version: pkg.manifest.version });
  }

  const report = {
    key: generationKey,
    root: tmpDir,
    packages: [...materializedPackages, ...installedPackages],
    externals: Object.fromEntries(externalInstalls),
    scannedFiles: scannedFiles.size,
    compiledFiles: compiledFiles.length,
    missing,
  };
  fs.writeFileSync(markerPath.replace(outDir, tmpDir), JSON.stringify(report, null, 2));
  const finalMarker = path.join(tmpDir, '.dsh-payload-complete.json');
  if (!fs.existsSync(finalMarker)) fs.writeFileSync(finalMarker, JSON.stringify(report, null, 2));
  if (fs.existsSync(outDir)) fs.rmSync(outDir, { recursive: true, force: true });
  fs.renameSync(tmpDir, outDir);
  report.root = outDir;
  for (const pkg of report.packages) pkg.dir = pkg.dir.replace(tmpDir, outDir);
  fs.writeFileSync(path.join(outDir, '.dsh-payload-complete.json'), JSON.stringify(report, null, 2));
  writeInputs(generationKey);
  console.log(JSON.stringify(report));
} catch (error) {
  fs.rmSync(tmpDir, { recursive: true, force: true });
  console.error(error?.stack || String(error));
  process.exit(1);
}
