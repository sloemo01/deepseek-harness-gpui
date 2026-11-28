import json, os, csv
from pathlib import Path

OUT=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/integrated-head-fe4a6a311b/presets-plugins-models')
AUDIT='fe4a6a311b4462f759e848d44f13435995e67ab2'
LANE='presets-plugins-models'

def defect(id,title,severity,area,rustPaths,oraclePaths,evidence,userImpact,remediationScope,size,deps,confidence='high'):
    return {
        'id':id,'title':title,'severity':severity,'confidence':confidence,'area':area,
        'rustPaths':rustPaths,'oraclePaths':oraclePaths,'evidence':evidence,
        'userImpact':userImpact,'remediationScope':remediationScope,
        'estimatedLaneSize':size,'dependencies':deps,
    }

def e(text, refs=None):
    d={'type':'static-inspection','text':text}
    if refs: d['references']=refs
    return d

D=[]
D.append(defect(
'PPM-001','Native LLM runtime and provider implementations use incompatible type planes, and no production LLM service is constructed','critical','model/provider runtime',
['rust/crates/llm/llm/src/units/u085a/runtime.rs','rust/crates/llm/llm/src/units/u085a/types.rs','rust/crates/llm/llm/src/units/u085b/types.rs','rust/crates/llm/llm/src/units/u085c/runtime.rs','rust/crates/llm/llm-deepseek/src/units/u087a/mod.rs'],
['packages/llm/llm/src/index.ts','packages/llm/llm/src/types.ts'],
[e('u085a defines one LlmAdapter trait at rust/crates/llm/llm/src/units/u085a/runtime.rs:92; u085c defines a different LlmAdapter trait at u085c/runtime.rs:43 and the production-shaped LlmRuntime at line 263. DeepSeek implements the u085a trait at llm-deepseek/src/units/u087a/mod.rs:1177, so it is not the trait u085c::LlmRuntime::register_adapter accepts.'),
 e('The same crate republishes parallel LlmError/LlmFailure/model metadata/message types from u085a and u085b. rg found LlmRuntime::new only inside u085c inline tests (lines 1490 onward); no production construction or ctx service publication exists in rust/crates or rust/apps.')],
'No native provider adapter can actually be registered in the native LLM runtime without a type conversion/rewrite, and no production runtime exists even for a corrected adapter. Native model calls, model catalogs, retry policy, streaming interception, image preparation, and provider topology are therefore non-functional as migrated Rust behavior.',
'Unify the canonical LLM vocabulary, adapter trait, stream error model, and runtime service in one ownership plane; update all provider crates and add a production Cordis service/provider registration seam with focused streaming/catalog fixtures.','xlarge',['llm core ownership decision','attachment identity decision']))

D.append(defect(
'PPM-002','The pi-ai provider plugin has no adapter, authentication context, login flows, or Cordis lifecycle','critical','pi-ai provider lifecycle',
['rust/crates/llm/llm-pi-ai/src/units/u084a/mod.rs','rust/crates/llm/llm-pi-ai/src/units/u084b/index.rs','rust/crates/llm/llm-pi-ai/src/units/u084c/provider.rs'],
['packages/llm/llm-pi-ai/src/adapter.ts','packages/llm/llm-pi-ai/src/auth.ts','packages/llm/llm-pi-ai/src/login.ts','packages/llm/llm-pi-ai/src/index.ts'],
[e('ts2rust extraction of the oracle found exported PiAiAdapterOptions/PiAiAuthInjection/PiAiAdapter in adapter.ts, RECORD_SCOPE/recordKeyFor/credentialStoreFrom/authContextFrom in auth.ts, registerPiAiFlows in login.ts, and inject/apply in index.ts; none of those names or equivalents exists in the Rust crate.'),
 e('Rust u084b/index.rs is explicitly “Plugin-level pure facts” and its fallback directory_entries passes an empty catalog at lines 110-124. rg found no impl Plugin, register_adapter/registerConfigurableProviders/registerModelDiscovery, PiAiAdapter, credential_store_from, auth_context_from, or register_pi_ai_flows production surface in the pi-ai crate.')],
'Every pi-ai-backed provider family is inert in the native rewrite: configured routes cannot authenticate, prepare headers, stream inference, perform OAuth/sign-in, dynamically register routes, or refresh the provider directory.',
'Implement the pi-ai adapter and plugin lifecycle: credential/auth facades, header waterfall, attachment/image access, replay degradation logging, login flows, dynamic route registration, model discovery registration, settings volatile-update handling, and exact error taxonomy.','xlarge',['PPM-001 unified LLM adapter/runtime plane','PPM-007 catalog materialization']))

