#!/usr/bin/env python3
"""Generate compact machine-readable final artifacts from the validation scans."""
import csv
import json
from pathlib import Path

artifact = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/pipeline-ir-construct-coverage')
inv = json.loads((artifact / 'construct-inventory.compact.json').read_text())
val = json.loads((artifact / 'validation-ir-analysis.json').read_text())
scan = json.loads((artifact / 'scriptkind-heuristic-scan.json').read_text())
commands = json.loads((artifact / 'validation-command-lines.json').read_text())
counts = inv['counts']
file_meta = {x['file']: x for x in inv['files']}
source = val['sourceConstructs']
ir = val['irStats']

def c(key):
    return counts.get(key, {'occurrences': 0, 'files': 0, 'file_percent': 0, 'examples': []})

def enrich(example):
    if not example:
        return None
    meta = file_meta.get(example['file'], {})
    rel = example['file']
    if meta:
        base = 'oracle'
        absolute = '/Users/devin/repos/deepseek-harness/' + rel
    elif rel.startswith('rust/tools/') or rel.startswith('rust/migration/'):
        base = 'rewrite'
        absolute = '/Users/devin/repos/deepseek-harness-gpui/' + rel
    else:
        base = 'oracle'
        absolute = '/Users/devin/repos/deepseek-harness/' + rel
    return {
        'file': rel,
        'pathBase': base,
        'absolutePath': absolute,
        'line': example.get('line'),
        'kind': example.get('kind'),
        'snippet': example.get('snippet'),
        'detail': example.get('detail', ''),
        'lane': meta.get('lane'),
        'crate': meta.get('crate'),
        'target_scope': meta.get('target_scope'),
    }

def ex(key, index=0):
    arr = c(key).get('examples', [])
    return enrich(arr[index]) if len(arr) > index else None

def vex(key):
    return enrich(val['evidence'].get(key)) if val['evidence'].get(key) else None

def custom_evidence(file, line, kind, snippet, detail=''):
    return enrich({'file': file, 'line': line, 'kind': kind, 'snippet': snippet, 'detail': detail})

