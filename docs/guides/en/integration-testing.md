# Integration Testing

> Orchestrate multi-endpoint business flows with extracted variables and step assertions.

## Scenario library, workflow editor and run history

Entry: workbench switcher / navigation "Integration Test" (`/integration`).

- **Scenario library**: manage cross-endpoint business flows in the project; scenarios live in nested folders and can be searched, duplicated, deleted and batch-selected.
- **Workflow editor**: arrange endpoint steps in order with requests, extraction rules (`extract`) and assertions; variables extracted by earlier steps are available via `{{var}}`.
- **Runs**: run one scenario, matrix rows or a whole folder; running scenarios can be cancelled; results show per-step requests, responses, extracted variables and assertion details.
- **Execution history**: a unified history page filters by scenario / folder / suite / batch / environment / status / failure category / time, shows success-rate trends, failed-step location, two-run comparison and CSV / JSON report export (see [TEST-HISTORY.md](../../TEST-HISTORY.md)).
- **Failure analysis**: failed runs can use the AI failure analysis (when an AI model is configured) for root-cause suggestions and fix drafts.

---

## Related guides and next steps

[Test Suites](test-suites.md) · [Run History](https://github.com/weihubeats/Miyo/blob/main/docs/TEST-HISTORY.md)
