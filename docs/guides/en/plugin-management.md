# Plugin Management

> Install plugins from the market or locally, confirm signatures and permissions, and manage updates, rollback and uninstall.

## Plugin market, local installation and permissions

Entry: workbench switcher / navigation "Plugin Center" (`/plugins`).

- **Market tab**: discover plugins from the official static signed index with version, authors, permissions, compatibility and category; search / filter, copy download URLs, remote install (download → inspect → permission confirmation → install → enable). If the current platform has no package, the card shows "platform unsupported" and disables install.
- **Installed tab**: runtime state, enable / disable, update, roll back to a previous version, uninstall (optionally keeping data); Sidecar PID / version / restart counters are visible.
- **Local install**: pick a `.miyo` package or remote address, inspect manifest, signature trust (official / foreign / unsigned) and file integrity, confirm each permission (high-risk permissions require a separate checkbox), then install.
- **Signed market index**: the index is Ed25519-signed; the host rejects invalid signatures. See [plugin/SIGNING.md](../../plugin/SIGNING.md) and [plugin/MARKETPLACE.md](../../plugin/MARKETPLACE.md).
- **Plugin system**: plugin routes and navigation are registered dynamically at runtime and reclaimed on disable / uninstall; see [PLUGIN-SYSTEM.md](../../PLUGIN-SYSTEM.md) for SDK, permissions and sandbox.

---

## Related guides and next steps

[Kafka Workbench](kafka.md) · [XXL-JOB Workbench](xxl-job.md)