rows = [
    {
        'id': 'scriptkind-heuristic-parse-corruption',
        'category': 'extractor coverage gap',
        'construct': 'TypeScript/TSX ScriptKind selection and parse diagnostics',
        'severity': 'critical',
        'global_occurrences': scan['tsFilesMisparsedAsTsxByHeuristic'],
        'global_files': scan['tsFilesMisparsedAsTsxByHeuristic'],
        'global_file_percent': round(100 * scan['tsFilesMisparsedAsTsxByHeuristic'] / inv['denominatorFiles'], 2),
        'validation_source_count': scan['filesWithParseDiagnostics'],
        'validation_ir_structured_count': 0,
        'ir_state': 'corrupt partial AST; diagnostics omitted',
        'raw_text_state': 'partial and sometimes grammatically wrong',
        'evidence': [custom_evidence('packages/shell/tool-bash-persistent/src/index.ts', 405, 'ParseDiagnostic', "const serialized = async <T>(owner: Agent, operation: () => Promise<T>): Promise<T> => {", '58 diagnostics in this file; exports[] empty in generated IR')],
        'impact': '41 .ts files are parsed as TSX merely because strings contain </ or />; 2 files produce 116 diagnostics. In the bash persistent tool the generic arrow is interpreted as JSX and all real exports disappear from file.exports.',
        'recommendation': 'Select ScriptKind strictly from extension and fail extraction on parseDiagnostics.',
    },
    {
        'id': 'variable-statement-kind-alias',
        'category': 'extractor coverage gap',
        'construct': 'VariableStatement kind identity',
        'severity': 'high',
        'global_occurrences': c('variable_statement_top_level')['occurrences'],
        'global_files': c('variable_statement_top_level')['files'],
        'global_file_percent': c('variable_statement_top_level')['file_percent'],
        'validation_source_count': source['variableStatements'],
        'validation_ir_structured_count': 0,
        'ir_state': 'present but mislabeled as FirstStatement',
        'raw_text_state': 'present',
        'evidence': [ex('variable_statement_top_level')],
        'impact': 'ts.SyntaxKind reverse lookup chooses the FirstStatement alias. In the validation IR 132/132 extracted variable statements have kind FirstStatement, not VariableStatement, so consumers keyed on the documented kind miss them.',
        'recommendation': 'Canonicalize aliases, at minimum ts.isVariableStatement(node) -> VariableStatement, before writing IR.',
    },
    {
        'id': 'exported-variable-api-surface',
        'category': 'extractor coverage gap plus skeleton/rendering gap',
        'construct': 'exported const/let/var declarations, including exported arrow values',
        'severity': 'high',
        'global_occurrences': c('exported_variable_declaration_names')['occurrences'],
        'global_files': c('exported_variable_declaration_names')['files'],
        'global_file_percent': c('exported_variable_declaration_names')['file_percent'],
        'validation_source_count': source['exportedVariableNames'],
        'validation_ir_structured_count': 0,
        'ir_state': 'variables structured inside declarations but exports[] contains placeholder FirstStatement',
        'raw_text_state': 'present',
        'evidence': [custom_evidence('packages/client/ui-input-trigger/src/core/menu.ts', 94, 'ArrowFunction', 'export const menuReduce: MenuReduce = (state, ev) => {', 'validation IR exports contain FirstStatement placeholders rather than menuReduce/exactMatch')],
        'impact': '2,986 exported variable names occur in 1,039 files. In validation, 0/32 correct exported variable names appear in exports[]; 26 become FirstStatement placeholders and 6 are omitted after parse corruption. Skeleton emits 0 variable statements.',
        'recommendation': 'Use declarationList names for exports[] and render exported values/functions from VariableStatement.',
    },
    {
        'id': 'reexports-unstructured',
        'category': 'extractor coverage gap',
        'construct': 'export ... from, export *, export * as, type-only re-exports, local export lists',
        'severity': 'critical',
        'global_occurrences': c('export_declaration_all')['occurrences'],
        'global_files': c('export_declaration_all')['files'],
        'global_file_percent': c('export_declaration_all')['file_percent'],
        'validation_source_count': source['exportDeclarations'],
        'validation_ir_structured_count': ir['exportDeclarationsMarkedExported'],
        'ir_state': 'raw-only; exported=false and no module/clause structure',
        'raw_text_state': 'present in declaration.text',
        'evidence': [ex('reexport_named'), ex('reexport_star')],
        'impact': f"1,461/1,520 export declarations are re-exports; named re-exports carry {c('reexport_named_specifiers')['occurrences']} specifiers globally. Validation has 124 declarations and 264 named re-exported symbols, but 0 are represented in exports[] or structured clauses.",
        'recommendation': 'Extract moduleSpecifier, isTypeOnly, named/namespace/star clause elements, aliases, and export entries.',
    },
    {
        'id': 'export-assignments-unstructured',
        'category': 'extractor coverage gap',
        'construct': 'export default expression / export assignment',
        'severity': 'high',
        'global_occurrences': c('export_assignment_all')['occurrences'],
        'global_files': c('export_assignment_all')['files'],
        'global_file_percent': c('export_assignment_all')['file_percent'],
        'validation_source_count': source['exportAssignments'],
        'validation_ir_structured_count': ir['exportAssignmentsMarkedExported'],
        'ir_state': 'raw-only; exported=false and no expression structure',
        'raw_text_state': 'present in declaration.text',
        'evidence': [ex('export_default_expression'), custom_evidence('packages/account/deepseek-account/src/index.ts', 871, 'ExportAssignment', 'export default DeepSeekAccount')],
        'impact': '324 files use export-assignment syntax; validation has 9/9 marked exported=false and omitted from exports[]. No export= occurrences were found in the inventory.',
        'recommendation': 'Represent export assignments as explicit default/equals exports with expression text and referenced identifier when available.',
    },
    {
        'id': 'namespace-module-nested-drop',
        'category': 'extractor coverage gap',
        'construct': 'namespace/module/declare global blocks and nested declarations',
        'severity': 'high',
        'global_occurrences': c('namespace_or_module_declaration')['occurrences'],
        'global_files': c('namespace_or_module_declaration')['files'],
        'global_file_percent': c('namespace_or_module_declaration')['file_percent'],
        'validation_source_count': source['moduleDeclarations'],
        'validation_ir_structured_count': 0,
        'ir_state': 'moduleBody raw string only; nested statements absent as nodes',
        'raw_text_state': 'present as opaque moduleBody',
        'evidence': [ex('namespace_with_module_block')],
        'impact': f"667 module declarations occur in 518 files; 622 have blocks containing {c('namespace_nested_statement')['occurrences']} nested statements. Validation has 19 nested statements; 8 interface method signatures are outside top-level interfaces and therefore absent from structured members (5 additional type-literal methods are raw-only for a separate reason).",
        'recommendation': 'Recursively extract ModuleBlock statements with the same declaration extractor and preserve augmentation target/module kind.',
    },
    {
        'id': 'declare-statements-partially-preserved',
        'category': 'extractor validation case',
        'construct': 'declare statements / ambient declarations',
        'severity': 'low',
        'global_occurrences': c('declare_statement_top_level')['occurrences'],
        'global_files': c('declare_statement_top_level')['files'],
        'global_file_percent': c('declare_statement_top_level')['file_percent'],
        'validation_source_count': source['declareStatements'],
        'validation_ir_structured_count': 14,
        'ir_state': 'partial: DeclareKeyword is preserved in modifiers; ambient module contents remain raw-only',
        'raw_text_state': 'present',
        'evidence': [custom_evidence('apps/desktop/src/client/styles.d.ts', 2, 'ModuleDeclaration', "declare module '*.css'", 'validation IR modifiers include DeclareKeyword')],
        'impact': '663 top-level declare statements occur in 516 files. The modifier itself is machine-readable, but there is no normalized ambient boolean and declare module/global blocks inherit the namespace nesting gap.',
        'recommendation': 'Keep the modifier and add an explicit ambient boolean plus recursive ambient module contents.',
    },
    {
        'id': 'generic-type-parameters-missing',
        'category': 'extractor coverage gap and semantic conversion risk',
        'construct': 'generic type parameters, constraints, defaults, variance-relevant API shape',
        'severity': 'high',
        'global_occurrences': c('generic_type_parametered_declaration')['occurrences'],
        'global_files': c('generic_type_parametered_declaration')['files'],
        'global_file_percent': c('generic_type_parametered_declaration')['file_percent'],
        'validation_source_count': source['genericDeclarations'],
        'validation_ir_structured_count': ir['objectsWithTypeParametersKey'],
        'ir_state': 'no structured typeParameters field',
        'raw_text_state': 'present only inside raw declaration/member text',
        'evidence': [ex('generic_type_parametered_declaration')],
        'impact': f"1,043 declarations carry {c('generic_type_parameters_total')['occurrences']} type parameters in 384 files. Validation IR has 0 typeParameters objects for 33 generic declarations.",
        'recommendation': 'Extract name, constraint, default, and variance-relevant position for every type parameter on interfaces, aliases, classes, functions, and methods.',
    },
    {
        'id': 'decorators-missing',
        'category': 'extractor coverage gap and semantic conversion risk',
        'construct': 'class/member/parameter decorators',
        'severity': 'high',
        'global_occurrences': c('decorated_node')['occurrences'],
        'global_files': c('decorated_node')['files'],
        'global_file_percent': c('decorated_node')['file_percent'],
        'validation_source_count': source['decoratedNodes'],
        'validation_ir_structured_count': ir['objectsWithDecoratorsKey'],
        'ir_state': 'no structured decorators field; modifiers exclude decorators',
        'raw_text_state': 'often present only in enclosing class/declaration raw text, not member objects',
        'evidence': [ex('decorated_node'), custom_evidence('packages/account/deepseek-account/src/index.ts', 627, 'MethodDeclaration', "@Remote({ mode: 'stream' })")],
        'impact': f"266 decorated nodes carry {c('decorator_usages_total')['occurrences']} decorators in 50 files. Validation IR has 0 decorators keys for 16 decorated nodes. @Remote mode/stream metadata is behaviorally significant.",
        'recommendation': 'Use ts.getDecorators for declarations, members, and parameters; store expression text and arguments.',
    },
    {
        'id': 'interface-method-parameters-missing',
        'category': 'extractor coverage gap plus skeleton/rendering gap',
        'construct': 'interface method signatures',
        'severity': 'critical',
        'global_occurrences': c('interface_method_signature')['occurrences'],
        'global_files': c('interface_method_signature')['files'],
        'global_file_percent': c('interface_method_signature')['file_percent'],
        'validation_source_count': source['interfaceMethodSignaturesInTopLevelInterfaces'],
        'validation_ir_structured_count': ir['methodSignaturesWithParams'],
        'ir_state': 'name/kind/return type present; params absent',
        'raw_text_state': 'present in enclosing interface raw text',
        'evidence': [ex('interface_method_signature')],
        'impact': f"1,935 interface method signatures carry {c('interface_method_signature_parameters')['occurrences']} parameters globally. In validation, 38 top-level interface methods are in IR but 0 have params; the skeleton renders ProcessShutdown as an empty struct.",
        'recommendation': 'Treat MethodSignature like other signatures: params, returnType, typeParameters, optional/modifiers; render methods as trait/service contract entries rather than dropping them.',
    },
    {
        'id': 'type-literal-methods-raw-only',
        'category': 'extractor coverage gap',
        'construct': 'method signatures inside inline type literals',
        'severity': 'medium',
        'global_occurrences': c('type_literal_method_signature')['occurrences'],
        'global_files': c('type_literal_method_signature')['files'],
        'global_file_percent': c('type_literal_method_signature')['file_percent'],
        'validation_source_count': source['typeLiteralMethodSignatures'],
        'validation_ir_structured_count': 0,
        'ir_state': 'raw-only inside aliasType or type text',
        'raw_text_state': 'present as type text',
        'evidence': [ex('type_literal_method_signature') or ex('method_signature_all')],
        'impact': '234 type-literal method signatures occur in 77 files and receive no member-level representation because only interface members are extracted.',
        'recommendation': 'Add a structured type-node representation or at least method-member extraction for type literals.',
    },
    {
        'id': 'object-literal-methods-raw-only',
        'category': 'extractor coverage gap and semantic conversion risk',
        'construct': 'object literal methods/getters/setters',
        'severity': 'high',
        'global_occurrences': c('object_literal_method_or_accessor')['occurrences'],
        'global_files': c('object_literal_method_or_accessor')['files'],
        'global_file_percent': c('object_literal_method_or_accessor')['file_percent'],
        'validation_source_count': source['objectMethodsAccessors'],
        'validation_ir_structured_count': 0,
        'ir_state': 'raw-only inside variable/property initializer text',
        'raw_text_state': 'present in initializer text',
        'evidence': [ex('object_literal_method_or_accessor')],
        'impact': f"700 object-literal methods/accessors occur in 277 files, including {c('object_literal_getter')['occurrences']} getters. These frequently implement tool execute/render/presenter behavior but have no structured params, return types, or bodies.",
        'recommendation': 'Extract object literal member signatures/bodies recursively for initializers, at least for exported values and tool/config object literals.',
    },
    {
        'id': 'arrow-function-expressions-raw-only',
        'category': 'extractor coverage gap plus skeleton/rendering gap',
        'construct': 'arrow functions and function expressions',
        'severity': 'high',
        'global_occurrences': c('arrow_function_expression')['occurrences'],
        'global_files': c('arrow_function_expression')['files'],
        'global_file_percent': c('arrow_function_expression')['file_percent'],
        'validation_source_count': source['arrowFunctions'],
        'validation_ir_structured_count': 0,
        'ir_state': 'raw-only as initializer/body text; no params/returnType/body fields',
        'raw_text_state': 'present where enclosed by an extracted declaration',
        'evidence': [ex('exported_arrow_function_variable')],
        'impact': f"23,328 arrows occur in 60.27% of files; 2,879 are variable initializers and {c('exported_arrow_function_variable')['occurrences']} are directly exported arrow variables. Validation has 716 arrows and 9 exported arrow variables; skeleton functions omit createRequire, detectTrigger, and menuReduce.",
        'recommendation': 'When a variable initializer is ArrowFunction or FunctionExpression, extract the same signature/body fields as FunctionDeclaration and render it as a function/value skeleton.',
    },
    {
        'id': 'function-expressions-raw-only',
        'category': 'extractor coverage gap',
        'construct': 'function expressions',
        'severity': 'medium',
        'global_occurrences': c('function_expression')['occurrences'],
        'global_files': c('function_expression')['files'],
        'global_file_percent': c('function_expression')['file_percent'],
        'validation_source_count': source['functionExpressions'],
        'validation_ir_structured_count': 0,
        'ir_state': 'raw-only as initializer/body text; no params/returnType/body fields',
        'raw_text_state': 'present where enclosed by an extracted declaration',
        'evidence': [ex('function_expression')],
        'impact': '220 function expressions occur in 146 files. They are less common than arrows but have the same missing signature/body structure when assigned or nested.',
        'recommendation': 'Use the same initializer signature extraction proposed for arrow functions.',
    },
    {
        'id': 'async-generators-and-iterators-unmarked',
        'category': 'extractor coverage gap and semantic conversion risk',
        'construct': 'generator functions, async generators, AsyncIterable/AsyncIterator types',
        'severity': 'high',
        'global_occurrences': c('async_generator_function_like')['occurrences'],
        'global_files': c('async_generator_function_like')['files'],
        'global_file_percent': c('async_generator_function_like')['file_percent'],
        'validation_source_count': source['asyncGenerators'],
        'validation_ir_structured_count': ir['objectsWithGeneratorKey'],
        'ir_state': 'async flag may be present; generator/asterisk and yield/stream nature absent',
        'raw_text_state': 'present in raw signature/body text',
        'evidence': [ex('async_generator_function_like'), ex('async_iterator_type_reference')],
        'impact': f"225 generator function-likes occur in 167 files; 110 are async generators in 85 files. There are also {c('for_await_statement')['occurrences']} for-await consumers in {c('for_await_statement')['files']} files and {c('async_iterator_type_reference')['occurrences']} async-iterator type references in 123 files. Validation IR has 0 generator markers for 9 async generators.",
        'recommendation': 'Capture generator and asyncGenerator booleans plus yield points; map explicitly to Rust streams/iterators rather than ordinary async functions.',
    },
    {
        'id': 'overloads-unlinked',
        'category': 'extractor coverage gap and semantic conversion risk',
        'construct': 'function/method overload signatures and implementations',
        'severity': 'medium',
        'global_occurrences': c('overload_signature_all')['occurrences'],
        'global_files': c('overload_signature_all')['files'],
        'global_file_percent': c('overload_signature_all')['file_percent'],
        'validation_source_count': source['overloadSignatures'],
        'validation_ir_structured_count': 0,
        'ir_state': 'partial: signatures are separate members/declarations but not linked to implementation',
        'raw_text_state': 'present',
        'evidence': [ex('overload_signature_with_implementation')],
        'impact': f"{c('overload_signature_all')['occurrences']} overload signatures occur in {c('overload_signature_all')['files']} files: {c('overload_signature_with_implementation')['occurrences']} with implementations and {c('overload_signature_without_implementation')['occurrences']} signature-only/ambient overload signatures. Consumers must infer grouping by adjacent identical names; skeleton generation can duplicate or drop the public contract depending on declaration kind.",
        'recommendation': 'Add overloadGroup/implementation indexes and mark signatureOnly versus implementation explicitly.',
    },
    {
        'id': 'constructor-parameter-properties-missing-modifiers',
        'category': 'extractor coverage gap and semantic conversion risk',
        'construct': 'constructor parameter properties (readonly/public/private/protected)',
        'severity': 'high',
        'global_occurrences': c('constructor_parameter_property')['occurrences'],
        'global_files': c('constructor_parameter_property')['files'],
        'global_file_percent': c('constructor_parameter_property')['file_percent'],
        'validation_source_count': source['constructorParameterProperties'],
        'validation_ir_structured_count': 0,
        'ir_state': 'parameter name/type/default only; property-generation modifiers absent',
        'raw_text_state': 'present in constructor raw text',
        'evidence': [ex('constructor_parameter_property')],
        'impact': '1,169 constructor parameter properties occur in 507 files. They imply generated instance fields in TypeScript; Rust conversion needs explicit struct fields, but IR does not expose visibility/readonly/property semantics.',
        'recommendation': 'Include parameter modifiers, decorators, and a parameterProperty boolean in params().',
    },
    {
        'id': 'classes-not-rendered-by-skeleton',
        'category': 'skeleton/rendering gap',
        'construct': 'class declarations and class methods/getters/setters',
        'severity': 'high',
        'global_occurrences': c('top_level_ClassDeclaration')['occurrences'],
        'global_files': c('top_level_ClassDeclaration')['files'],
        'global_file_percent': c('top_level_ClassDeclaration')['file_percent'],
        'validation_source_count': source['classMethodsAccessors'],
        'validation_ir_structured_count': ir['memberKinds'].get('MethodDeclaration', 0) + ir['memberKinds'].get('GetAccessor', 0) + ir['memberKinds'].get('SetAccessor', 0),
        'ir_state': 'extractor partial/present for top-level classes; skeleton absent',
        'raw_text_state': 'present',
        'evidence': [ex('class_getter'), ex('class_setter')],
        'impact': f"1,086 top-level classes and {c('class_method_or_accessor')['occurrences']} class methods/accessors occur globally. Validation IR contains 40 classes and 259 source class methods/accessors, but skeleton-index has no classes collection and the renderer never emits class/trait/impl structure.",
        'recommendation': 'Add class/impl skeleton rendering with lifecycle, constructors, accessors, static members, inheritance/trait mapping, and disposal review checklists.',
    },
    {
        'id': 'jsx-expression-nesting-raw-only',
        'category': 'extractor coverage gap plus UI semantic conversion risk',
        'construct': 'JSX nested inside expression containers and exact text whitespace',
        'severity': 'high',
        'global_occurrences': c('jsx_nested_inside_expression')['occurrences'],
        'global_files': c('jsx_nested_inside_expression')['files'],
        'global_file_percent': c('jsx_nested_inside_expression')['file_percent'],
        'validation_source_count': source['jsxEmbeddedInExpression'],
        'validation_ir_structured_count': 0,
        'ir_state': 'partial: direct JSX tree structured; expression-contained JSX remains opaque expression text',
        'raw_text_state': 'present inside expression text; whitespace normalized for JSX text',
        'evidence': [ex('jsx_nested_inside_expression')],
        'impact': f"4,134 JSX nodes occur inside expression containers in 324 files, compared with {c('jsx_outermost_root')['occurrences']} outermost roots. Validation has 23 embedded nodes that are not structured as nodes, hiding conditional/repeated render trees needed for GPUI reconstruction.",
        'recommendation': 'Recursively analyze JSX expressions, represent nested JSX as child nodes with conditional-expression context, and preserve raw whitespace/spans.',
    },
    {
        'id': 'exterior-comments-dropped',
        'category': 'extractor coverage gap and missing oracle evidence',
        'construct': 'file-leading, inter-statement, trailing comments and JSDoc outside node text',
        'severity': 'medium',
        'global_occurrences': c('comments_exterior_to_top_level_text')['occurrences'],
        'global_files': c('comments_exterior_to_top_level_text')['files'],
        'global_file_percent': c('comments_exterior_to_top_level_text')['file_percent'],
        'validation_source_count': source['commentsExterior'],
        'validation_ir_structured_count': ir['objectsWithCommentsKey'],
        'ir_state': 'dropped unless inside an extracted node span',
        'raw_text_state': 'absent for exterior comments; interior comments incidental in raw text',
        'evidence': [ex('comments_exterior_to_top_level_text')],
        'impact': f"{c('comments_exterior_to_top_level_text')['occurrences']} of {c('comments_total_files')['occurrences']} comments (49.79%) are exterior to top-level node text, affecting 95.06% of files. Validation has 314/676 exterior comments and zero structured comment fields.",
        'recommendation': 'Capture leading/trailing comment ranges and JSDoc per file/declaration with source spans, or retain a lossless source trivia map.',
    },
    {
        'id': 'static-blocks-and-advanced-signatures-incomplete',
        'category': 'extractor coverage gap plus skeleton/rendering gap',
        'construct': 'class static blocks, call/construct/index signatures',
        'severity': 'medium',
        'global_occurrences': c('class_static_block')['occurrences'] + c('call_signature')['occurrences'] + c('construct_signature')['occurrences'] + c('index_signature')['occurrences'],
        'global_files': c('static_block_or_advanced_signature')['files'],
        'global_file_percent': c('static_block_or_advanced_signature')['file_percent'],
        'validation_source_count': source['classStaticBlocks'],
        'validation_ir_structured_count': 0,
        'ir_state': 'kind/name only or raw-only; bodies/params not structured',
        'raw_text_state': 'present in enclosing raw text',
        'evidence': [ex('class_static_block')],
        'impact': f"Inventory finds {c('class_static_block')['occurrences']} static blocks, {c('call_signature')['occurrences']} call signatures, {c('construct_signature')['occurrences']} construct signatures, and {c('index_signature')['occurrences']} index signatures. None receive full signature/body extraction or skeleton rendering.",
        'recommendation': 'Handle ClassStaticBlockDeclaration bodies and signature-like interface members explicitly.',
    },
    {
        'id': 'css-assets-excluded-from-bundle',
        'category': 'missing test/oracle evidence',
        'construct': 'CSS/asset oracle inputs for UI migration',
        'severity': 'medium',
        'global_occurrences': 278,
        'global_files': 278,
        'global_file_percent': round(100 * 278 / 4144, 2),
        'validation_source_count': 0,
        'validation_ir_structured_count': 0,
        'ir_state': 'not represented in ts2rust IR or bundle manifest',
        'raw_text_state': 'absent from bundle',
        'evidence': [custom_evidence('rust/tools/ts2rust_bundle.py', 50, 'PipelineCode', "files = [x for x in files if x and x.endswith(('.ts', '.tsx', '.js', '.mjs'))]", 'lanes.json contains 278 .css references')],
        'impact': 'TS2RUST.md step 4 requires exact CSS/locale/assets for UI, but the bundler filters inputs to code extensions only; 278/4,144 lane input references (6.71%) are CSS and do not travel as oracle evidence.',
        'recommendation': 'Add an asset oracle manifest or copy mechanism for CSS/locale/static assets instead of treating them as extractor inputs.',
    },
    {
        'id': 'test-oracle-inputs-absent',
        'category': 'missing test/oracle evidence',
        'construct': 'behavior fixtures/tests in migration bundle inputs',
        'severity': 'high',
        'global_occurrences': 0,
        'global_files': 0,
        'global_file_percent': 0,
        'validation_source_count': 0,
        'validation_ir_structured_count': 0,
        'ir_state': 'not represented by design in current bundle',
        'raw_text_state': 'absent',
        'evidence': [custom_evidence('rust/tools/ts2rust_bundle.py', 50, 'PipelineCode', "files = [x for x in files if x and x.endswith(('.ts', '.tsx', '.js', '.mjs'))]", 'lanes.json supplies 4,144 input file references; none are test/spec files')],
        'impact': 'TS2RUST.md step 5 requires behavior fixtures, but bundle generation only invokes extractor/skeleton and writes manifests; 0/4,144 lane input references are tests/specs, so no oracle evidence travels with a lane bundle.',
        'recommendation': 'Add explicit oracle mapping per package: relevant tests, snapshot identifiers, commands, and expected behavioral fixtures in bundle-manifest.json.',
    },
    {
        'id': 'js-mjs-scriptkind-uncertain',
        'category': 'semantic conversion risk',
        'construct': '.js/.mjs files accepted by bundle but parsed through TS/TSX heuristic',
        'severity': 'medium',
        'global_occurrences': 67,
        'global_files': 67,
        'global_file_percent': round(100 * 67 / 4144, 2),
        'validation_source_count': 0,
        'validation_ir_structured_count': 0,
        'ir_state': 'not audited as TypeScript/TSX in this lane; no ScriptKind.JS branch exists',
        'raw_text_state': 'unknown/partial depending on syntax',
        'evidence': [custom_evidence('rust/tools/ts2rust_bundle.py', 50, 'PipelineCode', "files = [x for x in files if x and x.endswith(('.ts', '.tsx', '.js', '.mjs'))]")],
        'impact': 'The migration inventory has 58 .mjs and 9 .js inputs (67/4,144 = 1.62%). ts2rust-extract has only TS/TSX selection, so JavaScript-specific parsing is not explicit even though the bundler admits these files.',
        'recommendation': 'Either exclude non-TypeScript inputs loudly or parse them with ScriptKind.JS/JSX and record the distinction in IR.',
    },
]
# Fill absent file percentages where union was not computed.
for row in rows:
    if row['global_files'] is None:
        row['global_files'] = 'not-computed-union'
        row['global_file_percent'] = None