D.append(defect(
'PPM-003','DeepSeek API-key and account crates are configuration helpers only; neither provider plugin is registered','critical','DeepSeek provider lifecycle',
['rust/crates/llm/llm-deepseek-api-key/src/units/u090a/mod.rs','rust/crates/llm/llm-deepseek-account/src/units/u090a/mod.rs','rust/crates/llm/llm-deepseek/src/units/u087a/mod.rs','rust/crates/llm/llm-deepseek/src/units/u087b/listing.rs'],
['packages/llm/llm-deepseek-api-key/src/index.ts','packages/llm/llm-deepseek-account/src/index.ts','packages/llm/llm-deepseek/src/index.ts'],
[e('Oracle llm-deepseek-api-key apply starts at index.ts:34, calls ctx.llm.registerConfigurableProviders at line 89, and registerDeepSeekProvider at line 92. Oracle account apply starts at line 27, registers directory entries at line 99 and the provider at line 111.'),
 e('The Rust API-key unit ends at small helpers such as resolve_api_key_config (u090a/mod.rs:37), missing_api_key, headers, and native-auth metadata. The account unit likewise ends at resolve_account_config, override merge helpers, task cancellation, and error constructors. Repository-wide rg found no production use of resolve_api_key_config/resolve_account_config and no Cordis Plugin or provider registration for either crate.')],
'The two shipped DeepSeek routes cannot become usable through native configuration or sign-in. Users can store credentials or sign in, but no native adapter route, configurable provider directory entry, model listing cache, credential rejection, or revocation behavior is mounted.',
'Implement both credential-route plugins against the unified LLM runtime: exact config schema, credential/env resolution, configurable-provider directory rows, DeepSeek adapter/listing registration, account revocation cancellation, volatile settings updates, and oracle error payloads.','large',['PPM-001 unified LLM runtime','DeepSeek account/auth facade ownership']))

D.append(defect(
'PPM-004','Production preset composition mounting is unwired','critical','agent preset runtime',
['rust/crates/boot/app-boot/src/units/u093a/presets.rs','rust/crates/boot/app-boot/src/units/u093a/mod.rs','rust/crates/preset/agent-preset-registry/src/units/u103b/mod.rs','rust/crates/preset/agent-preset-registry/src/units/u103b/registry.rs'],
['packages/preset/agent-preset-registry/src/index.ts','packages/preset/agent-preset-registry/src/mount.ts'],
[e('Oracle registration eagerly activates a scoped plugin tree in agent-preset-registry/src/index.ts:96-137 using mount.ts.'),
 e('Rust exposes register_presets at boot/app-boot/u093a/presets.rs:58, but the production boot path calls only register_preset_declarations at u093a/mod.rs:109. rg finds PresetMounter implementations only in inline test doubles (presets.rs test and agent-preset unit tests); the newer PresetMountDriver in registry.rs:86-89 likewise has only test drivers. The app boot callers pass no mounter.')],
'Declarative preset rows can parse, but the native runtime cannot actually mount standard/ptc/minimal/cordis plugin compositions in isolated scopes, audit rows, bind agents to retained revisions, or collect revisions. Any apparently working behavior is dependent on non-native compatibility execution rather than the migrated Rust implementation.',
'Implement the production scoped Loader mounter, wire register_presets into boot with the real mounter, reconcile the duplicate Registry/AgentPresetRegistry state machines, and cover activation diagnostics plus revision retention/disposal.','large',['Loader scoped mounting and effect disposal semantics','PPM-008 native built-in plugin factories']))

D.append(defect(
'PPM-005','Agent-preset remote API, durable session projection, and composition inheritance are missing from production wiring','critical','agent preset remote/session behavior',
['rust/crates/preset/agent-preset-registry/src/units/u103b/registry.rs','rust/crates/preset/agent-preset-registry/src/units/u103b/types.rs','rust/apps/dsh-gpui/src/main.rs'],
['packages/preset/agent-preset-registry/src/index.ts','packages/preset/agent-preset-registry/src/session.ts','packages/preset/agent-preset-registry/src/mount.ts'],
[e('Oracle Service.init registers agentPresetProjectionDefinition and forwards session events at index.ts:71-77; @Remote select is at line 363; composeFrom/serviceFor/recompose/acquireScope are lines 312-397; recompose emits tools/change at line 351.'),
 e('The Rust registry.rs state machine contains pure helpers such as read_document/assert_selection_unlocked, and types.rs contains pure projection helpers, but rg found no production sessionProjections registration, Remote endpoint wiring, settings volatile binding, select/recompose/composeFrom/acquireScope/serviceFor implementation, session append, or tools/change emission. GPUI only issues agentPresets/list at apps/dsh-gpui/src/main.rs:874-879.')],
'Users cannot reliably inspect or switch a blank session preset through the native Host API; selections are not durable across replay/restart, children cannot inherit exact parent revisions, cold transcript reads cannot acquire the correct scope, and tool catalogs do not refresh after recomposition.',
'Implement and wire the remote registry service end to end: Typert/Remote endpoints, blank-session selection fencing, durable projection registration/replay, session event forwarding, exact revision inheritance/service lookup, recomposition tool invalidation, and Settings default binding.','large',['PPM-004 production preset mounter','session projection and remote service seams']))

