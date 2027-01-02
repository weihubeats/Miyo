# XXL-JOB Workbench

> Use the XXL-JOB plugin to manage Admin instances, jobs, GLUE, Cron and logs.

## XXL-JOB plugin capabilities and install

- Plugin `com.miyo.xxl-job` is an independently released `ui-sidecar` plugin; all data comes from the XXL-JOB Admin HTTP API, never a direct database connection. Current version, minimum Miyo version and platforms are shown in the plugin center.
- Capabilities: multi-Admin instance management (passwords AES-256-GCM encrypted), login adaptation (legacy `/login` and 3.2+ xxl-sso with runtime fallback), dashboard, job management and manual trigger, GLUE workbench (source editing / diff preview / history / rollback), Cron debugging (Quartz validation, templates, time zones, DST), executor management, scheduling / execution logs with cancel and re-trigger.
- Releases: the plugin center / matching plugin release provides four-platform `.miyo` assets and `SHA256SUMS.txt`; also installable from the plugin market.
- Full install / configuration / security / troubleshooting: [plugins/xxl-job/README.md](../../../plugins/xxl-job/README.md).

---

## Related guides and next steps

[Plugin Management](plugin-management.md) · [XXL-JOB plugin guide](https://github.com/weihubeats/Miyo/blob/main/plugins/xxl-job/README.md)
