# Runtime attempt notes

No dsh/dsh-gui process was launched. The fleet46 serialized runtime lock `/tmp/dsh46-runtime-lock` was owned by other lanes at each probe:

- 2026-11-29T06:36:02Z — lane=bash-foreground-env-cwd pid=72089 acquired=2026-11-29T06:34:51Z
- 2026-11-29T06:38:46Z — lane=memory-payload-node-attribution pid=74244 acquired=2026-11-29T06:38:03Z
- 2026-11-29T06:40:49Z — lane=right-sidebar-start-cards-residual pid=51054 acquired=2026-11-29T06:40:32Z

The lock was never stolen or removed by this lane. Static exact-candidate evidence was sufficient for a fail verdict; no runtime behavior claim is made.
