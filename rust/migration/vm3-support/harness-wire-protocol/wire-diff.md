# Harness wire protocol extraction diff

Generated: `2026-11-28T03:15:52.214562+00:00`

## Summary

- `total_compared`: **257**
- `match`: **51**
- `different`: **0**
- `missing-in-rust`: **206**
- `missing-in-oracle`: **0**
- `blocking_gap_count`: **206**

## Gaps and differences

### `authentication/browser_cookie_attributes` — missing-in-rust

- Oracle canonical: `{"conditional": ["Secure"], "required": ["Max-Age", "Path=/", "Expires", "HttpOnly", "SameSite=Strict"]}`
- Rust canonical: `null`
- Oracle evidence: `packages/host/authentication-token/src/browser-auth.ts:193` `sessionCookie` — `const attributes = `${name}=${value}; Max-Age=${String(maxAgeSeconds)}; Path=/; Expires=${new Date(expiresAt).toUTCString()}; HttpOnly; SameSite=Strict``

### `authentication/browser_cookie_payload_v1_fields` — missing-in-rust

- Oracle canonical: `["version", "authority", "issuedAt", "expiresAt"]`
- Rust canonical: `null`
- Oracle evidence: `packages/host/authentication-token/src/browser-auth.ts:41` `BrowserCookiePayload` — `interface BrowserCookiePayload {`

### `authentication/browser_cookie_payload_v2_fields` — missing-in-rust

- Oracle canonical: `["version", "authority", "issuedAt", "expiresAt", "id"]`
- Rust canonical: `null`
- Oracle evidence: `packages/host/authentication-token/src/browser-auth.ts:48` `ApiCookiePayload` — `interface ApiCookiePayload extends Omit<BrowserCookiePayload, 'version'> {`

### `authentication/browser_cookie_prefix` — missing-in-rust

- Oracle canonical: `"dsh-auth-"`
- Rust canonical: `null`
- Oracle evidence: `packages/host/authentication-token/src/browser-auth.ts:19` `COOKIE_PREFIX` — `const COOKIE_PREFIX = 'dsh-auth-'`

### `authentication/browser_cookie_value_format` — missing-in-rust

- Oracle canonical: `{"format": "v<version>.<base64url-json-payload>.<base64url-hmac-sha256>", "hmac_input": "base64url-json-payload"}`
- Rust canonical: `null`
- Oracle evidence: `packages/host/authentication-token/src/browser-auth.ts:203` `encodeCookie` — `return `v${payload.version}.${body}.${encodeBase64Url(signature(secret, body))}``

### `authentication/connect_interactions_values` — missing-in-rust

- Oracle canonical: `["answer", "none"]`
- Rust canonical: `null`
- Oracle evidence: `packages/host/authentication-token/src/browser-auth.ts:384` `authorizeConnect` — `if (declarations.length > 1 || (interactions !== 'answer' && interactions !== 'none')) {`

### `authentication/launch_token_query_parameter` — missing-in-rust

- Oracle canonical: `"token"`
- Rust canonical: `null`
- Oracle evidence: `packages/host/authentication-token/src/browser-auth.ts:18` `TOKEN_QUERY` — `const TOKEN_QUERY = 'token'`

### `authentication/pairing_max_body_bytes` — missing-in-rust

- Oracle canonical: `1024`
- Rust canonical: `null`
- Oracle evidence: `packages/client/remote-connection/src/pairing-routes.ts:12` `MAX_BODY_BYTES` — `const MAX_BODY_BYTES = 1024`

### `authentication/pairing_operations` — missing-in-rust

- Oracle canonical: `["request", "status", "cancel"]`
- Rust canonical: `null`
- Oracle evidence: `packages/client/remote-connection/src/pairing-routes.ts:14` `Operation` — `type Operation = 'request' | 'status' | 'cancel'`

### `authentication/pairing_ticket_input` — missing-in-rust

- Oracle canonical: `{"exact_keys": true, "id_format": "uuid", "required_fields": ["id", "secret"], "secret_format": "base64url-43"}`
- Rust canonical: `null`
- Oracle evidence: `packages/client/remote-connection/src/pairing-routes.ts:13` `ticketInput` — `const ticketInput = z.object({ id: z.uuid(), secret: z.string().regex(/^[A-Za-z0-9_-]{43}$/u) }).strict()`

### `authentication/pairing_ticket_response_fields` — missing-in-rust

- Oracle canonical: `["id", "code", "authority", "sourceIp", "expiresInMs", "secret", "pollIntervalMs"]`
- Rust canonical: `null`
- Oracle evidence: `packages/client/remote-connection/src/pairing-types.ts:27` `PairingTicket` — `export interface PairingTicket extends PendingPairingRequest, PairingCredential {`

### `authentication/remote_cookie_attributes` — missing-in-rust

- Oracle canonical: `{"conditional": ["Secure"], "required": ["Max-Age", "Path=/", "Expires", "HttpOnly", "SameSite=Strict"]}`
- Rust canonical: `null`
- Oracle evidence: `packages/client/remote-connection/src/remote-auth.ts:169` `createSessionCookie` — `const cookie = `${cookieName(authority)}=${signed}.${signature}; Max-Age=${String(this.lifetimeMs / 1000)}; Path=/; Expires=${new Date(expiresAt).toUTCString()}; HttpOnly; SameSite=Strict``

### `authentication/remote_cookie_payload_fields` — missing-in-rust

- Oracle canonical: `["version", "authority", "issuedAt", "expiresAt"]`
- Rust canonical: `null`
- Oracle evidence: `packages/client/remote-connection/src/remote-auth.ts:123` `parsePayload` — `if (!record(value) || Object.keys(value).length !== 4 || value.version !== VERSION`

### `authentication/remote_cookie_prefix` — missing-in-rust

- Oracle canonical: `"dsh-remote-"`
- Rust canonical: `null`
- Oracle evidence: `packages/client/remote-connection/src/remote-auth.ts:106` `cookieName` — `return `dsh-remote-${encode(createHash('sha256').update(authority).digest())}``

### `authentication/remote_cookie_value_format` — missing-in-rust

- Oracle canonical: `{"format": "v1.<base64url-json-payload>.<base64url-hmac-sha256>", "hmac_input": "v1.<base64url-json-payload>"}`
- Rust canonical: `null`
- Oracle evidence: `packages/client/remote-connection/src/remote-auth.ts:167` `createSessionCookie` — `const signed = `v${VERSION}.${body}``

### `connection_rpc_envelope/client-request-schema` — missing-in-rust

- Oracle canonical: `{"unknown_field_policy": "zod-default-strip-at-transport-schema", "validator": "zod-object"}`
- Rust canonical: `null`
- Oracle evidence: `packages/client/connection/src/rpc-schema.ts:35` `clientRequestSchema` — `export const clientRequestSchema = z.object({`

### `connection_rpc_envelope/server-response-schema` — missing-in-rust

- Oracle canonical: `{"unknown_field_policy": "zod-default-strip-at-transport-schema", "validator": "zod-object"}`
- Rust canonical: `null`
- Oracle evidence: `packages/client/connection/src/rpc-schema.ts:43` `serverResponseSchema` — `export const serverResponseSchema = z.object({`

### `connection_rpc_envelope/transport-error-code` — missing-in-rust

- Oracle canonical: `"gateway/internal"`
- Rust canonical: `null`
- Oracle evidence: `packages/client/connection/src/rpc.ts:60` `transportError` — `code: 'gateway/internal',`

### `constants/CONNECT_PATH` — missing-in-rust

- Oracle canonical: `"/connect"`
- Rust canonical: `null`
- Oracle evidence: `packages/client/connection/src/connect-protocol.ts:7` `CONNECT_PATH` — `export const CONNECT_PATH = '/connect'`

### `constants/COOKIE_PREFIX` — missing-in-rust

- Oracle canonical: `"dsh-auth-"`
- Rust canonical: `null`
- Oracle evidence: `packages/host/authentication-token/src/browser-auth.ts:19` `COOKIE_PREFIX` — `const COOKIE_PREFIX = 'dsh-auth-'`

### `constants/EVENTS_ENDPOINT` — missing-in-rust

- Oracle canonical: `"$events"`
- Rust canonical: `null`
- Oracle evidence: `packages/test-support/remote-mock/src/remote-mock.ts:71` `EVENTS_ENDPOINT` — `const EVENTS_ENDPOINT = '$events'`

