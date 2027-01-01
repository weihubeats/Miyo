# AI Test Workspace

> Configure AI models and use sessions, tool calls, side-effect approvals and artifacts to assist testing.

## AI configuration, sessions and tool calls

Entry: workbench switcher → "AI Test Automation" (`/ai-test`, marked beta/under test).

- **Prerequisite**: Settings → AI model: OpenAI-compatible Base URL / API Key / model name (optional Temperature, Max Tokens) with a connection test.
- **Sessions**: new session, full session list, search, switch and delete (with confirmation); titles truncate with full tooltip; sessions are isolated per project.
- **Chat**: streaming output, smart auto-scroll (pauses when you scroll up and shows a "jump to latest" control), Markdown with copyable fenced code blocks, tool-call cards (args / result summary, duration, error reason, expandable full JSON), side-effect approval cards (risk level, target project / object, consequences, collapsed args, duplicate-submit guard, failure recovery).
- **Tools & artifacts**: the agent can call project / endpoint / scenario / test-case / run-analysis tools; the right panel shows scenario drafts, case drafts, fix proposals, failure analysis, coverage and dependency reports with collapse / expand, generation time and source session, and their action entries.
- **Safety**: side-effect tool calls pause for explicit approve / deny; AI model credentials stay on the local machine.

---

## Related guides and next steps

[Agent & MCP](../../en/AGENT.md) · [Troubleshooting](../../en/TROUBLESHOOTING.md)