positive_coverage = [
    {
        'construct': 'correctly parsed TypeScript/TSX grammar when ScriptKind follows extension',
        'count': inv['denominatorFiles'],
        'evidence': 'audit-constructs.mjs parsed all 3,783 inventory files by extension with 0 parse diagnostic files',
    },
    {
        'construct': 'imports',
        'count': c('top_level_ImportDeclaration')['occurrences'],
        'files': c('top_level_ImportDeclaration')['files'],
        'evidence': 'import declarations are structured with module, default/namespace/named clause, and clause-level typeOnly',
    },
    {
        'construct': 'top-level function declarations',
        'count': c('top_level_FunctionDeclaration')['occurrences'],
        'files': c('top_level_FunctionDeclaration')['files'],
        'evidence': 'params, returnType, body, async, modifiers are extracted; generics/overload grouping remain gaps',
    },
    {
        'construct': 'interface property signatures',
        'count': c('interface_property_signature')['occurrences'],
        'files': c('interface_property_signature')['files'],
        'evidence': 'property name/type/optional/readonly are extracted for interface members',
    },
    {
        'construct': 'class methods and accessors in extractor IR',
        'count': c('class_method_or_accessor')['occurrences'],
        'files': c('class_method_or_accessor')['files'],
        'evidence': 'MethodDeclaration, Constructor, GetAccessor, and SetAccessor receive params/returnType/body in members(); skeleton still drops classes',
    },
    {
        'construct': 'outermost JSX roots',
        'count': c('jsx_outermost_root')['occurrences'],
        'files': c('jsx_outermost_root')['files'],
        'evidence': 'validation has 10 genuine source roots and 10 corresponding genuine IR roots, plus 2 spurious roots caused by TSX parse corruption',
    },
]