### `constants/TOKEN_QUERY` — missing-in-rust

- Oracle canonical: `"token"`
- Rust canonical: `null`
- Oracle evidence: `packages/host/authentication-token/src/browser-auth.ts:18` `TOKEN_QUERY` — `const TOKEN_QUERY = 'token'`

### `error_codes/agent-preset/conflict` — missing-in-rust

- Oracle canonical: `"agent-preset/conflict"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/session-controller/src/types.ts:191` `RemoteErrorDetailsMap` — `'session/workspace-attach-failed': { readonly sessionId: SessionId; readonly workspaceId: string }`

### `error_codes/agent-preset/invalid` — missing-in-rust

- Oracle canonical: `"agent-preset/invalid"`
- Rust canonical: `null`
- Oracle evidence: `packages/preset/agent-preset-registry/src/types.ts:67` `RemoteErrorDetailsMap` — `/** The id is unusable, already taken, or its composition cannot be installed. */`

### `error_codes/agent-preset/locked` — missing-in-rust

- Oracle canonical: `"agent-preset/locked"`
- Rust canonical: `null`
- Oracle evidence: `packages/preset/agent-preset-registry/src/types.ts:69` `RemoteErrorDetailsMap` — `/** The session's conversation has started, so its composition is fixed. */`

### `error_codes/agent-preset/not-found` — missing-in-rust

- Oracle canonical: `"agent-preset/not-found"`
- Rust canonical: `null`
- Oracle evidence: `packages/preset/agent-preset-registry/src/types.ts:65` `RemoteErrorDetailsMap` — `/** No declaration supplies the requested identity. */`

### `error_codes/cotTranslation/failed` — missing-in-rust

- Oracle canonical: `"cotTranslation/failed"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/client-ui-cot-translation/src/types.ts:25` `RemoteErrorDetailsMap` — `/** Provider or input failure, without original text or response details. */`

### `error_codes/credential/rejected` — missing-in-rust

- Oracle canonical: `"credential/rejected"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/settings-controller/src/types.ts:25` `RemoteErrorDetailsMap` — `* never the value.`

### `error_codes/deepseekChatImport/owner-only` — missing-in-rust

- Oracle canonical: `"deepseekChatImport/owner-only"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/deepseek-chat-import/src/types.ts:7` `RemoteErrorDetailsMap` — `/** Only the owner may import; every other principal is refused. */`

### `error_codes/directory-picker/create-failed` — missing-in-rust

- Oracle canonical: `"directory-picker/create-failed"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/workspace-controller/src/types.ts:59` `RemoteErrorDetailsMap` — `/** The parent is not fully qualified, the name is not one segment, or creation failed. */`

### `error_codes/directory-picker/exists` — missing-in-rust

- Oracle canonical: `"directory-picker/exists"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/workspace-controller/src/types.ts:57` `RemoteErrorDetailsMap` — `/** A child of that name is already there. */`

### `error_codes/directory-picker/unavailable` — missing-in-rust

- Oracle canonical: `"directory-picker/unavailable"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/workspace-controller/src/types.ts:53` `RemoteErrorDetailsMap` — `/** The verb needs an interaction the composed backend does not serve. */`

### `error_codes/directory-picker/unreadable` — missing-in-rust

- Oracle canonical: `"directory-picker/unreadable"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/workspace-controller/src/types.ts:55` `RemoteErrorDetailsMap` — `/** The target is not fully qualified, or the backend cannot list it. */`

### `error_codes/document-render/failed` — missing-in-rust

- Oracle canonical: `"document-render/failed"`
- Rust canonical: `null`
- Oracle evidence: `packages/document/office-kit/src/types.ts:165` `RemoteErrorDetailsMap` — `/** The source was authorized, but its conversion failed. */`

### `error_codes/forgePanel/action-failed` — missing-in-rust

- Oracle canonical: `"forgePanel/action-failed"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/client-ui-forge/src/types.ts:688` `RemoteErrorDetailsMap` — `/** The code host refused the change or could not be reached; the message gives the host's reason. */`

### `error_codes/forgePanel/action-unknown` — missing-in-rust

- Oracle canonical: `"forgePanel/action-unknown"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/client-ui-forge/src/types.ts:690` `RemoteErrorDetailsMap` — `/** The code host did not confirm whether it applied the change, which must be checked there before trying again. */`

### `error_codes/forgePanel/base-missing` — missing-in-rust

- Oracle canonical: `"forgePanel/base-missing"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/client-ui-forge/src/types.ts:699` `RemoteErrorDetailsMap` — `/** The base branch chosen for the `branch` scope does not exist, as after the branch was deleted. */`

### `error_codes/forgePanel/branch-exists` — missing-in-rust

- Oracle canonical: `"forgePanel/branch-exists"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/client-ui-forge/src/types.ts:669` `RemoteErrorDetailsMap` — `/** A local branch with the requested new branch name exists in the Session's checkout. */`

### `error_codes/forgePanel/checks-failed` — missing-in-rust

- Oracle canonical: `"forgePanel/checks-failed"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/client-ui-forge/src/types.ts:708` `RemoteErrorDetailsMap` — `/** Complete checks could not be loaded; the polling preview remains available. */`

### `error_codes/forgePanel/commits-missing` — missing-in-rust

- Oracle canonical: `"forgePanel/commits-missing"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/client-ui-forge/src/types.ts:712` `RemoteErrorDetailsMap` — `/** A chosen commit is no longer among the listed commits of the branch or change request, or the commits are out of order. */`

### `error_codes/forgePanel/commits-not-linear` — missing-in-rust

- Oracle canonical: `"forgePanel/commits-not-linear"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/client-ui-forge/src/types.ts:714` `RemoteErrorDetailsMap` — `/** A chosen commit after the first lacks the commit listed before it as its first parent, so two ends cannot name the run. */`

### `error_codes/forgePanel/description-failed` — missing-in-rust

- Oracle canonical: `"forgePanel/description-failed"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/client-ui-forge/src/types.ts:720` `RemoteErrorDetailsMap` — `/** The code host did not provide a change request's description; the message says why. */`

### `error_codes/forgePanel/diff-failed` — missing-in-rust

- Oracle canonical: `"forgePanel/diff-failed"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/client-ui-forge/src/types.ts:710` `RemoteErrorDetailsMap` — `/** The code host did not provide the change request's diff or file, or its status has not been read yet; the message says why. */`

### `error_codes/forgePanel/diff-too-large` — missing-in-rust

- Oracle canonical: `"forgePanel/diff-too-large"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/client-ui-forge/src/types.ts:705` `RemoteErrorDetailsMap` — `* or its provider refuses a change request's diff or file over a size limit.`

### `error_codes/forgePanel/filter-config-failed` — missing-in-rust

- Oracle canonical: `"forgePanel/filter-config-failed"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/client-ui-forge/src/types.ts:701` `RemoteErrorDetailsMap` — `/** Filter configuration could not be read completely; no comparison ran. Correct Git settings or the output limit before retrying. */`

### `error_codes/forgePanel/invalid-branch` — missing-in-rust

- Oracle canonical: `"forgePanel/invalid-branch"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/client-ui-forge/src/types.ts:665` `RemoteErrorDetailsMap` — `/** The requested base branch name is empty. */`

### `error_codes/forgePanel/invalid-name` — missing-in-rust

- Oracle canonical: `"forgePanel/invalid-name"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/client-ui-forge/src/types.ts:667` `RemoteErrorDetailsMap` — `/** The requested new branch name breaks one of Git's branch-name rules, or the worktree service's refusal of a leading `-`. */`

### `error_codes/forgePanel/lens-failed` — missing-in-rust

- Oracle canonical: `"forgePanel/lens-failed"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/client-ui-forge/src/types.ts:732` `RemoteErrorDetailsMap` — `* the message says which.`

### `error_codes/forgePanel/lens-missing` — missing-in-rust

- Oracle canonical: `"forgePanel/lens-missing"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/client-ui-forge/src/types.ts:726` `RemoteErrorDetailsMap` — `/** No lens with the requested identity is registered, as after its plugin unloaded. */`

### `error_codes/forgePanel/lens-stale` — missing-in-rust

- Oracle canonical: `"forgePanel/lens-stale"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/client-ui-forge/src/types.ts:728` `RemoteErrorDetailsMap` — `/** The files the view shows are no longer the files the panel reads, so the view reads them again before asking. */`

### `error_codes/forgePanel/no-fork-point` — missing-in-rust

