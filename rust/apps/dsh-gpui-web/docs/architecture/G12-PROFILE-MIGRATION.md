# Goal 12.4 — profile migration across upgrades (on-demand loader recordings)

Analysis of the design in [ON-DEMAND-LOADER.md](ON-DEMAND-LOADER.md) against the migration claim:
the first boot after an upgrade must not regress, and no user migration step may be needed.
Written in the upgrade-guide format; becomes a real `docs/upgrade-guide/` entry when the loader ships.

---

```yaml
kind: upgrade-guide
description: On-demand loader recordings invalidate naturally across upgrades; no migration step
```

## Change

The on-demand loader persists per-plugin registration recordings so asleep plugins can boot without
running their JavaScript. A recording's validity key includes three components: the plugin's version
and content, the plugin's resolved configuration, and the DSH version itself. Any upgrade of the
application therefore invalidates every stored recording at once; upgrading or reconfiguring a single
plugin invalidates only that plugin's recording.

## Migration

None. Recordings are a cache, not user data:

- **First boot after an upgrade is all-awake.** With no valid recordings for the new DSH version,
  every plugin activates awake — exactly today's behavior before the loader ships. The design's
  compat fallback guarantees the first post-upgrade boot is never worse than the status quo; the
  constant-time startup benefit is absent for exactly one boot per upgrade, which is inherent to
  version-keyed caching and not a regression.
- **Recordings repopulate during that boot.** As each plugin activates awake, its registrations are
  recorded under the new key, so the second and later boots after the upgrade go back to constant
  time with no user action.
- **Stale recordings cannot corrupt the session.** If a stale entry were ever read (e.g. a key
  collision after a downgrade), the wake path re-plays the recorded registrations and the runtime
  guard promotes the plugin to awake the moment anything diverges — worst case the plugin simply
  runs awake, which is today's behavior.
- **No migration of user data is involved.** Sessions, settings, installed plugins, and credentials
  live outside the recording store; nothing user-owned is keyed by DSH version.

One store-hygiene note for the implementation owner (not a user step): invalidated recordings are
dead weight in the recording store and can be garbage-collected lazily when a new recording for the
same plugin is written. This affects disk usage only, never correctness.

## Verification of the claim

The claim "first run after upgrade is awake, subsequent boots constant" holds in the design as
written, because the recording key includes the DSH version component. If the key ever drops the
DSH-version component (e.g. to share recordings across patch releases), the claim must be
re-verified: a plugin whose registration behavior changed because of a host change would then boot
asleep from a stale recording, and the runtime guard's promotion cost would apply on the first
divergence instead of at boot. That relaxation is a design decision, not a migration concern.