D.append(defect(
'PPM-006','Persona rows cannot reach a production system-prompt registry','critical','agent preset persona/system prompt',
['rust/crates/preset/persona/src/units/u103b/mod.rs','rust/crates/preset/persona/src/units/u103b/contract.rs'],
['packages/preset/persona/src/index.ts','packages/core/system-prompt/src/index.ts'],
[e('Rust persona expects trait PromptRegistry at rust/crates/preset/persona/src/units/u103b/mod.rs:169 and a PromptService wrapper at line 175; apply fails with “systemPrompt service is unavailable” when it is absent at lines 668-696.'),
 e('Repository-wide rg found impl PromptRegistry only in the persona unit test (around mod.rs:280) and no production PromptService construction. No integration with the system-prompt crate exists.')],
'Preset persona configuration is accepted but cannot affect the model-visible system prompt. Minimal mode cannot perform its complete prompt replacement or suppress runtime context, and custom presets silently lose their defining behavior when run through the native stack.',
'Implement the PromptRegistry adapter over the production system-prompt service, including scoped registration ownership, strict interpolation, exact order keys, complete replacement, empty-suffix shadowing, runtime-context suppression, and unload restoration.','medium',['system-prompt service native ownership','PPM-004 preset mounting']))

D.append(defect(
'PPM-007','pi-ai provider metadata parity stops at endpoint/environment rows; the installed provider/model catalog is absent','high','provider metadata and model catalog',
['rust/crates/llm/llm-pi-ai/src/units/u084c/provider_data.rs','rust/crates/llm/llm-pi-ai/src/units/u084c/pi.rs','rust/crates/llm/llm-pi-ai/src/units/u084c/provider.rs','rust/crates/llm/llm-pi-ai/src/units/u084b/config.rs'],
['packages/llm/llm-pi-ai/src/catalog.ts','packages/llm/llm-pi-ai/src/provider-data.generated.ts','packages/llm/llm-pi-ai/src/models.ts'],
[e('Positive parity: Rust provider_data.rs contains all 42 generated provider keys in oracle order, including nvidia at line 160 with NVIDIA_API_KEY and https://integrate.api.nvidia.com/v1.'),
 e('Missing parity: oracle catalog.ts imports builtinProviders/getBuiltinModels at line 15, exposes catalogProvider/catalogProviderIds/catalogModels at lines 199/208/217, and merges installed defaults in resolveRouteModels at line 858. Rust has no catalogProviderIds/catalogModels implementation and no static model records; PiProvider merely has a models Vec at pi.rs:450-457, while provider.rs says catalog integration must pass the installed provider once the seam is available (lines 88-92).')],
'NVIDIA and the other 41 pi-ai providers may appear as metadata rows in carefully supplied data, but they have no native model metadata, protocol capabilities, reasoning levels, context windows, input modalities, pricing defaults, or inference dispatch. Models settings and configuration validation cannot offer or validate the oracle catalog.',
'Port the installed pi-ai catalog/model materialization: provider order and filtering, model descriptors and compat flags, route merge/override semantics, strict/deferred diagnostics, protocol sharing, reasoning efforts, NVIDIA fixtures, and generated-data drift checks.','large',['PPM-002 pi-ai adapter lifecycle','upstream pi-ai catalog representation decision']))

D.append(defect(
'PPM-008','Built-in plugin execution still depends on the legacy TypeScript/Node compatibility boundary; native factory coverage is only a small subset','high','built-in plugin composition',
['rust/apps/dsh/src/runtime_boot.rs','rust/crates/boot/app-boot/src/units/u093a/presets.rs','rust/crates/bundle/web-app/src/units/u099c/startup.rs','rust/crates/bundle/sdk-app/src/units/u100b/startup.rs','rust/crates/bundle/acp-app/src/units/u103a/startup.rs'],
['packages/bundle/base/cordis.patch.yml','packages/bundle/web-app/cordis.patch.yml','packages/bundle/web-app/presets/standard.patch.yml','packages/bundle/web-app/presets/ptc.patch.yml','packages/bundle/web-app/presets/minimal.patch.yml','packages/bundle/web-app/presets/cordis.patch.yml'],
[e('Inventory generated for this audit found 4 shipped presets, 109 flattened preset rows, 271 bundle rows, and 230 unique built-in plugin implementation surfaces across 225 packages. Ownership mapping is complete, and 229 surfaces have some non-placeholder Rust target-scope source.'),
 e('Only 6 unique surfaces had exact native factory registration evidence: @deepseek-ai/dsh-acp-app, @deepseek-ai/dsh-agent-preset, @deepseek-ai/dsh-agent-preset-registry, @deepseek-ai/dsh-persona, @deepseek-ai/dsh-sdk-app, and @deepseek-ai/dsh-web-app/startup. runtime_boot.rs instead instantiates NodeJsBridge at line 394 and RuntimeLegacyResolver at line 224, explicitly admitting unmigrated product plugins at a compatibility boundary.')],
'Most built-in plugin behavior is not owned by migrated Rust production code. A runtime without the TypeScript package tree/Node bridge cannot activate the shipped compositions, and even when compatibility execution works it preserves the old implementation rather than validating the Rust ports.',
'Create a native factory admission inventory and implement/register factories profile-by-profile, prioritizing rows in shipped presets; keep legacy resolution explicit and fail-loud, and add boot diffs proving each row activates natively or through an intentional compatibility admission.','xlarge',['PPM-004 preset mounting','per-plugin subsystem migrations'],'medium'))