- Oracle canonical: `"forgePanel/no-fork-point"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/client-ui-forge/src/types.ts:696` `RemoteErrorDetailsMap` — `* default branch that HEAD shares history with and the checkout is not a worktree the Session created.`

### `error_codes/forgePanel/no-worktree` — missing-in-rust

- Oracle canonical: `"forgePanel/no-worktree"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/client-ui-forge/src/types.ts:671` `RemoteErrorDetailsMap` — `/** The Session has no created worktree to restore or leave. */`

### `error_codes/forgePanel/not-a-checkout` — missing-in-rust

- Oracle canonical: `"forgePanel/not-a-checkout"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/client-ui-forge/src/types.ts:692` `RemoteErrorDetailsMap` — `/** The Session's directory is not inside a Git checkout, so it has no local changes. */`

### `error_codes/forgePanel/not-bound` — missing-in-rust

- Oracle canonical: `"forgePanel/not-bound"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/client-ui-forge/src/types.ts:679` `RemoteErrorDetailsMap` — `/** The URL is not a visible binding of the Session that a provider serves, so the panel does not act on it. */`

### `error_codes/forgePanel/not-waiting` — missing-in-rust

- Oracle canonical: `"forgePanel/not-waiting"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/client-ui-forge/src/types.ts:675` `RemoteErrorDetailsMap` — `/** No message of the Session waits after a failed or stopped attempt to create its worktree. */`

### `error_codes/forgePanel/restore-failed` — missing-in-rust

- Oracle canonical: `"forgePanel/restore-failed"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/client-ui-forge/src/types.ts:677` `RemoteErrorDetailsMap` — `/** The removed worktree could not be checked out again; the message gives the reason. */`

### `error_codes/forgePanel/review-failed` — missing-in-rust

- Oracle canonical: `"forgePanel/review-failed"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/client-ui-forge/src/types.ts:724` `RemoteErrorDetailsMap` — `/** The code host did not provide the change request's review threads, or its status has not been read yet; the message says why. */`

### `error_codes/forgePanel/review-unsupported` — missing-in-rust

- Oracle canonical: `"forgePanel/review-unsupported"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/client-ui-forge/src/types.ts:722` `RemoteErrorDetailsMap` — `/** The code host's provider cannot read review threads, so the changes view shows none. */`

### `error_codes/forgePanel/reviewers-failed` — missing-in-rust

- Oracle canonical: `"forgePanel/reviewers-failed"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/client-ui-forge/src/types.ts:718` `RemoteErrorDetailsMap` — `/** The code host did not list the accounts a review can be requested from; the message says why. */`

### `error_codes/forgePanel/session-busy` — missing-in-rust

- Oracle canonical: `"forgePanel/session-busy"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/client-ui-forge/src/types.ts:673` `RemoteErrorDetailsMap` — `/** The Session's Agent is not loaded or has other work, so its checkout cannot change now. */`

### `error_codes/forgePanel/session-started` — missing-in-rust

- Oracle canonical: `"forgePanel/session-started"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/client-ui-forge/src/types.ts:661` `RemoteErrorDetailsMap` — `/** A turn of the Session has started, or its worktree was created, so its worktree request can no longer change. */`

### `error_codes/forgePanel/stale-head` — missing-in-rust

- Oracle canonical: `"forgePanel/stale-head"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/client-ui-forge/src/types.ts:685` `RemoteErrorDetailsMap` — `* request again at once, so a later status names the current head.`

### `error_codes/forgePanel/unrecognized-url` — missing-in-rust

- Oracle canonical: `"forgePanel/unrecognized-url"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/client-ui-forge/src/types.ts:659` `RemoteErrorDetailsMap` — `/** No registered provider serves the change request URL. */`

### `error_codes/forgePanel/viewed-failed` — missing-in-rust

- Oracle canonical: `"forgePanel/viewed-failed"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/client-ui-forge/src/types.ts:716` `RemoteErrorDetailsMap` — `/** The code host did not provide the signed-in user's viewed marks on the change request's files; the message says why. */`

### `error_codes/forgePanel/worktrees-unavailable` — missing-in-rust

- Oracle canonical: `"forgePanel/worktrees-unavailable"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/client-ui-forge/src/types.ts:663` `RemoteErrorDetailsMap` — `/** No worktree service is mounted. */`

### `error_codes/job/not-found` — missing-in-rust

- Oracle canonical: `"job/not-found"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/job-controller/src/types.ts:43` `RemoteErrorDetailsMap` — `/** The session's job list no longer carries a killable row under that id. */`

### `error_codes/liveshareShares/audit-unavailable` — missing-in-rust

- Oracle canonical: `"liveshareShares/audit-unavailable"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/liveshare/src/share-api-types.ts:350` `RemoteErrorDetailsMap` — `/** The Relay's audit trail could not be read; `body` carries a relay answer unchanged. */`

### `error_codes/liveshareShares/endpoint-not-offered` — missing-in-rust

- Oracle canonical: `"liveshareShares/endpoint-not-offered"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/liveshare/src/share-api-types.ts:345` `RemoteErrorDetailsMap` — `/** A submitted policy names an endpoint the platform catalog does not offer. */`

### `error_codes/liveshareShares/invalid-access-mode` — missing-in-rust

- Oracle canonical: `"liveshareShares/invalid-access-mode"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/liveshare/src/share-api-types.ts:317` `RemoteErrorDetailsMap` — `/** The requested access mode is not one this build stores. */`

### `error_codes/liveshareShares/invalid-allows-fork` — missing-in-rust

- Oracle canonical: `"liveshareShares/invalid-allows-fork"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/liveshare/src/share-api-types.ts:321` `RemoteErrorDetailsMap` — `/** The requested fork switch is not a boolean. */`

### `error_codes/liveshareShares/invalid-capabilities` — missing-in-rust

- Oracle canonical: `"liveshareShares/invalid-capabilities"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/liveshare/src/share-api-types.ts:325` `RemoteErrorDetailsMap` — `/** The submitted capability selection is not a list of plugin groups. */`

### `error_codes/liveshareShares/invalid-relay` — missing-in-rust

- Oracle canonical: `"liveshareShares/invalid-relay"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/liveshare/src/share-api-types.ts:327` `RemoteErrorDetailsMap` — `/** The requested Relay address is not a usable base URL. */`

### `error_codes/liveshareShares/invalid-relay-url` — missing-in-rust

- Oracle canonical: `"liveshareShares/invalid-relay-url"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/liveshare/src/share-api-types.ts:329` `RemoteErrorDetailsMap` — `/** The posted Relay address is neither null nor a string, or does not normalize. */`

### `error_codes/liveshareShares/invalid-session-mode` — missing-in-rust

- Oracle canonical: `"liveshareShares/invalid-session-mode"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/liveshare/src/share-api-types.ts:323` `RemoteErrorDetailsMap` — `/** The requested tier is not one this build drives. */`

### `error_codes/liveshareShares/invalid-ttl` — missing-in-rust

- Oracle canonical: `"liveshareShares/invalid-ttl"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/liveshare/src/share-api-types.ts:319` `RemoteErrorDetailsMap` — `/** The requested lifetime is not a positive safe-integer count of minutes within the ceiling. */`

### `error_codes/liveshareShares/missing-permission` — missing-in-rust

- Oracle canonical: `"liveshareShares/missing-permission"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/liveshare/src/share-api-types.ts:315` `RemoteErrorDetailsMap` — `/** A permission update named neither the tier nor the fork switch. */`

### `error_codes/liveshareShares/missing-session-id` — missing-in-rust

- Oracle canonical: `"liveshareShares/missing-session-id"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/liveshare/src/share-api-types.ts:313` `RemoteErrorDetailsMap` — `/** A creation or publish check named no Session. */`

### `error_codes/liveshareShares/missing-session-ids` — missing-in-rust

- Oracle canonical: `"liveshareShares/missing-session-ids"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/liveshare/src/share-api-types.ts:302` `RemoteErrorDetailsMap` — `/** An addition named no usable Session id. */`

### `error_codes/liveshareShares/missing-share-id` — missing-in-rust

- Oracle canonical: `"liveshareShares/missing-share-id"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/liveshare/src/share-api-types.ts:300` `RemoteErrorDetailsMap` — `/** A share-writing request named no share. */`

### `error_codes/liveshareShares/owner-login-required` — missing-in-rust

