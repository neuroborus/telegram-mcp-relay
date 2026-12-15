# Configuration and Secrets

For initial installation, Telegram IDs/webhook checks, private directory preparation and
optional systemd examples, follow [setup](SETUP.md). Install the
[agent operating policy](AGENT_POLICY.md) in consuming projects.

The library provides `Config::load`, side-effect-free `Config::parse` and explicit
`Config::load_secrets`, with no network I/O in these operations. The binary takes exactly one
TOML path: `telegram-mcp-relay /absolute/path/to/config.toml`. Startup validates settings and
secrets, opens protected SQLite/export roots and configured private download roots, binds the
listener, then completes startup cleanup before serving MCP or starting Telegram activity. Start with the
[synthetic example](../config/relay.example.toml);
unlisted settings retain [central defaults](../src/config.rs). Unknown fields and inline
credentials fail. TOML input is bounded to 64 KiB.

Specify a nonzero destination `telegram.chat_id` inside nonempty `allowed_chat_ids`, positive
`allowed_user_ids`, and 1–64 export roots. IDs are bounded to 52 bits; ID lists to 256 entries.
Binding requires loopback and a nonzero port; `/mcp` is fixed. Paths must be absolute after
initial `~/` expansion against HOME. Relative paths, parent traversal, `~other-user` and `/`
export roots fail. Parsing does not inspect/create roots or storage. SQLite opening is explicit
through `Database::open`; `OutboundFiles::new` explicitly opens and pins existing export roots.
Root paths and every ancestor must be real directories without symlinks. File opening uses
Linux `openat2` (kernel 5.6+); unavailable or sandbox-denied resolution fails closed. Roots
are pinned until the opener is dropped: replacing a configured root pathname does not grant
access to its replacement. Recreate the opener to adopt an operator-changed root.

Bot secrets default to `TELEGRAM_BOT_TOKEN`; choose `telegram.bot_token_env` or `bot_token_file`,
never both. Optional MCP authentication uses `server.auth_token_env` or `auth_token_file`.
Bearer values need at least 32 ASCII bearer-alphabet characters; all credentials are limited
to 4,096 bytes (trailing CR/LF accepted). Debug and errors redact credentials, input and paths.
Unix secret files must be regular, single-link, effective-user-owned, owner-readable and
inaccessible to group/others (normally 0600/0400). Leaf symlinks and symlinked immediate parents
fail; descriptors are checked before bounded reads. Keep ancestors trusted and secret/database
paths outside exports. Protect environment sources with a mode-0600 service environment file.

`server.create_auth_token_file=true` requires an existing private owned parent (normally 0700).
It creates 64 hex characters from 32 OS-random bytes with exclusive mode-0600 creation and a
synced write. Existing files are validated, never overwritten/repaired; failed writes may leave
an incomplete private file requiring operator removal. No parent directories are auto-created.

## Session delegation

`server.delegation_token_file` is omitted by default. Set it to an absolute path or a path
beginning with `~/` to enable the delegation controls and effect admission. Also configure
the ordinary MCP bearer. Generate an independent random value and provision it in a protected
secret file owned by the daemon's effective user, using the Unix requirements and bearer
alphabet above.
Relay requires the two values to differ and never generates or repairs the host secret.