D.append(defect(
'PPM-009','The substantial native Models settings implementation is not mounted in the GPUI settings shell','high','model/provider settings UI',
['rust/apps/dsh-gpui/src/main.rs','rust/crates/client/ui-settings-models/src/units/u150a','rust/crates/client/ui-settings-models/src/units/u155b','rust/crates/client/ui-settings-models/src/units/u155c'],
['packages/client/ui-settings-models/src/client/index.ts','packages/client/ui-settings-models/src/client/store.ts'],
[e('The ui-settings-models crate contains about 19,661 lines of Rust across provider cards, credential controls, endpoint discovery, retry/model editing, onboarding, and operations. Yet apps/dsh-gpui imports only ModelsCopy from u155b (main.rs:47); “models” renders title/intro at main.rs:3302/3311 inside simple_settings_body beginning at line 3295.'),
 e('Oracle ui-settings-models registers settings.section at client/index.ts:143-153, joins llm/listProviders and llm/listConfigurableProviders in store.ts:45 and 233-247, refreshes on settings/credential/provider topology events at index.ts:128-141, and supplies credential/discovery operations. None of those surfaces appears in GPUI.')],
'Users cannot natively view provider health, add/edit custom providers, store or remove API keys, discover endpoint models, choose model metadata/retry behavior, or complete DeepSeek onboarding from Settings. The visible Models page is effectively a label despite the migrated components existing nearby.',
'Mount the existing GPUI Models section assembly in the shell: connect remote llm/settings/credentials facades, provider directory snapshots, discovery and credential operations, onboarding overlays, invalidation events, and focus/error/locale behavior.','large',['PPM-001/PPM-002/PPM-003 provider backend wiring','remote settings and credentials endpoint availability']))

D.append(defect(
'PPM-010','Agent-preset GPUI integration is a read-only roster, not the oracle selection/default/guide/create surface','high','agent preset settings UI',
['rust/apps/dsh-gpui/src/main.rs','rust/crates/client/ui-agent-preset/src/units/u154a','rust/crates/client/ui-agent-preset/src/units/u154b'],
['packages/client/ui-agent-preset/src/client/index.ts','packages/client/ui-agent-preset/src/client/seat-store.ts','packages/client/ui-agent-preset/src/client/settings-store.ts','packages/client/ui-agent-preset/src/client/AgentPresetSection.tsx'],
[e('Oracle index.ts describes and mounts the hero seat, session-header label, settings section, default editing, composition view, Creator-mode path, and coding-tools gating (notably lines 1-18 and apply at line 73). seat-store.ts calls remote.agentPresets.select at line 244.'),
 e('GPUI imports only AgentPresetCopy (main.rs:22). simple_settings_body renders the same sectionIntro as title and detail (main.rs:3303/3312), then loops roster rows at main.rs:3333-3378 with no select control, default write, composition document action, guide dialog, create-plugin menu item, or session seat.')],
'Users can at most see preset names/descriptions. They cannot select a preset for a blank session, change the new-task default, inspect composition YAML, open usage guidance, create custom presets, or receive locked/broken error behavior in the native shell.',
'Wire the existing ui-agent-preset seat/section stores and views into GPUI: roster loading, session binding and blank-selection RPC, settings writes, coding-tools gating, guide/composition dialogs, Creator-mode navigation, analytics, and error states.','medium',['PPM-005 remote preset API','settings remote mutation availability']))

D.append(defect(
'PPM-011','Plugin manager backend operations exist as a facade but no production Cordis service, remote namespace, or tool owner constructs them','high','plugin lifecycle backend',
['rust/crates/boot/plugin-manager/src/units/u094b/manager.rs','rust/crates/boot/plugin-manager/src/units/u094c/tools.rs','rust/crates/boot/plugin-manager/src/units/u094c/operations.rs','rust/apps/dsh-gpui/src/main.rs'],
['packages/boot/plugin-manager/src/index.ts','packages/boot/plugin-manager/src/types.ts'],
[e('Oracle PluginManager is a TypertRemoteService at index.ts:325 with listBundles at 506, updateBundle at 746, setPluginEnabled/setBundleEnabled at 937/955, installBundle at 977, and removeBundle at 1156.'),
 e('Rust u094b/manager.rs has PluginManagerConfig/PluginManager at lines 51/124 and methods such as list_bundles line 355 and install_bundle line 872, and u094c/tools.rs has a management tool schema. Repository-wide rg found no PluginManager::new or PluginManagerConfig::new production call, no impl Plugin/service provide, and no remote endpoint implementation; GPUI only issues pluginManager/listBundles at main.rs:878-883.')],
'Even a correct UI cannot manage plugins natively: enable/disable, install, uninstall, update, version listing, build approval, HMR application, cancellation, progress events, and model-facing management tools have no owning production service.',
'Implement the plugin-manager service plugin and remote/tool registration: construct config from profile context, inject live inventory/HMR/approval/official-catalog facades, expose exact Remote methods/events, register model tools, and validate rollback/restart-required semantics.','large',['profile context/inventory service integration','HMR apply seam','official bundle catalog seam']))