def counts_compact():
    keys = [
        'top_level_ImportDeclaration','top_level_FunctionDeclaration','variable_statement_top_level','top_level_ClassDeclaration','top_level_InterfaceDeclaration','top_level_TypeAliasDeclaration','top_level_EnumDeclaration','top_level_ModuleDeclaration','top_level_ExportDeclaration','top_level_ExportAssignment','top_level_ExpressionStatement','top_level_IfStatement','top_level_ForOfStatement','top_level_TryStatement',
        'export_declaration_all','reexport_from_or_star','reexport_named','reexport_named_specifiers','reexport_star','reexport_namespace','export_local_list','export_local_specifiers','export_assignment_all','export_default_expression','export_equals',
        'namespace_or_module_declaration','namespace_with_module_block','namespace_nested_statement','declare_statement_top_level','default_modifier_top_level_declaration',
        'decorated_node','decorator_usages_total','generic_type_parametered_declaration','generic_type_parameters_total','overload_signature_with_implementation',
        'overload_signature_all','overload_signature_with_implementation','overload_signature_without_implementation','method_signature_all','interface_method_signature','interface_method_signature_parameters','type_literal_method_signature','interface_property_signature','index_signature','call_signature','construct_signature',
        'class_method_or_accessor','class_getter','class_setter','object_literal_method_or_accessor','object_literal_getter','object_literal_setter','constructor_parameter_property','class_static_block','static_block_or_advanced_signature',
        'arrow_function_expression','arrow_function_variable_initializer','exported_arrow_function_variable','function_expression','generator_function_like','async_generator_function_like','async_iterator_type_reference','for_await_statement',
        'jsx_outermost_root','jsx_element','jsx_self_closing_element','jsx_fragment','jsx_expression_container','jsx_nested_inside_expression','comments_total_files','comments_exterior_to_top_level_text'
    ]
    return {k: {x: c(k)[x] for x in ('occurrences','files','file_percent')} for k in keys if k in counts}

