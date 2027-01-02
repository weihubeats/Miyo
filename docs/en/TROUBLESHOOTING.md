# Miyo Troubleshooting

This page collects common troubleshooting entry points. See the User Guide and plugin docs for full behavior.

## Install and launch

- macOS says the app is "damaged": Gatekeeper blocks un-notarized apps. Run `xattr -cr /Applications/Miyo.app`, then right-click → Open.
- Windows SmartScreen warning: choose "More info → Run anyway". The installer has no code-signing certificate yet.
- Environment variables look garbled: the data directory's `master.key` was lost, so values cannot be decrypted; restore from a backup JSON.
- The dev build cannot see release data: dev uses the isolated `Miyo-dev` data directory. Move data with a backup JSON.

## Agent / MCP

- MCP reports `spawn ENOENT`: the `miyo-mcp` binary is not on PATH. Installers bundle it; use the absolute path inside the install (macOS: `/Applications/Miyo.app/Contents/MacOS/miyo-mcp`).

## Plugins

- Kafka plugin connection and consume troubleshooting: [plugins/kafka/docs/TROUBLESHOOTING.md](../../plugins/kafka/docs/TROUBLESHOOTING.md)
- XXL-JOB plugin troubleshooting: [plugins/xxl-job/docs/TROUBLESHOOTING.md](../../plugins/xxl-job/docs/TROUBLESHOOTING.md)

## Reporting a problem

Use the Feedback button in the app's top bar to generate a local diagnostics report and attach it to a GitHub Issue.


## FAQ

| Problem | Fix |
| --- | --- |
| First launch blocked | Windows SmartScreen: "More info → Run anyway"; macOS right-click → Open; if "damaged" run `xattr -cr /Applications/Miyo.app` |
| Linux missing libraries | Install the distribution packages for `webkit2gtk-4.1` / `gtk-3` |
| Environment values look wrong | Check that `master.key` in the data directory is intact; restore from a backup JSON if needed |
| Mock port busy | The port auto-increments; or stop the process occupying it |
| OpenAPI import fails | Supports OpenAPI 3.0 / 3.1 / Swagger 2.0 / Postman v2.1 (JSON/YAML); 3.1 is normalized and `webhooks` are dropped |
| Database corrupted | Startup runs integrity checks; copy a snapshot from `snapshots/` over `miyo.db` or restore from a backup |
| Plugin missing / cannot enable | Verify it is installed and enabled, Miyo meets `min_app_version`, the platform is supported, and check signature trust and permission confirmation |
| AI workspace says not configured | Settings → AI model: fill in the OpenAI-compatible configuration and test the connection |
| Agent / MCP unresponsive | Start the desktop app; verify `agent-port` / `agent-token` match the client (dev and release directories are isolated) |
| Requests time out | Raise the global timeout in Settings; allow more for load tests or large downloads |
| Report a problem | "Feedback" in the top bar generates a local diagnostics report for a GitHub Issue |
