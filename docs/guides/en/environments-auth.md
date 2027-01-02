# Environments & Authentication

> Configure environments, variables, base URLs, authentication, cookies, proxy and TLS.

## Environments, variables and related settings

- Environments are per project: create / edit environments in Settings or the top-bar environment manager. Each environment holds variables, one `base_url` (may contain `{{variables}}`), plus global variables / global params.
- `{{name}}` works in URLs, Params, Headers, Body and Auth; precedence is environment > project > built-in variables (`$uuid`, `$timestamp`, `$isoTimestamp`, `$randomInt`, …).
- Environment values are encrypted at rest with AES-256-GCM (key: `master.key` in the data directory — **do not delete**).
- The top-bar environment selector remembers the active environment per project; environments can be imported / exported (native Miyo JSON / Postman Environment).
- Settings also configure the global HTTP proxy, TLS options, auto-increment sequences (`{{$seq}}`), request timeout, theme (system / dark / light) and data directory.
- Cookie Jar replays login cookies automatically; the sidebar Cookies tab inspects / clears per domain and Headers can disable replay per request.

---

## Related guides and next steps

[API Debugging](api-debugging.md) · [API Automated Testing](api-automated-testing.md)
