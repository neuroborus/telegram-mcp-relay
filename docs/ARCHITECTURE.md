# Architecture

## Current status

The binary now loads one TOML path and runs the shared library composition on Tokio's
current-thread runtime, with structured `tracing` diagnostics on stderr. It wires protected
SQLite, the bounded Telegram client, text/document delivery, the shared protected MCP endpoint,
one reply poller, typing, notices, retention/reclamation, opt-in history, authorized private
downloads, read-only current guidance and opt-in host delegation controls. The [public API reference](../README.md#public-tools-and-results)
describes the actual DTOs, resources, errors and handle permissions. Startup and supervision are
described under [runtime and ownership](#runtime-and-ownership), including graceful accepted-send
draining after SIGINT/SIGTERM in the binary or host cancellation through the embedding API.
The [agent-experience validation record](TESTING.md#agent-experience-composition-validation)
records complete mixed-protocol C6 and both locked release builds at
`e7575f2636480b35fa1da75134e337fadb9a4a00`. All fifteen planned steps reached DONE at
`70fedf8471b8981a802fa0085d527f6bd5d35645`; the separate
[extension HOST record](MEASUREMENTS.md#agent-experience-host-acceptance) scopes the later
installation, protocol, Telegram and confined-file observations.
The earlier coordinator [validation evidence](TESTING.md#recorded-validation-evidence)
reports successful complete workspace tests, including composition, shutdown and protocol
fixtures, at captured commit `968802371f94f51eedab66998eff6031762db5ea`. The
[mocked HOST benchmark](MEASUREMENTS.md#recorded-host-capture) measures the library-linked probe
with separate mock/driver accounting. User-unit verification initially failed because the
configured executable was absent, then
[passed after binary installation](MEASUREMENTS.md#unit-verification-and-remaining-acceptance).
That historical trial installed, enabled or started no service unit. The later
[dated baseline](MEASUREMENTS.md#dated-baseline-host-observations) records one bounded text-flow
cycle under a transient process and canonical-unit runtime failure `218/CAPABILITIES`.
Neither record supplies new-feature live acceptance or universal idle-host wake.
Reply ingestion authorizes input and commits replies/dispositions with the cursor.
A cancellable single-consumer long poller drives it.
Bounded library inbox snapshots, pre-processing claims, durable processing-start,
explicit reconciliation and acknowledgment operations are available. MCP registration and
outbound tools, read-only inbox resources and inbox/processing/acknowledgment tools are
available. Modern resource subscriptions deliver bounded post-commit inbox invalidations;
bounded asks use the common claim path without disabling events. Confirmed processing now drives
one shared, capped typing scheduler in the library and consumes one start acknowledgment
attempt per reply: a 👀 reaction by default, or threaded text.
Durable notice-attempt arbitration and one bounded factual-notice dispatcher are available
in the library, including service-Reply loop suppression across restart and uncertain sends.
Indexed bounded retention cleanup, incremental disk reclamation and a startup/daily library
scheduler are included in daemon composition.

The library now provides centralized validated TOML settings and typed, redacted startup
errors in `config`/`error`, with protected Unix secret resolution under `config::secrets`.
Parsing has no side effects; startup resolves secrets before opening storage or listeners.
See [configuration](CONFIGURATION.md).

Pure title normalization and outbound formatting now live in `domain::outbound`, with typed
length errors in `error`. These functions perform no network or database effects. Text delivery
and document delivery use them before admission and sends.

The complete dependency resolution lives in `Cargo.lock`. The release profile enables thin
LTO, one codegen unit and stripping.
Add dependencies only as their implementations land.

The following boundaries are the intended MVP design from
[the specification](product/TECHNICAL_SPECIFICATION.md), especially sections 3–13.
Replace intended claims with verified implementation details as each component lands; record
the actual tested SDK/protocol versions and any compatibility gaps here.

## Dependency baseline

The 2026-10-29 dependency review used cached published crates.io packages and registry metadata.
Archive checksums matched the registry, and the inspected extracted sources matched those
archives. Telegram documentation was reviewed from a saved official API reference; no live
Telegram requests or MCP interoperability tests have been performed.

| Dependency | Selected version | Direct features (defaults disabled) | Purpose |
| --- | --- | --- | --- |
| [rmcp](https://docs.rs/crate/rmcp/3.8.0/features) | 3.8.0 | `server`, `transport-streamable-http-server` | Official MCP server, schema support and shared HTTP transport foundation |
| [Tokio](https://docs.rs/crate/tokio/1.54.1/features) | 1.54.1 | `fs`, `io-util`, `macros`, `net`, `rt`, `signal`, `sync`, `time` | Current-thread runtime, loopback listener, bounded I/O/admission, deadlines and Unix shutdown signals |
| [tracing](https://docs.rs/crate/tracing/0.1.44/features) | 0.1.44 | `std` | Structured diagnostic events |
| [tracing-subscriber](https://docs.rs/crate/tracing-subscriber/0.3.23/features) | 0.3.23 | `fmt`, `std` | Fallible stderr diagnostic initialization with an INFO ceiling |
| [serde](https://docs.rs/crate/serde/1.0.229/features) | 1.0.229 | `derive`, `std` | Typed settings deserialization; already in the SDK graph |
| [toml](https://docs.rs/crate/toml/1.1.3/features) | 1.1.3+spec-1.1.0 | `parse`, `serde`, `std` | TOML input without display/serialization or ordering features |
| [rustix](https://docs.rs/crate/rustix/1.1.4/features) | 1.1.4 | `std`, `fs`, `process` | Safe descriptor opening and effective-owner checks without application unsafe code |
| [getrandom](https://docs.rs/crate/getrandom/0.4.3/features) | 0.4.3 | none | OS randomness for bearer-file creation; already in the SDK graph |
| [unicode-segmentation](https://docs.rs/crate/unicode-segmentation/1.13.3/features) | 1.13.3 | none | Unicode extended grapheme boundaries for title truncation, without runtime dependencies |
| [rusqlite](https://docs.rs/crate/rusqlite/0.32.1/features) | 0.32.1 | `bundled` | Embedded SQLite with fixed source/bindings, strict tables and JSON validation |
| [reqwest](https://docs.rs/crate/reqwest/0.13.5/features) | 0.13.5 | `json`, `multipart`, `rustls`, `stream` | Reusable direct Telegram HTTPS client with streamed multipart uploads, without default features |
| [serde_json](https://docs.rs/crate/serde_json/1.0.154/features) | 1.0.154 | `std` | Bounded Bot API envelope decoding; already locked through rmcp |
| [futures-util](https://docs.rs/crate/futures-util/0.3.34/features) | 0.3.34 | `std` | Lazy fallible file-chunk stream; already in the locked SDK graph |
| `http`, `http-body-util`, `hyper`, `hyper-util`, `tokio-util` | 1.5.0, 0.1.5, 1.12.0, 0.1.21, 0.7.20 | `std`; none; `http1`, `server`; `tokio`; `rt` | Existing HTTP types/body adapters, bounded HTTP/1 serving and SDK cancellation without a second MCP stack |

Dev-only Tokio `test-util` supports controlled deadlines. Direct `sync` use supplies owned
send-admission permits; it was already
enabled in the locked SDK graph and adds no packages or lockfile changes.

Tokio's `signal` feature adds the locked transitive `signal-hook-registry` 1.4.8, reusing
existing `errno` and `libc` dependencies. Its version and checksum come from the cached Tokio
1.54.1 upstream lockfile. The cached Tokio source confirms synchronous registration through
`signal(SignalKind)` and asynchronous receipt through `Signal::recv`; handlers remain installed
after listeners drop. The production binary and measurement wrapper register them; the
library leaves signal ownership to its host. Signal regressions are included in the recorded
complete C6 outcome; installed-service operation is not established.

The reqwest archive checksum matches published registry metadata;
its inspected client, chunked-response and retry sources match the archive. Its `json` and
`rustls` features enable JSON, rustls with AWS-LC and platform certificate verification;
default charset, HTTP/2, proxy discovery and compression features are unnecessary. Source
inspection confirms `Response::chunk`, `ClientBuilder::retry`, `retry::never`, `https_only`,
timeouts and redirect/proxy controls. No MCP client feature is added.

Document delivery adds reqwest `multipart`/`stream` and Tokio filesystem/I/O support.
The same checksum-verified reqwest archive confirms `Part::stream_with_length`,
`Body::wrap_stream` and streaming multipart construction. The additional MIME and WASM-stream
lock entries come from that archive's upstream lockfile, preserving existing pinned versions.
Their locally provisioned archives match the committed lockfile checksums. This is source/API
inspection. The recorded C4–C6 and release-build outcomes cover the locked source at the
[composition baseline](TESTING.md#agent-experience-composition-validation).

Offline lock generation resolved the HTTP/TLS/platform dependency closure without changing
previously locked versions. The manifest and lock additions accompany the adapter to preserve
locked builds.

Configuration dependency versions/features were reviewed from cached published registry metadata.
Live DNS and new crate archives were unavailable for API/compilation verification in that turn.

The title dependency's version, checksum, features and Rust 1.85 minimum were selected from
cached published registry metadata. Its cached archive now matches the checksum in
`Cargo.lock`; source inspection confirms `UnicodeSegmentation::grapheme_indices(true)`,
the declared minimum and the absence of runtime dependencies. Native bounds below match
specification §9.3 and the saved official Telegram API reference, with conservative UTF-16
counting. The [composition baseline](TESTING.md#agent-experience-composition-validation) tested
native entity layout. The [2026-11-01 HOST trial](MEASUREMENTS.md#agent-experience-host-acceptance)
records Telegram acceptance of native-framed text and a document, with visual rendering unverified.

Feature unification also enables Tokio I/O utilities, synchronization and time, and tracing
attributes through the SDK. It does not enable Tokio's multi-thread runtime or the SDK's
client, OAuth, tool macros or child-process transport. The diagnostics formatter omits ANSI,
JSON, environment filters and the log adapter. The locked graph requires Rust 1.89 because
of `uuid` 1.29.0; rmcp itself declares Rust 1.88. The minimum toolchain is not separately tested.

The rmcp source defines `ProtocolVersion::V_2026_07_28`, `server/discover` and
`subscriptions/listen`. `ServerHandler::accepted_subscription_filter` and `listen` accept
subscription interests; `SubscriptionSink::send` enforces the accepted resource URI filter.
Modern `StreamableHttpService` dispatch creates a handler for each request, so later
application state must be shared through its factory. The protected transport below uses this
lifecycle and the subscription API below. No external client interoperability is claimed.

## Protected MCP transport

`routes::McpEndpoint` serves only the configured loopback listener and fixed `/mcp` path.
The SDK owns parsing, negotiation, dispatch and SSE. Each factory call clones one shared
`handlers::McpHandler`, including its SQLite handle; HTTP identity never creates an agent session.
The checksum-verified locked rmcp 3.8.0 sources provide negotiation and both HTTP lifecycles.
Exactly MCP 2025-06-18 and 2026-07-28 are advertised. Modern requests retain matching
`Mcp-Method` and `MCP-Protocol-Version` headers and `_meta` protocolVersion/clientCapabilities;
`Mcp-Name` must match the tool name or resource URI. The SDK rejects missing or mismatched
modern metadata before dispatch. Modern discovery advertises tools and resources with
`subscribe=true`; `subscriptions/listen` and resource notifications retain their existing path.

Legacy `initialize` uses the bounded SDK session manager. The first request may omit the
protocol header; a present header must match `params.protocolVersion`. The SDK negotiates
2025-06-18, including its initialization fallback for unsupported requested versions or a
modern version sent through the old handshake. `McpHandler::initialize` uses the SDK's
`negotiate_initialize` hook and removes resource subscription capability from that response:
legacy clients get tools and read-only resources, without `resources/subscribe` events.
Initialization never calls application registration. Subsequent requests and
`notifications/initialized` carry the returned `Mcp-Session-Id` plus the negotiated
`MCP-Protocol-Version: 2025-06-18`; modern-only headers and per-request metadata are unnecessary.
The SDK ignores `Mcp-Method` for legacy declarations (including an initialization without
a protocol header); a supplied method is validated when declaring the modern version.
The SDK returns initialization and request results as SSE, even with JSON response preference;
notifications and DELETE termination return 202. Unknown/terminated session reads/calls return
404. A transport close leaves durable application identities and replies untouched.

Host must be the configured numeric authority or `localhost`, including its port. Present
Origin must use HTTP with either authority; missing Origin supports native clients. Duplicate
Host/Origin values and unapproved absolute authorities fail closed. Configured bearer auth
requires exactly one matching Authorization header before SDK dispatch, including initialization,
session POST, GET and DELETE. Duplicate protocol/session/method/name headers, invalid session
tokens and session/version declarations outside the supported handshake set fail closed.
A missing version header on a session request implies unsupported 2025-03-26 and is rejected;
a modern version with a legacy session ID is rejected rather than silently dropping that ID.
Session-bearing POSTs also reject complete matching inline lifecycle metadata with HTTP 400,
for live, unknown and terminated sessions alike. Otherwise rmcp would select stateless routing
and discard the supplied session ID. This preflight uses SDK message/metadata types, reads
at most `limits.request_bytes` under HTTP admission and shutdown cancellation, and passes
the original bytes unchanged to the SDK. Partial legacy metadata and the SDK's version-mismatch
errors retain their existing behavior. Ordinary session calls remain under bounded session
work admission, cancellation and DELETE ownership.
Request bodies are bounded incrementally, including chunked bodies. Admission lasts through response
completion/drop, including SSE; saturation returns 503. Connections are limited to twice request
admission plus one, with 32 headers, 16 KiB header/buffer bounds and a ten-second header
deadline. There is no global call timeout. Shutdown closes admission, connections and pending
body reads before draining accepted work. Stalled clients cannot extend that drain.

Under saturated calls, a reserved HTTP slot admits registration, inbox, processing inactivity
and reconciliation, acknowledgment, verified host revocation and legacy initialization,
resource reads, ping, cancellation/initialized notifications and legacy DELETE.
A processing call with `active=true` moves from that slot to a separate
bounded slot as soon as its body is classified, so recovery remains available while Telegram
delivery is pending. Admission uses the bounded parsed body. Sends, asks, waits and subscription
streams cannot use either fallback slot. Authentication, metadata, body limits, safe errors and
shutdown cancellation still apply.

Correlation uses fresh random IDs, never client-supplied IDs. Authorization, the host token,
proxy authorization, cookies and client correlation headers are removed before SDK dispatch. HTTP rejection text is
static; JSON-RPC failures retain codes, IDs and structured negotiation data with safe messages.
Binary diagnostics suppress rmcp targets, whose upstream logs can contain raw metadata;
library embedders must retain this filter. The accepted
[composition validation](TESTING.md#agent-experience-composition-validation) includes legacy
HTTP coverage; older recorded outcomes cover their original snapshots. Extended-runtime
named-client discovery and bounded live effects are recorded separately from the limited
baseline text trial; neither proves every host model's new-tool use or universal idle wake.

### SDK transport session bounds

`routes::sessions::BoundedSessions` wraps rmcp's `create_local_session`,
`LocalSessionHandle` and `WorkerTransport` APIs. Legacy HTTP routing uses this adapter;
modern stateless routing remains SDK-owned. Both share the existing handler and database
and never register application identities during transport setup.

Transport admission and outstanding request/stream admission each use
`limits.concurrent_requests`, independently of HTTP response admission. One additional
notification slot allows cancellation under request pressure. Saturation fails immediately;
admission remains charged while workers retire or SDK contexts outlive an HTTP body.
One additional legacy transport slot is reserved for initialization with verified host
credentials. It follows the same transport retirement rules and shares the existing work and
notification budgets.
Every session's SDK queues have capacity `clamp(concurrent_requests, 2, 16)`. Completed
request channels are removed after terminal delivery (or SDK cancellation), SDK context
release and response stream EOF/drop. Retaining a completed stream does not retain admission.
Their permits remain charged through channel removal. No event store or completed-stream
replay is enabled. Standalone/shadow stream creation consumes the same bounded stream budget.

When legacy work is saturated, recovery requests and processing calls with `active=true` use
one separate fallback slot each. Both include SDK context and channel retirement in their
lifetimes. Notification admission remains separate. HTTP and SDK fallback slots do not increase
waiter admission.

The adapter requires initialization and `notifications/initialized` within ten seconds,
expires idle sessions after five minutes, and checks active sessions at most once per second
in addition to ownership-change notifications. Attached calls/streams do not expire for
inactivity, so valid long calls retain their configured service deadlines. A disconnected
request gets thirty seconds to finish; afterward the adapter cancels it through the SDK.
It retires an entirely abandoned session, while preserving attached calls in that session.
These are transport lifetimes, independent of durable session/route/reply retention.

Channel setup/control operations have a ten-second deadline; interrupted or failed setup
retires that transport because its SDK channel state may be incomplete. Shutdown drops even
unpolled stream receivers to release queue backpressure, cancels the SDK worker and awaits
transport retirement plus outstanding handler contexts. Receiver registration uses the same
lock as the retirement sweep; channels arriving after cancellation are released immediately.
Accepted outbound sends retain their existing bounded completion/bookkeeping path and daemon
drain. SDK service response draining
can add its existing grace period; no short deadline aborts admitted sends. The accepted
composition C6 covers the original synthetic adapter regressions for these ownership rules.

### Trusted host delegation controls

The loopback MCP endpoint verifies the ordinary bearer before checking the separate
`X-Relay-Host-Token` header. Both credentials are stripped. The verified authority marker
travels in the HTTP request parts that rmcp provides to the individual call on either
revision. It never becomes a legacy session or peer attribute. Request body or metadata
fields cannot supply the marker. Verified revoke calls can use HTTP and legacy SDK recovery
admission during ordinary wait saturation. Grant calls use ordinary admission.
A verified legacy initialize without a session ID can enter the HTTP recovery lane and use
the reserved legacy transport slot, so a separate operator client can connect while the
ordinary slots are occupied. The reservation affects transport creation only. A later
privileged call still requires both credentials on that request.

The handler uses one tool catalog for SDK lookup, listing and guidance. The opt-in controls
grant or remove consent for an existing Relay application session after validation of the
numeric chat and sender allowlists, the opaque workspace identifier, explicit permissions
and expiry. Session registration, replies, claims and shared history confer no consent.
The host maps the workspace identifier and enforces confinement and repository rules.

The shared SQLite guard serializes grants, revocation and cleanup. An indexed, connection-local
temporary table in memory holds at most one grant per session, bounded by the configured
session limit. Each grant expires no later than its session expiry at issuance, even if the
session later resumes. Revocation deletes its row, bounded cleanup reclaims expired and
retired-session state, and restarting clears every active grant. A checked durable
generation counter prevents reuse on replacement or restart. Exhaustion denies issuance
without changing the existing grant. Revocation removes the grant present at execution.
Operators serialize consent changes and establish retirement of any uncertain earlier grant
request before relying on revocation.

Agent text and document sends, including asks, reserve the active generation under the
shared database guard for the configured destination chat. On confirmation, the route
transaction retains that generation only if it still matches an active grant for the
session and confirmed chat. Service acknowledgments reserve ordinary routes. A grant
replacement or restart requires a new send. Relay establishes ordering through the send
reservation and confirmed route, independently of Telegram's whole-second message date.

The host-only `telegram_delegated_effect` tool uses ordinary request admission. Preview
and final admission use the same claim fence as processing and completion. While holding
the database guard, Relay samples the current time, verifies the live session and claim,
and matches retained original-text provenance to the active grant's generation, chat and
sender. It checks the current allowlists, workspace identifier and named action. This read
is ordered with revocation, completion and claim rotation. The response carries the
original text, verified identifiers, action, generation and grant expiry.

Final admission echoes the host's approved effect fingerprint in that call's MCP response.
Relay writes no admission or executor state. The host holds exclusive reply/action ownership
through reconciliation and effect execution, consumes the matching response once and records
the outcome. Revocation or rotation before the check denies admission. One already admitted
operation can finish, and later effects require fresh admission. Response uncertainty grants
no dispatch authority.
The [host recovery fixture](TESTING.md#host-effect-and-monitoring-regressions) models shared
private intent and an action lock that survives claim rotation. The instrumented executor
records a synthetic commit state in a disposable workspace. The consuming host owns
confinement, approvals, repository checks and actual execution.

## MCP registration and outbound tools

`McpHandler::new` shares one SQLite handle, outbound service and pinned file-root opener
across per-request SDK handlers. `telegram_register` validates a meaningful title on every call
and a project or workspace `directory_label` for each new session. Omitting the label on resume
keeps the saved value. Both fields reject leading absolute and home paths under the shared
[display validation rule](#outbound-formatting). The response includes `session_key`, normalized `title`,
`directory_label` (null for a missing or invalid saved label) and stable `inbox_uri`. Missing both identifiers
creates a new session. Supplying both requires an existing match. Renaming affects future sends.
Equal titles keep separate identities.

Sending text, questions or files and starting processing require valid stored metadata.
`SESSION_METADATA_REQUIRED` prompts re-registration with a valid title and label under the
same identity. The existing transaction keeps routes, inbox replies and processing ownership
with that identity.

`telegram_send` accepts `session_key` and `text`. `telegram_send_file` accepts `session_key`,
an absolute approved local `path` and an optional `caption` (empty by default). Both accept
an optional boolean `wait_for_reply`. `telegram_ask` has a separate request schema with the
same text and formatting fields as `telegram_send` and no wait flag. All three use the shared
domain formatter to resolve the optional `format` and native entity list. The services validate
the rendered question or caption with its session framing before ask waiter admission or file
opening. Delivery validates the final framing and limits against current metadata before send
admission. Success includes `telegram_chat_id` and `outbound_message_id` after the composite
reply route commits. Empty captions retain the session header.

The locked rmcp 3.8.0 `Tool` input/output schema builders use typed Serde DTOs and the SDK's
already-enabled schemars support; no new crate/features are needed. `tools/list` is stable,
unpaginated, private and immediately stale (`ttlMs=0`); supplied cursors are invalid.
Unknown tools and malformed/missing/extra argument fields return safe JSON-RPC invalid-params
errors. Application failures return `isError=true` with structured `code`, safe `message`
and `details`, mirrored in text content. Length errors retain exact counts/guidance; file-size
errors retain byte limits/counts; Telegram rejections retain numeric code/retry delay.
Uncertain delivery and confirmed-send bookkeeping failure remain distinct and explicitly
forbid automatic resending. Supplied paths, keys, bodies and upstream descriptions are never
included in errors. The recorded C6 outcome covers the original synthetic MCP and Telegram
fixtures. Named-client interoperability has separate evidence.
The separate [dated HOST trial](MEASUREMENTS.md#agent-experience-host-acceptance) records
fresh eleven-tool discovery and bounded real text/file/history/download effects.

## MCP inbox resources and reply tools

`resources/templates/list` exposes the stable
`telegram-bridge://sessions/{session_key}/inbox` template. `resources/list` stays empty,
including after registration: it never enumerates session keys. Direct `resources/read`
requires a generated session handle in that URI, independent of any connection registration.
The shared local bearer token and session handles assume trusted local clients, as described
under [security](#retention-and-security); they are not separate per-client identities.

Snapshots contain JSON `replies` and nullable `next_uri`. Optional `?limit=1..100` defaults
to 100; follow `next_uri` unchanged for keyset pagination in receipt-time/update-ID order.
Each page also respects the configured reply payload budget. Continuations use
`?limit=N&after=created_at,telegram_update_id,reply_id`, scoped by the URI's session key.
The reply ID breaks ties across reused update IDs; legacy two-component cursors remain valid
with their original boundary semantics. Pages reflect current durable state, not a frozen
history. All delivery states, text/caption, attachment
metadata and routing IDs are visible; tokens are never present. Timestamps are Unix
milliseconds. Reads never claim, acknowledge or refresh session activity. Lists and reads
are private and immediately stale (`ttlMs=0`). Malformed URIs/cursors and unknown sessions
return safe protocol errors; rmcp maps missing resources to `-32602` for MCP 2026-07-28.
The locked SDK also requires `Mcp-Name` to match `params.uri` on resource reads.

`telegram_inbox({session_key, limit?})` uses the common ordered claim transaction and returns
`replies` with fresh `claim_token` values. It claims only pending or lease-expired
pre-processing replies and never completes them. Preserve each reply ID and current token.
`telegram_processing({session_key, reply_id, claim_token, active, message?})` records the first
start when active and preserves ownership when inactive. The first start drives the
[shared typing scheduler](#confirmed-processing-typing) and consumes one acknowledgment attempt
on the originating Telegram message. Relay validates optional literal `message` with the
complete framing on every active call before changing state; a supplied message is always a
framed threaded reply. Omission follows `delivery.processing_start_ack`: `reaction` (default)
calls `setMessageReaction` with 👀, and `message` sends “✅ Request received. Working on it.”
`message` with any other action returns `REQUEST_INVALID`.
For explicit processing recovery, omit `active` and instead supply
`reconcile_request_id`: save a fresh random 1–64-byte request ID with the current token before
dispatch. Exactly one action is required. The result returns the reply ID, current token and
original first start. Save the rotated token; retry a lost response with the identical saved
request ID and prior token. Registration alone never rotates ownership. The result also
reports `start_acknowledgment` as `sent`, `uncertain`, `failed` or `already_started`, with
`start_acknowledgment_kind` (`message` or `reaction`) when the call consumed the attempt.
Confirmed text returns `sent` with the outbound ID; a reaction has no outbound ID. Either
includes `start_acknowledgment_error_code: "SEND_BOOKKEEPING_FAILED"` if local bookkeeping
fails after Telegram confirmed the effect. For text, the reply route may be missing; for a
reaction, only the attempt confirmation failed. A failed reaction never falls back to text.
Reconciliation, inactivity and repeated starts return `already_started` without a send or kind.

`telegram_ack({session_key, reply_id, claim_token})` removes the successfully handled payload
through the existing bounded receipt transaction and returns `reply_id`/`acknowledged=true`.
Identical valid-token retries succeed while the receipt remains valid; stale or wrong-session
claims return `CLAIM_INVALID`. The recorded C6 outcome covers the original synthetic MCP
interaction cases. Named-client interoperability has separate evidence.
The processing-start cases defined in the current `src/routes/inbox.rs` exercise both protocol
revisions with a synthetic Telegram peer and no guidance call. The current composition and
storage cases also cover typing, opt-in journaling and preservation of v11 processing state
through migration. Current execution evidence comes from the applicable Runner FINALIZE receipts.

## MCP resource subscriptions

The library implements MCP 2026-07-28 `subscriptions/listen` through locked rmcp 3.8.0.
Supply `params.notifications.resourceSubscriptions` with concrete canonical inbox URIs
returned by registration, plus the usual required request metadata and matching `Mcp-Method`.
The SDK acknowledges the accepted filter with `notifications/subscriptions/acknowledged`;
`SubscriptionSink::notify_resource_updated` emits `notifications/resources/updated` and attaches
`params._meta["io.modelcontextprotocol/subscriptionId"]` matching the listen request ID.
This is a POST SSE stream; closing it cancels that request, without changing durable replies.

Only known session keys authorize interests, using the same saved-handle trust model as reads.
Unknown/malformed URIs, templates, query pages and unsupported notification categories are
omitted from the accepted filter. Empty acceptance completes immediately. Requests exceeding
`limits.subscriptions` URI entries (including duplicates) accept no interests. Duplicate
accepted URIs share one delivery interest. Resource listings remain stable and private.
Legacy subscription methods and older protocol revisions are unsupported.

`repositories::notifications` holds at most `limits.subscriptions` listeners (default 64),
each with at most that many inbox keys and `limits.subscription_queue` pending signals
(default 16). Successful reply, claim, first processing-start, reconciliation and acknowledgment
transactions publish after commit; rejected/rolled-back operations, redelivery and idempotent
retries do not. Signals contain only a session key, never reply payloads or tokens. Dispatch
uses nonblocking bounded queues and coalesces already queued changes for the same inbox.
A full queue closes only that listener. Each SDK sink send also has a five-second backpressure
deadline. Cancellation, disconnect, overflow and sink
failure release interests/admission. SDK transport queues and HTTP response admission supply
additional independent bounds; no per-session task or idle inbox polling is introduced.

The SDK acknowledges before entering the application listener. The listener arms its queue,
then sends one initial invalidation per accepted inbox to cover commits during that setup gap.
Clients read SQLite-backed resources or claim through `telegram_inbox`, including after
reconnect/restart; signals are neither persistent nor replayed and never claim or acknowledge.
There is no guarantee that a host wakes an idle LLM. The recorded C6 outcome covers the
original [synthetic HTTP protocol tests](TESTING.md). Live named-client subscription and event
delivery remain unverified. Later capability advertisement and bounded HOST effects are
[recorded separately](MEASUREMENTS.md#agent-experience-host-acceptance).

## Bounded observation storage

Incoming observation uses the separately bounded history storage introduced in v8, with
protected transactional schema v9 adding reply references and source IDs on new completions,
and replacing global update-ID uniqueness with composite message/notice identity.
Journal rows hold source identity, bounded text/display snapshots, nonsecret session display
IDs and opaque message handles. Raw attachment adapter IDs remain in private provenance
rows and existing own-reply metadata. Journal records have no fields for raw file IDs,
credentials, recovery tokens, local source paths or file bytes. Lazy display mappings are
private and expire with sessions; stored display snapshots survive without pinning private
recovery identities. New incoming, outgoing and service snapshots omit invalid legacy titles
and project labels. Admission charges the same safe display fields used for insertion.

Own-reply provenance requires a retained matching reply even when history is disabled;
shared provenance requires an enabled retained matching journal source. Foreign keys clear
expired/deleted source references independently, and indexed cleanup retires expired/orphaned
provenance in bounded batches. Journal pressure rolls back without consuming inbox quotas or
evicting valid replies. Coverage starts at actual observation, not migration; restart marks
possible gaps and cannot reconstruct older bodies. Confirmed outgoing text/captions and service
messages now use the same journal when enabled. Authorized shared reads and separately enabled
lazy attachment downloads use retained matching provenance.
Returned document identifiers stay in private attachment provenance, never source paths or bytes. See
[history settings and privacy](CONFIGURATION.md#opt-in-history-storage).

Ingress authorizes chat/user IDs and rejects bot senders before retaining observations. With
history enabled it journals text/captions and document/photo metadata, including standalone,
unroutable and notice-targeted messages. Supported input is the Bot API `message` projection;
edited messages, channel posts and other update kinds remain unsupported. Display context is
bounded and untrusted; quoted bodies, arbitrary update fields, local paths and file bytes are
not archived. Actual bot visibility depends on Telegram group/privacy configuration.

One transaction commits journal/display records, private attachment provenance, the routed
reply or disposition, and cursor advancement. Only after commit does a new routed reply signal
inbox interests. Failure rolls all of them back. Observing a standalone/unroutable message
cannot assign an inbox owner, refresh another session or change notice/loop arbitration.
Source chat/message identity deduplicates journal/provenance and retained deliveries, including
new completion receipts across restart/lower or reused update-ID sequences. No legacy source
identity is invented. Existing routes retain precedence over quoted service wording, and admitted-send
deferral still precedes lost-notice recognition.
A retained journal record without an ingress update ID cannot suppress its first authorized
routed Reply; the ingestion transaction records that ID together with the routing disposition.

Coverage begins at the first committed observation. Its last timestamp is the last distinct
stored observation, not a promise of continuous chat coverage. Restarts, lower ID sequences,
failed polling or malformed batches mark possible gaps. The upstream unconsumed-update window
is separately **at most 24 hours**; no Bot API general history retrieval or reconstruction of
unseen/expired messages is provided.

## Authorized shared history reads

`HistoryService` applies authenticated opt-in, a retained caller identity, configured/default
chat scope and current chat/user allowlists on every `telegram_history` call. Incoming records
require retained authorized sender provenance; outgoing/service entries use confirmed bot
provenance. Older journal rows are reused without inventing missing sources or bodies. Legacy
routes/replies are not backfilled into history. Reads never query or mutate claim tokens,
reconciliation grants, processing, acknowledgment, session activity or the ingress cursor.

`repositories::history_read` walks `(chat_id, observed_at, message_handle)` through its existing
index, one record at a time and one bounded lookahead. Every visited row counts, including
expired, unauthorized and nonmatching rows. Record and byte ceilings bound sparse search;
only authorized, retained attachment handles/display metadata are projected, at most ten per
message. Private adapter file IDs never enter results. UTF-8 case-sensitive substring search
covers bodies and display labels; public session display IDs filter without private keys.

Versioned opaque bookmarks contain only filters, ordering and expiry. They are ordering hints,
not credentials or authorization grants. Changing chat/display/query filters or using an expired
bookmark fails; cleanup need not preserve the anchor row. Every returned record is reauthorized
and checked against its own expiry. Pagination is a live keyset view, not a frozen chat snapshot;
concurrent capture or clock changes can require a fresh query.

Structured-result serialization reserves bounded continuation/framing space and accounts for
escaped JSON without allocating a second serialized body. No record or attachment list is
truncated. A page can stop before the next matching record; an oversized first match returns
`HISTORY_RESPONSE_TOO_LARGE`. MCP framing can repeat the bounded structured data. An empty page
with `scan_incomplete=true` is not the end of matching history; follow `next_cursor`.

Coverage always describes local retained observations with possible gaps. Per-chat/current-user
original observation start is not durably tracked, so `observation_start` is null. Individual
`observed_at`/`expires_at` values are factual; `known_gaps` is the daemon's recorded gap flag,
not evidence of continuous coverage when false. Stored expiry remains authoritative;
`retention_days` describes current capture/bookmark policy. Bot visibility, unseen/expired data
and Telegram's separate at-most-24-hour update window remain limitations, not a past-chat API.

## Bounded asks

`telegram_ask` shares outbound text validation and cancellation-safe bookkeeping with
`telegram_send`. Server-configured waiting defaults to 600 seconds (1–86,400). Results
include the committed `telegram_chat_id`/`outbound_message_id`, `status`
and nullable `reply`: `sent` means waiting is disabled, `reply_received` includes one fenced
claim, and `wait_timeout` means no claim was acquired before the deadline. An inbox consumer
winning a claim leaves the ask waiting for another eligible reply to that question.

`services::ask` reserves and arms a one-slot coalescing interest before sending, then rechecks
SQLite after route commit and every signal. Claims match session and composite question
identity through `InboxService`. `limits.waiters` (default 16) is independent of listener
admission; exhaustion returns `WAIT_CAPACITY` before Telegram effects. One finite deadline
starts after send bookkeeping, without inbox polling or extra workers. Resource events
continue when an ask claims a reply, waiting is disabled or admission is full.

The handler observes SDK cancellation, including HTTP disconnects. Dropping the ask releases
admission; admitted sends still finish bookkeeping. Wait termination never deletes routes/replies,
acknowledges work, starts processing, interrupts agents or emits Telegram notices. Claims lost
with responses recover under the existing lease. Post-send `ASK_WAIT_FAILED` includes committed
outbound IDs and inbox recovery guidance, never permission to resend. Clients may need tool
timeouts exceeding wait plus send time; the bridge cannot configure them or guarantee a new
LLM turn. The recorded C6 result covers the original synthetic ask/event cases in
[testing](TESTING.md).

`telegram_wait({session_key, outbound_message_id})` arms the same targeted wait after an
already-successful text/document send, with no send or upload. It validates the retained route
in the configured chat and its session owner before effects, including when waiting is disabled.
Unknown, foreign or expired targets return the safe `WAIT_TARGET_INVALID` error. Under the
database guard it authorizes and registers interest before the durable catch-up query, sharing
ask's admission, notifications and claim loop. Early replies need no signal; inbox/ask/wait
consumers cannot simultaneously claim the same reply. Unrelated targets remain untouched.

Results contain `telegram_chat_id`, `outbound_message_id`, `status` and nullable `reply`.
Statuses are `disabled` (no interest or claim), `reply_received` (one ordinary fenced claim)
and `wait_timeout`. The default 600-second deadline starts when the authorized wait is armed.
Cancellation, timeout and shutdown retire only the interest; no route/reply deletion, resend,
processing start, acknowledgment or timeout notice occurs. Recover a lost claim response through
normal inbox leases. Both protocols expose the tool; modern events remain independent. The
accepted complete C6 covers the original synthetic wait cases. The separate
[HOST trial](MEASUREMENTS.md#agent-experience-host-acceptance) completed a post-file wait with
`wait_timeout` after 600.003 seconds, without resend; it establishes no automatic idle-host wake.

With `wait_for_reply: true`, `telegram_send` and `telegram_send_file` use the same
route-authorized wait after committing the send's reply route. With daemon waiting enabled,
combined calls acquire waiter admission at that point, so saturation can fail the wait after
confirmed delivery. MCP cancellation releases the combined call during delivery or waiting.
The outbound service keeps ownership of admitted delivery and route bookkeeping. On
`SEND_WAIT_FAILED`, use the saved `outbound_message_id` from `details` with `telegram_wait`
without resending. The combined result includes the wait status and any claimed `reply`.
Omission preserves the original two-field result. An explicit flag returns `disabled` if it
is `false` or daemon waiting is disabled. In either case no waiter slot is acquired.
The [synthetic cases](TESTING.md#after-send-wait-regressions) exercise both protocol paths in
source. Current execution evidence comes from Runner FINALIZE receipts.

## Outbound formatting

`SessionTitle` collapses Unicode whitespace to one ASCII space, trims edges, strips controls
and unsafe invisible/directional formatting controls. Titles exceeding 50 extended grapheme
clusters keep at most 49 plus `…`. Valid titles within the limit round-trip unchanged.
Registration rejects blank titles and generic placeholders, including bracketed variations and
titles whose retained text is blank or a placeholder apart from the truncation ellipsis.
The validation comparison ignores invisible modifiers such as joiners, variation selectors
and the combining grapheme joiner. It treats blank Braille and Hangul spaces as whitespace.
Valid labels preserve these characters when rendered. Persisted titles retain their stored
truncation. `DirectoryLabel` requires 1–100 normalized Unicode scalars. Both fields reject
absolute Unix, Windows, UNC and home-path prefixes after leading whitespace, opening brackets,
quotes and backticks. The check stops at the prefix, including when a closing delimiter or prose
follows. The same rule gates stored metadata, notice framing and new journal snapshots.
Both labels are redacted in diagnostics and grant no file or routing authority. Request
validation uses `REQUEST_INVALID` and identifies the field to correct.

`format_text` and `format_caption` return validated verbatim text with a native bold `[title]`
on the first line and the italic project label on the second. A nonempty body follows one blank
line (two newlines). An empty caption retains just the header. Brackets are outside the title
label limit. `format_notice` retains the exact `🔧 ` prefix and adds the known-session header
when available. Notice recognition accepts the headers issued for older sessions.
Entity offsets and lengths use UTF-16 code units, including the service prefix. Text uses
`entities` and multipart documents use `caption_entities`.
`domain::outbound::markup` parses strict Markdown in send, ask and send_file by default
and produces literal text and body-relative UTF-16 entities. An invalid span, delimiter or
metadata returns `MARKUP_INVALID` with a zero-based Unicode scalar position in the input.
Markdown links require an explicit HTTP(S) authority immediately after `://`.
Explicit `plain` or omitted format with a nonempty native entity array preserves verbatim text
and caller-provided spans. Telegram receives literal text and entities without a `parse_mode`.
`domain::outbound::entities` owns the shared typed entity schema and deterministic validator:
at most 100 spans, positive lengths, checked UTF-16 ranges on scalar boundaries, kind-specific
bounded metadata and official containment rules. It supports bold/italic/underline/strikethrough/
spoiler, code/pre, text_link and both quote kinds. Code/pre never overlap; overlaps otherwise
require containment and a styling span. Other non-style entities cannot contain each other.
The existing reqwest URL parser validates absolute allowed-scheme links without effects.
Both paths use the entity validator. Validated offsets shift by the UTF-16 framing length.
Invalid argument types return MCP invalid-params errors. Invalid explicit native ranges,
metadata or nesting and explicit Markdown with nonempty native entities return `REQUEST_INVALID`.

Before allocating final output or admitting a send, these functions count every visible
scalar and UTF-16 unit: prefix, brackets, title/ellipsis, directory, separators and full body.
They enforce the fixed 1,000-scalar cap plus conservative native bounds of 4,096 UTF-16 units
for text/notices and 1,024 for captions. A very large single title grapheme can cause rejection even with an
empty body. Native entity metadata adds no visible characters. These contracts follow the
[Telegram entity](https://core.telegram.org/bots/api#messageentity),
[text](https://core.telegram.org/bots/api#sendmessage) and
[document](https://core.telegram.org/bots/api#senddocument) interfaces. Earlier header-only
formatting proofs passed with C6 at the recorded composition baseline. Current format
coverage is defined in [testing](TESTING.md#strict-markdown-regressions) and awaits FINALIZE
receipts. The dated HOST trial accepted native-framed text and a document at its original baseline.
Real-agent Markdown rendering remains pending HOST evidence.

`TEXT_TOO_LONG` carries serializable details: `limit=1000`, `actual_characters`,
`native_limit_utf16`, `actual_utf16_units` and file-delivery `guidance`. Native caption
rejections retain the actual scalar count even when it is within 1,000. Error details and
diagnostics contain counts and static guidance, never the supplied title or body. Callers
must prepare the file themselves; this layer performs no send or route registration.

## SQLite initialization

`repositories::Database::open` explicitly opens one synchronous private connection. It requires
an existing effective-user-owned private parent and a regular, single-link, owned mode-0600
database; creation is exclusive and does not repair existing permissions. Descriptor checks
reject leaf/parent symlinks, unsafe existing journal/WAL sidecars and special files before
SQLite opens the path with `SQLITE_OPEN_NOFOLLOW`. Ancestors and same-user access are trusted.
Failures retain only safe typed classifications, without SQLite SQL, paths or row values.

The version 1 baseline uses strict tables for sessions, composite chat/message routes, incoming
replies, the singleton cursor, minimal valid-token acknowledgment receipts and notice attempts.
Only incoming text/captions and attachment metadata have payload columns in that baseline;
it stores no outbound bodies, full Telegram updates, file bytes or typing leases. The later
bounded journal adds explicitly opted-in bodies as described above. A NULL initial cursor
means no update has been processed. Timestamps use Unix milliseconds. Schema version 2 adds
minimal update dispositions, including one compact ignored marker, through a transactional
migration preserving existing records.
Version 3 adds a session/receipt-time/update-ID index for ordered inbox access.
Version 4 adds nullable recovery-proof columns for the latest processing reconciliation;
existing claims and first-start timestamps survive the transactional migration.
Version 5 adds an unroutable-attempt flag and indexes for receipt-ordered notice eligibility
and composite trigger deduplication, preserving existing attempts and receipt times.
Version 6 extends the session expiry index with its key for bounded cleanup pagination.
Version 7 adds nullable bounded session directory display metadata; existing sessions default
to omission, preserving identities, routes, claims and notices.

Version 9 rebuilds reply, completion, disposition and notice keys to allow update-ID reuse
across sequences. It preserves every token/reconciliation field and attachment reference.
Version 12 adds nullable start acknowledgment state and bounded literal text to replies.
Existing processing replies retain their first start and leave both columns null. The text
column holds the attempted payload: the literal text body before Relay adds the title and
project header, or 👀 for a reaction. There is no kind column or migration; existing
attempted and sent rows are unchanged.
Version 13 adds the persistent delegation generation counter to the singleton cursor row.
Normal Telegram cursor updates leave it intact. The migration preserves existing session,
route and reply state and initializes no active grants.
Version 14 adds a nullable delegation generation to routes and a nullable generation and
numeric sender pair to replies. Legacy routes and replies retain ordinary behavior with
empty provenance. The two integers on a qualifying reply and the route generation count
toward existing metadata limits and share their enclosing records' retention.
Before a schema upgrade, Relay disables foreign-key actions for SQLite's parent-table rebuild
procedure. It checks all foreign keys before commit and restores enforcement after success or
rollback. Capacity or DDL failures roll back all changes.

Initialization enables incremental auto-vacuum before the schema transaction. DDL, initial
cursor, application ID and version commit together under an immediate transaction; errors
roll back the schema. Foreign/unversioned nonempty databases and unknown versions are rejected.
Foreign keys restrict session deletion while children survive; replies have no route foreign
key, so an expired route can later be removed independently. Indexes cover identity, ordered
inboxes, question matching, notice eligibility and each record's expiry.

Connections use DELETE rollback journals, FULL synchronization, a 100 ms busy timeout, a
512 KiB suggested page cache, eight cached statements, disabled mmap and in-memory temporary
work. `max_page_count` limits main-file growth to the configured budget rounded down to pages;
an already oversized database is rejected without eviction. The cap covers the main file,
including reusable pages, rather than the whole filesystem allocation. Rollback journals
require additional transient headroom; see [disk maintenance](#physical-disk-maintenance).
No synchronous database guard may cross an await.

rusqlite 0.32.1 embeds SQLite 3.46.0 through libsqlite3-sys 0.30.1; `bundled` also enables
`modern_sqlite` and pregenerated bindings. Cached published sources match checksum-verified
archives, and the used APIs were inspected. Focused storage tests use this embedded build.
Live registry/SQLite documentation requests failed at DNS resolution; no latest-version claim
or live Telegram behavior is implied by the pinned dependency verification.

## Retention cleanup

`Database::cleanup_batch` uses one immediate transaction to delete at most 100 expired rows
per table, including replies, acknowledgment receipts, notice attempts, update dispositions,
routes and active delegation records.
It then examines at most 100 expired sessions after expired child batches have drained.
Expiry-index scans and a session `(expires_at, session_key)` cursor bound candidate selection;
protected sessions cannot stall later candidates. Failed transactions advance no sweep cursor
and publish no inbox invalidations. Successful reply deletion signals only after commit.
Each batch returns bounded committed reply-deletion identities to the cleanup service.
The durable Telegram cursor is never removed or reset, including when its last reply expires.

Independent default 30-day deadlines remain anchored to original route creation, reply receipt
and last session activity. Processing replies expire only at reply retention, regardless of
claim, typing or wait deadlines. Route, inbox, claim, processing and acknowledgment queries
exclude expired records before physical deletion. A session identity remains resumable while
retained: cleanup preserves it while any route, reply, acknowledgment receipt or admitted send
needs it. This includes expired children awaiting a later bounded batch. Registration can
refresh a retained identity; after deletion an old saved handle fails, and an external ID can
register a fresh session. Cleanup never refreshes activity or evicts valid records for capacity.

`services::cleanup::CleanupService` performs a startup sweep, yields between committed batches,
then sleeps for `storage.cleanup_interval_hours` (default 24). One shared-database admission
permit prevents duplicate schedulers. Shutdown or cancellation stops between transactions;
restart safely scans durable state again. No record has its own timer.
`CleanupService::with_typing` attaches the same scheduler as inbox/outbound services and
releases deleted replies' remembered caps after commit, under the shared database guard.
Rollback preserves both durable replies and RAM activity/caps.
After deletion, the scheduler snapshots the free-list count and yields before each separate
reclamation transaction. This finite initial page budget prevents concurrent churn from
extending the sweep indefinitely. Remaining free pages can be reused by ordinary writes and
are reconsidered next sweep. Daemon startup waits for the entire first sweep before starting
polling, notices or MCP serving, retaining the same cleanup lease for periodic maintenance.

## Physical disk maintenance

`Database::reclaim_batch` drains every result row from `PRAGMA incremental_vacuum(32)` inside
one immediate transaction, then commits. Each SQLite step removes at most one free-list page;
pointer-map boundary pages may also disappear. The locked SQLite 3.46.0 source confirms the
step limit and row-per-step behavior: executing only the first result would reclaim one page.
There is no full `VACUUM`, second database copy, unbounded reclamation transaction or per-record
timer. This does not compact partially occupied pages, so file size need not equal live payload
size. A failed maintenance transaction leaves valid records recoverable, and cannot undo
earlier logical cleanup, inbox notifications or typing-cap release. Cancellation between
transactions preserves committed reductions; restart discovers remaining work from SQLite.

`Database::disk_usage` reports main-file and DELETE-journal lengths, allocated bytes derived
from Unix 512-byte block counts, page size, reusable free-list pages and the effective whole-page main
cap. The main file remains pinned by its validated descriptor; journal inspection uses the
pinned private directory, rejects symlinks/special/unprotected files and treats only absence
as zero. It never scans arbitrary directories or includes local paths in diagnostics.
`temp_store=MEMORY` keeps query work and statement subjournals off disk; no attached databases
or persistent upload copies exist. Temporary disk usage is therefore zero for these operations,
while temporary query/subjournal **memory** remains additional to the suggested page cache.

The main-file cap defaults to 64 MiB (configurable from 1 MiB to 1 GiB, rounded down to pages).
It is not a total-disk quota: allow extra space for the rollback journal's original modified
pages, per-page records and sector-aligned headers. A large expiry batch may journal much of
the database even though it deletes at most 100 rows per table. FULL synchronization, DELETE
journaling and `journal_size_limit=0` remain intact; completed transactions remove their
journal, while interrupted ones may leave a protected hot journal needed for recovery.
Bounded reclamation also needs journal headroom and can fail on an exhausted filesystem;
never delete a hot journal or evict valid replies to make it succeed. Restore space and reopen
or retry maintenance. SQLite page-cap failures map to `STORAGE_CAPACITY`; other filesystem/I/O
failures retain safe storage errors. Physical-filesystem ENOSPC/crash fault injection remains
an operational limitation of the synthetic tests.

Usage is a snapshot rather than peak telemetry or reserved disk space, and excludes filesystem
metadata, snapshots, logs and user-owned outbound sources. Filesystem allocation rounding can
exceed file lengths. The private directory and same-user single-process ownership remain trust
requirements; concurrent external writers/replacement invalidate accounting assumptions.
No runtime peak-disk measurement is claimed for this implementation; the historical resource
capture and later bounded operational probes have separate scopes.

## Session and route persistence

`Database::register_session` uses an immediate transaction to register/resume by external ID
or a saved handle and rename future messages. New handles contain 32 OS-random bytes encoded
as 64 hex characters. Identical titles never share identity; absent external ID and handle
means a new session. An unknown supplied handle fails without creating a replacement. When
both identifiers are supplied they must already match. Registration does not touch replies
or processing ownership. Results include effective title/directory display metadata and a
stable inbox URI helper.

Registration and successful route bookkeeping refresh session activity/expiry monotonically.
Read-only session and composite chat/message route lookups do not refresh activity. Text and
document routes use the same transaction path; conflicts never overwrite an existing route.
Route expiry is fixed to the original Telegram message creation time, independently of session
activity. Expired routes are excluded at lookup even before cleanup; a retained session remains
resumable while its valid children await later cleanup/recovery.

`reserve_route` admits an in-flight send against route count and logical metadata capacity;
its owned reservation crosses awaits without a database guard and releases capacity on drop.
All runtime admissions must share one `Database`. Registration/rename includes outstanding
reservations in its budget. Retained expired rows still count until cleanup; pressure never
evicts data. Logical session/route charges are 128 bytes per row plus UTF-8 identity/title/directory
bytes (route rows include the session key). SQLite pages have their separate physical cap.
Reservations live only in RAM and do not guarantee post-send disk success: the sending service
reports failed bookkeeping distinctly from an unknown send outcome. Bounded physical
maintenance is implemented as described under [disk maintenance](#physical-disk-maintenance).

## Text delivery

`services::outbound::OutboundService` clones share the application's `Arc<Mutex<Database>>`,
Telegram client and bounded send admission. Construct one service with the configured,
allowlisted destination; tool callers cannot select another chat. It resolves the session
and validates the complete normalized-title text before acquiring a nonwaiting permit from
`limits.background_tasks` and reserving route metadata. Saturation returns `SEND_CAPACITY`;
storage pressure returns `STORAGE_CAPACITY`, without sending or refreshing activity.

After admission, an owned Tokio task attempts the send once and commits its composite route
and session activity through `persist_route`. No database guard crosses an await. Telegram
message dates are converted from seconds to repository milliseconds. Dropping/canceling the
caller leaves this bounded task and reservation alive until the HTTP result and bookkeeping
finish. A shared `TaskTracker` retires completed task storage immediately; daemon shutdown closes
send admission and drains tracked work, including disconnected callers. Tracking is armed before
permit acquisition so concurrent close cannot miss an admitted send. Crashes and forced process
termination can still interrupt bookkeeping. With authenticated history opt-in, admission also
reserves the exact visible body/display and bounded returned document metadata. Other journal
writes honor outstanding reservations. Success atomically commits the route, activity and
journal/provenance. The disabled history journal stores no outbound body. Presentation is captured
before sending, so an in-flight rename cannot relabel the historical message. Reservations
are logical admission, not a guarantee against later disk or SQLite failure. Missing older
outgoing bodies cannot be reconstructed.

A threaded text processing acknowledgment uses the same send permit, route and opt-in
outgoing journal. It threads to the owned reply in its currently allowlisted chat using
Telegram `reply_parameters`. The acknowledgment may still be delivered if the original Telegram
message is unavailable. The journal records the intended parent, and replies to the
acknowledgment use its ordinary text route. The default reaction shares the same allowlist
check, send permit, tracked task and deadline, but reserves no route or journal entry. It calls
`setMessageReaction` once with one ordinary 👀 emoji on the owned reply's chat and message,
never retried, then records `sent`. A decoded 4xx rejection is `failed`; a `false` result,
malformed body, transport error, deadline or 5xx is `uncertain`. Either acknowledgment leaves
the reply's typing lease active. The initial tool call can take the usual text-send deadline
plus local bookkeeping. See [Telegram ReplyParameters](https://core.telegram.org/bots/api#replyparameters)
and [setMessageReaction](https://core.telegram.org/bots/api#setmessagereaction).

A consistent 4xx rejection remains definitive. A lost/invalid response remains
`TELEGRAM_DELIVERY_UNCERTAIN`, with no fabricated route. A confirmed accepted send whose
route transaction fails returns `SEND_BOOKKEEPING_FAILED`, explicitly warning that Telegram
accepted it but reply routing could not be saved. For a text start acknowledgment this code
appears alongside the confirmed outbound ID in the successful processing result; for a
reaction it means the attempt confirmation failed. Neither
outcome authorizes automatic resending. Failures from detached work log only a static error
code. Ordinary outbound tool success requires a committed route. Reservations and task
permits release on completion or failure.
The [recorded C6 outcome](TESTING.md#recorded-validation-evidence) covers the original text
delivery cases. The current tests define assertions for required project framing and final
length boundaries. Their execution evidence comes from the applicable Runner FINALIZE receipts.

## Confined outbound files

`services::files::OutboundFiles` opens up to 64 approved roots once and pins their directory
descriptors. Linux `openat2` with `BENEATH`, `NO_SYMLINKS` and `NO_MAGICLINKS` confines each
lookup in the kernel, including during directory replacement. Root opening also rejects
symlinks in every ancestor. Linux 5.6+ is required; unsupported or denied resolution fails
closed without a canonicalize/open fallback. All symlinks are rejected, including internal
ones. A root pathname replacement cannot redirect the pinned authority to a new directory.

Caller paths must be absolute, without parent traversal, and component-prefix matched to an
approved root. Read-only, nonblocking opening avoids FIFO hangs; metadata from the returned
descriptor must identify a regular file with read permission bits. OS permissions apply.
The inclusive opening-size ceiling is the lower configured decimal-MB limit, never above
50,000,000 bytes. `FILE_UNAVAILABLE` and `FILE_TOO_LARGE` retain no paths or OS error strings;
the latter contains only actual/limit byte counts. Debug output redacts file/root metadata.

`ValidatedFile` carries that original descriptor, opening size and a sanitized ASCII basename
of at most 128 bytes. It copies no file content and performs no Telegram or SQLite operation.
Replacing the source pathname cannot change the opened inode. In-place writes, truncation,
hard links and mounted content remain within the trusted-local-file model; this is not an
immutable content snapshot. The uploader below bounds reads to the opening size, uses this
handle directly and handles truncation.

The saved official [Bot API](https://core.telegram.org/bots/api#senddocument) reference fetched
on 2026-10-29 was rechecked against its recorded SHA-256 during file-boundary implementation.
Both `sendDocument` and multipart file-sending guidance document a 50 MB cloud ceiling.
Live DNS was unavailable for a fresh fetch; no live upload or new platform-limit experiment
is claimed. Decimal MB is the conservative interpretation used by configuration and opening.

## Document delivery

`OutboundService::send_file` consumes a `ValidatedFile` from the confined opener and formats
the prepared caption with isolated native title and project entities before admission.
Both the final 1,000-scalar and 1,024-UTF-16-unit limits apply; an empty description leaves only the headers.
Text and documents share send admission, metadata reservations, detached task ownership and
the successful-send transaction. A confirmed document commits a composite `Document` route
and activity atomically, plus its caption/presentation and any returned document metadata
when history is enabled. Missing returned metadata creates no invented attachment. Returned
metadata is bounded and validated; failure after confirmed acceptance is bookkeeping failure,
not permission to resend. No file contents or local source path is stored.

The private client uploader sends multipart `chat_id`, `caption`, serialized `caption_entities`
and `document` fields from the original descriptor with its sanitized filename and opening size.
It neither reopens a
path nor copies a file. Lazy reads and Tokio's file buffer are each capped at 64 KiB; total
reads stop at the opening size even after growth. Early EOF fails the body instead of
finishing a partial upload. Pathname replacement leaves the original inode selected; in-place
writes remain observable, so this is not a content snapshot. No whole-file allocation occurs.

One attempt has a finite 600-second deadline covering upload and bounded response decoding,
with the existing five-second connect limit. Consistent 4xx rejection, ambiguous delivery and
post-send bookkeeping failure retain the text service's distinct errors. Read failure,
truncation or timeout during an attempted upload is conservatively uncertain; none authorizes
automatic replay or a fabricated route. Caller cancellation leaves admitted work running to
bookkeeping completion. Graceful daemon shutdown drains the same tracked work. The
[recorded C6 outcome](TESTING.md#recorded-validation-evidence) covers the original synthetic
document cases. The current tests define project-line framing and caption boundaries. Their
execution evidence comes from the applicable Runner FINALIZE receipts. The
[HOST capture](MEASUREMENTS.md#workload-and-observed-resources) records a near-limit streamed
upload through the probe and loopback mock, not a live Telegram upload. The separate
[2026-11-01 HOST trial](MEASUREMENTS.md#agent-experience-host-acceptance) accepted one real
document and verified its 44-byte authorized download; it is not a near-limit live benchmark.

## Telegram HTTP client

`clients::telegram::TelegramClient` owns one reusable reqwest/rustls pool; clones share it.
The production constructor uses `https://api.telegram.org` by default or the explicit numeric
loopback HTTP origin selected in [configuration](CONFIGURATION.md#telegram-bot-api-upstream).
It disables proxy discovery, redirects and reqwest retries, and retains no transport errors or
Telegram descriptions.
Crate tests and the explicit [resource probe](MEASUREMENTS.md) can construct a mock endpoint;
the probe accepts only a numeric loopback address and sends a fixed synthetic token path.
Production startup shares that client across polling, delivery, typing and notices. The delivery
service owns title formatting, destination authorization, capacity reservations and durable
routes for text/document sends.

The adapter provides `getUpdates`, `getWebhookInfo`, native-entity `sendMessage`, streamed
`sendDocument` and typing `sendChatAction`. Updates retain
only message/reply IDs, sender/chat, text/caption and document/photo metadata; quoted messages
are not recursively decoded. DTO and client Debug output is redacted. Outbound text passes
the existing final scalar/native validator before I/O. No route or cursor changes occur here.

Connection establishment has a five-second limit. Standard calls cover headers and the whole
response body within 15 seconds, configured poll seconds plus ten for `getUpdates`, or
600 seconds for documents including upload. Local getFile uses the remaining download
deadline and makes one attempt, as described below.
Advertised and actual body sizes are capped by `limits.telegram_response_bytes` before JSON
decoding. Retryable reads allow up to three attempts with exponential 250/500 ms
backoff plus less than that interval of jitter. Telegram `retry_after` takes precedence;
delays above 30 seconds are returned to the caller without shortening or sleeping. There
are at most two retry sleeps, so each invocation remains finite. Cancellation drops the call.

Message/document sends are attempted once. A consistent API rejection with a 4xx code is definitive;
transport loss, timeout, malformed/oversized results, server errors or inconsistent message
identity yield `TELEGRAM_DELIVERY_UNCERTAIN`. Callers must not automatically resend. Safe
errors keep only classifications, numeric codes and retry delays. Webhook conflicts (409)
remain explicit errors; the adapter never deletes webhooks or drops pending updates.

The official [Telegram Bot API](https://core.telegram.org/bots/api) snapshot fetched on
2026-10-29 at 18:34 UTC was checked against its recorded SHA-256. It documents text 1–4,096
characters, captions 0–1,024 after entity parsing, cloud document uploads up to 50 MB and
optional downloads up to 20 MB. The bridge uses a conservative decimal-MB upload ceiling
and UTF-16 caption count; this does not claim a live Unicode boundary experiment.

The same reference documents unique update IDs that can restart randomly after a week without
updates; they are not a global numeric high-water mark. It confirms `getUpdates` batches of
1–100, positive long-poll timeouts,
confirmation by a higher offset, destructive negative offsets (rejected here), and up to
24 hours of update retention. Webhooks and long polling are mutually exclusive;
`getWebhookInfo.url` is empty when unset. Switching requires an operator-authorized
`deleteWebhook(drop_pending_updates=false)`, never an automatic reset. `retry_after` is a
minimum number of seconds before repeating a rate-limited request; typing lasts at most
five seconds and can clear on a new bot message. These are documented API contracts,
not live bot observations.

At the historical cloud baseline `e7575f2636480b35fa1da75134e337fadb9a4a00`, Runner FINALIZE
passed the full suite through the read-only trusted route, including the HTTP client socket
tests. Earlier Native attempts failed at loopback `bind` with `Operation not permitted`.
See the [cloud composition record](TESTING.md#agent-experience-composition-validation). The separate
[2026-11-01 HOST record](MEASUREMENTS.md#agent-experience-host-acceptance) covers bounded live
text and document effects and one authorized same-host 44-byte cloud download round trip.
Live rate-limit/retry, Unicode-boundary and other API edge cases remain unverified.

## Private attachment download adapter

`clients::telegram::download` provides private `getFile` and streamed-download methods through
the existing shared client. The authorized attachment service integrates this adapter with
the private persistent store below, reserving an owned writer and checking retained provenance
before calling it. The adapter itself never opens a destination path or creates files.

The getFile envelope uses the existing bounded decoder. The returned
stable `file_unique_id` must match retained provenance; the bounded opaque `file_id` may differ
because Telegram permits multiple valid IDs for one file. Missing paths are unavailable.
Cloud getFile retains the existing read-retry policy and returns relative paths bounded to
4,096 ASCII bytes with safe segments. File origin and token prefix come from the validated
API origin. Redirects, traversal, unsolicited partial responses and nonidentity content
encoding fail closed. Relay never exposes upstream error bodies.

An opt-in operator-managed `--local` Bot API materializes the file on upstream disk during
getFile and returns an absolute path. Relay makes one getFile request within the remaining
transfer deadline. It accepts only normalized paths lexically below the approved source
root. Relay checks the root's identity and uses `openat2` beneath the startup-pinned directory
to reject symlinks, magic links and mount crossings. A path-only lookup screens for a regular
file before the confined read-only open. Relay checks the read descriptor's identity, type and
size before copying. The size must fit the reservation and match the returned size when present.
Relay leaves the upstream file intact. Upstream paths can contain bot tokens and stay private.
[Official local Bot API contract](https://core.telegram.org/bots/api#using-a-local-bot-api-server)

Both backends enforce actual streamed bytes independently of metadata. Writes are at most
64 KiB with no whole-file buffer. A single deadline covers metadata, streaming, writer
backpressure and flush, with a backend ceiling of 600 seconds in cloud mode and 3,600
seconds in local mode. On cancellation or failure the owned download store drains outstanding
source and writer I/O and removes partial output before releasing reservations. Errors retain
no URLs, IDs, OS diagnostics or paths. The separate upload limit stays at 50,000,000 bytes
or the lower configured value.

The saved official [getFile](https://core.telegram.org/bots/api#getfile) and
[File](https://core.telegram.org/bots/api#file) reference fetched on 2026-10-29 was rechecked
against its recorded SHA-256 during this implementation. It documents up-to-20-MB downloads,
optional size/path fields, token-based download links valid for at least one hour and obtaining
a fresh link through getFile after expiry. It does not guarantee filename/MIME preservation.
The bridge's decimal-byte cloud ceiling is conservative application policy.

## Private owned download store

`services::downloads` backs the authorized attachment tool; its
[central settings](CONFIGURATION.md#private-download-storage) default to disabled. Schema
v11 preserves `download_records` ownership and widens reservation bounds for local mode.
The migration copies the bounded ownership records into SQLite's in-memory temporary schema
and reuses the old table's pages within the same transaction.
Records contain no file bytes, source paths or Telegram identifiers. Immediate reservations
use the lower of the retained file size and the configured per-file limit, or the configured
limit when the retained size is missing. Reservations bound count, concurrent work,
logical payload bytes and pending filesystem demand before effects. The total payload quota
counts reserved bytes until completion and actual bytes thereafter. Disk admission separately
covers pending reservations on the same filesystem, the new reservation and minimum free-space
headroom. Each new disk reservation rounds the data up to filesystem blocks (at least 512 bytes
per block) and adds one block of metadata per 256 data blocks or fraction thereof, plus one extra.
The allowance budgets for ext4 extent-tree leaves and indexes with 4 KiB blocks. The writer
checks measured allocation against the reservation after preallocation and at completion on
every filesystem. Existing main-file limits bound bookkeeping. Download admission preserves
history and inbox rows.

Roots are opened once through `openat2` with beneath/no-symlink/no-magic-link resolution and
checked for effective ownership and mode 0700. Lifetime directory locks exclude a second store.
The writer first creates an unnamed mode-0600 inode (`O_TMPFILE`), records its device/inode,
preallocates the bounded payload and syncs it. Only then does an exclusive descriptor-based
`linkat` publish its generated name beneath the pinned root, followed by directory sync.
The internal `/proc/self/fd` source is a kernel-owned descriptor link, not a caller-supplied
symlink. A crash before linking automatically drops the unnamed inode; a crash afterward has
durable identity proof. No original filename/MIME affects this sequence.

The download adapter writes to that already reserved descriptor. A tracked worker owns
the reservation and output even after caller cancellation. Its admission-time deadline covers
scheduling, allocation, network/write work, final sync and bookkeeping. Blocked kernel
operations are drained before cleanup rather than falsely reported as canceled. Completion
truncates unused preallocation, syncs data, rechecks root/file identity and commits actual
bytes, measured allocation and expiry. Returned
paths are daemon-local; root replacement causes failure instead of publishing a replacement path.

Cleanup reads keyset batches of at most 100 records under a hard 1,024-record bound, never a
directory scan. A durable retiring state precedes an exclusive rename to a recovery name.
Identity/type/permission/link checks precede deletion, with another identity check after rename;
replacements are preserved. Directory sync precedes forgetting the reservation. Missing output
after a crash is recoverable; unknown or inconsistent ownership fails closed without discarding
its capacity charge. Private roots and their contents must remain trusted local filesystem
authority; this does not isolate files from a malicious same-user administrator.

One maintenance owner retires expired completed files, while startup additionally recovers
interrupted reservations/writes. Shutdown closes admission, cancels network work and waits for
tracked writers and maintenance before its final sweep. Valid completed files remain until
expiry. The application supervises its maintenance alongside the existing workers; handler
shutdown closes admission before transport cancellation and drains owned I/O. Writer panic
signals supervision while preserving drainage and ownership cleanup. No additional process
or external runtime service is introduced.
Completed output awaiting caller acceptance remains cleanup-owned: cancellation discards the
undisclosed file even if its worker has already finished and queued the result.

`services::attachments` resolves retained opaque handles through thin typed handler dispatch.
Indexed queries bind each grant to a live matching reply owned by the caller or a live matching
journal message. Own replies require retained authorized sender provenance independently of
history; shared access additionally requires current authenticated history opt-in, source
direction and chat/user authorization. Legacy source gaps fail closed. Reads/projections never
claim, process, acknowledge or refresh another session. Own-reply results add safe `attachments`
metadata alongside the existing compatible `attachment_metadata`; history handles use the same
resolver. Original filenames and MIME never become filesystem authority.

Authorization is checked at request admission, by the owned worker before file effects, after
preallocation before publication/network access, and before result disclosure. Source identity
changes, expiry or authorization loss remove the owned output without altering reply/history
data. Final identity checks and durable expiry capping confine the returned path and ensure its
lifetime cannot exceed the authorized source. Each successful call materializes its own bounded
copy; results claim only daemon-local filesystem access to untrusted bytes, never remote access
or permission to execute content. The [composition validation record](TESTING.md#agent-experience-composition-validation)
records complete C6 and locked release build passes for the historical cloud baseline at
`e7575f2636480b35fa1da75134e337fadb9a4a00`. Current [local regressions](TESTING.md#relay-002-local-bot-api-downloads)
define synthetic retrieval coverage on both MCP revisions. The [interaction acceptance record](TESTING.md#interaction-rules-acceptance)
records the executed integration baseline. The [2026-11-01 HOST record](MEASUREMENTS.md#agent-experience-host-acceptance) covers one
authorized same-host 44-byte cloud round trip under the original deployment conditions.

## Current agent guidance

`telegram_guidance({})` is a typed, read-only tool available without an application session.
Version 4 added meaningful title and project label requirements and their recovery path.
Version 5 describes strict Markdown, explicit plain mode and the compatible native entity
path. Version 6 integrates those rules with examples for reply intent, file approval,
first-start acknowledgment and recovery. Version 7 names the configured start default (👀
reaction or threaded text), the explicit text override, failure without fallback and
`start_acknowledgment_kind`. Version 8 adds the effective delegation capability, operator
guidance and both consent controls when enabled. Version 9 adds effect preview and
admission, with host approval, response binding and recovery rules. Version 10 explains
host-owned monitoring deadlines, cancellation and executor recovery. The HOST observations
below cover version 1.
Standard rmcp 3.8.0 `ServerConfig` instructions expose a compact policy before tools through
legacy initialization and modern discovery.
They fit 500 Unicode scalars and 512 UTF-16 units.
No enforced handshake, adapter, secret or local path is added.
`services::guidance` projects only nonsecret effective capabilities, finite limits and a
versioned self-contained policy. The handler adds its actual production tool names/descriptions
and supported protocol revisions; the independently maintained expected DTO catalog remains
separate. No configuration serialization, paths, allowlist identities, credentials, database
reads at call time, Telegram requests, host metadata inspection or handshake state are added.

Every interaction description requests guidance first per client conversation, including
registration. Title and label validation applies whether the client reads guidance or skips it.
The response distinguishes modern resource subscriptions from legacy tool/resource reads and
server budgets from unknown client concurrency, deadlines and idle-wake behavior. It explains
identity and native headers, complete scalar/caption limits, prepared-file reports, bounded
asks and both waiting paths for sends, inbox recovery, current fences and saved-pair
reconciliation, scoped sends, proactive communication, shared observation and daemon-local
files. The [consumer policy](AGENT_POLICY.md) includes the current waiting contract in §6.2. Run-frozen
contributor guidance stays unchanged until the authorized post-release follow-up. Earlier
version-1 guidance source/HTTP proofs passed with complete C6. The separate
[HOST trial](MEASUREMENTS.md#agent-experience-host-acceptance) read guidance version 1 through
both protocols; a fresh Codex metadata probe listed eleven tools without a model turn.

The original composition fixture in `app::tests::extended` uses synthetic authenticated
clients on both protocols against the actual daemon. It combines native document/wait delivery,
ask/inbox/event contention, observational shared history, authorized own/shared downloads,
shutdown cleanup and saved-fence recovery under changed history policy after restart. It reuses
the complete independent expected catalog and preserves exact protocol envelope differences.
Feature-local saturation, active-call and confinement proofs remain in the complete suite.
Complete C6 and both locked release builds apply to the recorded baseline.
See the [accepted validation record](TESTING.md#agent-experience-composition-validation).
The current guidance-free interaction fixture requires its own Runner FINALIZE receipts.
HOST, live-client, filesystem and performance outcomes have separate evidence. See the
[interaction rules acceptance record](TESTING.md#interaction-rules-acceptance).

## Reply ingestion

`services::ingress::IngressService` accepts only allowlisted chats and non-bot senders with
text/captions or document/photo metadata. Authorized standalone content can be observed with
history enabled; only explicit Replies select inbox routes. Unsupported/unapproved updates
compact into a single ignored marker. Authorized unknown/expired routes retain an unroutable
disposition with the triggering chat/message IDs, independently of optional observation.
No full update is retained.
The repository resolves composite routes and commits a distinct pending reply, receipt-based
expiry, monotonic session activity and cursor together. Redelivery produces no new reply.
For delegation, the Bot API adapter accepts original top-level text with a positive message
ID, a valid chat ID and a numeric non-bot sender. It discards unsupported fields and marks
forwarding (including legacy fields), quotes and quote entities, inline code and preformatted
code entities, alternate senders, automated and business origins, media and captions
ineligible. Unrecognized Message fields also rule out delegation. The parent reference
supplies the route target without contributing provenance. In the same transaction as the
reply and cursor, Relay stores the sender and generation only if the route generation
still matches the active grant for that session, chat and sender. An ingress retry preserves
its receipt time for ordinary routing and checks grant expiry at the retry. Ordinary
payloads expose no delegation provenance.
Only a successful commit returns `IngestOutcome::ReplyStored` and publishes an inbox signal.
Retained update IDs are compared with authorized composite message identities, including
new acknowledgment receipts and journal observations. IDs alone cannot suppress a new source
after a sequence reset. Legacy completion tokens remain valid without inventing source IDs.
The cursor also records only the current authorized source, or no source for ignored input.
Duplicates are suppressed across restart; an unseen lower ID can start a new sequence.
Redelivering a retained update leaves the current cursor unchanged, including after a reset.

Callers must submit ordered Telegram batches and stop at errors; gaps cannot reveal omitted input.
Capacity/disk failures preserve cursor/replies. UTF-8 text plus bounded attachment JSON count
toward inbox bytes; identities, attachment JSON, unroutable dispositions, receipts and notices join shared
variable metadata accounting including send reservations. Unroutable dispositions share the
receipt count budget and reply TTL. The fixed ignored marker is bookkeeping like the singleton
cursor: it consumes no receipt or variable metadata admission and remains under the physical
database cap. Compacting it removes no reply, receipt or notice obligation; older ignored input
may be ignored again without retaining contents or generating effects. Ingestion stores bounded
attachment provenance without fetching bytes; only an authorized explicit attachment call downloads them.

## Durable notice arbitration

`NoticePolicy` uses `delivery.processing_start_grace_seconds` (default 60) and the two
`notifications` switches. `Database::take_notice_attempts` selects at most 100 unexpired
eligible records in receipt-time/update-ID order through partial eligibility indexes.
Unconfirmed eligibility starts at durable receipt plus grace; claims do not suppress it.
A recorded first processing start excludes the reply permanently, including after inactivity,
reconciliation or typing expiry. Completed replies have no pending notice obligation.

An immediate transaction serializes first start and notice admission across connections.
If first start commits first, no attempt is returned. If notice admission commits first,
a later start remains valid but cannot undo that attempt. Each returned attempt already has
a durable record and source flag; a crash before dispatch or an ambiguous send consumes it.
It is an attempt decision, not proof of delivery, and never authorizes automatic retries.

Authorized unroutable dispositions commit with ingress and deduplicate by composite trigger
independently of reused update IDs. Retained attempts also suppress redelivery after
disposition removal.
Notice attempts share the receipt count and metadata budgets with acknowledgments and
unroutable dispositions, including outstanding send reservations. Any batch admission/SQL
failure rolls back every decision without removing replies or advancing ingress. Attempt
expiry stays anchored to the source reply/disposition expiry; attempts have no payload or
reply/session foreign key. Implemented bounded retention cleanup deletes expired attempts
alongside the other child tables without changing their independent deadlines or valid replies.

`services::notices::NoticeService` holds one scheduler lease per shared database handle.
One global one-second sweep admits at most one eligible attempt, with one bounded HTTP send
at a time and no per-reply tasks/timers. Startup recovers eligibility from SQLite. The current
chat allowlist and complete final Unicode limits are checked before sending. Known sessions use
a native bold title and factual unconfirmed-processing wording. Unsafe legacy titles render as
`Agent Session` in the notice. A valid project label appears as a separate italic line. Unknown
routes use the concise instruction to Reply to a newer agent message. All notices begin with `🔧 `.
Invalid final lengths consume the attempt without sending, splitting or truncating. Disabled
categories remain untouched.

History-enabled dispatch reserves journal capacity before consuming the attempt and rechecks
the selected candidate under the write lock. Capacity pressure leaves it eligible; a concurrent
processing start can still prevent admission. Success atomically records the composite notice
ID and a service journal entry with its trigger ID and presentation snapshot, never an ordinary
route or session activity. Rejection, ambiguous delivery, cancellation and failed
success bookkeeping cannot authorize replay. Rate-limit delays postpone other notice attempts
without retrying the consumed one. Shutdown, loss of the supervisor or dropping the run future
cancels the current request and releases admission. Daemon supervision owns this scheduler.

Ingress silently commits Replies to retained composite notice IDs as ignored. If the success
ID was lost, bot-authored quoted text matching the reserved service wording (including an old
normalized title and legacy bracketed/unprefixed notices) also suppresses a loop across restart
or attempt cleanup. The new prefixed title/directory form is recognized too. Ordinary live
routes take precedence, and the wording fallback waits for already-pending ordinary sends to
settle. The fallback deliberately treats matching bot text without a live route as service
text; human-authored matches and other unknown bot messages remain unroutable. The saved
official Bot API reference above confirms optional `Message.from`/`text` in the original
`reply_to_message`; parsing retains only these shallow fields and never nested Replies.
No service-Reply contents are persisted or published to inbox subscribers. Routine activity,
confirmed long work, wait/typing expiry and reconnects introduce no notice trigger.

## Inbox snapshots and claims

`Database::inbox_snapshot` reads unexpired replies in receipt-time/update-ID order, preserving
ordered Telegram batch ties, with reply IDs breaking otherwise equal keys after ID reuse.
Keyset pagination covers every delivery state without acquiring ownership, exposing claim
tokens or refreshing session activity. Pages and claims are limited
to 100 items and `limits.reply_bytes` of combined UTF-8 text/attachment payload. If a newly
lowered limit cannot fit the first retained reply, return capacity pressure without skipping it.

`services::inbox::InboxService` validates the configured 1–600-second claim lease (default 60).
Inbox, ask and post-send wait consumers share one immediate SQLite transaction for ordered selection,
metadata admission and claims. Optional question filtering includes both chat and outbound
message ID within the session. Each acquisition uses a fresh 32-byte OS-random fencing token;
only a committed transaction returns tokens. Admission counts token bytes and outstanding send
reservations, replacing an old token's charge during recovery. Failure rolls back the batch.
Pre-processing claims become eligible exactly at lease expiry, including after restart, with
the same reply ID and a rotated token. Leases never extend reply retention. Processing replies
are excluded from automatic recovery; reads/claims never acknowledge, delete or start typing.

The inbox service validates the session, unexpired reply and current token.
Pre-processing claims must also have an unexpired lease. The first active call atomically
records processing start, removes the claim lease, and records the acknowledgment as
`attempted` with its literal body or 👀. Retained acknowledgment text counts against the metadata
budget and is removed with the reply at completion or expiry. This retention applies even
with shared history disabled. The inbox service updates RAM
typing after the fenced transition and hands the consumed attempt to the outbound service.
After Telegram confirms delivery, Relay records `sent` if the reply is still retained. A
crash after the transition, a failure or an uncertain send leaves the attempt consumed.
Repeated starts preserve the original timestamp and never send another copy. Inactivity
preserves durable ownership.

Explicit `reconcile_processing` requires the saved current token as a compare-and-swap fence
for a processing reply and a fresh, unguessable client request ID of 1–64 UTF-8 bytes
(for example, a random UUID). Clients save both before dispatch. It rotates the token and
acquisition time while preserving the
reply ID, first-start timestamp, payload and retention deadline. The same transaction retains
the request ID and prior-token proof: an identical retry recovers the committed result after
response loss/restart without changing timestamps or requiring fresh capacity. Only the latest
proof survives; a later rotation, completion or reply expiry prevents its replay. Registration
does not reconcile claims. Distinct competing resume requests have one winner; stale tokens
cannot start/stop processing, change ownership or acknowledge. Clients preserve returned tokens.
Proof bytes count toward shared metadata, replace the prior proof and disappear with the reply.

`InboxService::acknowledge` accepts a valid claimed or processing reply and atomically replaces
its payload with a minimal valid-token receipt. Repeated acknowledgment with the same session,
reply ID and token succeeds while that receipt remains valid, including after restart or at
capacity. Receipt retention uses the configured reply TTL from completion; retries never
refresh it. Receipt counts share `limits.receipts` with unroutable dispositions. Metadata
admission accounts for replacement bytes and outstanding send reservations. Admission or
transaction failure preserves the reply and ownership; no valid records are evicted.

## Confirmed-processing typing

`OutboundService::typing` exposes one shared `services::typing::TypingService` for sender clones,
`InboxService::with_typing` and `CleanupService::with_typing`. `McpHandler` connects sender/inbox
activity once for all request factories; daemon cleanup attaches that same typing handle.
Only a successful durable `processing(active=true)` enables activity. Receipt, claims, reads,
waits and registration never start typing. A new reconciliation rotation stops the previous
RAM activity; an explicit active call with the rotated token resumes within the original
first-start cap. Recovering an identical reconciliation result leaves resumed activity intact.

One lazy task merges active replies per chat, sends immediately when the chat is eligible and
refreshes every configured four seconds by default. Each request is attempted once and bounded
by the refresh interval and remaining chat activity; rate-limit cooldowns honor `retry_after`.
The single task polls bounded concurrent request futures, at most one per allowlisted chat,
admitting all due chats in stable order. A stalled request cannot delay another chat. One
coordinated timer cancels requests whose chat becomes inactive or reaches its deadline.
A request already delivered to Telegram cannot be recalled; its visible status lasts at most
about five seconds and may clear on a bot message.
Cooldowns survive quick stop/start races, limiting each chat to one attempt per interval.

The durable first-start timestamp bounds activity at 600 seconds (or a lower configured cap).
Monotonic caps survive inactivity, reconciliation and expiry, so a backwards wall-clock change
cannot extend them on a later active call. Valid inactivity or acknowledgment stops that reply;
a known accepted agent text/document send stops only its session,
including when detached bookkeeping later fails. Rejected/uncertain sends preserve activity.
Other active sessions keep the merged chat eligible. Failed transitions have no typing effect.

Active and inactive cap entries contain only IDs/deadlines/flags and together are bounded by
`limits.inbox_items`; acknowledgment or committed retention cleanup releases an entry.
Admission never evicts remembered caps.
Cooldowns and outstanding request futures are bounded by the allowlisted chats.
At idle the task exits, with no periodic timer for retained caps. The last shared handle
cancels the worker; a new service starts empty. Typing expiry affects no durable processing/ack state,
wait or agent execution, and sends no notice. Daemon supervision observes unexpected worker
abort/panic or scheduler-state failure through a bounded watch signal, without an idle timer.

## Telegram long polling

`services::polling::PollingService` holds one lease shared by the application's database
handle, including across separate service instances. A competing consumer fails before HTTP.
Startup inspects `getWebhookInfo`; a nonempty webhook or a 409 polling conflict stops with a
safe rejection. It never deletes webhooks or pending updates. The existing verified Bot API
reference above supplies the offset, batch, timeout and conflict contracts; no live bot was used.

Each sequential `getUpdates` requests at most 100 messages with the configured timeout
(45 seconds by default). The existing client bounds response bytes and parsing. The poller
validates strict batch ordering and nonnegative, incrementable IDs before any batch effects;
gaps and lower IDs from a new sequence remain valid. Each new offset comes only from the
durable cursor plus one. An unresolved update holds its bounded batch locally, retries that
update and prevents another poll from confirming past it. Capacity pressure never evicts a
reply. Receipt timestamps remain fixed across local retries.

At batch receipt, ingress captures a bounded snapshot of outstanding route reservations,
including detached text/document sends. Unknown authorized Replies defer only while sends in
that snapshot can still produce a route; later admissions cannot extend the wait. Known routes
and ignored input do not wait. Completion or failure releases the reservation before waking
ingress, which rechecks routing under the same database guard used for admission and persistence.
The wakeup is armed before checking, and no database guard crosses an await. New committed
replies emit coalesced in-memory watch revisions; consumers must read SQLite after a wakeup or
restart. These internal watch signals remain separate from the shared database's bounded
post-commit subscription interests; neither path competes for or consumes replies.

After the client's finite read retries, transient failures use quiet exponential backoff with
jitter (one to 30 seconds locally); `retry_after` can extend that delay and is never shortened.
Storage pressure uses the same bounded local backoff. Shutdown, loss of the supervisor's watch
sender or dropping the run future cancels HTTP and waits, releases the lease and preserves
committed replies/cursor. The next consumer resumes from SQLite. Daemon supervision stops peer
services on terminal poll failure, then drains already admitted sends before returning the failure.
The recorded complete C6 outcome covers the original poller cases.

## Runtime and ownership

The binary registers SIGINT and SIGTERM before starting services, then passes their shutdown
future to `app::run_until` and awaits completion. Registration failure emits the safe static
`SHUTDOWN_SIGNAL_UNAVAILABLE` code and exits before service startup. `app::run_until` loads the
supplied configuration path and resolves protected secrets. The Telegram client pins the
upstream root in local Bot API mode. Startup then opens one SQLite connection and constructs
the services, pinning export and configured private download roots before binding the loopback
listener.
The same `Arc<Mutex<Database>>` reaches MCP handlers, outbound delivery, ingress, cleanup and
notices, plus attachment authorization/download bookkeeping. All Telegram adapters clone one
reusable client. Post-commit subscription/wait
signals remain database-owned; no extra relay or periodic inbox reader is needed.

One fixed supervisor owns cleanup, polling, notices, private-download maintenance, MCP serving
and an observer for typing and admitted-send failures.
Cleanup retains its exclusive lease and completes startup deletion/reclamation before the
other loops start. Each loop remains bounded by its existing admission policy; these fixed
supervisors are additional to `limits.background_tasks` admitted sends. The typing scheduler
still starts lazily on confirmed processing, merges chats and retires when idle. Restart
constructs empty RAM typing state rather than replaying durable processing into activity.

An unexpected service exit or panic fails the composition, cancels its peers and awaits their
retirement. Safe diagnostics include only static service/error codes and package version;
join panic payloads, settings, secrets and paths are never formatted by supervision.
Construction/bind failure starts no worker; failed startup cleanup starts no serving or
Telegram activity. Initialization may leave a private database/token file; startup never
deletes or repairs operator files to roll back an error.

`app::run_until` accepts a host cancellation future. Shutdown first fences tool/send admission
and closes bounded subscription/wait interests, then cancels MCP connections and service loops.
Synchronous ingress transactions finish before yielding; unresolved updates remain unconfirmed
and recover from the durable cursor. Handler/listener futures and every admitted send are tracked
and drained, including sends whose callers disconnected. Download admission closes and active
transfers are canceled. The store drains tracked local source and owned-file I/O before
retiring partial output and releasing reservations. Valid completed owned files remain until
stored expiry. Kernel filesystem I/O can outlast a logical download deadline and cannot be
forcibly preempted. Route bookkeeping drains without a separate short shutdown timeout.
Existing 15-second text and 600-second upload deadlines bound network attempts,
followed by synchronous SQLite bookkeeping. Failure, uncertainty and failed bookkeeping never
authorize replay or create a guessed route. Service errors survive draining; individual send
failures retain their safe diagnostics. Detached send panics wake supervision and fail draining.

Typing admission closes too: the lazy worker wakes, drops pending best-effort actions and is
awaited without waiting for its refresh timer. Shutdown never acknowledges replies or resets
processing identity, and sends no shutdown/timeout notice. Completed task results are not
accumulated in a growing supervisor collection. Diagnostics retain static service/error codes;
no additional log queue or per-agent task is introduced.

Both library entry points remain free of process-wide signal handlers. `app::run` waits for a
supervised service failure; embedding hosts that need graceful shutdown supply cancellation
and await `app::run_until`. Dropping its future only fences admission, cancels the SDK and aborts
the supervisor task set, without awaiting detached sends. In the binary, either SIGINT or SIGTERM
starts the drain; repeated signals do not force an early exit. Allow pending uploads, download
I/O and bookkeeping to finish before an external service-manager deadline. SIGKILL, process crashes and
forced termination can bypass draining and interrupt bookkeeping after Telegram accepts a send;
they do not justify automatically resending. Composition tests use the same private constructor
with a mocked client.

The explicit `resource_probe` Cargo example links this same library composition through
`app::probe::run_until`. It rejects credential sources, uses a separate loopback mock, transfers
an already-bound matching MCP listener and reports readiness only after startup cleanup and
service spawning. It shares production admission, streaming, supervision and shutdown draining;
it adds no alternate daemon or file-copy path. Its current-thread wrapper installs shutdown
signals and emits one readiness line, with no diagnostic subscriber. Mock and driver memory
is measured separately in the [recorded HOST capture](MEASUREMENTS.md#recorded-host-capture),
which discloses these probe differences and lifetime-high-water limitations. Production
bootstrap and live Telegram were not measured.

One Rust binary serves concurrent MCP clients at a loopback Streamable HTTP endpoint and
owns one Telegram long-poll consumer, one reusable HTTP client and one embedded SQLite store.
Use the official MCP Rust SDK rather than inventing JSON-RPC or maintaining parallel HTTP stacks.
Subscriptions and bounded waits are complementary delivery mechanisms. Do not introduce
vendor-specific wake adapters, stdio process-per-client deployment or agent lifecycle control.

Services own registration, send/upload, durable ingress, reply claims and acknowledgment.
Domain rules own normalized titles, Unicode limits, identity, state transitions and expiry.
The SQLite repository owns atomicity and fencing; Telegram and MCP adapters own serialization,
network/protocol behavior and cancellation. Shared state contains handles, not duplicate history.

## Durable delivery invariants

- An agent session is an explicit persisted identity, independent of transport connections.
  Titles are display labels, normalized and limited to 50 graphemes including cutoff `…`;
  bold brackets frame them outside that label limit.
- Validate final outgoing text/captions at 1,000 Unicode scalars including the header before
  any send/route mutation. Captions also obey the conservative 1,024 UTF-16-unit native bound.
  Overlength returns `TEXT_TOO_LONG`; no splitting, truncation or implicit file creation.
- Persist `(chat_id, message_id) → session_key` for successful text and document sends. Never
  route by title or last activity. Lost send responses yield uncertainty rather than blind retry.
- Accept only approved sender/chat pairs. Commit the accepted Reply and Telegram cursor
  atomically before confirming a later polling offset, then notify subscribers and waiters.
- Resource reads are read-only. Claiming `telegram_inbox` calls and wait results share one
  atomic claim path. Rotate fencing tokens on new claims, reject stale tokens, and require
  explicit completion acknowledgment. Beginning
  processing is not completion; disconnection must not delete accepted replies.
- Emit subscribed resource notifications even while a waiter is armed. Reads recover durable
  state after reconnect; notification delivery is not a replay log or an LLM wake guarantee.
- Start typing only after confirmed processing, cap refresh at ten minutes and keep idle free
  of typing activity. Warn once after the grace period only if processing never started.
- Bound task counts, timers, parser sizes, upload buffers and inbox capacity. Stream files
  through approved roots with safe opening. Outgoing bodies enter the journal only with the
  explicit bounded history opt-in. The start acknowledgment body is also retained as private
  reply state until completion or expiry. Outbound file contents are never persisted.

## Retention and security

Routes expire 30 days after their original message, sessions after last activity and unacked
replies 30 days after receipt by default. Active session traffic does not extend old routes.
Library cleanup preserves still-valid replies and referential integrity in bounded batches.
Bounded incremental reclamation follows cleanup; deletion alone need not shrink the file.
Capacity pressure cannot silently evict valid replies.
Telegram keeps unconsumed updates for at most 24 hours; the bridge cannot reconstruct a longer
offline gap from conversation history.

Bind loopback by default; validate Host/Origin against DNS rebinding and support a protected
bearer token. Require explicit Telegram allowlists and file roots, redact secrets and treat
incoming text/files as untrusted data. Opaque session keys and claim tokens reduce accidental
cross-session consumption; a shared local bearer token is not strong isolation between
mutually hostile local clients. [Setup](SETUP.md) documents this trust assumption, protected
installation paths, webhook-safe migration and current client requirements; the
[agent policy](AGENT_POLICY.md) includes the complete copyable specification policy and
explicit processing-recovery guidance. The recorded mocked capture and static HOST unit
verification remain separate evidence. The initial absent-executable failure was resolved by
later binary installation and successful static verification. The separately
[dated baseline](MEASUREMENTS.md#dated-baseline-host-observations) records limited live text flow
and an installed canonical unit that failed at runtime; it does not establish extension acceptance.

## Protocol compatibility gate

The implementation advertises MCP `2025-06-18` initialization/tools/read-only resources and
`2026-07-28` discovery/tools/resources/`subscriptions/listen` through locked rmcp 3.8.0.
[Legacy HTTP fixtures](../src/routes/legacy.rs) define negotiation, security and shared-handler
regressions. Complete C6 passed for the original mixed-protocol composition baseline. Existing modern
event proofs remain in place. The [dated HOST record](MEASUREMENTS.md#agent-experience-host-acceptance)
now records eleven-tool discovery in a fresh Codex metadata probe, legacy initialization,
both protocols' catalogs/guidance and bounded modern HTTP text/file/history/download/post-file-wait
effects. The resumed model still cached seven tools; live model-driven new-tool use, asks, subscription event delivery,
independent visual rendering and universal idle-host wake are not established. The pre-extension
seven-tool/text trial remains a separate historical result.
See [client requirements](SETUP.md#connect-mcp-clients) and specification sections 5–6 and 18.

The historical [HOST benchmark](MEASUREMENTS.md#recorded-host-capture) remains tied to
`968802371f94f51eedab66998eff6031762db5ea` and its original hashes/figures. Its modern driver
observations and resource figures are not new measurements of this changed runtime.
