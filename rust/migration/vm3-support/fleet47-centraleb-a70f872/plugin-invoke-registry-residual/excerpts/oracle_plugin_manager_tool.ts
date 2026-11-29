    },
    output: {
      schema: { type: 'string' },
      render: (_args, value) => [{ type: 'text', text: value }],
    },
    async execute(args, exec) {
      const policy = ctx.sandboxPolicy.resolve(exec.agent === undefined ? {} : { session: exec.agent.session })
      await approveEscalation({
        requestedMode: 'danger-full-access', effectiveMode: policy.mode, subject: 'plugin management operation',
        justification: `plugin_manager ${JSON.stringify(args)}. Profile changes persist across sessions; installed Host code runs outside the workspace sandbox.`,
      }, { approver: ctx.get('approval'), agent: exec.agent, callId: exec.callId,
        toolName: 'plugin_manager', signal: exec.signal })
      exec.signal.throwIfAborted()
      const manager = ctx.pluginManager
      switch (args.action) {
        case 'list_version_exemptions':
          return JSON.stringify({ runtimeVersion: getDshRuntimeVersion(), ...manager.listVersionExemptions() })
        case 'set_version_exemption':
          if (args.target === undefined || args.runtimeVersion === undefined || args.enabled === undefined) {
            throw new ToolArgsError(['target package-name@version, runtimeVersion, and enabled are required'])
          }
          return JSON.stringify(withNextStep(
            await manager.setVersionExemption(args.target, args.runtimeVersion, args.enabled, args.acceptRisk)))
        case 'list_plugins':
        case 'list_bundles': {
          const offset = args.offset ?? 0
          const limit = args.limit ?? 25
          if (!Number.isInteger(offset) || offset < 0 || !Number.isInteger(limit) || limit < 1 || limit > 100) {
            throw new ToolArgsError(['offset must be a non-negative integer and limit must be an integer from 1 to 100'])
          }
          const rows = args.action === 'list_plugins' ? await manager.listPlugins() : await manager.listBundles()
          const entries = rows.slice(offset, offset + limit).map(({ meta: _meta, ...row }) =>
            'rows' in row
              // GUI listing and update eligibility do not change the tool's management operations.
              ? (({ update: _update, listedByDefault: _listedByDefault, ...bundle }) => ({
                ...bundle, rows: bundle.rows.map(({ meta: _rowMeta, ...declared }) => declared),
              }))(row)
              : row)
          return JSON.stringify({ entries, total: rows.length,
            nextOffset: offset + entries.length < rows.length ? offset + entries.length : null })
        }
        case 'set_plugin':
        case 'set_bundle': {
          if (args.target === undefined || args.enabled === undefined) throw new ToolArgsError(['target and enabled are required'])
          return JSON.stringify(withNextStep(await (args.action === 'set_plugin'
            ? manager.setPluginEnabled(args.target as PluginEntryId, args.enabled)
            : manager.setBundleEnabled(args.target, args.enabled))))
        }
        case 'install_bundle':
          if (args.target === undefined) throw new ToolArgsError(['target package spec is required'])
          return JSON.stringify(withNextStep(await manager.installBundle(args.target, {
            ...args.enabled === undefined ? {} : { enabled: args.enabled },
            ...args.approvedBuilds === undefined ? {} : { approvedBuilds: args.approvedBuilds },
            ...args.registry === undefined ? {} : { registry: args.registry },
          })))
        case 'remove_bundle':
          if (args.target === undefined) throw new ToolArgsError(['target bundle name is required'])
          return JSON.stringify(withNextStep(await manager.removeBundle(args.target)))
        /* v8 ignore next -- tool JSON validation rejects actions outside the declared enum */
        default: return assertNever(args.action)
      }
    },
    presentCall: args => ({ card: 'generic', title: 'Manage profile plugins', kind: args.action.startsWith('list_') ? 'read' : 'other', rawInput: args }),
  }))
}