- Oracle canonical: `"liveshareShares/owner-login-required"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/liveshare/src/share-api-types.ts:333` `RemoteErrorDetailsMap` — `/** Creating a share requires a verified owner credential at the effective Relay. */`

### `error_codes/liveshareShares/owner-state-held` — missing-in-rust

- Oracle canonical: `"liveshareShares/owner-state-held"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/liveshare/src/share-api-types.ts:341` `RemoteErrorDetailsMap` — `/** Another running host owns the owner state, so this host refuses to change the shares. */`

### `error_codes/liveshareShares/owner-state-unavailable` — missing-in-rust

- Oracle canonical: `"liveshareShares/owner-state-unavailable"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/liveshare/src/share-api-types.ts:339` `RemoteErrorDetailsMap` — `/** The owner state file could not be written; the previous record is still in force. */`

### `error_codes/liveshareShares/relay-unavailable` — missing-in-rust

- Oracle canonical: `"liveshareShares/relay-unavailable"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/liveshare/src/share-api-types.ts:337` `RemoteErrorDetailsMap` — `/** The Relay did not accept the registration this host attempted. */`

### `error_codes/liveshareShares/relay-upgrade-required` — missing-in-rust

- Oracle canonical: `"liveshareShares/relay-upgrade-required"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/liveshare/src/share-api-types.ts:335` `RemoteErrorDetailsMap` — `/** The effective Relay predates owner identity binding, so a verified credential cannot help. */`

### `error_codes/liveshareShares/relay-url-required` — missing-in-rust

- Oracle canonical: `"liveshareShares/relay-url-required"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/liveshare/src/share-api-types.ts:331` `RemoteErrorDetailsMap` — `/** No Liveshare server address is saved, so the request has nowhere to publish or probe. */`

### `error_codes/liveshareShares/session-workspace-mismatch` — missing-in-rust

- Oracle canonical: `"liveshareShares/session-workspace-mismatch"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/liveshare/src/share-api-types.ts:308` `RemoteErrorDetailsMap` — `/** A source Session belongs to a different Workspace than the share's other sources. */`

### `error_codes/liveshareShares/session-workspace-unknown` — missing-in-rust

- Oracle canonical: `"liveshareShares/session-workspace-unknown"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/liveshare/src/share-api-types.ts:306` `RemoteErrorDetailsMap` — `/** A source Session belongs to no Workspace. */`

### `error_codes/liveshareShares/share-not-found` — missing-in-rust

- Oracle canonical: `"liveshareShares/share-not-found"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/liveshare/src/share-api-types.ts:298` `RemoteErrorDetailsMap` — `/** No share this host publishes carries the requested id. */`

### `error_codes/liveshareShares/unknown-plugin` — missing-in-rust

- Oracle canonical: `"liveshareShares/unknown-plugin"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/liveshare/src/share-api-types.ts:343` `RemoteErrorDetailsMap` — `/** A submitted capability names a plugin that offers no viewer endpoints. */`

### `error_codes/liveshareShares/workspace-unavailable` — missing-in-rust

- Oracle canonical: `"liveshareShares/workspace-unavailable"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/liveshare/src/share-api-types.ts:304` `RemoteErrorDetailsMap` — `/** The composition mounts no Workspace registry, so source placement cannot be checked. */`

### `error_codes/llm/model-discovery-rejected` — missing-in-rust

- Oracle canonical: `"llm/model-discovery-rejected"`
- Rust canonical: `null`
- Oracle evidence: `packages/llm/llm/src/types.ts:328` `RemoteErrorDetailsMap` — `/** A draft provider interrogation refused or failed. */`

### `error_codes/pairing/read-failed` — missing-in-rust

- Oracle canonical: `"pairing/read-failed"`
- Rust canonical: `null`
- Oracle evidence: `packages/client/remote-connection/src/client/pairing-resource.ts:18` `RemoteErrorDetailsMap` — `/** The approval-list read failed before a response was received. */`

### `error_codes/plan/invalid-address` — missing-in-rust

- Oracle canonical: `"plan/invalid-address"`
- Rust canonical: `null`
- Oracle evidence: `packages/client/ui-plan/src/client/plan-resource.ts:10` `RemoteErrorDetailsMap` — `/** The resource URL does not identify a plan invocation. */`

### `error_codes/plan/not-found` — missing-in-rust

- Oracle canonical: `"plan/not-found"`
- Rust canonical: `null`
- Oracle evidence: `packages/client/ui-plan/src/client/plan-resource.ts:12` `RemoteErrorDetailsMap` — `/** The Session has no readable plan for this invocation. */`

### `error_codes/plan/read-failed` — missing-in-rust

- Oracle canonical: `"plan/read-failed"`
- Rust canonical: `null`
- Oracle evidence: `packages/client/ui-plan/src/client/plan-resource.ts:14` `RemoteErrorDetailsMap` — `/** The Session history read failed. */`

### `error_codes/plugin-manager/detail-unavailable` — missing-in-rust

- Oracle canonical: `"plugin-manager/detail-unavailable"`
- Rust canonical: `null`
- Oracle evidence: `packages/boot/plugin-manager/src/types.ts:19` `RemoteErrorDetailsMap` — `* not exist. Bundle files come from local directories and public CDNs, which never answer `denied`.`

### `error_codes/plugin-manager/invalid-language` — missing-in-rust

- Oracle canonical: `"plugin-manager/invalid-language"`
- Rust canonical: `null`
- Oracle evidence: `packages/boot/plugin-manager/src/types.ts:14` `RemoteErrorDetailsMap` — `/** The display language is not a BCP 47 language id. */`

### `error_codes/plugin-manager/unknown-bundle` — missing-in-rust

- Oracle canonical: `"plugin-manager/unknown-bundle"`
- Rust canonical: `null`
- Oracle evidence: `packages/boot/plugin-manager/src/types.ts:12` `RemoteErrorDetailsMap` — `/** The profile lists no such bundle, or its directory cannot be resolved. */`

### `error_codes/plugin-market/detail-unavailable` — missing-in-rust

- Oracle canonical: `"plugin-market/detail-unavailable"`
- Rust canonical: `null`
- Oracle evidence: `packages/boot/plugin-market/src/types.ts:28` `RemoteErrorDetailsMap` — `* file that does not exist.`

### `error_codes/plugin-market/fetch-failed` — missing-in-rust

- Oracle canonical: `"plugin-market/fetch-failed"`
- Rust canonical: `null`
- Oracle evidence: `packages/boot/plugin-market/src/types.ts:14` `RemoteErrorDetailsMap` — `/** The source did not supply the index, or the index exceeded its size limit. */`

### `error_codes/plugin-market/invalid-index` — missing-in-rust

- Oracle canonical: `"plugin-market/invalid-index"`
- Rust canonical: `null`
- Oracle evidence: `packages/boot/plugin-market/src/types.ts:16` `RemoteErrorDetailsMap` — `/** The fetched document is not valid format-1 JSON; `path` names the offending JSON value. */`

### `error_codes/plugin-market/invalid-index-url` — missing-in-rust

- Oracle canonical: `"plugin-market/invalid-index-url"`
- Rust canonical: `null`
- Oracle evidence: `packages/boot/plugin-market/src/types.ts:10` `RemoteErrorDetailsMap` — `/** An index address is invalid for its HTTP(S) or Git source. */`

### `error_codes/plugin-market/invalid-query` — missing-in-rust

- Oracle canonical: `"plugin-market/invalid-query"`
- Rust canonical: `null`
- Oracle evidence: `packages/boot/plugin-market/src/types.ts:18` `RemoteErrorDetailsMap` — `/** A search page request is out of range; `field` names the offending query field. */`

### `error_codes/plugin-market/settings-unavailable` — missing-in-rust

- Oracle canonical: `"plugin-market/settings-unavailable"`
- Rust canonical: `null`
- Oracle evidence: `packages/boot/plugin-market/src/types.ts:20` `RemoteErrorDetailsMap` — `/** Index sources cannot be saved without the settings service and this service's profile entry. */`

### `error_codes/plugin-market/unknown-index` — missing-in-rust

- Oracle canonical: `"plugin-market/unknown-index"`
- Rust canonical: `null`
- Oracle evidence: `packages/boot/plugin-market/src/types.ts:12` `RemoteErrorDetailsMap` — `/** The URL is not one of the configured index sources. */`

### `error_codes/plugin-market/unknown-plugin` — missing-in-rust

