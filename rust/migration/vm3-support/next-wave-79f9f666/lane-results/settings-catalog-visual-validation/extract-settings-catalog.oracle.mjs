import {readFileSync} from 'node:fs'
import {volatileForm, plainConfig, projectForm} from '/Users/devin/repos/deepseek-harness/packages/settings/settings/src/schema.ts'
import {parseEntryYaml} from '/Users/devin/repos/deepseek-harness/vendor/include/src/index.ts'
import {composeEntries} from '/Users/devin/repos/deepseek-harness/packages/boot/app-boot/src/profile.ts'
import {Config as general} from '/Users/devin/repos/deepseek-harness/packages/client/ui-settings-general/src/index.ts'
import {Config as models} from '/Users/devin/repos/deepseek-harness/packages/client/ui-settings-models/src/index.ts'
import {Config as account} from '/Users/devin/repos/deepseek-harness/packages/client/ui-settings-account/src/index.ts'
import {Config as chat} from '/Users/devin/repos/deepseek-harness/packages/client/ui-chat/src/index.ts'
import {Config as conversation} from '/Users/devin/repos/deepseek-harness/packages/client/ui-conversation/src/index.ts'
import {Config as settings} from '/Users/devin/repos/deepseek-harness/packages/client/ui-settings/src/index.ts'
import {Config as locale} from '/Users/devin/repos/deepseek-harness/packages/client/locale/src/index.ts'
import {Config as theme} from '/Users/devin/repos/deepseek-harness/packages/client/ui-theme/src/index.ts'
import {PermissionPresetService} from '/Users/devin/repos/deepseek-harness/packages/interaction/permission-presets/src/index.ts'
import {ActionCards} from '/Users/devin/repos/deepseek-harness/packages/interaction/action-cards/src/index.ts'
import {Config as sessionLog} from '/Users/devin/repos/deepseek-harness/packages/session/session-log-deepseek/src/index.ts'
import {AgentPresetRegistry} from '/Users/devin/repos/deepseek-harness/packages/preset/agent-preset-registry/src/index.ts'
import {Config as deepseek} from '/Users/devin/repos/deepseek-harness/packages/llm/llm-deepseek-api-key/src/config.ts'
import {Config as deepseekAccount} from '/Users/devin/repos/deepseek-harness/packages/llm/llm-deepseek-account/src/config.ts'
import {Config as piAi} from '/Users/devin/repos/deepseek-harness/packages/llm/llm-pi-ai/src/config.ts'

function volatileAccess(schema) {
  if (schema.meta.volatile) return true
  if (schema.type !== 'object') return undefined
  const dict = Object.fromEntries(Object.entries(schema.dict ?? {}).flatMap(([key, child]) => {
    const access = volatileAccess(child)
    return access === undefined ? [] : [[key, access]]
  }))
  return Object.keys(dict).length ? { dict } : undefined
}

import {AgentDefaultModelConfig} from '/Users/devin/repos/deepseek-harness/packages/core/agent-default-model/src/index.ts'
import {Config as connection} from '/Users/devin/repos/deepseek-harness/packages/client/connection/src/index.ts'
import {Config as shortcuts} from '/Users/devin/repos/deepseek-harness/packages/client/shortcuts/src/index.ts'
import {Config as documentPreview} from '/Users/devin/repos/deepseek-harness/packages/client/ui-sidebar-documentpreview/src/index.ts'
import {Config as workspaceNav} from '/Users/devin/repos/deepseek-harness/packages/client/ui-workspace/src/index.ts'
import {Config as accountNotifications} from '/Users/devin/repos/deepseek-harness/packages/client/ui-account-notifications/src/index.ts'
import {Config as contextMenu} from '/Users/devin/repos/deepseek-harness/packages/client/ui-context-menu/src/index.ts'
import ProductAnalytics from '/Users/devin/repos/deepseek-harness/packages/client/product-analytics/src/index.ts'
import {SubagentModelSelectionConfig} from '/Users/devin/repos/deepseek-harness/packages/subagent/tool-subagent/src/model-selection-settings.ts'

import {AgentLoop} from '/Users/devin/repos/deepseek-harness/packages/core/agent-loop/src/index.ts'
import {WebRuntime} from '/Users/devin/repos/deepseek-harness/packages/web/web/src/index.ts'
import {Config as webSearchDeepseek} from '/Users/devin/repos/deepseek-harness/packages/web/web-search-deepseek/src/index.ts'
import {Config as webDeepseekApi} from '/Users/devin/repos/deepseek-harness/packages/web/web-deepseek-api/src/index.ts'
import {SubagentRuntime} from '/Users/devin/repos/deepseek-harness/packages/subagent/subagent/src/index.ts'
import McpServerManager from '/Users/devin/repos/deepseek-harness/packages/mcp/mcp-manager/src/index.ts'

const entries = {
  'agent-loop': AgentLoop.Config,
  web: WebRuntime.Config,
  'web-search-deepseek': webSearchDeepseek,
  'web-deepseek-api': webDeepseekApi,
  subagent: SubagentRuntime.Config,
  'mcp-manager': McpServerManager.Config,
  'agent-default-model': AgentDefaultModelConfig.Config,
  connection,
  shortcuts,
  'ui-sidebar-documentpreview': documentPreview,
  'ui-workspace': workspaceNav,
  'ui-account-notifications': accountNotifications,
  'ui-context-menu': contextMenu,
  'product-analytics': ProductAnalytics.Config,
  'subagent-model-selection-settings': SubagentModelSelectionConfig.Config,
  'ui-settings-general': general,
  'ui-settings-models': models,
  'ui-settings-account': account,
  'ui-chat': chat,
  'ui-conversation': conversation,
  'ui-settings': settings,
  locale,
  'ui-theme': theme,
  permission: PermissionPresetService.Config,
  'action-cards': ActionCards.Config,
  'session-log-deepseek': sessionLog,
  'agent-preset-registry': AgentPresetRegistry.Config,
  'llm-deepseek': deepseek,
  'llm-deepseek-account': deepseekAccount,
  'llm-pi-ai': piAi,
}
const compositionLayers = [
  parseEntryYaml(readFileSync('/Users/devin/repos/deepseek-harness/packages/bundle/base/cordis.patch.yml', 'utf8')),
  parseEntryYaml(readFileSync('/Users/devin/repos/deepseek-harness/packages/bundle/web-app/cordis.patch.yml', 'utf8')),
]
const compositionRows = composeEntries(compositionLayers)
const compositionConfig = (ns) => {
  const config = compositionRows.find(row => row.id === ns)?.config
  return config !== null && typeof config === 'object' && !Array.isArray(config) ? config : {}
}

const out = {}
for (const [ns, schema] of Object.entries(entries)) {
  const form = volatileForm(schema)
  out[ns] = {
    schema: form?.toJSON() ?? null,
    defaultValue: form ? projectForm(form, plainConfig(new schema(ns === 'agent-preset-registry' ? { default: 'standard' } : ns === 'agent-default-model' ? { provider: 'deepseek-official', model: 'deepseek-flash' } : ns === 'product-analytics' ? { appVersion: 'dev' } : ns === 'web' ? { fetchProvider: 'http' } : {}))) : null,
    writeBase: form ? projectForm(form, plainConfig(compositionConfig(ns))) : null,
    volatileAccess: volatileAccess(schema) ?? null,
  }
}
console.log(JSON.stringify(out, null, 2))