D.append(defect(
'PPM-012','Plugin settings in GPUI are a static read-only list rather than the oracle lifecycle UI','high','plugin lifecycle settings UI',
['rust/apps/dsh-gpui/src/main.rs','rust/crates/client/ui-plugin-manager/src/units/u153b','rust/crates/client/ui-plugin-manager/src/units/u153c'],
['packages/client/ui-plugin-manager/src/client/PluginManagerPage.tsx','packages/client/ui-plugin-manager/src/client/manager-store.ts'],
[e('Oracle PluginManagerPage includes row switches, install dialog and folded pnpm output, uninstall confirmation, update/version flows, detail pages, and toasts; examples are AddPluginMenu at line 74, EnableSwitch at 413, uninstall/update callbacks at 772-823, install dialog at 1061, and the page at 1592.'),
 e('GPUI simple_settings_body handles “plugins” at main.rs:3380-3432 by iterating bundle name/description and drawing only a check/close icon for enabled state. It imports only presentation translate from ui-plugin-manager (main.rs:39), not the manager store/detail/version components.')],
'Users cannot install, remove, enable, disable, update, inspect versions, read diagnostics, approve build scripts, or resolve plugin errors from the native settings UI. The UI can misleadingly show a static enabled icon for software it cannot control.',
'Mount the GPUI plugin-manager page/store against the backend remote namespace: list/detail state, enable switches, install/update/uninstall dialogs, version checks, install progress/log streaming, build approval, sync notices, and error toasts.','medium',['PPM-011 plugin manager backend service','plugin detail/market remote surfaces']))

scopes=[
{'id':'RS-LLM-CORE','title':'Unify LLM core type ownership and production runtime service','estimatedLaneSize':'xlarge','defects':['PPM-001'],'scope':'Choose one canonical message/model/stream/error plane; reconcile u085a/u085b/u085c; expose production Cordis LLM service; port all provider implementations to it and validate streaming/catalog fixtures.'},
{'id':'RS-PIAI-CATALOG','title':'Materialize pi-ai provider/model catalog including NVIDIA','estimatedLaneSize':'large','defects':['PPM-007'],'scope':'Port installed catalog descriptors, model metadata, ordering, validation/override merge, compat/reasoning metadata, and generated-data parity fixtures.'},
{'id':'RS-PIAI-LIFECYCLE','title':'Implement pi-ai adapter, auth, login, and dynamic plugin lifecycle','estimatedLaneSize':'xlarge','defects':['PPM-002'],'scope':'Implement inference adapter and all settings/credential/registration effects; depends on RS-LLM-CORE and RS-PIAI-CATALOG.'},
{'id':'RS-DEEPSEEK-PROVIDERS','title':'Register DeepSeek API-key and account provider plugins','estimatedLaneSize':'large','defects':['PPM-003'],'scope':'Implement effectful plugin rows, directories, credential resolution, listing caches, account revocation, and exact errors on the unified runtime.'},
{'id':'RS-PRESET-RUNTIME','title':'Implement production preset scoped mounting and registry wiring','estimatedLaneSize':'large','defects':['PPM-004'],'scope':'Implement real mounter/loader integration, reconcile duplicate registries, wire boot factories, and prove revision retention/disposal.'},
{'id':'RS-PRESET-REMOTE-PERSONA','title':'Implement preset remote/session projection/settings/persona integration','estimatedLaneSize':'large','defects':['PPM-005','PPM-006'],'scope':'Wire Remote list/read/select, durable projection, inheritance/service lookup, tools invalidation, settings default, and production system-prompt adapter.'},
{'id':'RS-BUILTIN-FACTORIES','title':'Native built-in factory admission and activation coverage','estimatedLaneSize':'xlarge','defects':['PPM-008'],'scope':'Inventory 230 surfaces by profile/preset, implement/register native factories in dependency order, retain explicit legacy admissions, and diff active compositions.'},
{'id':'RS-MODELS-UI','title':'Mount Models settings provider/credential/discovery UI','estimatedLaneSize':'large','defects':['PPM-009'],'scope':'Connect existing GPUI components and stores to live remotes, mutations, onboarding, invalidation, discovery, and error states.'},
{'id':'RS-PRESET-UI','title':'Mount agent-preset selection/default/guide UI','estimatedLaneSize':'medium','defects':['PPM-010'],'scope':'Connect existing preset seat/section implementation to GPUI and remote/settings APIs.'},
{'id':'RS-PLUGIN-LIFECYCLE','title':'Implement plugin manager backend service and mount lifecycle UI','estimatedLaneSize':'large','defects':['PPM-011','PPM-012'],'scope':'Construct/wire backend service/remotes/tools, then connect existing GPUI manager stores/views for install/update/enable/uninstall/version flows.'},
]