- Oracle canonical: `"plugin-market/unknown-plugin"`
- Rust canonical: `null`
- Oracle evidence: `packages/boot/plugin-market/src/types.ts:22` `RemoteErrorDetailsMap` — `/** The index lists no such plugin or version. */`

### `error_codes/remote-access/denied` — missing-in-rust

- Oracle canonical: `"remote-access/denied"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/remote-access/src/types.ts:119` `RemoteErrorDetailsMap` — `interface RemoteErrorDetailsMap {`

### `error_codes/remote-connection/disposed` — missing-in-rust

- Oracle canonical: `"remote-connection/disposed"`
- Rust canonical: `null`
- Oracle evidence: `packages/client/remote-connection/src/types.ts:41` `RemoteErrorDetailsMap` — `'remote-connection/owner-required': Record<string, never>`

### `error_codes/remote-connection/owner-required` — missing-in-rust

- Oracle canonical: `"remote-connection/owner-required"`
- Rust canonical: `null`
- Oracle evidence: `packages/client/remote-connection/src/types.ts:40` `RemoteErrorDetailsMap` — `interface RemoteErrorDetailsMap {`

### `error_codes/remote-connection/token-unavailable` — missing-in-rust

- Oracle canonical: `"remote-connection/token-unavailable"`
- Rust canonical: `null`
- Oracle evidence: `packages/client/remote-connection/src/types.ts:44` `RemoteErrorDetailsMap` — `/** The optional Token provider did not publish a login URL for this application. */`

### `error_codes/remote-connection/unavailable` — missing-in-rust

- Oracle canonical: `"remote-connection/unavailable"`
- Rust canonical: `null`
- Oracle evidence: `packages/client/remote-connection/src/types.ts:42` `RemoteErrorDetailsMap` — `'remote-connection/disposed': Record<string, never>`

### `error_codes/remote-connection/url-too-long` — missing-in-rust

- Oracle canonical: `"remote-connection/url-too-long"`
- Rust canonical: `null`
- Oracle evidence: `packages/client/remote-connection/src/types.ts:45` `RemoteErrorDetailsMap` — `'remote-connection/token-unavailable': Record<string, never>`

### `error_codes/schedule/input-invalid` — missing-in-rust

- Oracle canonical: `"schedule/input-invalid"`
- Rust canonical: `null`
- Oracle evidence: `packages/schedule/schedule/src/types.ts:599` `RemoteErrorDetailsMap` — `/** The Schedule request failed validation before it was stored. */`

### `error_codes/schedule/target-archived` — missing-in-rust

- Oracle canonical: `"schedule/target-archived"`
- Rust canonical: `null`
- Oracle evidence: `packages/schedule/schedule/src/types.ts:601` `RemoteErrorDetailsMap` — `/** A delivery or run reached a `session` target that the Workspace registry lists as archived. */`

### `error_codes/session-status/not-found` — missing-in-rust

- Oracle canonical: `"session-status/not-found"`
- Rust canonical: `null`
- Oracle evidence: `packages/client/ui-session-status/src/types.ts:27` `RemoteErrorDetailsMap` — `/** The requested Session does not exist. */`

### `error_codes/session-status/unavailable` — missing-in-rust

- Oracle canonical: `"session-status/unavailable"`
- Rust canonical: `null`
- Oracle evidence: `packages/client/ui-session-status/src/types.ts:29` `RemoteErrorDetailsMap` — `/** Reading state could not be updated; the previous value remains visible. */`

### `error_codes/session/agent-busy` — missing-in-rust

- Oracle canonical: `"session/agent-busy"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/session-controller/src/types.ts:188` `RemoteErrorDetailsMap` — `'session/writer-held': { readonly sessionId: SessionId }`

### `error_codes/session/attachment-invalid` — missing-in-rust

- Oracle canonical: `"session/attachment-invalid"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/session-controller/src/types.ts:194` `RemoteErrorDetailsMap` — `readonly requestedPreset: string`

### `error_codes/session/conflict` — missing-in-rust

- Oracle canonical: `"session/conflict"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/session-controller/src/types.ts:181` `RemoteErrorDetailsMap` — `'session/model-unavailable': { readonly provider: string; readonly model: string }`

### `error_codes/session/fork-unavailable` — missing-in-rust

- Oracle canonical: `"session/fork-unavailable"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/session-controller/src/types.ts:199` `RemoteErrorDetailsMap` — `'session/title-invalid': { readonly sessionId: SessionId }`

### `error_codes/session/invalid-time-zone` — missing-in-rust

- Oracle canonical: `"session/invalid-time-zone"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/session-controller/src/types.ts:189` `RemoteErrorDetailsMap` — `'session/agent-busy': { readonly reason: string }`

### `error_codes/session/migration-required` — missing-in-rust

- Oracle canonical: `"session/migration-required"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/session-controller/src/types.ts:200` `RemoteErrorDetailsMap` — `'session/fork-unavailable': { readonly sessionId: SessionId }`

### `error_codes/session/model-unavailable` — missing-in-rust

- Oracle canonical: `"session/model-unavailable"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/session-controller/src/types.ts:180` `RemoteErrorDetailsMap` — `'session/provider-models-unavailable': { readonly provider: string }`

### `error_codes/session/not-found` — missing-in-rust

- Oracle canonical: `"session/not-found"`
- Rust canonical: `null`
- Oracle evidence: `packages/core/session/src/types.ts:578` `RemoteErrorDetailsMap` — `/** The named Session does not exist; produced by every layer that resolves a SessionId. */`

### `error_codes/session/observation-ended` — missing-in-rust

- Oracle canonical: `"session/observation-ended"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/session-controller/src/types.ts:175` `RemoteErrorDetailsMap` — `/** A wait observation ended before a stopping state; the caller should reread. */`

### `error_codes/session/projections-unavailable` — missing-in-rust

- Oracle canonical: `"session/projections-unavailable"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/session-controller/src/types.ts:185` `RemoteErrorDetailsMap` — `readonly existingCwd?: string`

### `error_codes/session/provider-credentials-unavailable` — missing-in-rust

- Oracle canonical: `"session/provider-credentials-unavailable"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/session-controller/src/types.ts:178` `RemoteErrorDetailsMap` — `'session/wait-timeout': Record<string, never>`

### `error_codes/session/provider-models-unavailable` — missing-in-rust

- Oracle canonical: `"session/provider-models-unavailable"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/session-controller/src/types.ts:179` `RemoteErrorDetailsMap` — `'session/provider-credentials-unavailable': Record<string, never>`

### `error_codes/session/queue-item-not-found` — missing-in-rust

- Oracle canonical: `"session/queue-item-not-found"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/session-controller/src/types.ts:196` `RemoteErrorDetailsMap` — `'session/attachment-invalid': { readonly reason: string }`

### `error_codes/session/steer-unavailable` — missing-in-rust

- Oracle canonical: `"session/steer-unavailable"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/session-controller/src/types.ts:197` `RemoteErrorDetailsMap` — `'session/queue-item-not-found': { readonly itemId: MessageId }`

### `error_codes/session/title-invalid` — missing-in-rust

- Oracle canonical: `"session/title-invalid"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/session-controller/src/types.ts:198` `RemoteErrorDetailsMap` — `'session/steer-unavailable': { readonly itemId: MessageId }`

### `error_codes/session/wait-timeout` — missing-in-rust

- Oracle canonical: `"session/wait-timeout"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/session-controller/src/types.ts:177` `RemoteErrorDetailsMap` — `/** No state arrived before the deadline; a timeout after a state returns its value instead. */`

### `error_codes/session/workspace-attach-failed` — missing-in-rust

- Oracle canonical: `"session/workspace-attach-failed"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/session-controller/src/types.ts:190` `RemoteErrorDetailsMap` — `'session/invalid-time-zone': { readonly value: string }`

### `error_codes/session/writer-held` — missing-in-rust

- Oracle canonical: `"session/writer-held"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/session-controller/src/types.ts:187` `RemoteErrorDetailsMap` — `'session/projections-unavailable': Record<string, never>`

### `error_codes/settings/conflict` — missing-in-rust

- Oracle canonical: `"settings/conflict"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/settings-controller/src/types.ts:19` `RemoteErrorDetailsMap` — `* than an invalid request: the caller must re-read and re-apply.`

### `error_codes/settings/rejected` — missing-in-rust

- Oracle canonical: `"settings/rejected"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/settings-controller/src/types.ts:14` `RemoteErrorDetailsMap` — `* namespace, a read-only provider, schema validation, storage.`

