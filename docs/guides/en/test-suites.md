# Test Suites

> Group scenarios and configure batch runs, parallelism, retries, pause / resume and crash recovery.

## Suite management, batch execution and reports

Entry: Integration Test → "Test Suites" tab.

- A suite is a project-level collection of scenario references, order and enabled flags (it does not copy scenario steps); the same scenario can belong to several suites.
- Batch configuration: serial / parallel (1–50 concurrency), failure policy (continue / stop / retry / skip pending), skip disabled scenarios; execution environment follows the active environment.
- Batches support **pause / resume / cancel**, retrying failed items and rerunning the batch; reports show per-scenario results, failed step, failure category and duration, exportable as CSV / JSON.
- After an unexpected app exit, startup marks leftover batches `interrupted`; resume or rerun them from the batch details.
- See [TEST-SUITES.md](../../TEST-SUITES.md) for the data model and state machine.

---

## Related guides and next steps

[Integration Testing](integration-testing.md) · [Troubleshooting](../../en/TROUBLESHOOTING.md)
