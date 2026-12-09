# Goal 8 verdict audit: pre-registered definitions (written before reading any sample)

Unit: one plugin package in a repo tree at clone time (shallow clone of the
default branch), not the published npm tarball. Sample: seed 8, per-stratum
shuffle of v6 rescan packages (sample.jsonl; reserve rows follow in order).

A verdict is FALSE-LAZY when:
- host_inert: importing or applying the entry has any effect (top-level
  statement with effects, non-empty apply), or the module exports something the
  loader would consume beyond name/apply (e.g. a Config schema).
- lazy_candidate: the module has top-level effects (this includes top-level
  side-effect calls such as appendFileSync), or apply does work at boot that
  the loader snapshot does not stand in for: listeners, timers, ctx.on/ctx.provide,
  routes, prompt sections or agent presets (not covered by snapshots), or any
  non-registration call.
- deferred_candidate (client): anything at load beyond slot registration on
  surface-open or on-demand slots (listeners, timers, global patches, DOM writes,
  service provision, top-level effects). Each half is tagged with its goal-7
  tier (settings = every slot settings.section; idle = other).
- client inert: any effect on import or apply.

Procedure: the auditor (g8_audit.cjs, TypeScript parser, never executes sample
code) clears only syntactic proofs; every flag and every unverifiable package
is adjudicated by hand from evidence lines; a blind random 20 of cleared
packages is hand-read. Packages whose re-classification (current binary)
changes verdict or digest are replaced from the reserve.
Intervals: per-stratum exact (Clopper-Pearson) 95%; combined rate weighted by
population (2565 host_inert / 1118 lazy_candidate / 965 deferred_candidate / 3 client inert).