### `error_codes/speech/invalid-audio` — missing-in-rust

- Oracle canonical: `"speech/invalid-audio"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/api-speech-to-text/src/types.ts:7` `RemoteErrorDetailsMap` — `/** Audio encoding or intake limits prevented transcription. */`

### `error_codes/speech/transcription-failed` — missing-in-rust

- Oracle canonical: `"speech/transcription-failed"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/api-speech-to-text/src/types.ts:9` `RemoteErrorDetailsMap` — `/** The selected provider rejected transcription. */`

### `error_codes/subagent/attachment-invalid` — missing-in-rust

- Oracle canonical: `"subagent/attachment-invalid"`
- Rust canonical: `null`
- Oracle evidence: `packages/subagent/subagent/src/control-types.ts:122` `RemoteErrorDetailsMap` — `/** Image admission or model image-capability refusal. */`

### `error_codes/subagent/catalog-diagnostic` — missing-in-rust

- Oracle canonical: `"subagent/catalog-diagnostic"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/session-controller/src/types.ts:204` `RemoteErrorDetailsMap` — `readonly childSessionId: SessionId`

### `error_codes/subagent/delivery-unavailable` — missing-in-rust

- Oracle canonical: `"subagent/delivery-unavailable"`
- Rust canonical: `null`
- Oracle evidence: `packages/subagent/subagent/src/control-types.ts:124` `RemoteErrorDetailsMap` — `/** The child exists but its inbox cannot admit the message now. */`

### `error_codes/subagent/invalid-time-zone` — missing-in-rust

- Oracle canonical: `"subagent/invalid-time-zone"`
- Rust canonical: `null`
- Oracle evidence: `packages/subagent/subagent/src/control-types.ts:116` `RemoteErrorDetailsMap` — `/** A browser-supplied zone is neither UTC nor a canonical IANA name. */`

### `error_codes/subagent/not-found` — missing-in-rust

- Oracle canonical: `"subagent/not-found"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/session-controller/src/types.ts:201` `RemoteErrorDetailsMap` — `'session/migration-required': { readonly sessionId: SessionId }`

### `error_codes/subagent/not-resumable` — missing-in-rust

- Oracle canonical: `"subagent/not-resumable"`
- Rust canonical: `null`
- Oracle evidence: `packages/subagent/subagent/src/control-types.ts:118` `RemoteErrorDetailsMap` — `/** The addressed child cannot take a continuation. */`

### `error_codes/subagent/unauthorized` — missing-in-rust

- Oracle canonical: `"subagent/unauthorized"`
- Rust canonical: `null`
- Oracle evidence: `packages/subagent/subagent/src/control-types.ts:120` `RemoteErrorDetailsMap` — `/** The supplied address or live subagent-tree identity could not be verified. */`

### `error_codes/terminal/control-unavailable` — missing-in-rust

- Oracle canonical: `"terminal/control-unavailable"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/terminal-controller/src/types.ts:9` `RemoteErrorDetailsMap` — `/** Input or resize was refused without invalidating the output attachment. */`

### `error_codes/terminal/limit-reached` — missing-in-rust

- Oracle canonical: `"terminal/limit-reached"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/terminal-controller/src/types.ts:11` `RemoteErrorDetailsMap` — `/** Retained screens and pending allocations consume the Session's terminal quota. */`

### `error_codes/terminal/unavailable` — missing-in-rust

- Oracle canonical: `"terminal/unavailable"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/terminal-controller/src/types.ts:7` `RemoteErrorDetailsMap` — `/** The terminal identity is missing or has begun process cleanup. */`

### `error_codes/terminal/view` — missing-in-rust

- Oracle canonical: `"terminal/view"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/terminal-controller/src/client/model.ts:23` `RemoteErrorDetailsMap` — `/** Client terminal failure preserved through the Remote stream supervisor. */`

### `error_codes/workspace-file/not-directory` — missing-in-rust

- Oracle canonical: `"workspace-file/not-directory"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/workspace-files/src/types.ts:225` `RemoteErrorDetailsMap` — `/** The path is not a directory, so it has no children to list. */`

### `error_codes/workspace-file/not-found` — missing-in-rust

- Oracle canonical: `"workspace-file/not-found"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/workspace-files/src/types.ts:212` `RemoteErrorDetailsMap` — `/** No entry exists at that path inside the workspace. */`

### `error_codes/workspace-file/not-regular-file` — missing-in-rust

- Oracle canonical: `"workspace-file/not-regular-file"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/workspace-files/src/types.ts:220` `RemoteErrorDetailsMap` — `/** The path is not a regular file, so it has no text to read. */`

### `error_codes/workspace-file/not-text` — missing-in-rust

- Oracle canonical: `"workspace-file/not-text"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/workspace-files/src/types.ts:218` `RemoteErrorDetailsMap` — `/** The content read so far is not decodable UTF-8 text, or the page carries NUL bytes. */`

### `error_codes/workspace-file/outside-workspace` — missing-in-rust

- Oracle canonical: `"workspace-file/outside-workspace"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/workspace-files/src/types.ts:214` `RemoteErrorDetailsMap` — `/** The directory listing or watch path resolves outside the Session's workspace root. */`

### `error_codes/workspace-file/search-failed` — missing-in-rust

- Oracle canonical: `"workspace-file/search-failed"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/workspace-files/src/types.ts:208` `RemoteErrorDetailsMap` — `/** Search cannot run: missing subprocess, launch/execution failure, or configured timeout. */`

### `error_codes/workspace-file/too-large` — missing-in-rust

- Oracle canonical: `"workspace-file/too-large"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/workspace-files/src/types.ts:216` `RemoteErrorDetailsMap` — `/** The requested page exceeds the configured byte cap; nothing is returned. */`

### `error_codes/workspace-file/unknown-workspace` — missing-in-rust

- Oracle canonical: `"workspace-file/unknown-workspace"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/workspace-files/src/client/types.ts:38` `RemoteErrorDetailsMap` — `* are resolved by the Host without a Client Session summary.`

### `error_codes/workspace-file/unsupported-address` — missing-in-rust

- Oracle canonical: `"workspace-file/unsupported-address"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/workspace-files/src/client/types.ts:31` `RemoteErrorDetailsMap` — `* `absolute/<absolute path>`. Raised by the Client provider; the Host never`

### `error_codes/workspace-file/watch-unsupported` — missing-in-rust

- Oracle canonical: `"workspace-file/watch-unsupported"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/workspace-files/src/types.ts:210` `RemoteErrorDetailsMap` — `/** The filesystem provider cannot initialize a watch for this target. */`

### `error_codes/workspace/invalid-path` — missing-in-rust

- Oracle canonical: `"workspace/invalid-path"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/workspace-controller/src/types.ts:34` `RemoteErrorDetailsMap` — `/** The requested directory cannot back a Workspace. */`

### `error_codes/workspace/move-invalid` — missing-in-rust

- Oracle canonical: `"workspace/move-invalid"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/workspace-controller/src/types.ts:47` `RemoteErrorDetailsMap` — `/** The Session or its anchor is not in the Workspace's manual order. */`

### `error_codes/workspace/name-conflict` — missing-in-rust

- Oracle canonical: `"workspace/name-conflict"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/workspace-controller/src/types.ts:36` `RemoteErrorDetailsMap` — `/** Another Workspace already uses the requested name. */`

### `error_codes/workspace/not-found` — missing-in-rust

- Oracle canonical: `"workspace/not-found"`
- Rust canonical: `null`
- Oracle evidence: `packages/workspace/workspace/src/types.ts:25` `RemoteErrorDetailsMap` — `/** No registration carries that Workspace identity. */`

### `error_codes/workspace/session-active` — missing-in-rust

- Oracle canonical: `"workspace/session-active"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/workspace-controller/src/types.ts:41` `RemoteErrorDetailsMap` — `* without a write; `activity` names what must stop first.`

### `http_routes` — missing-in-rust

- Oracle canonical: `"/"`
- Rust canonical: `null`
- Oracle evidence: `packages/client/remote-connection/src/index.ts:150` `http-route` — `kind: 'exact', path: '/', auth: 'anonymous',`

### `http_routes//api/changes.summary` — missing-in-rust

- Oracle canonical: `"/api/changes.summary"`
- Rust canonical: `null`
- Oracle evidence: `packages/client/ui-deliverables/src/present-open.ts:27` `http-route` — `path: CHANGED_FILES_PATH, methods: ['GET'], requestBody: 'buffered',`

