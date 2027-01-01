# Mock & Realtime

> Run the local Mock Server with rules and fault injection, and debug WebSocket / SSE.

## Mock Server

- Start from Settings or the top-bar Mock menu: listens on `http://127.0.0.1:4010`, auto-incrementing when the port is busy.
- Match priority: **Mock rules** (method + path + header + body conditions) first, then the endpoint's saved response examples.
- Template variables: `{{params.id}}`, `{{query.name}}`, `{{headers.X-Token}}`, `{{mock.uuid|email|name|word|timestamp|int}}`, etc.
- Supports delay (`delay_ms`) and fault injection (`fault_rate_pct` + `fault_status`); hot reload applies changes without restart.
- Mock status is shown in the top bar with start / stop and rule management.

---

## Realtime debugging

- WebSocket / SSE workbench (see 3.3); can pop out into its own window without the main brand / back button.
- WebSocket supports text frames, Ping, auto-reconnect, connection history and traffic stats; SSE parses frames and shows `Last-Event-ID`.
- Route `/realtime`, reachable from the header workbench switcher.

---

## Related guides and next steps

[API Debugging](api-debugging.md) · [Troubleshooting](../../en/TROUBLESHOOTING.md)
