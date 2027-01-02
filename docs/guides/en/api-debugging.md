# API Debugging

> From request editing and response inspection to GraphQL, WebSocket, SSE, code generation and import / export.

## Request editing

- The address bar supports methods (HTTP methods + `GRPC`), path, Base URL resolution and send; `Ctrl/⌘+Enter` sends, `Ctrl/⌘+S` saves.
- Pasting a cURL command into the address bar is auto-detected and applied to the current request (method / URL / headers / body / Basic auth).
- Config tabs: **Params / Headers / Body / Auth / Path (path variables) / Scripts / Examples / Code**.
- Body modes: none / form-data / x-www-form-urlencoded / raw (JSON, Text, …) / binary / GraphQL; each mode keeps its own content; JSON supports pretty / minify / copy.
- Auth: None / Basic / Bearer / API Key / OAuth2 (authorization code, client credentials, password, implicit); tokens attach automatically.
- Secondary views in the endpoint editor: **Debug / Design / Docs / Test Cases / Mock**. The old "Tests" tab was retired: assertions live in Test Cases, and pre/post scripts live in the "Scripts" config tab.

## Response

- The response area shows status, duration, size, headers and body; JSON is pretty-printed with tree / raw views.
- The "Request" tab next to the response shows the request actually sent (rendered URL, query, headers, cookies, body) and is transient.
- Supports response find, maximize / fullscreen, saving the body to disk; request history supports keyword / status filters, resend and delete.

## GraphQL and realtime debugging

- **GraphQL**: route `/graphql`; enter URL, Query, Variables and OperationName; distinguishes `data` and `errors`; save as a tree endpoint or generate code.
- **Realtime debugging**: route `/realtime`, supports a popped-out window.
  - WebSocket: send text frames / Ping, auto-reconnect toggle, message log capped at 500 entries.
  - SSE: parses frames (event/data/id) and shows the `Last-Event-ID` resume position.

## Code generation and import / export

- "Export code": cURL / JavaScript (fetch) / Java / Go / Rust / Python / PHP; output is the rendered request (variables substituted, auth headers included).
- Import: OpenAPI 3.0 / 3.1 / Swagger 2.0 / Postman Collection v2.1 (JSON or YAML), cURL and polyglot code snippets; 3.1 is normalized to a 3.0 subset and top-level `webhooks` are dropped.
- Export: OpenAPI, Markdown docs and project JSON backups.

---

## Related guides and next steps

[Environments & Authentication](environments-auth.md) · [API Automated Testing](api-automated-testing.md)