report = {
    'schema': 'dsh-ts2rust-ir-construct-coverage-report-v1',
    'generatedAt': inv['generatedAt'],
    'baseline': {
        'rewrite': '/Users/devin/repos/deepseek-harness-gpui',
        'rewriteCommit': '57a22bc1c9747bb065bf72aa8a7435697f503641',
        'branch': 'gpui-rust-rewrite',
        'oracle': '/Users/devin/repos/deepseek-harness',
        'oracleTypeScriptVersion': '6.0.3',
    },
    'denominators': {
        'allLaneInputFileReferences': 4144,
        'typescriptTsxInventoryFiles': inv['denominatorFiles'],
        'tsFiles': 3283,
        'tsxFiles': 500,
        'cssFilesExcludedFromConstructInventory': 278,
        'mjsFilesAdmittedByBundlerButExcludedFromConstructInventory': 58,
        'jsFilesAdmittedByBundlerButExcludedFromConstructInventory': 9,
        'pythonFilesExcludedFromConstructInventory': 16,
        'lanes': inv['laneCount'],
        'laneFileCounts': {},
    },
    'commands': {
        'baselineRevision': 'git rev-parse HEAD',
        'baselinePipelineDiff': 'git diff --stat 4e26708c6bbcd74823115e1e50aa333a6556a00e..HEAD -- rust/tools/TS2RUST.md rust/tools/ts2rust-extract.mjs rust/tools/ts2rust-skeleton.mjs rust/tools/ts2rust_bundle.py',
        'inventory': 'node audit-constructs.mjs',
        'pipelineValidationDriver': 'python3 run_validation_extract.py',
        'comparison': 'node analyze-validation-ir.mjs',
        'scriptKindHeuristicScan': 'node scan-scriptkind.mjs',
        'oracleInputScan': 'python3 scan-oracle-inputs.py',
        'artifactGeneration': 'python3 generate_final_artifacts.py',
        'extractorArgvExactJson': 'validation-command-lines.json',
        'skeletonArgvExactJson': 'validation-command-lines.json',
    },
    'validationSet': {
        'fileCount': commands['file_count'],
        'selection': 'greedy representative files containing priority constructs plus the two persistent-shell parse-corruption files',
        'irDeclarations': ir['declarations'],
        'irDeclarationKinds': ir['declarationKinds'],
        'extractorParseDiagnostics': val['extractorParseDiagnostics'],
        'correctParseDiagnostics': val['parseDiagnostics'],
        'skeletonIndexCounts': val['skeletonIndexCounts'],
    },
    'globalConstructCounts': counts_compact(),
    'positiveCoverage': positive_coverage,
    'fieldNotes': {
        'global_file_percent': 'percentage of the 3,783 .ts/.tsx inventory files unless the row explicitly states an all-input denominator',
        'validation_ir_structured_count': 'count explicitly represented for the row\'s target feature in validation IR; raw-only text and partial adjacent evidence do not count',
    },
    'gaps': rows,
}
# lane distribution
lane_counts = {}
for f in inv['files']:
    lane_counts[f['lane']] = lane_counts.get(f['lane'], 0) + 1
