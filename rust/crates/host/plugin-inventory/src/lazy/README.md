# Lazy-service map proposal (schema v1)

This directory contains a **proposal artifact only**. It is not consulted by
the Loader, the Cordis bridge, `node_worker.rs`, or any startup path, and it is
not an approval to activate lazy plugin behavior.

The canonical review artifact is [`service-map.v1.json`](service-map.v1.json).
`mod.rs` makes that artifact parseable as typed Rust data and validates its
schema and initial policy in unit tests. The implementation deliberately keeps
the data inside `plugin-inventory` because the inventory crate already owns
static plugin classification artifacts; this module adds no runtime consumer.

## Method dispositions

- `replayable` — registration-shaped work that can be captured for a dormant
  stand-in **only when every listed replay constraint holds**. In schema v1 the
  only replayable methods are `tools.register` and `commands.register`, and only
  for registrations that are `global`, `unconditional`, have `no-when`, and
  have `no-routing-key`. A violated constraint makes the owner resident.
- `resident` — live behavior that cannot be reconstructed from a registration
  snapshot: event hooks, `provide`, `inject`, lifecycle effects, nested plugin
  mounting, web routes, prompt/session projections, agent presets,
  authorization flows, and subprocess access.
- `resident-on-use` — no replayable registration is created, but the call
  requires live native state, object identity, or invocation context at the
  moment it is made. Agent, session, subagent, credential, session-persistence,
  loader, LLM, approval, and similar service operations are in this class. A
  sleeping stand-in cannot serve them; a resident plugin may use them after it
  wakes.
- `unavailable` — no worker projection or method authority exists. Unknown
  services default here. Representative unprojected services (`sessionController`,
  `fs`, `sessionQuery`, `attachments`, `workspaceRegistry`, `storageDomain`,
  `pluginManager`, `typert`, `connection.authentication`) carry `*` catch-all
  rules so future oracle methods do not silently change classification.

The initial map is intentionally narrower than the long-term design sketches:
static prompt sections may become replayable later, but v1 limits replay to pure
tool/command registrations because those are the only forms covered by the
existing `lazy_snapshot_of` oracle.

## Schema and versioning

`schemaVersion` is `1`. Version 1 is strict: unknown JSON fields fail parsing,
so additive or semantic schema changes require a new schema version and a
validator update. Validation covers:

- schema-version and proposal-only activation markers;
- unique service and method names;
- rationale and stable source evidence on every method;
- replay constraints present exactly where required and forbidden elsewhere;
- the v1 semantic invariants for resident hooks/effects/subprocess methods,
  resident-on-use live service projections, and unavailable unprojected
  services;
- conservative defaults and required recording-invalidation inputs
  (`plugin-version`, `plugin-config`, `loader-row`, `dsh-version`, and
  `map-schema-version`).

Negative fixtures under `fixtures/` prove that versioning, duplicate names,
incomplete replay constraints, incorrect unprojected-service claims, incorrect
initial-policy classifications, and accidental runtime activation markers are
rejected.

## Approval boundary

Merging this directory would only mean accepting a reviewable data proposal and
its validation tests. It must not be interpreted as approval to:

- edit or machine-patch `node_worker.rs`;
- expose a reduced lazy `ctx` at runtime;
- promote/demote plugin activations;
- change Loader, webserver, or worker lifecycle behavior;
- persist or replay new activation snapshots.

Those steps need the later user-approved design called out in the architecture
plan.
