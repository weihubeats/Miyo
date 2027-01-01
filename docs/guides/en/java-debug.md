# Java Debug

> Attach to local JVMs, use the Runtime SDK compatibility mode and invoke methods or Java integration steps.

## Attach, Runtime SDK and method invocation

- Built-in workbench `com.miyo.java-debug` (Java live method debugging, Attach 2.0), default "Local process (Attach)" mode:
  - discovers local Java processes (OS scan + Attach Listener cross-check) and injects the debugging agent after explicit confirmation;
  - browses loaded classes / Spring Beans / methods and invokes them through a risk-graded controlled reflection layer, showing return values, stack traces and timing;
  - keeps the v1 "Runtime SDK" compatibility mode;
  - methods can be saved to the project or as test cases; debug history, integration Java steps and MCP Java tools share one execution pipeline.
- See [JAVA-DEBUG.md](../../JAVA-DEBUG.md) for architecture, protocol, compatibility and limits.

---

## Related guides and next steps

[Plugin Management](plugin-management.md) · [Java debugging architecture](https://github.com/weihubeats/Miyo/blob/main/docs/JAVA-DEBUG.md)