report['denominators']['laneFileCounts'] = dict(sorted(lane_counts.items()))
(artifact / 'coverage-report.json').write_text(json.dumps(report, indent=2) + '\n')

with (artifact / 'gap-matrix.csv').open('w', newline='') as fh:
    fields = ['id','category','construct','severity','global_occurrences','global_files','global_file_percent','validation_source_count','validation_ir_structured_count','ir_state','raw_text_state','evidence_file','evidence_line','crate','target_scope','impact','recommendation']
    writer = csv.DictWriter(fh, fieldnames=fields)
    writer.writeheader()
    for row in rows:
        ev = next((x for x in row['evidence'] if x), {}) or {}
        writer.writerow({
            'id': row['id'], 'category': row['category'], 'construct': row['construct'], 'severity': row['severity'],
            'global_occurrences': row['global_occurrences'], 'global_files': row['global_files'], 'global_file_percent': row['global_file_percent'],
            'validation_source_count': row['validation_source_count'], 'validation_ir_structured_count': row['validation_ir_structured_count'],
            'ir_state': row['ir_state'], 'raw_text_state': row['raw_text_state'],
            'evidence_file': ev.get('absolutePath') or ev.get('file'), 'evidence_line': ev.get('line'), 'crate': ev.get('crate'), 'target_scope': ev.get('target_scope'),
            'impact': row['impact'], 'recommendation': row['recommendation'],
        })
print(json.dumps({'gaps': len(rows), 'coverageReport': 'coverage-report.json', 'gapMatrix': 'gap-matrix.csv'}, indent=2))
