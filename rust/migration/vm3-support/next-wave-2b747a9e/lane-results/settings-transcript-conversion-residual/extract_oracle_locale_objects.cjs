// Extract exported/locale object literals from the TypeScript oracle without executing it.
const ts = require('/Users/devin/repos/deepseek-harness/node_modules/typescript');
const fs = require('fs');
const path = require('path');
const files = process.argv.slice(2);
const sources = new Map();
const variables = new Map();
const imports = new Map();

function unwrap(expr) {
  let out = expr;
  while (ts.isAsExpression(out) || ts.isSatisfiesExpression(out) || ts.isTypeAssertionExpression(out) || ts.isParenthesizedExpression(out)) out = out.expression;
  return out;
}
function keyOf(name, sf) {
  if (ts.isStringLiteral(name) || ts.isNumericLiteral(name)) return name.text;
  return name.getText(sf);
}
function varkey(file, name) { return file + '\0' + name; }

for (const file of files) {
  const text = fs.readFileSync(file, 'utf8');
  const sf = ts.createSourceFile(file, text, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
  sources.set(file, sf);
  const local = new Map();
  const imps = new Map();
  for (const st of sf.statements) {
    if (ts.isImportDeclaration(st) && ts.isStringLiteral(st.moduleSpecifier) && st.importClause?.namedBindings && ts.isNamedImports(st.importClause.namedBindings)) {
      const target = path.resolve(path.dirname(file), st.moduleSpecifier.text);
      for (const spec of st.importClause.namedBindings.elements) {
        imps.set(spec.name.text, { file: target, name: (spec.propertyName || spec.name).text });
      }
    }
    if (!ts.isVariableStatement(st)) continue;
    for (const decl of st.declarationList.declarations) {
      if (!ts.isIdentifier(decl.name) || !decl.initializer) continue;
      local.set(decl.name.text, unwrap(decl.initializer));
    }
  }
  variables.set(file, local);
  imports.set(file, imps);
}

function textOf(expr, file, seen = new Set()) {
  expr = unwrap(expr);
  if (ts.isStringLiteral(expr) || ts.isNoSubstitutionTemplateLiteral(expr)) return expr.text;
  if (ts.isBinaryExpression(expr) && expr.operatorToken.kind === ts.SyntaxKind.PlusToken) {
    const l = textOf(expr.left, file, seen), r = textOf(expr.right, file, seen);
    if (l !== undefined && r !== undefined) return l + r;
  }
  if (ts.isIdentifier(expr)) {
    const init = variables.get(file)?.get(expr.text);
    if (init && !seen.has(varkey(file, expr.text))) {
      seen.add(varkey(file, expr.text));
      return textOf(init, file, seen);
    }
  }
  return undefined;
}

function objectOf(expr, file, seen = new Set()) {
  expr = unwrap(expr);
  if (!ts.isObjectLiteralExpression(expr)) return undefined;
  const sf = sources.get(file);
  const out = {};
  for (const prop of expr.properties) {
    if (ts.isPropertyAssignment(prop)) {
      const val = textOf(prop.initializer, file, new Set(seen));
      if (val !== undefined) out[keyOf(prop.name, sf)] = val;
    } else if (ts.isSpreadAssignment(prop) && ts.isIdentifier(prop.expression)) {
      const name = prop.expression.text;
      let targetFile = file, targetName = name;
      const imported = imports.get(file)?.get(name);
      if (imported) { targetFile = imported.file; targetName = imported.name; }
      const id = varkey(targetFile, targetName);
      if (!seen.has(id)) {
        const init = variables.get(targetFile)?.get(targetName);
        const nested = init && objectOf(init, targetFile, new Set([...seen, id]));
        if (nested) Object.assign(out, nested);
      }
    }
  }
  return out;
}

const result = {};
for (const file of files) {
  result[file] = {};
  for (const [name, init] of variables.get(file) || []) {
    const obj = objectOf(init, file, new Set([varkey(file, name)]));
    if (obj && Object.keys(obj).length) result[file][name] = obj;
  }
}
console.log(JSON.stringify(result, null, 2));
