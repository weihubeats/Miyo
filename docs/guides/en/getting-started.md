# Getting Started

> This guide helps you install Miyo, launch it for the first time and send your first API request.

## Create a project

- Use **Create Project** on the home page, fill in the name and base URL (`base_url`, usable as `{{base_url}}`); see [Project Management](project-management.md) for details.

## Install

| Platform | Installer | Notes |
| --- | --- | --- |
| Windows | `Miyo_<version>_x64-setup.exe` (NSIS) | On SmartScreen choose "More info → Run anyway" |
| macOS | `Miyo_<version>_aarch64.dmg` / `x64.dmg` | Not notarized; right-click → Open on first run; if "damaged" run `xattr -cr /Applications/Miyo.app` |
| Linux | `.deb` / `.rpm` / `.AppImage` | Requires system WebKit/GTK (webkit2gtk-4.1, gtk-3) |

Download installers from [GitHub Releases](https://github.com/weihubeats/Miyo/releases). In-app auto-update is available via "About → Check for Updates".

## First launch

The local SQLite database initializes automatically (no network, no account). The default data directory is `Miyo` under the system data directory (dev builds use an isolated `Miyo-dev` directory). The dashboard shows stat cards, the project list and project creation:

The top bar contains the brand, **workbench switcher**, project tabs, environment selector, docs / Mock / tool entries, settings and feedback. `Ctrl/⌘+K` opens the global command palette.

---

## Your first API request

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

## Related guides and next steps

[Project Management](project-management.md) · [API Debugging](api-debugging.md) · [Environments & Authentication](environments-auth.md)