Keep the host secret outside outbound exports, private download roots and any local Bot API
root. Startup checks export separation against resolved paths and mount aliases on Linux.
Keep configuration, directories and mounts under trusted local control. Store the extra
credential only in the daemon and the separate operator-only MCP client. The ordinary
bearer stays sufficient for model-callable connections, which must have no access to the
host secret file or the operator client's headers.
[Operator consent, expiry and revocation](../README.md#operator-only-session-delegation)

## Telegram Bot API upstream

| `[telegram]` setting | Default | Accepted values |
| --- | --- | --- |
| `bot_api` | `"cloud"` | `"cloud"` selects `https://api.telegram.org`. `"local"` selects an operator-managed loopback Bot API server. |
| `local_bot_api_url` | Omitted | Required in local mode. Use an HTTP origin with a literal loopback IPv4 or IPv6 address and an explicit nonzero port, such as `http://127.0.0.1:8081` or `http://[::1]:8081`. Supply only the scheme and authority, with no credentials, path (including a trailing slash), query or fragment. |
| `local_bot_api_files_root` | Omitted | Required in local mode. Use an absolute, dedicated upstream working directory. Initial `~/` expands against the daemon's HOME. |

Cloud mode requires both local keys to be omitted. The upstream working directory must be
separate from `downloads.roots`, `files.allowed_roots`, `storage.path` and all configured
secret files. Relay checks expanded paths when parsing. At startup it resolves existing path
prefixes, compares filesystem device and inode, and reads `/proc/self/mountinfo` to detect aliases
through nested bind mounts. Startup ignores namespace files when comparing backing directories
and rejects opaque mounts that cover a configured path. Dangling symlinks in configured paths
fail validation. Local-mode startup requires an existing upstream directory with no symlink
components. Relay pins the directory and rejects a replacement until restart. Keep the
operator-managed working directory and Relay paths separate when changing mounts.

With downloads enabled, a `--local` server returns absolute paths. Relay needs read and
traversal access to the same files under the configured root. The root may be a mount point.
Attachment paths below it must stay on that mount, including when a bind mount is added
after startup. Relay writes its own private copy. Plan space for both the upstream file and
the Relay copy. The operator owns upstream storage limits and cleanup. See
[local upstream setup](SETUP.md#optional-local-bot-api-upstream).

## Delivery, storage and resource limits

Wait/grace settings accept 1–86,400 seconds; claims 1–600; independent typing duration 1–600
with refresh 1–5 seconds no longer than that duration. Long polling defaults to 45 (1–50).
Independent session/route/reply TTLs default to 30 days (1–3,650); cleanup to 24 hours (1–168).
The library cleanup scheduler sweeps on startup and after each configured interval, yielding
between indexed bounded transactions. Expired records count against capacity until deleted;
valid children, completion receipts and admitted sends protect session identity. See
[retention cleanup](ARCHITECTURE.md#retention-cleanup) for independent expiry and recovery.
Library notice arbitration uses `delivery.processing_start_grace_seconds` (default 60) from
durable receipt and honors `notifications.notify_unconfirmed_processing` and
`notifications.notify_unroutable` (both default true). Disabled categories consume no attempts.
The library dispatcher sweeps once per second, sends one admitted attempt at a time and
rechecks the current chat allowlist. Daemon composition owns this scheduler and cleanup,
and shares one typing scheduler between processing, sends and retention deletion.

`delivery.processing_start_ack` selects the first-start acknowledgment when
`telegram_processing(active=true)` omits `message`. The default `"reaction"`, also used by
existing files without the key, reacts with 👀 on the received message and creates no
outbound message, route or history record. `"message"` restores the threaded
“✅ Request received. Working on it.” Other values are rejected at startup. An explicit
literal `message` is always threaded text. A failed reaction never falls back to text. See
[reply tools](ARCHITECTURE.md#mcp-inbox-resources-and-reply-tools) for the outcome fields.

`telegram_ask` honors `delivery.wait_fallback_enabled` (default true) and
`delivery.wait_timeout_seconds` (default 600), starting its deadline after send bookkeeping.
`telegram_wait` uses the same settings and shared `limits.waiters` budget (default 16, at most
`limits.concurrent_requests`). Asks reserve before sending; after-send waits authorize and arm
the retained target before querying replies, independently of subscriptions. Disabled asks
return after sending; disabled after-send waits validate the route but never send or claim.
Events and inbox recovery remain active. See [bounded asks](ARCHITECTURE.md#bounded-asks)
for cancellation, errors and client timeout requirements.

Uploads accept 1–50 decimal MB, with an inclusive ceiling of 50,000,000 bytes or the lower
configured limit. Opening rejects relative paths, parent traversal, symlinks (including ones
whose targets remain inside a root), nonregular and unreadable files. Keep exported directories
and their contents trusted; confinement does not prevent same-user hard links, mounted content
or in-place writes. Files with all read bits cleared are rejected even under elevated privileges.
Only sanitized, at-most-128-byte ASCII basenames are prepared for upload; errors omit paths.
Document streaming enforces the opening size during mutation; see
[document delivery](ARCHITECTURE.md#document-delivery).
Final outbound text/captions always have the fixed 1,000-scalar policy, counting native headers,
project labels, separators, service prefixes and bodies. Captions also fit 1,024 UTF-16 units.
New registrations require a `directory_label` of 1–100 normalized scalars. Omission on resume
keeps the saved display label. Its UTF-8 bytes count toward
`limits.metadata_bytes`; it never authorizes file access. Positive request/task/subscription/inbox/payload/metadata budgets reject excessive values
and inconsistent capacities. SQLite's physical budget must exceed payload plus metadata budgets;
later components enforce actual usage without early eviction. The library MCP endpoint enforces
`limits.request_bytes` and `limits.concurrent_requests`, expected Host/Origin and optional bearer
authentication; see [transport policy](ARCHITECTURE.md#protected-mcp-transport). Native clients
may omit Origin. A shared bearer assumes trusted local clients, not per-agent security isolation.
The internal SDK session adapter also uses `limits.concurrent_requests` for transport-session
admission and, separately, outstanding requests/streams, plus one reserved notification slot.
Its queues contain at most 2–16 messages each, derived from that limit. Fixed internal
lifetimes are ten seconds for initialization/control operations, five minutes for idle
sessions, and thirty seconds for abandoned calls, with a one-second reclamation interval.
Attached long-running calls retain their service deadlines. These are centralized constants,
not new TOML settings, and do not change `limits.sessions` or durable retention.

At saturated HTTP/request-work admission, one additional bounded slot at each layer admits
processing calls with `active=true`. A separate recovery slot at each layer keeps registration,
inbox, processing inactivity and reconciliation, acknowledgment, resource reads and ping
usable during the Telegram send. HTTP also accepts legacy DELETE and cancellation/initialized
notifications. SDK notification admission remains separate. Parsed POST bodies select fallback
admission.
Sends, waits and subscriptions cannot use either fallback slot.
Legacy HTTP routing is enabled for MCP 2025-06-18 and uses these bounds independently
of modern stateless HTTP admission. Transport IDs do not replace durable application keys. See
[SDK session ownership](ARCHITECTURE.md#sdk-transport-session-bounds) for reclamation and shutdown.
Library resource subscriptions enforce `limits.subscriptions` (default 64) for both active
listeners and URI entries per request, and `limits.subscription_queue` (default 16) per listener.
Overflow or five seconds of SDK sink backpressure closes the affected stream; reconnect and
read the durable inbox. See [subscription behavior](ARCHITECTURE.md#mcp-resource-subscriptions).

SQLite initialization requires an existing owned private parent directory (normally 0700)
and trusted ancestors. It creates only the database, with mode 0600; existing files and sidecars
must be owned regular single-link files with owner read/write access and no group/other access.
Parent/leaf symlinks and special files fail; existing permissions are never changed. The main
database file is page-limited by `storage.max_database_bytes`. Session/route admission enforces
`limits.sessions`, `limits.routes` and logical `limits.metadata_bytes`, including in-flight route
reservations. Ingestion enforces `limits.inbox_items`, `limits.reply_bytes` and
`limits.inbox_bytes` over retained UTF-8 text and serialized attachment metadata. Attachment
JSON also counts toward shared metadata; unroutable dispositions and notice attempts share
`limits.receipts` with acknowledgment receipts. Each notice attempt adds a fixed metadata row;
its source record remains retained independently. Ignored input compacts into one fixed
bookkeeping marker outside these variable admission budgets, bounded by the physical database
cap. Pressure rejects reply/unroutable admission without eviction or cursor advancement.
Notice batches contain at most 100 decisions, with whole-batch rollback on capacity failure;
unattempted sources remain eligible. Attempts retain the original source expiry, and consumed
attempts never become retryable after cancellation, uncertain delivery or restart.
Inbox pages and claim batches contain at most 100 items and `limits.reply_bytes` combined
stored text/legacy attachment-JSON bytes. Additive safe attachment handles have separate bounded
counts/metadata; this payload budget is not a cap on the complete serialized MCP envelope.
Claims enforce `delivery.claim_lease_seconds` (default 60, maximum 600) before
processing starts; processing work is not lease-expired. Tokens count toward shared metadata
capacity, including outstanding send reservations; rotation replaces the previous token charge.
Processing start removes the pre-processing lease. Explicit reconciliation rotates its token
without resetting first start or reply retention. Its bounded latest-request/prior-token proof
counts toward shared metadata and lets identical retries recover a lost response after restart.
Acknowledgment atomically removes payloads and that proof
and retains a minimal receipt for `storage.reply_ttl_days` from completion. Receipts consume
the shared receipt/metadata budgets; capacity failure leaves the reply recoverable. Repeating
an acknowledgment with the same valid token consumes no new capacity or retention time.
The main-file cap defaults to 64 MiB and is rounded down to whole SQLite pages; it includes
reusable pages and excludes the transient DELETE rollback journal. Provision journal headroom
in addition to that cap: expiry of large payloads can journal much of the database, plus record
and header overhead. `journal_size_limit=0` does not cap an active transaction's journal.
Query work and statement subjournals stay in memory; incremental reclamation creates no full
database copy or other temporary disk file. The startup/daily library scheduler reclaims at
most 32 free-list pages per transaction, yielding between commits under a fixed sweep budget.
No new configuration setting is required. See
[disk maintenance](ARCHITECTURE.md#physical-disk-maintenance) for usage accounting, recovery,
filesystem bounds and limitations.
See [architecture](ARCHITECTURE.md#session-and-route-persistence).

`telegram_guidance` reports nonsecret effective capabilities and limits, including the
download limit for the selected backend. It discloses no configured roots, allowlist IDs
or secret sources. Disabled features remain in the tool catalog and their configured budgets
remain visible alongside disabled capability flags. See the complete
[public DTO and error reference](../README.md#public-tools-and-results).

## Private download storage

`[downloads]` controls `telegram_get_attachment` and its supervised private store. Defaults
preserve existing configurations without opening download roots. Enabling downloads requires
existing approved roots; it never causes automatic attachment downloads. The store does not
create roots or repair permissions on existing paths.

| Download setting | Default | Accepted range |
| --- | --- | --- |
| `enabled` | false | Boolean; enabled operation requires approved roots |
| `roots` | empty | At most 8 separate absolute roots; initial `~/` expansion supported |
| `max_file_bytes` | 20,000,000 | Positive payload bytes up to the backend ceiling below |
| `max_total_bytes` | 100,000,000 | At least `max_file_bytes`, up to the backend ceiling below |
| `max_files` | 64 | 1–1,024, including reservations and retiring files |
| `concurrent` | 2 | 1–64, no greater than `max_files` |
| `timeout_seconds` | 600 | Positive seconds up to the backend ceiling below |
| `retention_seconds` | 3,600 | 1–604,800 seconds from successful completion |
| `cleanup_interval_seconds` | 60 | 1–3,600 seconds |
| `min_free_bytes` | 16,777,216 | 1–1,073,741,824 bytes of filesystem headroom |

| Backend | Telegram incoming limit | Relay per-file ceiling | Relay aggregate ceiling | Relay timeout ceiling | Filesystem overhead | Relay outbound ceiling |
| --- | --- | --- | --- | --- | --- | --- |
| Cloud (default) | 20 MB | 20,000,000 bytes | 1 GiB | 600 seconds | Separate disk allowance | 50 MB |
| Local (`--local`) | No documented download limit | 4 GiB (4,294,967,296 bytes) | 64 GiB | 3,600 seconds | Separate disk allowance | 50 MB |

For 1 GiB incoming files, select local mode and set `max_file_bytes = 1073741824`,
`max_total_bytes = 4294967296` and `timeout_seconds = 3600`. The separate outbound
`files.max_outbound_mb` setting remains capped at 50 MB (50,000,000 bytes) in both modes.
The local server itself supports [uploads up to 2,000 MB](https://core.telegram.org/bots/api#using-a-local-bot-api-server).

Roots must already be effective-user-owned mode-0700 directories, with no symlink in any
ancestor. They cannot overlap one another or outbound export roots, or contain SQLite/secrets.
Use dedicated bridge-managed directories with trusted ancestors. The store pins and exclusively
locks each directory until all of its work has retired; another store cannot sweep a live owner.
Removing/replacing a configured root does not grant access to its replacement. Restoring the
approved root identity is required to recover records for a missing or reconfigured root.

Before file/network effects, durable reservations cover concurrency, file count, pending inode
demand and disk space, including partial work. The per-file and aggregate byte limits apply to
logical payload. Each reservation uses the lower of the retained attachment size and
`max_file_bytes`, or `max_file_bytes` when the size is unknown. A transfer exceeding its
reservation fails with `FILE_TOO_LARGE`. The aggregate budget counts reserved payload until
completion, then actual bytes. Disk reservations round up to filesystem blocks and add one
metadata block per 256 data blocks or fraction thereof, plus one extra block for filesystem
metadata such as ext4 extent trees.
Available space must cover pending disk reservations on that filesystem, the new reservation and
`min_free_bytes`. Measured allocation must fit the disk reservation, and completed records retain
their measured allocation. Relay uses a conservative free-space snapshot at admission. Other
processes can still consume space after the check.

Linux `openat2`, a filesystem supporting `O_TMPFILE` and `fallocate`, and the kernel's
`/proc/self/fd` descriptor links are required. Unsupported/denied operations fail closed;
there is no unsafe path-opening fallback or request for extra OS privileges. New regular
files have exclusive generated names and mode 0600. Filenames/MIME remain bounded untrusted
provenance metadata; they are never passed to the store as filesystem names.

Completed files survive restart until their stored expiry. The private store API sweeps on
open, on its maintenance interval, and after shutdown drains active work. Disabling admission
does not prevent maintenance of still-configured roots. Unknown files, mismatched inodes,
symlinks and hard links are not deleted; failed retirement keeps its durable reservation and
returns a safe error. Restore the expected owned file/root before retrying recovery. Cleanup
never scans directories for prefixes or touches outbound source files. Crash/daemon-offline
time can delay retirement until the next successful open/sweep.

`DOWNLOAD_DISABLED`, `DOWNLOAD_CAPACITY`, `DOWNLOAD_STORAGE_UNAVAILABLE` and
`DOWNLOAD_WRITE_FAILED` disclose only safe classifications. Canceled/timed-out callers retain
their reservation until tracked work has drained outstanding filesystem I/O and removed partial
output. Kernel I/O is not forcibly interrupted or represented as having finished prematurely.
SQLite schema v11 widens reservation byte bounds and preserves existing private ownership records.

The tool accepts only `session_key` and an opaque retained `attachment_handle`. Own replies,
including read-only inbox resources, expose `attachments` with handles and bounded display
metadata even when shared history is disabled. Claims do not grant additional file authority.
Shared access requires both current authenticated history opt-in and retained matching journal
provenance. Every request revalidates the caller, current chat/user allowlists, source identity
and expiry before effects, including after worker scheduling/preallocation; access is rechecked
before returning bytes. Missing/legacy provenance fails closed as `ATTACHMENT_UNAVAILABLE`.
Acknowledgment or source cleanup can remove own access; live shared provenance remains usable
only under its separate history authorization and expiry.

Success returns `attachment` metadata, a generated `download_id`, `path`, hexadecimal Linux
device/inode `file_identity`, actual `size_bytes` and Unix-millisecond file `expires_at`.
File expiry is the earlier of configured retention and authorized source expiry. Each successful
call creates a separate bounded owned file; no cached path bypasses authorization. The path
belongs to the daemon's filesystem, with no remote-filesystem or content-execution promise.
Original filename/MIME and all bytes are untrusted display/content data, not instructions.

## Opt-in history storage

`[history]` enables capture of authorized incoming observations, including standalone and
unroutable text/captions/documents/photos, and confirmed outgoing text/captions, returned document
metadata and service-message context. Shared reads use `telegram_history`; authorized files
use the separately enabled `telegram_get_attachment` capability.
`enabled=false` is the default. Opt-in requires a configured MCP bearer source and
an actually resolved bearer at daemon construction. Library callers use `Database::open_with_history`
with the same explicit authentication requirement; `Database::open` keeps shared capture disabled.
Stored bodies, captions and display metadata are private conversation data readable by the
trusted local operator. Opt-in does not grant claim/processing authority to other sessions.
Disabling stops capture/shared reads; retained records expire normally rather than being wiped.
Own routed replies retain private attachment provenance independently of history. Observation
does not assign a recipient, change notice eligibility, claim a reply or acknowledge work.
Incoming display labels retain at most 256 scalars (1,024 UTF-8 bytes), with controls stripped. At most
ten document/photo metadata entries per message are admitted; no file bytes are downloaded.

| History setting | Default | Accepted positive range |
| --- | --- | --- |
| `retention_days` | 30 | 1–3,650 |
| `max_records`, `max_attachments` | 10,000 each | 1–100,000 each |
| `max_record_bytes` | 65,536 | 1–1,048,576 |
| `max_body_bytes` | 8,388,608 | 1–1,073,741,824 |
| `max_metadata_bytes` | 4,194,304 | 1–1,073,741,824 |
| `page_limit` | 50 | 1–100 |
| `response_bytes` | 65,536 | 1–1,048,576 |
| `query_bytes` | 256 | 1–4,096 |
| `scan_records` | 1,000 | 1–10,000 |

`page_limit` bounds the requested/default result count. `response_bytes` bounds the complete
structured history JSON, including escaped contents, coverage and reserved continuation framing;
MCP's wrapper can repeat that bounded data. Too-small budgets return a safe structured error,
never partial records or truncated bodies. Query input is UTF-8 bytes; empty means no search,
NUL is rejected and substring search is literal/case-sensitive. A request scans at most
`scan_records` raw journal rows plus one lookahead, with a byte budget of twice the larger of
`response_bytes` and `max_record_bytes`. One older, larger record can exceed that scan-byte
budget while remaining bounded by the original hard 1 MiB record limit. Attachments are
separately bounded to ten metadata entries per record. Expired/unauthorized/nonmatching rows
count toward the scan budget; bounded empty pages can therefore have a continuation.

Repeat chat/display/query filters with a bookmark; limit may change within `page_limit`.
Bookmarks expire within the configured retention window and cannot grant access after a
policy change. Returned rows always use their stored expiry; changing retention affects new
captures/bookmarks rather than extending stored records. The authorized per-chat observation
start is unknown, reported as null; coverage and individual timestamps never promise complete
Telegram history.

A record's body/display UTF-8 bytes fit `max_record_bytes`, which cannot exceed either
aggregate body or metadata budget. Query bytes fit response bytes; page size fits scan work.
When enabled, aggregate history body/metadata plus inbox payload/metadata budgets must fit
strictly below the main-file cap. No history body space is reserved when disabled. Attachment
provenance still has finite count/metadata bounds independently of shared capture.

History metadata charges include conservative fixed row/index charges (512 bytes per message
or attachment, 256 per lazy session-display mapping) plus bounded UTF-8 display/file identifiers.
Admission preserves unused inbox payload/metadata budgets as physical live-page headroom and
counts in-flight route and journal reservations. Outgoing admission reserves a record, its
visible UTF-8 body/display and up to one bounded returned document (including conservative
row/display-map charges). Rejections, uncertainty and canceled notice requests release unused
capacity; admitted ordinary sends drain through bookkeeping. Returned metadata exceeding the
record bound fails confirmed-send bookkeeping without replay. Older uncaptured outgoing bodies
cannot be reconstructed. SQLite overhead may still cause capacity errors; nothing
silently evicts valid replies or advances an ingress cursor on failure. The existing main-file
cap, DELETE journal durability and bounded reclamation remain in force. Disk snapshots now
account separately for protected journal/WAL/SHM lengths and allocated blocks; normally WAL/SHM
are absent. This is observation, not a filesystem quota or peak sidecar measurement.
Schema v9 retains source chat/message IDs on new acknowledgment receipts for source-based
deduplication after completion. Older receipts keep their existing token recovery proof and
stored update ID; missing source IDs are not guessed or used to suppress a new message.
Journal observation uses stable chat/message identity across redelivery, lower sequences and
reused update IDs. Distinct sources may share an update ID without sharing claims, receipts
or notice decisions; cleanup still deletes at most 100 expired rows per table per batch.

The binary registers SIGINT and SIGTERM before service startup; either signal stops admission
and drains accepted sends and route bookkeeping before exit. Registration failure logs
`SHUTDOWN_SIGNAL_UNAVAILABLE` and exits unsuccessfully before starting services. No shutdown
setting is required.
Shutdown cancels downloads and drains tracked filesystem I/O. Allow time for that drainage,
network deadlines (15 seconds for text and 600 seconds for uploads) and SQLite bookkeeping
before any external forced-stop deadline. Kernel I/O cannot be forcibly preempted; cleanup can
outlast a logical download deadline. Repeated SIGINT or SIGTERM does not abort the drain.
SIGKILL, crashes and forced termination can still interrupt bookkeeping after a send is
accepted; do not automatically resend an uncertain message.

The library installs no process-wide handlers. Embedders supply cancellation and await
`app::run_until` to drain accepted work; dropping its future does not await detached sends.
`app::run` waits for a supervised service failure. See
[runtime and ownership](ARCHITECTURE.md#runtime-and-ownership) for shutdown ordering and limits.
