# Kafka Workbench

> Use the Kafka plugin to debug clusters, Topics, message produce / consume and Consumer Groups.

## Kafka plugin capabilities, security and install

- Plugin `com.miyo.kafka` is an independently released `ui-sidecar` plugin with a bundled `rdkafka` sidecar. Install from the plugin market or download the platform package from the plugin center / matching plugin release. Current version, minimum Miyo version and platforms are shown in the plugin center.
- Capabilities: multi-cluster connections (PLAINTEXT / SSL / SASL_PLAINTEXT / SASL_SSL, PLAIN / SCRAM-SHA-256/512), Topic management and configs, message producing (JSON / Text / Raw, headers, templates, continuous send), isolated debug consumption (Earliest / Latest / Offset / timestamp, pause / resume, state preserved across tabs, virtual scrolling), read-only Consumer Groups (members, offsets, LEO, Lag), Topic consumers and message search (business messageId / Partition+Offset with consumption progress inference), Brokers view.
- Security: passwords and client keys use AES-256-GCM; debug consumption uses a dedicated Group and never commits offsets.
- Full install / configuration / troubleshooting: [plugins/kafka/README.md](../../../plugins/kafka/README.md) and `plugins/kafka/docs/`.

---

## Related guides and next steps

[Plugin Management](plugin-management.md) · [Kafka plugin guide](https://github.com/weihubeats/Miyo/blob/main/plugins/kafka/README.md)