statistics={
 'auditCommit':AUDIT,
 'oracleCommitRead':'4b399c39a6d1479cd84ca591b4d7c88e24d38a96',
 'presets':4,
 'flattenedPresetRows':109,
 'bundlePluginRows':271,
 'uniqueBuiltInPluginSurfaces':230,
 'uniqueBuiltInPluginPackages':225,
 'ownershipMappedSurfaces':230,
 'surfacesWithNonPlaceholderRustStaticSource':229,
 'surfacesPartiallyPlaceholderByHeuristic':1,
 'exactNativeFactoryRegistrationEvidenceSurfaces':6,
 'piAiGeneratedProviderRows':42,
 'nvidiaProviderRowPresent':True,
 'nvidiaModelCatalogPresent':False,
 'uiSettingsModelsRustLinesApprox':19661,
 'defects':len(D),
 'critical':sum(1 for d in D if d['severity']=='critical'),
 'high':sum(1 for d in D if d['severity']=='high'),
 'medium':sum(1 for d in D if d['severity']=='medium'),
 'low':sum(1 for d in D if d['severity']=='low'),
}

evidence={
 'inventory':{
  'source':'generate-preset-plugin-inventory.mjs run against the exact integrated checkout; raw matrix in parity-matrix.json/csv',
  'counts':{k:statistics[k] for k in ['presets','flattenedPresetRows','bundlePluginRows','uniqueBuiltInPluginSurfaces','uniqueBuiltInPluginPackages','ownershipMappedSurfaces','surfacesWithNonPlaceholderRustStaticSource','exactNativeFactoryRegistrationEvidenceSurfaces']},
  'note':'The one heuristic partial surface is ui-schedule u160a, whose oracle host entry is intentionally an empty apply; it is not counted as a defect here.'
 },
 'piAiProviderMetadata':{
  'oracleGeneratedRows':42,
  'rustGeneratedRows':42,
  'nvidiaOracle':{'env':['NVIDIA_API_KEY'],'defaultBaseURL':'https://integrate.api.nvidia.com/v1'},
  'nvidiaRust':'rust/crates/llm/llm-pi-ai/src/units/u084c/provider_data.rs:160-163',
  'missingRustCatalogSymbols':['catalogProvider','catalogProviderIds','catalogModels','resolveRouteModels','PiAiAdapter','credentialStoreFrom','authContextFrom','registerPiAiFlows'],
  'evidenceScript':'llm-pi-ai-oracle-ir.json was produced with rust/tools/ts2rust-extract.mjs and contains the exact oracle declarations/exports.'
 },
 'negativeSpaceChecks':[
  {'query':'LlmRuntime::new','result':'only inline unit-test constructions in rust/crates/llm/llm/src/units/u085c/runtime.rs; no production hit in rust/crates or rust/apps'},
  {'query':'register_presets(...)','result':'production caller absent; only definition and inline unit-test call; boot calls register_preset_declarations instead'},
  {'query':'impl PromptRegistry / PromptService construction','result':'only persona unit-test implementation; no production implementation'},
  {'query':'PluginManager::new or PluginManagerConfig::new','result':'no production construction hit in rust/crates or rust/apps'},
  {'query':'PiAiAdapter/credentialStoreFrom/authContextFrom/registerPiAiFlows','result':'no Rust production equivalent; oracle exports confirmed in extraction IR'}
 ],
 'positiveCompatibilityEvidence':[
  'rust/apps/dsh/src/runtime_boot.rs:394 constructs NodeJsBridge and runtime_boot.rs:224 defines RuntimeLegacyResolver, so conditional composition expressions and unmigrated TypeScript plugins may run through a compatibility boundary; this does not constitute native Rust behavior parity.',
  'u093d/u093b/u093c app-boot placeholder findings in older support audits are stale at fe4a6a311b and were not reported as defects here.',
  'client/ui-schedule u160a is intentionally an empty host apply matching the oracle and was excluded from defects.'
 ]
}