### `http_routes//api/deepseek-chat-import/archive` — missing-in-rust

- Oracle canonical: `"/api/deepseek-chat-import/archive"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/deepseek-chat-import/src/index.ts:94` `http-route` — `() => ctx.connection.fetch.register({ path: UPLOAD_PATH, methods: ['POST'], requestBody: 'streaming', fetch: route }),`

### `http_routes//api/experimental-inspector/bootstrap` — missing-in-rust

- Oracle canonical: `"/api/experimental-inspector/bootstrap"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/inspector/src/host/plugin.ts:66` `http-route` — `path: INSPECTOR_BOOTSTRAP_PATH, methods: ['GET'], requestBody: 'buffered',`

### `http_routes//api/file` — missing-in-rust

- Oracle canonical: `"/api/file"`
- Rust canonical: `null`
- Oracle evidence: `packages/api/session-controller/src/media-references.ts:78` `http-route` — `path: '/api/file',`

### `http_routes//api/liveshare.ownerCredential` — missing-in-rust

- Oracle canonical: `"/api/liveshare.ownerCredential"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/liveshare/src/host/owner-http-routes.ts:163` `http-route` — `path: '/api/liveshare.ownerCredential',`

### `http_routes//api/liveshare.ownerLoginStart` — missing-in-rust

- Oracle canonical: `"/api/liveshare.ownerLoginStart"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/liveshare/src/host/owner-http-routes.ts:207` `http-route` — `path: '/api/liveshare.ownerLoginStart',`

### `http_routes//api/plugin-manager/detail-file` — missing-in-rust

- Oracle canonical: `"/api/plugin-manager/detail-file"`
- Rust canonical: `null`
- Oracle evidence: `packages/boot/plugin-manager/src/index.ts:400` `http-route` — `path: DETAIL_FILE_PATH, methods: ['GET'], requestBody: 'buffered', fetch: request => this.serveDetailFile(request),`

### `http_routes//api/plugin-market/detail-file` — missing-in-rust

- Oracle canonical: `"/api/plugin-market/detail-file"`
- Rust canonical: `null`
- Oracle evidence: `packages/boot/plugin-market/src/index.ts:158` `http-route` — `path: DETAIL_FILE_PATH, methods: ['GET'], requestBody: 'buffered', fetch: request => this.serveDetailFile(request),`

### `http_routes//api/present.host` — missing-in-rust

- Oracle canonical: `"/api/present.host"`
- Rust canonical: `null`
- Oracle evidence: `packages/client/ui-deliverables/src/present-open.ts:22` `http-route` — `path: PRESENT_HOST_PATH, methods: ['GET'], requestBody: 'buffered',`

### `http_routes//api/session/uploadFileBinary` — missing-in-rust

- Oracle canonical: `"/api/session/uploadFileBinary"`
- Rust canonical: `null`
- Oracle evidence: `packages/client/file-upload/src/index.ts:81` `http-route` — `path: FILE_UPLOAD_PATH,`

### `http_routes//connect` — missing-in-rust

- Oracle canonical: `"/connect"`
- Rust canonical: `null`
- Oracle evidence: `packages/host/authentication-token/src/index.ts:63` `http-route` — `kind: 'exact', path: CONNECT_PATH, auth: 'anonymous',`

### `http_routes//inspector/devtools` — missing-in-rust

- Oracle canonical: `"/inspector/devtools"`
- Rust canonical: `null`
- Oracle evidence: `packages/experimental/inspector/src/host/plugin.ts:95` `http-route` — `kind: 'prefix', path: DEVTOOLS_PATH, auth: 'required',`

### `http_routes//open-in-app/apps` — missing-in-rust

- Oracle canonical: `"/open-in-app/apps"`
- Rust canonical: `null`
- Oracle evidence: `packages/host/open-in-app/src/index.ts:173` `http-route` — `path: OPEN_IN_APP_APPS_PATH,`

### `http_routes//open-in-app/icon` — missing-in-rust

- Oracle canonical: `"/open-in-app/icon"`
- Rust canonical: `null`
- Oracle evidence: `packages/host/open-in-app/src/index.ts:190` `http-route` — `path: OPEN_IN_APP_ICON_PREFIX_PATH,`

### `http_routes//open-in-app/open` — missing-in-rust

- Oracle canonical: `"/open-in-app/open"`
- Rust canonical: `null`
- Oracle evidence: `packages/host/open-in-app/src/index.ts:229` `http-route` — `path: OPEN_IN_APP_OPEN_PATH,`

### `http_routes//pairing/client.js` — missing-in-rust

- Oracle canonical: `"/pairing/client.js"`
- Rust canonical: `null`
- Oracle evidence: `packages/client/remote-connection/src/anonymous-assets.ts:15` `http-route` — `kind: 'exact', path: '/pairing/client.js', auth: 'anonymous',`

### `http_routes//plugins` — missing-in-rust

- Oracle canonical: `"/plugins"`
- Rust canonical: `null`
- Oracle evidence: `packages/client/modules/src/index.ts:715` `http-route` — `() => webCtx.webServer.register({ kind: 'prefix', path: PLUGIN_ROUTE, auth: 'anonymous', resource: request => this.fetchBundle(request) }),`

### `sdk_json_rpc/client_requests/approval/request` — missing-in-rust

- Oracle canonical: `{"method": "approval/request", "shape": "inline-object"}`
- Rust canonical: `null`
- Oracle evidence: `packages/sdk/protocol/src/types.ts:246` `HarnessSdkClientRequestMap` — `export interface HarnessSdkClientRequestMap {`

### `sdk_json_rpc/framing/error-envelope` — missing-in-rust

- Oracle canonical: `{"error_fields": ["code", "message"], "jsonrpc": "2.0", "required_fields": ["jsonrpc", "id", "error"]}`
- Rust canonical: `null`
- Oracle evidence: `packages/sdk/protocol/src/transport.ts:263` `JsonRpcLineTransport` — `this.write({ jsonrpc: '2.0', id, error: { code, message } })`

### `sdk_json_rpc/framing/handler-failure-code` — missing-in-rust

- Oracle canonical: `-32603`
- Rust canonical: `null`
- Oracle evidence: `packages/sdk/protocol/src/transport.ts:242` `JsonRpcLineTransport.writeError` — `this.writeError(id, -32603, error instanceof Error ? error.message : String(error))`

### `sdk_json_rpc/framing/malformed-lines-ignored` — missing-in-rust

- Oracle canonical: `true`
- Rust canonical: `null`
- Oracle evidence: `packages/sdk/protocol/src/transport.ts:212` `JsonRpcLineTransport.handleLine` — `// Only JSON syntax errors reach this catch; malformed peer lines are ignored.`

### `sdk_json_rpc/framing/method-not-found-code` — missing-in-rust

- Oracle canonical: `-32601`
- Rust canonical: `null`
- Oracle evidence: `packages/sdk/protocol/src/transport.ts:235` `JsonRpcLineTransport.writeError` — `this.writeError(id, -32601, `method not found: ${method}`)`

### `sdk_json_rpc/framing/newline-delimited-json` — missing-in-rust

- Oracle canonical: `{"framing": "newline-delimited-json", "terminator": "\\n"}`
- Rust canonical: `null`
- Oracle evidence: `packages/sdk/protocol/src/transport.ts:267` `JsonRpcLineTransport` — `this.output.write(`${JSON.stringify(message)}\n`)`

### `sdk_json_rpc/framing/notification-envelope` — missing-in-rust

- Oracle canonical: `{"jsonrpc": "2.0", "optional_fields": ["params"], "required_fields": ["jsonrpc", "method"]}`
- Rust canonical: `null`
- Oracle evidence: `packages/sdk/protocol/src/transport.ts:165` `JsonRpcLineTransport` — `this.write(params === undefined ? { jsonrpc: '2.0', method } : { jsonrpc: '2.0', method, params })`

### `sdk_json_rpc/framing/request-envelope` — missing-in-rust

- Oracle canonical: `{"id_prefix": "req_", "jsonrpc": "2.0", "required_fields": ["jsonrpc", "id", "method", "params"]}`
- Rust canonical: `null`
- Oracle evidence: `packages/sdk/protocol/src/transport.ts:129` `JsonRpcLineTransport` — `const message = { jsonrpc: '2.0', id, method, params }`

