# Papermill design review

This review explains the decisions in the [invoice2mail specification](SPEC.md). It covers [Papermill v0.2.0](https://github.com/DASPRiD/papermill/tree/v0.2.0), the starting point of the fork. Links refer to that release so the evidence stays readable as the fork changes. These are source observations and possible failure cases. No live customer accounts were tested.

Papermill already solves the hardest integration problem for this project. Its O2 and Vodafone clients sign in, list invoices, and return PDF bytes through a small common interface. Keep those clients, the native keyring integration, SQLite, and the existing cross-platform release targets. The changes below focus on the workflow around them.

## Different product goals

### An invoice in the inbox

Papermill supports the filesystem and Paperless-ngx. Neither destination sends an invoice by SMTP. A user who already processes incoming email needs an additional forwarding step. The fork will archive every invoice first, then send one PDF per message to a shared address if the account allows it. A successful SMTP handoff cannot prove that a downstream accounting service imported the PDF.

[Supported destinations](https://github.com/DASPRiD/papermill/blob/v0.2.0/README.md) · [Sink implementations](https://github.com/DASPRiD/papermill/tree/v0.2.0/src/sinks)

### Configuration and onboarding

Named sources, reusable sinks, and per-pair bindings let Papermill route accounts to several destinations with different metadata. Even a user who only wants one directory must understand all three concepts. The documented setup wizard manages a TOML file. Changing file syntax alone would leave that complexity intact.

The fork will expose one archive, one mail configuration, and a list of accounts in a hand-edited YAML file. An explicit `send_mail` flag keeps personal invoices local. The cost is losing per-destination routing, Paperless metadata, and configurable filename templates.

[Configuration model](https://github.com/DASPRiD/papermill/blob/v0.2.0/src/config.rs) · [Binding wizard](https://github.com/DASPRiD/papermill/blob/v0.2.0/src/setup/sources/bindings.rs)

Papermill's `mark --until` can record existing invoices as handled, but it requires a portal listing and records individual results per sink. A fixed, inclusive `since` expresses where automation starts, even for invoices that are not currently visible. Users still need to reconcile a partially handled first day.

[Mark operation](https://github.com/DASPRiD/papermill/blob/v0.2.0/src/mark.rs)

## Reliability issues visible in the code

### 1. How each project determines the start date

Papermill uses the latest invoice date recorded for a source as the inclusive start date for the next transfer. It then checks which destinations have already received each invoice in that date range.

invoice2mail uses a fixed, inclusive `since` date from the configuration. Users can set it to the first day they want the tool to cover. SQLite tracks each invoice individually, so archiving a newer invoice leaves the start date unchanged.

For example, suppose an August invoice has already been recorded and a July invoice becomes available later. Papermill's next transfer starts in August. With `since` set to July 1, invoice2mail still considers the July invoice and downloads it if it has no matching record.

[Transfer order](https://github.com/DASPRiD/papermill/blob/v0.2.0/src/transfer.rs#L32-L65) · [Date query](https://github.com/DASPRiD/papermill/blob/v0.2.0/src/state.rs#L89-L103)

### 2. A partial or unrelated file can count as delivered

The filesystem sink writes directly to the final path. An interrupted write can leave a partial file. If the invoice is retried, an existing path produces a successful receipt without checking its contents. The transfer then records success in SQLite. The filename template's `{source}` token also uses the provider kind, so two accounts at the same provider can share a target path if their other filename fields coincide.

Include the stable account name in the path, write to a temporary file, and publish without replacing existing files. If a crash leaves a file without a row, compare it with a fresh provider download before registering it. Report conflicting files and never mail them.

[Path and write logic](https://github.com/DASPRiD/papermill/blob/v0.2.0/src/sinks/filesystem/mod.rs#L67-L125) · [Receipt recording](https://github.com/DASPRiD/papermill/blob/v0.2.0/src/transfer.rs#L83-L116)

### 3. Successful transfer does not establish PDF integrity

O2 reads the successful response as bytes. Vodafone decodes Base64. Neither operation verifies the PDF structure. An unexpected HTML response with a successful HTTP status or an empty decoded attachment could reach the archive.

Reject obvious non-PDF and truncated responses before publication. Store the digest of the archived bytes and check it before sending. A digest detects later changes. Header and end-marker checks cannot establish that the original document renders correctly.

[O2 download](https://github.com/DASPRiD/papermill/blob/v0.2.0/src/sources/o2/client.rs#L119-L162) · [Vodafone decoding](https://github.com/DASPRiD/papermill/blob/v0.2.0/src/sources/vodafone/mod.rs#L106-L136)

### 4. A single failure can interrupt the rest of an account

The transfer loop propagates download and delivery errors immediately. Later invoices in that invocation can remain unprocessed. The fork will continue independent downloads and keep SMTP delivery separate. A failed mail attempt must never require a new portal login. If acceptance is unclear, require a manual decision before retrying. This last safeguard addresses a risk introduced by the fork's email feature.

[Transfer loop](https://github.com/DASPRiD/papermill/blob/v0.2.0/src/transfer.rs#L42-L120)

### 5. Credential recovery can discard a valid password

The runtime credential resolver stores prompted values before the provider authenticates them. The CLI deletes the stored credentials on `InvalidCredentials` before retrying. Portal clients can also classify a rejected session as that error. A scheduled job may then need an interactive prompt even if the original password was valid.

Save new passwords only after successful authentication. Preserve the last verified password during failed replacement, network errors, or session expiry. Only explicit password rejection should trigger a replacement prompt.

[Runtime resolver](https://github.com/DASPRiD/papermill/blob/v0.2.0/src/credentials.rs#L27-L45) · [Retry logic](https://github.com/DASPRiD/papermill/blob/v0.2.0/src/cli.rs#L171-L191) · [O2 session errors](https://github.com/DASPRiD/papermill/blob/v0.2.0/src/sources/o2/client.rs#L30-L55)

### 6. Keyring access and diagnostics need narrower boundaries

Papermill initializes the keyring before dispatching commands. The fork will access it only for operations needing secrets so users can inspect local status and the outbox even when the keyring is locked. O2 diagnostics can also include response headers and body excerpts or write raw responses to a temporary file on decoding errors. Keep errors useful with account, operation, and status information while omitting sensitive response contents.

[Startup](https://github.com/DASPRiD/papermill/blob/v0.2.0/src/main.rs) · [O2 diagnostics](https://github.com/DASPRiD/papermill/blob/v0.2.0/src/sources/o2/client.rs#L30-L85)

## Assumptions to verify

- **Multiple O2 accounts.** The original uses one device credential key. The code alone cannot establish whether O2 treats it as browser-wide or account-specific. Use isolated entries and verify alternating logins with two accounts. A remembered device cannot guarantee SMS-free access. [O2 authentication](https://github.com/DASPRiD/papermill/blob/v0.2.0/src/sources/o2/auth.rs)
- **Document identity.** Both adapters index document references by invoice number across contracts. O2 picks the first document, Vodafone the first matching invoice. Verify duplicate and conflicting references before relying on that number. Never silently overwrite conflicting references. O2 coverage currently extends to active mobile subscriptions. [O2 adapter](https://github.com/DASPRiD/papermill/blob/v0.2.0/src/sources/o2/mod.rs) · [Vodafone adapter](https://github.com/DASPRiD/papermill/blob/v0.2.0/src/sources/vodafone/mod.rs)
- **Platform coverage.** The release workflow builds for three desktop operating systems, while the regular test workflow runs on Ubuntu. Run tests on all three and check scheduled keyring access in real signed-in sessions. A successful build cannot settle that question. [Release builds](https://github.com/DASPRiD/papermill/blob/v0.2.0/.github/workflows/cd.yml) · [Tests](https://github.com/DASPRiD/papermill/blob/v0.2.0/.github/workflows/ci.yml)
