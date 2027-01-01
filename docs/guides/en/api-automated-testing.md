# API Automated Testing

> Validate endpoint behavior with test cases, assertions, extractors, load testing and history.

## Test cases, assertions, extractors and load testing

- The endpoint secondary view "Test Cases" (`TestCasesPanel` + `TestCaseDrawer`) keeps multiple cases per endpoint:
  - each case has its own method, path, params, headers, body, assertions and extractors;
  - list search covers name / method / path / body / params and header keys and values, with category filtering;
  - request body find (`⌘F/Ctrl+F`) highlights matches; format switching and diff comparison are available;
  - run one case, run all, cancel, inspect results and history.
- Assertion types include status, body contains, JSONPath, duration, `graphql_errors`, `length`, etc.; extractors store response values into variables for later cases / scenarios.
- Load testing: configure concurrency and total requests, view success / failure counts, QPS, average latency, P50/P90/P99 and error samples; cancellable.
- Test history keeps results with per-case details, failure reasons and comparison.
- Headless CI: run collections with `miyo-cli` and produce JUnit reports; see [CLI.md](../../CLI.md).

---

## Related guides and next steps

[CLI Test Runner](../../CLI.md) · [Integration Testing](integration-testing.md)