### `sdk_json_rpc/framing/result-envelope` — missing-in-rust

- Oracle canonical: `{"jsonrpc": "2.0", "required_fields": ["jsonrpc", "id", "result"]}`
- Rust canonical: `null`
- Oracle evidence: `packages/sdk/protocol/src/transport.ts:240` `JsonRpcLineTransport` — `this.write({ jsonrpc: '2.0', id, result })`

### `sdk_json_rpc/host_requests/user-question/ask` — missing-in-rust

- Oracle canonical: `{"method": "user-question/ask", "shape": "inline-object"}`
- Rust canonical: `null`
- Oracle evidence: `packages/sdk/protocol/src/types.ts:60` `HarnessSdkHostRequestMap` — `export interface HarnessSdkHostRequestMap {`

### `sdk_json_rpc/methods/initialize` — missing-in-rust

- Oracle canonical: `{"method": "initialize", "shape": "inline-object"}`
- Rust canonical: `null`
- Oracle evidence: `packages/sdk/protocol/src/types.ts:216` `HarnessSdkRequestMap` — `export interface HarnessSdkRequestMap {`

### `sdk_json_rpc/methods/session/prompt` — missing-in-rust

- Oracle canonical: `{"method": "session/prompt", "shape": "inline-object"}`
- Rust canonical: `null`
- Oracle evidence: `packages/sdk/protocol/src/types.ts:217` `HarnessSdkRequestMap` — `'initialize': { params: InitializeParams; result: InitializeResult }`

### `sdk_json_rpc/methods/session/query` — missing-in-rust

- Oracle canonical: `{"method": "session/query", "shape": "inline-object"}`
- Rust canonical: `null`
- Oracle evidence: `packages/sdk/protocol/src/types.ts:218` `HarnessSdkRequestMap` — `'session/prompt': { params: SessionPromptParams; result: SessionPromptResult }`

### `sdk_json_rpc/methods/session/resume` — missing-in-rust

- Oracle canonical: `{"method": "session/resume", "shape": "inline-object"}`
- Rust canonical: `null`
- Oracle evidence: `packages/sdk/protocol/src/types.ts:219` `HarnessSdkRequestMap` — `'session/query': { params: SessionQueryParams; result: SessionQueryResult }`

### `sdk_json_rpc/methods/session/wait` — missing-in-rust

- Oracle canonical: `{"method": "session/wait", "shape": "inline-object"}`
- Rust canonical: `null`
- Oracle evidence: `packages/sdk/protocol/src/types.ts:220` `HarnessSdkRequestMap` — `'session/resume': { params: SessionResumeParams; result: Record<string, never> }`

### `sdk_json_rpc/methods/session/working-directory/get` — missing-in-rust

- Oracle canonical: `{"method": "session/working-directory/get", "shape": "inline-object"}`
- Rust canonical: `null`
- Oracle evidence: `packages/sdk/protocol/src/types.ts:221` `HarnessSdkRequestMap` — `'session/wait': { params: SessionWaitParams; result: Record<string, never> }`

### `sdk_json_rpc/methods/session/working-directory/set` — missing-in-rust

- Oracle canonical: `{"method": "session/working-directory/set", "shape": "inline-object"}`
- Rust canonical: `null`
- Oracle evidence: `packages/sdk/protocol/src/types.ts:222` `HarnessSdkRequestMap` — `'session/working-directory/get': { params: SessionWorkingDirectoryParams; result: SessionWorkingDirectoryResult }`

### `sdk_json_rpc/methods/shutdown` — missing-in-rust

- Oracle canonical: `{"method": "shutdown", "shape": "inline-object"}`
- Rust canonical: `null`
- Oracle evidence: `packages/sdk/protocol/src/types.ts:223` `HarnessSdkRequestMap` — `'session/working-directory/set': { params: SessionWorkingDirectorySetParams; result: SessionWorkingDirectoryResult }`

### `sdk_json_rpc/notifications/session.event` — missing-in-rust

- Oracle canonical: `{"method": "session.event", "shape": "named-type"}`
- Rust canonical: `null`
- Oracle evidence: `packages/sdk/protocol/src/types.ts:201` `HarnessSdkNotificationMap` — `'user-question.cancelled': SdkUserQuestionCancelled`

### `sdk_json_rpc/notifications/session.query.completed` — missing-in-rust

- Oracle canonical: `{"method": "session.query.completed", "shape": "inline-object"}`
- Rust canonical: `null`
- Oracle evidence: `packages/sdk/protocol/src/types.ts:204` `HarnessSdkNotificationMap` — `/** Completion of a command query, including model activity and automatic goal rounds it starts. */`

### `sdk_json_rpc/notifications/session.status` — missing-in-rust

- Oracle canonical: `{"method": "session.status", "shape": "named-type"}`
- Rust canonical: `null`
- Oracle evidence: `packages/sdk/protocol/src/types.ts:202` `HarnessSdkNotificationMap` — `'session.event': SessionEventNotification`

### `sdk_json_rpc/notifications/subagent.finished` — missing-in-rust

- Oracle canonical: `{"method": "subagent.finished", "shape": "named-type"}`
- Rust canonical: `null`
- Oracle evidence: `packages/sdk/protocol/src/types.ts:211` `HarnessSdkNotificationMap` — `'subagent.started': SubagentStartedNotification`

### `sdk_json_rpc/notifications/subagent.started` — missing-in-rust

- Oracle canonical: `{"method": "subagent.started", "shape": "named-type"}`
- Rust canonical: `null`
- Oracle evidence: `packages/sdk/protocol/src/types.ts:208` `HarnessSdkNotificationMap` — `finalResponse: string`

### `sdk_json_rpc/notifications/user-question.cancelled` — missing-in-rust

- Oracle canonical: `{"method": "user-question.cancelled", "shape": "named-type"}`
- Rust canonical: `null`
- Oracle evidence: `packages/sdk/protocol/src/types.ts:200` `HarnessSdkNotificationMap` — `export interface HarnessSdkNotificationMap {`

## Matches

- `connection_rpc_envelope/client-request`
- `connection_rpc_envelope/endpoint-path-rules`
- `connection_rpc_envelope/failure`
- `connection_rpc_envelope/remote-call-payload`
- `connection_rpc_envelope/server-response`
- `connection_rpc_envelope/successful-result-attachments`
- `connection_rpc_envelope/successful-result-value-optional`
- `constants/API_PATH`
- `constants/REMOTE_EVENT_RESULT_ENDPOINT`
- `constants/REMOTE_EVENT_STREAM_ENDPOINT`
- `constants/REMOTE_STREAM_MUX_PATH`
- `error_codes/gateway/ambiguous-endpoint`
- `error_codes/gateway/arguments-invalid`
- `error_codes/gateway/bad-request`
- `error_codes/gateway/binding-invalid`
- `error_codes/gateway/cancelled`
- `error_codes/gateway/carrier-lost`
- `error_codes/gateway/context-failed`
- `error_codes/gateway/context-not-found`
- `error_codes/gateway/context-unavailable`
- `error_codes/gateway/definition-unavailable`
- `error_codes/gateway/input-invalid`
- `error_codes/gateway/interactions-forbidden`
- `error_codes/gateway/internal`
- `error_codes/gateway/invocation-unavailable`
- `error_codes/gateway/lookup-failed`
- `error_codes/gateway/lookup-not-found`
- `error_codes/gateway/lookup-unavailable`
- `error_codes/gateway/method-unavailable`
- `error_codes/gateway/peer-disposed`
- `error_codes/gateway/protocol`
- `error_codes/gateway/provider-mismatch`
- `error_codes/gateway/result-invalid`
- `error_codes/gateway/service-unavailable`
- `error_codes/gateway/signature-invalid`
- `error_codes/gateway/uplink-overflow`
- `http_routes//api`
- `http_routes//api/remote.mux`
- `remote_event_envelopes/frames/cancel`
- `remote_event_envelopes/frames/emit`
- `remote_event_envelopes/frames/ready`
- `remote_event_envelopes/frames/waterfall`
- `remote_stream_envelopes/client/cancel`
- `remote_stream_envelopes/client/end`
- `remote_stream_envelopes/client/item`
- `remote_stream_envelopes/client/open`
- `remote_stream_envelopes/event_rejection/shape`
- `remote_stream_envelopes/event_result/envelope`
- `remote_stream_envelopes/server/end`
- `remote_stream_envelopes/server/error`
- `remote_stream_envelopes/server/item`