validationNotes=[
 'Read-only static audit at the exact integrated baseline; no branch switch, commit, push, production edit, cargo invocation, or broad compilation was performed.',
 'Used rust/tools/ts2rust-extract.mjs unmodified to produce llm-pi-ai-oracle-ir.json for declaration/export comparison. ts2rust-skeleton.mjs was inspected but not needed because semantic negative-space and integration wiring were decisive.',
 'Static presence of Rust source is not treated as behavior parity. Defects emphasize missing production ownership, lifecycle wiring, type-plane incompatibility, and user-visible shell integration.',
 'Legacy TypeScript/Node compatibility may mask some runtime absences in development launches; defects are still migration defects because the audited Rust production implementation does not own the oracle behavior.',
 'No claim is made that the tree compiles or fails compilation; cargo was not run per constraints.'
]

obj={
 'schema':1,
 'auditCommit':AUDIT,
 'lane':LANE,
 'generatedBy':'devin-subagent-static-audit',
 'statistics':statistics,
 'defects':D,
 'remediationScopes':scopes,
 'validationNotes':validationNotes,
}
for name,data in [
 ('structured-output.json',obj),
 ('defects.json',{'schema':1,'auditCommit':AUDIT,'defects':D}),
 ('static-evidence.json',{'schema':1,'auditCommit':AUDIT,'evidence':evidence}),
 ('remediation-scopes.json',{'schema':1,'auditCommit':AUDIT,'remediationScopes':scopes}),
 ('parity-defects.json',D),
]:
    (OUT/name).write_text(json.dumps(data,indent=2)+"\n")

# compact CSV evidence matrix for auditors
with (OUT/'defect-matrix.csv').open('w',newline='') as f:
    w=csv.writer(f)
    w.writerow(['id','severity','area','title','rustPaths','oraclePaths','estimatedLaneSize','dependencies'])
    for d in D:
        w.writerow([d['id'],d['severity'],d['area'],d['title'],';'.join(d['rustPaths']),';'.join(d['oraclePaths']),d['estimatedLaneSize'],';'.join(d['dependencies'])])

