   195	   *   `policy-failed` when `bindings()`, a condition, or `explain()` throws,
   196	   *   logged once per policy until the next `invalidate()`. The Gateway
   197	   *   throws `remote-access/denied` for a denied call and drops a denied event.
   198	   */
   199	  decide(request: RemoteAccessRequest<Principal>): RemoteAccessDecision {
   200	    const { principal, action } = request
   201	    // oxlint-disable-next-line typescript/no-unnecessary-condition -- other packages merge non-owner kinds into PrincipalMap.
   202	    if (principal.kind === 'owner' || action === FOLLOW_ACTION) return ALLOW
   203	    const entry = this.policies.get(principal.kind)
   204	    if (entry === undefined) return NO_ALLOW
   205	    const bindings = this.bindingsOf(entry, principal, action)
