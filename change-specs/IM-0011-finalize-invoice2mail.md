---
status: implemented
updated: 2027-01-01
---

# IM-0011: Finalize invoice2mail

- **Type:** Change
- **Previous step:** [IM-0010](IM-0010-scheduled-execution.md)
- **Next step:** [IM-0012](IM-0012-prompt-interface.md)
- **Target:** [invoice2mail specification](../SPEC.md)

## Summary

Make the completed desktop workflow understandable and verify it against the full product specification.

## Motivation

Users need a reliable first run, a clear way to recover from failures, and accurate information about what has been verified on each platform.

## Scope

Finish public documentation, remove obsolete dependencies and active Papermill instructions, and review all acceptance criteria. Preserve attribution, license text, and historical records. No version bump, tag, draft release, publication, Docker packaging, or new providers.

## Behaviour

Document installation, configuration, interactive first use, account filters, previews, review before first send, and routine scheduling. Include macOS LaunchAgent, Windows Task Scheduler while logged on, and Linux systemd user timer examples. Cover keyring access, SMS prompts, archive backups, SQLite WAL files, restoration risks, and manual resolution.

## Technical approach

Map every scenario in section 8 of SPEC.md to a test or explicit manual verification. Record gaps and unverified platforms. Check the CLI against the example configuration, help text and actual binary name. Review the inherited `chrono` advisory decision from IM-0001. Document any remaining maintenance decision rather than silently expanding the rewrite.

Run the full local checks. Propose the manual three-system checks for approval. Smoke-test built executables on compatible systems when available. Follow WORKFLOW.md for any separately requested release.

## Privacy and security

Use invented examples and local test doubles. Keep credentials, invoices, local paths and account details out of public output. Real-account tests, SMS requests and external mail require explicit permission.

## Acceptance criteria

- A new user can follow the documented first-run and recovery sequence with the correct commands.
- All acceptance scenarios have evidence or a clearly identified verification gap. Do not claim release readiness while required checks are outstanding.
- The public project description, executable name, examples, and platform support agree.
- Audit decisions, upstream attribution and license notices remain documented. No version change or release is triggered.

## Evidence

Each scenario of section 8 in SPEC.md, with the automated tests in `src/` that cover it. They use simulated portals, a local mail server and invented data.

| Scenario | Evidence |
|---|---|
| Invoices before, on and after the start date; repeated run; late older invoice | `inclusive_order_repeat_late_arrival_and_missing_copy` |
| Two invoices on one day, one fails | `individual_failures_and_path_collisions_leave_other_accounts_available` |
| Personal account with `send_mail = false` | the same test, and `identity_path_and_recipient_are_fixed_at_archive_time` |
| Crash during file write | `interrupted_write_never_publishes_and_only_removes_owned_temp` |
| Crash before the SQLite commit; older database restored | `restored_files_require_verification_and_never_enter_the_send_queue`, `recovered_invoices_support_both_decisions` |
| SMTP rejects a message | `attempt_each_pending_invoice_once_in_date_order`, `explicit_replies_are_definite_and_a_lost_reply_is_unknown` |
| SMTP outcome unknown, or a crash before recording it | the same tests, `a_failed_state_update_stops_sending_and_becomes_uncertain`, `readers_leave_sending_untouched_until_next_writer_recovers_it` |
| Archived content changes before delivery | `local_problems_block_delivery_without_an_attempt` |
| Two concurrent writers | `writer_lock_survives_contention_and_releases_on_process_exit` |
| Dry run | `preview_never_downloads_or_writes`, `preview_changes_nothing`, `only_unattended_runs_and_sends_notify` |
| Platform defaults and path overrides | `defaults_use_platform_roots_and_overrides_follow_config_location` |
| First interactive run and repeat run | `reuse_verified_password_and_isolate_device_refresh`, `only_a_verified_password_reaches_the_keyring` |
| Two O2 accounts | `reuse_verified_password_and_isolate_device_refresh` |
| Rejected replacement or expired session | `replace_only_after_success_and_never_in_preview`, `stop_after_second_session_failure_without_replacing_password` |
| Locked keyring | `missing_and_locked_are_distinct_and_never_request_background_input`, `stalled_backend_does_not_hold_up_shutdown` |
| Scheduled run requiring SMS | `block_sms_before_request_and_reject_repeated_password_prompt`; continuing with other accounts is covered by `default_and_explicit_run_cover_both_phases_despite_a_failed_account` |
| Session rejected during a run | `stop_after_second_session_failure_without_replacing_password` |
| Scheduled run fails for one account | `default_and_explicit_run_cover_both_phases_despite_a_failed_account` |
| Failure notification cannot be sent | `a_failed_notification_is_not_repeated` |
| Missing SMTP password without a terminal | `only_a_verified_password_reaches_the_keyring`, `outages_and_oversized_messages_leave_the_queue_intact` |

## Verified with real accounts

Done by the maintainer on macOS on 1 January 2027, after the fixes in [PR 18](https://github.com/rphki/invoice2mail/pull/18) and [PR 19](https://github.com/rphki/invoice2mail/pull/19):

- O2 sign-in with password and SMS code, listing and download with one account.
- `test-mail`, `outbox` and `send` with the actual mail provider.
- A repeated interactive run. It read the saved credentials from Keychain, asked for neither the password nor an SMS code and recognized the known invoices.
- The macOS scheduling example, started once through `launchd`. The unattended run read the saved credentials from Keychain, found no new invoices and ended with exit code 0. A run at the scheduled time and a failure notification have not been observed yet.

The automated checks passed on macOS and Linux with PR 16, and last on Windows with PR 15.

## Open verification

These need the maintainer, because they use real accounts, external mail or a desktop session. The program is not ready for a release before they are done.

- Sign-in, listing and download at Vodafone, and two O2 accounts.
- A check at the recipient that a sent invoice arrives with a readable PDF.
- Saving and reading passwords in Credential Manager and Secret Service.
- The scheduling examples on Windows and Linux, including keyring access in the scheduled session and the `NUL` redirection on Windows.
- The checks on all three systems and the release builds for this state.

## Decisions

- **`chrono` stays for now.** `RUSTSEC-2026-0543` reports it as unmaintained, without a known vulnerability. It is used for issue dates and timestamps across the providers, the archive and SQLx. Replacing it during this step would touch all tested storage code without a security benefit. The exception in `deny.toml` remains, and a replacement needs its own change spec. Reconsider it if a vulnerability is reported.
- **No version change.** The package keeps version 0.2.0 until a release is requested.

## Doc updates

Update `README.md`, `ARCHITECTURE.md`, `STATUS.md`, `AGENTS.md`, `SECURITY.md`, `WORKFLOW.md` and `CHANGELOG.md` as applicable. Replace stale pre-rewrite statements in `SPEC.md` only once the behavior is implemented.