crit=statistics['critical']; high=statistics['high']
readme=f'''# Integrated-head audit: presets, plugins, models, and provider metadata

Baseline: `{AUDIT}` (`fe4a6a311b`). Oracle checkout read: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`. This lane was read-only: no production files were edited, no git mutation occurred, and no cargo check/build/test was run.

## Method

1. Inventoried shipped bundle and preset rows from the TypeScript oracle with `generate-preset-plugin-inventory.mjs` (copied/adapted into this artifact directory; it reads only the oracle and rewrite trees). Outputs: `parity-matrix.json`, `parity-matrix.csv`, `oracle-preset-inventory.json`, `ownership-map.json`, and `counts.json`.
2. Used the hardened `rust/tools/ts2rust-extract.mjs` unmodified to extract the pi-ai oracle surface into `llm-pi-ai-oracle-ir.json`, then compared exported adapter/auth/catalog/lifecycle symbols with the Rust crate.
3. Performed focused negative-space and wiring inspection with ripgrep/static reads for production construction, Cordis service/remote registration, preset mounting, persona/system-prompt integration, plugin lifecycle wiring, and GPUI settings integration.
4. Manually revalidated stale older audit candidates. In particular, app-boot `u093b/u093c/u093d` are no longer literal placeholders at this head, `NodeJsBridge` is now production-instantiated, and `ui-schedule` `u160a` is an intentional empty host `apply` matching the oracle.

The generator's original heuristic count object is preserved as `raw-inventory-counts.json`; the normalized `counts.json` removes its stale defect-count rows.\n\nMachine-readable canonical output: `structured-output.json`. Defect-only copies: `defects.json` and `defect-matrix.csv`. Negative-space details: `static-evidence.json`.

## Inventory counts

- 4 shipped presets: `standard`, `ptc`, `minimal`, `cordis`.
- 109 flattened preset composition rows and 271 bundle plugin rows.
- 230 unique built-in plugin implementation surfaces across 225 packages.
- 230/230 surfaces have migration ownership; 229 have some non-placeholder Rust target-scope source. This is only static presence, not behavior parity.
- Only 6 surfaces have exact native factory registration evidence. Most behavior still relies on the explicit TypeScript/Node legacy compatibility boundary.
- pi-ai generated provider metadata rows match count-for-count: 42/42, including NVIDIA (`NVIDIA_API_KEY`, `https://integrate.api.nvidia.com/v1`). However, this is endpoint/environment metadata only; the installed model catalog is absent.

## Defect summary

- Total defects: **{len(D)}**
- Critical: **{crit}**
- High: **{high}**
- Medium/low: **{statistics['medium']} / {statistics['low']}**

### Critical findings

1. **PPM-001 — LLM type-plane split and no production runtime.** `u085a` and `u085c` define incompatible `LlmAdapter` traits; DeepSeek implements the former while the production-shaped runtime accepts the latter, and `LlmRuntime::new` occurs only in tests.
2. **PPM-002 — pi-ai lifecycle absent.** No `PiAiAdapter`, auth/login flow, `apply`, dynamic adapter registration, model-discovery registration, or settings lifecycle exists in Rust production code.
3. **PPM-003 — DeepSeek API-key/account plugins are helpers only.** Neither effectful oracle plugin registration path exists.
4. **PPM-004 — preset composition mounting is unwired.** `register_presets` has no production caller and no production `PresetMounter`/`PresetMountDriver` implementation.
5. **PPM-005 — preset remote/durable session behavior missing.** No production Remote select/read wiring, session projection registration, inheritance/service lookup, or `tools/change` invalidation.
6. **PPM-006 — persona cannot reach system prompt.** `PromptRegistry` has only test implementations.

### High findings

7. **PPM-007 — pi-ai catalog/model metadata absent.** NVIDIA endpoint metadata is exact, but NVIDIA and all other pi-ai providers lack native installed model descriptors and catalog merge behavior.
8. **PPM-008 — built-in plugins remain legacy-hosted.** 230 surfaces are inventoried, but only 6 exact native registration surfaces were found.
9. **PPM-009 — Models settings UI not mounted.** About 19.7k lines of migrated settings-model Rust exist, but GPUI renders only title/intro.
10. **PPM-010 — Agent-preset UI is read-only.** No selection, default editing, composition view, guide, or creator path.
11. **PPM-011 — Plugin manager backend unwired.** Facade methods exist, but no production service construction, Remote namespace, or tool owner.
12. **PPM-012 — Plugin settings UI is static.** No install/update/uninstall/enable/version/progress operations.

## Positive parity and validation notes

- NVIDIA provider endpoint/environment metadata is present exactly in `rust/crates/llm/llm-pi-ai/src/units/u084c/provider_data.rs:160-163`; absence of model catalog/inference behavior is the defect, not that row.
- DeepSeek provider wire implementation is substantially present under `llm-deepseek/src/units/u087a` and `u087b` (`/messages`, `anthropic-version`, SSE/content-block translation, replay state, listing cache). This audit does **not** repeat the stale chat/completions incompatibility finding. The critical defect is registration/type-plane integration, not absence of the wire code.
- `NodeJsBridge` production construction at `rust/apps/dsh/src/runtime_boot.rs:394` means conditional `!!js` composition expressions have a compatibility execution path. The old “no production JS bridge” defect is therefore not reported.
- Because cargo was prohibited, this report makes no compile-success or compile-failure claim.

## Prioritized lane-sized remediation scopes

1. **RS-LLM-CORE (xlarge):** unify LLM core types/runtime and production service. Blocks all provider work.
2. **RS-PIAI-CATALOG (large):** materialize pi-ai provider/model catalog including NVIDIA.
3. **RS-PIAI-LIFECYCLE (xlarge):** implement pi-ai adapter/auth/login/dynamic lifecycle after core and catalog seams.
4. **RS-DEEPSEEK-PROVIDERS (large):** register API-key/account plugins and exact credential/listing behavior.
5. **RS-PRESET-RUNTIME (large):** implement real scoped preset mounting and boot wiring.
6. **RS-PRESET-REMOTE-PERSONA (large):** implement remote/session/settings behavior and production persona adapter.
7. **RS-BUILTIN-FACTORIES (xlarge):** inventory and register native built-in factories profile-by-profile with explicit legacy admissions.
8. **RS-MODELS-UI (large):** mount provider/credential/discovery Models settings UI.
9. **RS-PRESET-UI (medium):** mount preset selection/default/guide UI.
10. **RS-PLUGIN-LIFECYCLE (large):** wire plugin-manager backend service/remotes/tools and lifecycle UI.

Each scope is sized for one agent lane without intentionally spanning unrelated subsystems; cross-lane dependencies are explicit in `remediation-scopes.json`.
'''
(OUT/'README.md').write_text(readme)
# Normalize inventory counts so the raw generator's stale defect-row heuristic cannot be mistaken for audit findings.
counts_path=OUT/'counts.json'
if counts_path.exists():
    raw=json.loads(counts_path.read_text())
    if 'raw' not in raw:
        (OUT/'raw-inventory-counts.json').write_text(json.dumps({'schema':1,'note':'Raw output of generate-preset-plugin-inventory.mjs. defect_rows/placeholder_or_missing_unit_defects are naive inventory heuristics, not authoritative audit defects.','raw':raw},indent=2)+'\n')
        canonical={k:raw[k] for k in ['presets','preset_plugin_rows','bundle_rows','unique_plugin_surfaces','unique_plugin_packages','ownership_mapped','ownership_unmapped','present_static','partial','placeholder','missing','unmapped','runtime_native_registered'] if k in raw}
        canonical['notes']=['Static source presence does not imply behavior parity. The single partial heuristic is ui-schedule u160a, whose oracle host apply is intentionally empty and therefore is not an audit defect.','Authoritative defect count is in defects.json/structured-output.json, not the stale heuristic defect_rows field of the raw generator output.']
        canonical['authoritative_defects']=len(D)
        counts_path.write_text(json.dumps(canonical,indent=2)+'\n')
print(json.dumps({'defects':len(D),'critical':crit,'high':high,'out':str(OUT)},indent=2))
