## Default Permission

Miyo 核心插件的默认权限：允许前端调用全部 miyo 命令
（项目 / 接口 / 文件夹 / 环境 / cURL 解析 / 请求执行）。
命令的 allow-* 权限由 tauri-build 依据 invoke_handler 自动生成。

#### This default permission set includes the following:

- `allow-get-projects`
- `allow-save-project`
- `allow-update-projects-order`
- `allow-delete-project`
- `allow-set-active-project`
- `allow-get-active-project`
- `allow-list-project-stats`
- `allow-list-project-quality`
- `allow-list-endpoints`
- `allow-list-endpoint-summaries`
- `allow-get-endpoint`
- `allow-save-endpoint`
- `allow-delete-endpoint`
- `allow-duplicate-endpoint`
- `allow-list-folders`
- `allow-save-folder`
- `allow-delete-folder`
- `allow-parse-curl-command`
- `allow-list-environments`
- `allow-save-environment`
- `allow-set-active-environment`
- `allow-get-active-environment`
- `allow-delete-environment`
- `allow-export-environment`
- `allow-import-environment`
- `allow-get-global-variables`
- `allow-save-global-variables`
- `allow-get-global-params`
- `allow-save-global-params`
- `allow-execute-request`
- `allow-cancel-request`
- `allow-get-response-body`
- `allow-list-examples`
- `allow-save-example`
- `allow-delete-example`
- `allow-oauth-authorize`
- `allow-oauth-access-token`
- `allow-oauth-fetch-token`
- `allow-get-tls-settings`
- `allow-get-sensitive-patterns`
- `allow-set-sensitive-patterns`
- `allow-get-mcp-permissions`
- `allow-set-mcp-permissions`
- `allow-run-scenario-matrix`
- `allow-export-scenario-report`
- `allow-set-tls-settings`
- `allow-get-mcp-tools`
- `allow-set-mcp-tool-enabled`
- `allow-list-scenarios`
- `allow-save-scenario`
- `allow-delete-scenario`
- `allow-run-scenario`
- `allow-cancel-scenario-run`
- `allow-list-scenario-runs`
- `allow-list-recent-scenario-runs`
- `allow-project-scenario-run-stats`
- `allow-list-run-history`
- `allow-run-history-trend`
- `allow-demo-start`
- `allow-demo-stop`
- `allow-demo-status`
- `allow-list-scenario-summaries`
- `allow-list-scenario-folders`
- `allow-save-scenario-folder`
- `allow-delete-scenario-folder`
- `allow-move-scenario-folder`
- `allow-reorder-scenario-folders`
- `allow-move-scenarios`
- `allow-add-scenario-tags`
- `allow-set-scenarios-favorite`
- `allow-delete-scenarios`
- `allow-reorder-scenarios`
- `allow-delete-scenario-run`
- `allow-clear-scenario-runs`
- `allow-list-test-suites`
- `allow-save-test-suite`
- `allow-delete-test-suite`
- `allow-duplicate-test-suite`
- `allow-reorder-test-suite-items`
- `allow-set-test-suite-item-enabled`
- `allow-run-test-batch`
- `allow-resume-test-batch`
- `allow-pause-test-batch`
- `allow-cancel-test-batch`
- `allow-list-test-batches`
- `allow-list-test-batches-total`
- `allow-get-test-batch`
- `allow-delete-test-batch`
- `allow-recover-test-batches`
- `allow-get-scenario-run`
- `allow-codegen-render`
- `allow-cookie-list`
- `allow-cookie-clear`
- `allow-clipboard-write-text`
- `allow-list-request-histories`
- `allow-clear-request-histories`
- `allow-delete-request-history`
- `allow-list-recent-activities`
- `allow-mock-start`
- `allow-mock-stop`
- `allow-mock-stop-all`
- `allow-mock-status`
- `allow-get-mock-bind`
- `allow-set-mock-bind`
- `allow-mock-request-logs`
- `allow-mock-clear-logs`
- `allow-mock-reload`
- `allow-agent-start`
- `allow-agent-stop`
- `allow-agent-status`
- `allow-get-agent-integration-status`
- `allow-install-agent-integration`
- `allow-get-mcp-enabled`
- `allow-set-mcp-enabled`
- `allow-get-mcp-port`
- `allow-set-mcp-port`
- `allow-backup-export`
- `allow-backup-restore`
- `allow-import-document`
- `allow-read-text-file`
- `allow-export-openapi`
- `allow-export-docs`
- `allow-export-smoke-docs`
- `allow-save-text-file`
- `allow-test-endpoint`
- `allow-load-test`
- `allow-cancel-load-test`
- `allow-test-collection`
- `allow-cancel-test-collection`
- `allow-cancel-test-endpoint`
- `allow-get-test-case`
- `allow-reorder-test-cases`
- `allow-list-test-case-runs`
- `allow-get-test-case-run`
- `allow-delete-test-case-run`
- `allow-log-files`
- `allow-log-tail`
- `allow-log-dir-path`
- `allow-render-heartbeat`
- `allow-report-startup-stage`
- `allow-report-startup-failure`
- `allow-log-frontend-error`
- `allow-probe-layout`
- `allow-get-log-retention-days`
- `allow-set-log-retention-days`
- `allow-grpc-list-services`
- `allow-grpc-invoke`
- `allow-grpc-stream-close`
- `allow-grpc-list-proto-files`
- `allow-grpc-save-proto-files`
- `allow-grpc-delete-proto-file`
- `allow-ws-connect`
- `allow-ws-send`
- `allow-ws-disconnect`
- `allow-sse-connect`
- `allow-sse-disconnect`
- `allow-list-mock-rules`
- `allow-save-mock-rule`
- `allow-delete-mock-rule`
- `allow-get-http-proxy`
- `allow-set-http-proxy`
- `allow-get-http-timeout-ms`
- `allow-set-http-timeout-ms`
- `allow-get-data-dir`
- `allow-get-default-data-dir`
- `allow-set-data-dir`
- `allow-reset-data-dir`
- `allow-list-seq-counters`
- `allow-set-seq-counter`
- `allow-delete-seq-counter`
- `allow-test-http-proxy`
- `allow-list-request-examples`
- `allow-save-request-example`
- `allow-delete-request-example`
- `allow-list-test-cases`
- `allow-save-test-case`
- `allow-update-test-case-meta`
- `allow-set-test-case-folder`
- `allow-rename-test-case-folder`
- `allow-update-test-case-content`
- `allow-update-test-case-status`
- `allow-delete-test-case`
- `allow-list-teams`
- `allow-create-team`
- `allow-update-team`
- `allow-delete-team`
- `allow-move-project-to-team`
- `allow-sync-remote-list`
- `allow-sync-remote-create`
- `allow-sync-remote-delete`
- `allow-sync-push`
- `allow-sync-pull-preview`
- `allow-sync-pull-apply`
- `allow-sync-remote-list-projects`
- `allow-sync-import-project`
- `allow-get-ai-settings`
- `allow-set-ai-settings`
- `allow-ai-test-connection`
- `allow-ai-list-sessions`
- `allow-ai-get-session`
- `allow-ai-delete-session`
- `allow-ai-chat-send`
- `allow-ai-chat-approve`
- `allow-ai-chat-cancel`
- `allow-ai-analyze-dependencies`
- `allow-ai-analyze-coverage`
- `allow-ai-generate-test-case-drafts`
- `allow-ai-generate-scenario-draft`
- `allow-ai-propose-fix`
- `allow-ai-save-scenario-draft`
- `allow-ai-list-scenario-drafts`
- `allow-ai-apply-scenario-draft`
- `allow-ai-revert-scenario-draft`
- `allow-plugin-list-installed`
- `allow-plugin-list-catalog`
- `allow-plugin-get`
- `allow-plugin-inspect-package`
- `allow-plugin-install-from-path`
- `allow-plugin-install-builtin`
- `allow-plugin-uninstall`
- `allow-plugin-set-enabled`
- `allow-plugin-update-builtin`
- `allow-plugin-set-permissions`
- `allow-plugin-report-error`
- `allow-plugin-verify-integrity`
- `allow-plugin-logs`
- `allow-plugin-clear-logs`
- `allow-plugin-record-log`
- `allow-plugin-data-get`
- `allow-plugin-dir-get`
- `allow-plugin-data-set`
- `allow-plugin-data-delete`
- `allow-plugin-data-keys`
- `allow-plugin-session-create`
- `allow-plugin-read-asset`
- `allow-plugin-sidecar-start`
- `allow-plugin-sidecar-stop`
- `allow-plugin-sidecar-status`
- `allow-plugin-sidecar-request`
- `allow-plugin-update-from-path`
- `allow-plugin-rollback`
- `allow-plugin-market-index`
- `allow-plugin-versions`
- `allow-plugin-inspect-from-url`
- `allow-plugin-install-from-cached`
- `allow-java-discover-processes`
- `allow-java-probe-pid`
- `allow-java-attach-process`
- `allow-java-detach-process`
- `allow-java-unload-agent`
- `allow-java-attach-sessions`
- `allow-java-agent-status`
- `allow-java-agent-spring-status`
- `allow-java-agent-classes`
- `allow-java-agent-classes-stats`
- `allow-java-agent-classes-reindex`
- `allow-java-agent-class-detail`
- `allow-java-agent-methods`
- `allow-java-agent-beans`
- `allow-java-agent-invoke`
- `allow-java-agent-cancel`
- `allow-java-component-status`
- `allow-java-component-download`
- `allow-list-java-projects`
- `allow-save-java-project`
- `allow-delete-java-project`
- `allow-java-discover-local`
- `allow-java-probe-endpoint`
- `allow-java-test-connection`
- `allow-java-list-classes`
- `allow-java-list-methods`
- `allow-java-invoke`
- `allow-java-cancel-invocation`
- `allow-list-java-history`
- `allow-get-java-invocation`
- `allow-delete-java-invocation`
- `allow-clear-java-history`
- `allow-list-java-folders`
- `allow-save-java-folder`
- `allow-delete-java-folder`
- `allow-apply-java-tree-order`
- `allow-list-saved-java-methods`
- `allow-get-saved-java-method`
- `allow-save-saved-java-method`
- `allow-delete-saved-java-method`
- `allow-list-saved-java-method-history`
- `allow-run-saved-java-method`
- `allow-ai-get-session-page`

## Permission Table

<table>
<tr>
<th>Identifier</th>
<th>Description</th>
</tr>


<tr>
<td>

`miyo-tauri:allow-add-scenario-tags`

</td>
<td>

Enables the add_scenario_tags command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-add-scenario-tags`

</td>
<td>

Denies the add_scenario_tags command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-agent-start`

</td>
<td>

Enables the agent_start command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-agent-start`

</td>
<td>

Denies the agent_start command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-agent-status`

</td>
<td>

Enables the agent_status command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-agent-status`

</td>
<td>

Denies the agent_status command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-agent-stop`

</td>
<td>

Enables the agent_stop command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-agent-stop`

</td>
<td>

Denies the agent_stop command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-ai-analyze-coverage`

</td>
<td>

Enables the ai_analyze_coverage command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-ai-analyze-coverage`

</td>
<td>

Denies the ai_analyze_coverage command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-ai-analyze-dependencies`

</td>
<td>

Enables the ai_analyze_dependencies command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-ai-analyze-dependencies`

</td>
<td>

Denies the ai_analyze_dependencies command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-ai-apply-scenario-draft`

</td>
<td>

Enables the ai_apply_scenario_draft command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-ai-apply-scenario-draft`

</td>
<td>

Denies the ai_apply_scenario_draft command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-ai-chat-approve`

</td>
<td>

Enables the ai_chat_approve command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-ai-chat-approve`

</td>
<td>

Denies the ai_chat_approve command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-ai-chat-cancel`

</td>
<td>

Enables the ai_chat_cancel command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-ai-chat-cancel`

</td>
<td>

Denies the ai_chat_cancel command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-ai-chat-send`

</td>
<td>

Enables the ai_chat_send command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-ai-chat-send`

</td>
<td>

Denies the ai_chat_send command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-ai-delete-session`

</td>
<td>

Enables the ai_delete_session command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-ai-delete-session`

</td>
<td>

Denies the ai_delete_session command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-ai-generate-scenario-draft`

</td>
<td>

Enables the ai_generate_scenario_draft command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-ai-generate-scenario-draft`

</td>
<td>

Denies the ai_generate_scenario_draft command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-ai-generate-test-case-drafts`

</td>
<td>

Enables the ai_generate_test_case_drafts command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-ai-generate-test-case-drafts`

</td>
<td>

Denies the ai_generate_test_case_drafts command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-ai-get-session`

</td>
<td>

Enables the ai_get_session command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-ai-get-session`

</td>
<td>

Denies the ai_get_session command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-ai-get-session-page`

</td>
<td>

Enables the ai_get_session_page command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-ai-get-session-page`

</td>
<td>

Denies the ai_get_session_page command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-ai-list-scenario-drafts`

</td>
<td>

Enables the ai_list_scenario_drafts command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-ai-list-scenario-drafts`

</td>
<td>

Denies the ai_list_scenario_drafts command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-ai-list-sessions`

</td>
<td>

Enables the ai_list_sessions command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-ai-list-sessions`

</td>
<td>

Denies the ai_list_sessions command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-ai-propose-fix`

</td>
<td>

Enables the ai_propose_fix command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-ai-propose-fix`

</td>
<td>

Denies the ai_propose_fix command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-ai-revert-scenario-draft`

</td>
<td>

Enables the ai_revert_scenario_draft command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-ai-revert-scenario-draft`

</td>
<td>

Denies the ai_revert_scenario_draft command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-ai-save-scenario-draft`

</td>
<td>

Enables the ai_save_scenario_draft command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-ai-save-scenario-draft`

</td>
<td>

Denies the ai_save_scenario_draft command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-ai-test-connection`

</td>
<td>

Enables the ai_test_connection command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-ai-test-connection`

</td>
<td>

Denies the ai_test_connection command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-apply-java-tree-order`

</td>
<td>

Enables the apply_java_tree_order command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-apply-java-tree-order`

</td>
<td>

Denies the apply_java_tree_order command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-backup-export`

</td>
<td>

Enables the backup_export command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-backup-export`

</td>
<td>

Denies the backup_export command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-backup-restore`

</td>
<td>

Enables the backup_restore command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-backup-restore`

</td>
<td>

Denies the backup_restore command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-cancel-load-test`

</td>
<td>

Enables the cancel_load_test command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-cancel-load-test`

</td>
<td>

Denies the cancel_load_test command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-cancel-request`

</td>
<td>

Enables the cancel_request command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-cancel-request`

</td>
<td>

Denies the cancel_request command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-cancel-scenario-run`

</td>
<td>

Enables the cancel_scenario_run command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-cancel-scenario-run`

</td>
<td>

Denies the cancel_scenario_run command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-cancel-test-batch`

</td>
<td>

Enables the cancel_test_batch command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-cancel-test-batch`

</td>
<td>

Denies the cancel_test_batch command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-cancel-test-collection`

</td>
<td>

Enables the cancel_test_collection command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-cancel-test-collection`

</td>
<td>

Denies the cancel_test_collection command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-cancel-test-endpoint`

</td>
<td>

Enables the cancel_test_endpoint command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-cancel-test-endpoint`

</td>
<td>

Denies the cancel_test_endpoint command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-clear-java-history`

</td>
<td>

Enables the clear_java_history command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-clear-java-history`

</td>
<td>

Denies the clear_java_history command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-clear-request-histories`

</td>
<td>

Enables the clear_request_histories command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-clear-request-histories`

</td>
<td>

Denies the clear_request_histories command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-clear-scenario-runs`

</td>
<td>

Enables the clear_scenario_runs command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-clear-scenario-runs`

</td>
<td>

Denies the clear_scenario_runs command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-clipboard-write-text`

</td>
<td>

Enables the clipboard_write_text command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-clipboard-write-text`

</td>
<td>

Denies the clipboard_write_text command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-codegen-render`

</td>
<td>

Enables the codegen_render command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-codegen-render`

</td>
<td>

Denies the codegen_render command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-cookie-clear`

</td>
<td>

Enables the cookie_clear command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-cookie-clear`

</td>
<td>

Denies the cookie_clear command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-cookie-list`

</td>
<td>

Enables the cookie_list command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-cookie-list`

</td>
<td>

Denies the cookie_list command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-create-team`

</td>
<td>

Enables the create_team command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-create-team`

</td>
<td>

Denies the create_team command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-delete-endpoint`

</td>
<td>

Enables the delete_endpoint command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-delete-endpoint`

</td>
<td>

Denies the delete_endpoint command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-delete-environment`

</td>
<td>

Enables the delete_environment command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-delete-environment`

</td>
<td>

Denies the delete_environment command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-delete-example`

</td>
<td>

Enables the delete_example command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-delete-example`

</td>
<td>

Denies the delete_example command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-delete-folder`

</td>
<td>

Enables the delete_folder command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-delete-folder`

</td>
<td>

Denies the delete_folder command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-delete-java-folder`

</td>
<td>

Enables the delete_java_folder command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-delete-java-folder`

</td>
<td>

Denies the delete_java_folder command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-delete-java-invocation`

</td>
<td>

Enables the delete_java_invocation command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-delete-java-invocation`

</td>
<td>

Denies the delete_java_invocation command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-delete-java-project`

</td>
<td>

Enables the delete_java_project command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-delete-java-project`

</td>
<td>

Denies the delete_java_project command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-delete-mock-rule`

</td>
<td>

Enables the delete_mock_rule command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-delete-mock-rule`

</td>
<td>

Denies the delete_mock_rule command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-delete-project`

</td>
<td>

Enables the delete_project command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-delete-project`

</td>
<td>

Denies the delete_project command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-delete-request-example`

</td>
<td>

Enables the delete_request_example command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-delete-request-example`

</td>
<td>

Denies the delete_request_example command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-delete-request-history`

</td>
<td>

Enables the delete_request_history command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-delete-request-history`

</td>
<td>

Denies the delete_request_history command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-delete-saved-java-method`

</td>
<td>

Enables the delete_saved_java_method command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-delete-saved-java-method`

</td>
<td>

Denies the delete_saved_java_method command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-delete-scenario`

</td>
<td>

Enables the delete_scenario command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-delete-scenario`

</td>
<td>

Denies the delete_scenario command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-delete-scenario-folder`

</td>
<td>

Enables the delete_scenario_folder command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-delete-scenario-folder`

</td>
<td>

Denies the delete_scenario_folder command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-delete-scenario-run`

</td>
<td>

Enables the delete_scenario_run command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-delete-scenario-run`

</td>
<td>

Denies the delete_scenario_run command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-delete-scenarios`

</td>
<td>

Enables the delete_scenarios command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-delete-scenarios`

</td>
<td>

Denies the delete_scenarios command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-delete-seq-counter`

</td>
<td>

Enables the delete_seq_counter command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-delete-seq-counter`

</td>
<td>

Denies the delete_seq_counter command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-delete-team`

</td>
<td>

Enables the delete_team command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-delete-team`

</td>
<td>

Denies the delete_team command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-delete-test-batch`

</td>
<td>

Enables the delete_test_batch command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-delete-test-batch`

</td>
<td>

Denies the delete_test_batch command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-delete-test-case`

</td>
<td>

Enables the delete_test_case command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-delete-test-case`

</td>
<td>

Denies the delete_test_case command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-delete-test-case-run`

</td>
<td>

Enables the delete_test_case_run command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-delete-test-case-run`

</td>
<td>

Denies the delete_test_case_run command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-delete-test-suite`

</td>
<td>

Enables the delete_test_suite command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-delete-test-suite`

</td>
<td>

Denies the delete_test_suite command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-demo-start`

</td>
<td>

Enables the demo_start command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-demo-start`

</td>
<td>

Denies the demo_start command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-demo-status`

</td>
<td>

Enables the demo_status command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-demo-status`

</td>
<td>

Denies the demo_status command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-demo-stop`

</td>
<td>

Enables the demo_stop command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-demo-stop`

</td>
<td>

Denies the demo_stop command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-duplicate-endpoint`

</td>
<td>

Enables the duplicate_endpoint command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-duplicate-endpoint`

</td>
<td>

Denies the duplicate_endpoint command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-duplicate-test-suite`

</td>
<td>

Enables the duplicate_test_suite command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-duplicate-test-suite`

</td>
<td>

Denies the duplicate_test_suite command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-execute-request`

</td>
<td>

Enables the execute_request command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-execute-request`

</td>
<td>

Denies the execute_request command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-export-docs`

</td>
<td>

Enables the export_docs command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-export-docs`

</td>
<td>

Denies the export_docs command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-export-environment`

</td>
<td>

Enables the export_environment command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-export-environment`

</td>
<td>

Denies the export_environment command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-export-openapi`

</td>
<td>

Enables the export_openapi command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-export-openapi`

</td>
<td>

Denies the export_openapi command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-export-scenario-report`

</td>
<td>

Enables the export_scenario_report command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-export-scenario-report`

</td>
<td>

Denies the export_scenario_report command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-export-smoke-docs`

</td>
<td>

Enables the export_smoke_docs command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-export-smoke-docs`

</td>
<td>

Denies the export_smoke_docs command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-get-active-environment`

</td>
<td>

Enables the get_active_environment command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-get-active-environment`

</td>
<td>

Denies the get_active_environment command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-get-active-project`

</td>
<td>

Enables the get_active_project command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-get-active-project`

</td>
<td>

Denies the get_active_project command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-get-agent-integration-status`

</td>
<td>

Enables the get_agent_integration_status command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-get-agent-integration-status`

</td>
<td>

Denies the get_agent_integration_status command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-get-ai-settings`

</td>
<td>

Enables the get_ai_settings command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-get-ai-settings`

</td>
<td>

Denies the get_ai_settings command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-get-data-dir`

</td>
<td>

Enables the get_data_dir command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-get-data-dir`

</td>
<td>

Denies the get_data_dir command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-get-default-data-dir`

</td>
<td>

Enables the get_default_data_dir command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-get-default-data-dir`

</td>
<td>

Denies the get_default_data_dir command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-get-endpoint`

</td>
<td>

Enables the get_endpoint command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-get-endpoint`

</td>
<td>

Denies the get_endpoint command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-get-global-params`

</td>
<td>

Enables the get_global_params command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-get-global-params`

</td>
<td>

Denies the get_global_params command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-get-global-variables`

</td>
<td>

Enables the get_global_variables command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-get-global-variables`

</td>
<td>

Denies the get_global_variables command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-get-http-proxy`

</td>
<td>

Enables the get_http_proxy command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-get-http-proxy`

</td>
<td>

Denies the get_http_proxy command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-get-http-timeout-ms`

</td>
<td>

Enables the get_http_timeout_ms command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-get-http-timeout-ms`

</td>
<td>

Denies the get_http_timeout_ms command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-get-java-invocation`

</td>
<td>

Enables the get_java_invocation command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-get-java-invocation`

</td>
<td>

Denies the get_java_invocation command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-get-log-retention-days`

</td>
<td>

Enables the get_log_retention_days command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-get-log-retention-days`

</td>
<td>

Denies the get_log_retention_days command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-get-mcp-enabled`

</td>
<td>

Enables the get_mcp_enabled command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-get-mcp-enabled`

</td>
<td>

Denies the get_mcp_enabled command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-get-mcp-permissions`

</td>
<td>

Enables the get_mcp_permissions command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-get-mcp-permissions`

</td>
<td>

Denies the get_mcp_permissions command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-get-mcp-port`

</td>
<td>

Enables the get_mcp_port command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-get-mcp-port`

</td>
<td>

Denies the get_mcp_port command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-get-mcp-tools`

</td>
<td>

Enables the get_mcp_tools command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-get-mcp-tools`

</td>
<td>

Denies the get_mcp_tools command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-get-mock-bind`

</td>
<td>

Enables the get_mock_bind command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-get-mock-bind`

</td>
<td>

Denies the get_mock_bind command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-get-projects`

</td>
<td>

Enables the get_projects command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-get-projects`

</td>
<td>

Denies the get_projects command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-get-response-body`

</td>
<td>

Enables the get_response_body command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-get-response-body`

</td>
<td>

Denies the get_response_body command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-get-saved-java-method`

</td>
<td>

Enables the get_saved_java_method command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-get-saved-java-method`

</td>
<td>

Denies the get_saved_java_method command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-get-scenario-run`

</td>
<td>

Enables the get_scenario_run command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-get-scenario-run`

</td>
<td>

Denies the get_scenario_run command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-get-sensitive-patterns`

</td>
<td>

Enables the get_sensitive_patterns command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-get-sensitive-patterns`

</td>
<td>

Denies the get_sensitive_patterns command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-get-test-batch`

</td>
<td>

Enables the get_test_batch command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-get-test-batch`

</td>
<td>

Denies the get_test_batch command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-get-test-case`

</td>
<td>

Enables the get_test_case command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-get-test-case`

</td>
<td>

Denies the get_test_case command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-get-test-case-run`

</td>
<td>

Enables the get_test_case_run command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-get-test-case-run`

</td>
<td>

Denies the get_test_case_run command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-get-tls-settings`

</td>
<td>

Enables the get_tls_settings command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-get-tls-settings`

</td>
<td>

Denies the get_tls_settings command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-grpc-delete-proto-file`

</td>
<td>

Enables the grpc_delete_proto_file command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-grpc-delete-proto-file`

</td>
<td>

Denies the grpc_delete_proto_file command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-grpc-invoke`

</td>
<td>

Enables the grpc_invoke command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-grpc-invoke`

</td>
<td>

Denies the grpc_invoke command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-grpc-list-proto-files`

</td>
<td>

Enables the grpc_list_proto_files command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-grpc-list-proto-files`

</td>
<td>

Denies the grpc_list_proto_files command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-grpc-list-services`

</td>
<td>

Enables the grpc_list_services command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-grpc-list-services`

</td>
<td>

Denies the grpc_list_services command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-grpc-save-proto-files`

</td>
<td>

Enables the grpc_save_proto_files command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-grpc-save-proto-files`

</td>
<td>

Denies the grpc_save_proto_files command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-grpc-stream-close`

</td>
<td>

Enables the grpc_stream_close command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-grpc-stream-close`

</td>
<td>

Denies the grpc_stream_close command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-import-document`

</td>
<td>

Enables the import_document command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-import-document`

</td>
<td>

Denies the import_document command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-import-environment`

</td>
<td>

Enables the import_environment command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-import-environment`

</td>
<td>

Denies the import_environment command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-install-agent-integration`

</td>
<td>

Enables the install_agent_integration command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-install-agent-integration`

</td>
<td>

Denies the install_agent_integration command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-java-agent-beans`

</td>
<td>

Enables the java_agent_beans command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-java-agent-beans`

</td>
<td>

Denies the java_agent_beans command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-java-agent-cancel`

</td>
<td>

Enables the java_agent_cancel command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-java-agent-cancel`

</td>
<td>

Denies the java_agent_cancel command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-java-agent-class-detail`

</td>
<td>

Enables the java_agent_class_detail command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-java-agent-class-detail`

</td>
<td>

Denies the java_agent_class_detail command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-java-agent-classes`

</td>
<td>

Enables the java_agent_classes command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-java-agent-classes`

</td>
<td>

Denies the java_agent_classes command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-java-agent-classes-reindex`

</td>
<td>

Enables the java_agent_classes_reindex command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-java-agent-classes-reindex`

</td>
<td>

Denies the java_agent_classes_reindex command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-java-agent-classes-stats`

</td>
<td>

Enables the java_agent_classes_stats command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-java-agent-classes-stats`

</td>
<td>

Denies the java_agent_classes_stats command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-java-agent-invoke`

</td>
<td>

Enables the java_agent_invoke command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-java-agent-invoke`

</td>
<td>

Denies the java_agent_invoke command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-java-agent-methods`

</td>
<td>

Enables the java_agent_methods command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-java-agent-methods`

</td>
<td>

Denies the java_agent_methods command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-java-agent-spring-status`

</td>
<td>

Enables the java_agent_spring_status command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-java-agent-spring-status`

</td>
<td>

Denies the java_agent_spring_status command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-java-agent-status`

</td>
<td>

Enables the java_agent_status command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-java-agent-status`

</td>
<td>

Denies the java_agent_status command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-java-attach-process`

</td>
<td>

Enables the java_attach_process command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-java-attach-process`

</td>
<td>

Denies the java_attach_process command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-java-attach-sessions`

</td>
<td>

Enables the java_attach_sessions command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-java-attach-sessions`

</td>
<td>

Denies the java_attach_sessions command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-java-cancel-invocation`

</td>
<td>

Enables the java_cancel_invocation command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-java-cancel-invocation`

</td>
<td>

Denies the java_cancel_invocation command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-java-component-download`

</td>
<td>

Enables the java_component_download command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-java-component-download`

</td>
<td>

Denies the java_component_download command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-java-component-status`

</td>
<td>

Enables the java_component_status command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-java-component-status`

</td>
<td>

Denies the java_component_status command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-java-detach-process`

</td>
<td>

Enables the java_detach_process command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-java-detach-process`

</td>
<td>

Denies the java_detach_process command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-java-discover-local`

</td>
<td>

Enables the java_discover_local command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-java-discover-local`

</td>
<td>

Denies the java_discover_local command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-java-discover-processes`

</td>
<td>

Enables the java_discover_processes command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-java-discover-processes`

</td>
<td>

Denies the java_discover_processes command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-java-invoke`

</td>
<td>

Enables the java_invoke command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-java-invoke`

</td>
<td>

Denies the java_invoke command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-java-list-classes`

</td>
<td>

Enables the java_list_classes command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-java-list-classes`

</td>
<td>

Denies the java_list_classes command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-java-list-methods`

</td>
<td>

Enables the java_list_methods command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-java-list-methods`

</td>
<td>

Denies the java_list_methods command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-java-probe-endpoint`

</td>
<td>

Enables the java_probe_endpoint command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-java-probe-endpoint`

</td>
<td>

Denies the java_probe_endpoint command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-java-probe-pid`

</td>
<td>

Enables the java_probe_pid command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-java-probe-pid`

</td>
<td>

Denies the java_probe_pid command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-java-test-connection`

</td>
<td>

Enables the java_test_connection command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-java-test-connection`

</td>
<td>

Denies the java_test_connection command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-java-unload-agent`

</td>
<td>

Enables the java_unload_agent command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-java-unload-agent`

</td>
<td>

Denies the java_unload_agent command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-list-endpoint-summaries`

</td>
<td>

Enables the list_endpoint_summaries command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-list-endpoint-summaries`

</td>
<td>

Denies the list_endpoint_summaries command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-list-endpoints`

</td>
<td>

Enables the list_endpoints command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-list-endpoints`

</td>
<td>

Denies the list_endpoints command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-list-environments`

</td>
<td>

Enables the list_environments command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-list-environments`

</td>
<td>

Denies the list_environments command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-list-examples`

</td>
<td>

Enables the list_examples command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-list-examples`

</td>
<td>

Denies the list_examples command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-list-folders`

</td>
<td>

Enables the list_folders command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-list-folders`

</td>
<td>

Denies the list_folders command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-list-java-folders`

</td>
<td>

Enables the list_java_folders command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-list-java-folders`

</td>
<td>

Denies the list_java_folders command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-list-java-history`

</td>
<td>

Enables the list_java_history command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-list-java-history`

</td>
<td>

Denies the list_java_history command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-list-java-projects`

</td>
<td>

Enables the list_java_projects command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-list-java-projects`

</td>
<td>

Denies the list_java_projects command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-list-mock-rules`

</td>
<td>

Enables the list_mock_rules command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-list-mock-rules`

</td>
<td>

Denies the list_mock_rules command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-list-project-quality`

</td>
<td>

Enables the list_project_quality command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-list-project-quality`

</td>
<td>

Denies the list_project_quality command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-list-project-stats`

</td>
<td>

Enables the list_project_stats command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-list-project-stats`

</td>
<td>

Denies the list_project_stats command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-list-recent-activities`

</td>
<td>

Enables the list_recent_activities command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-list-recent-activities`

</td>
<td>

Denies the list_recent_activities command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-list-recent-scenario-runs`

</td>
<td>

Enables the list_recent_scenario_runs command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-list-recent-scenario-runs`

</td>
<td>

Denies the list_recent_scenario_runs command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-list-request-examples`

</td>
<td>

Enables the list_request_examples command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-list-request-examples`

</td>
<td>

Denies the list_request_examples command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-list-request-histories`

</td>
<td>

Enables the list_request_histories command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-list-request-histories`

</td>
<td>

Denies the list_request_histories command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-list-run-history`

</td>
<td>

Enables the list_run_history command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-list-run-history`

</td>
<td>

Denies the list_run_history command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-list-saved-java-method-history`

</td>
<td>

Enables the list_saved_java_method_history command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-list-saved-java-method-history`

</td>
<td>

Denies the list_saved_java_method_history command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-list-saved-java-methods`

</td>
<td>

Enables the list_saved_java_methods command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-list-saved-java-methods`

</td>
<td>

Denies the list_saved_java_methods command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-list-scenario-folders`

</td>
<td>

Enables the list_scenario_folders command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-list-scenario-folders`

</td>
<td>

Denies the list_scenario_folders command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-list-scenario-runs`

</td>
<td>

Enables the list_scenario_runs command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-list-scenario-runs`

</td>
<td>

Denies the list_scenario_runs command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-list-scenario-summaries`

</td>
<td>

Enables the list_scenario_summaries command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-list-scenario-summaries`

</td>
<td>

Denies the list_scenario_summaries command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-list-scenarios`

</td>
<td>

Enables the list_scenarios command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-list-scenarios`

</td>
<td>

Denies the list_scenarios command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-list-seq-counters`

</td>
<td>

Enables the list_seq_counters command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-list-seq-counters`

</td>
<td>

Denies the list_seq_counters command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-list-teams`

</td>
<td>

Enables the list_teams command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-list-teams`

</td>
<td>

Denies the list_teams command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-list-test-batches`

</td>
<td>

Enables the list_test_batches command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-list-test-batches`

</td>
<td>

Denies the list_test_batches command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-list-test-batches-total`

</td>
<td>

Enables the list_test_batches_total command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-list-test-batches-total`

</td>
<td>

Denies the list_test_batches_total command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-list-test-case-runs`

</td>
<td>

Enables the list_test_case_runs command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-list-test-case-runs`

</td>
<td>

Denies the list_test_case_runs command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-list-test-cases`

</td>
<td>

Enables the list_test_cases command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-list-test-cases`

</td>
<td>

Denies the list_test_cases command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-list-test-suites`

</td>
<td>

Enables the list_test_suites command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-list-test-suites`

</td>
<td>

Denies the list_test_suites command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-load-test`

</td>
<td>

Enables the load_test command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-load-test`

</td>
<td>

Denies the load_test command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-log-dir-path`

</td>
<td>

Enables the log_dir_path command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-log-dir-path`

</td>
<td>

Denies the log_dir_path command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-log-files`

</td>
<td>

Enables the log_files command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-log-files`

</td>
<td>

Denies the log_files command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-log-frontend-error`

</td>
<td>

Enables the log_frontend_error command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-log-frontend-error`

</td>
<td>

Denies the log_frontend_error command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-log-tail`

</td>
<td>

Enables the log_tail command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-log-tail`

</td>
<td>

Denies the log_tail command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-mock-clear-logs`

</td>
<td>

Enables the mock_clear_logs command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-mock-clear-logs`

</td>
<td>

Denies the mock_clear_logs command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-mock-reload`

</td>
<td>

Enables the mock_reload command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-mock-reload`

</td>
<td>

Denies the mock_reload command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-mock-request-logs`

</td>
<td>

Enables the mock_request_logs command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-mock-request-logs`

</td>
<td>

Denies the mock_request_logs command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-mock-start`

</td>
<td>

Enables the mock_start command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-mock-start`

</td>
<td>

Denies the mock_start command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-mock-status`

</td>
<td>

Enables the mock_status command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-mock-status`

</td>
<td>

Denies the mock_status command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-mock-stop`

</td>
<td>

Enables the mock_stop command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-mock-stop`

</td>
<td>

Denies the mock_stop command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-mock-stop-all`

</td>
<td>

Enables the mock_stop_all command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-mock-stop-all`

</td>
<td>

Denies the mock_stop_all command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-move-project-to-team`

</td>
<td>

Enables the move_project_to_team command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-move-project-to-team`

</td>
<td>

Denies the move_project_to_team command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-move-scenario-folder`

</td>
<td>

Enables the move_scenario_folder command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-move-scenario-folder`

</td>
<td>

Denies the move_scenario_folder command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-move-scenarios`

</td>
<td>

Enables the move_scenarios command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-move-scenarios`

</td>
<td>

Denies the move_scenarios command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-oauth-access-token`

</td>
<td>

Enables the oauth_access_token command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-oauth-access-token`

</td>
<td>

Denies the oauth_access_token command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-oauth-authorize`

</td>
<td>

Enables the oauth_authorize command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-oauth-authorize`

</td>
<td>

Denies the oauth_authorize command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-oauth-fetch-token`

</td>
<td>

Enables the oauth_fetch_token command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-oauth-fetch-token`

</td>
<td>

Denies the oauth_fetch_token command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-parse-curl-command`

</td>
<td>

Enables the parse_curl_command command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-parse-curl-command`

</td>
<td>

Denies the parse_curl_command command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-pause-test-batch`

</td>
<td>

Enables the pause_test_batch command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-pause-test-batch`

</td>
<td>

Denies the pause_test_batch command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-plugin-clear-logs`

</td>
<td>

Enables the plugin_clear_logs command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-plugin-clear-logs`

</td>
<td>

Denies the plugin_clear_logs command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-plugin-data-delete`

</td>
<td>

Enables the plugin_data_delete command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-plugin-data-delete`

</td>
<td>

Denies the plugin_data_delete command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-plugin-data-get`

</td>
<td>

Enables the plugin_data_get command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-plugin-data-get`

</td>
<td>

Denies the plugin_data_get command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-plugin-data-keys`

</td>
<td>

Enables the plugin_data_keys command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-plugin-data-keys`

</td>
<td>

Denies the plugin_data_keys command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-plugin-data-set`

</td>
<td>

Enables the plugin_data_set command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-plugin-data-set`

</td>
<td>

Denies the plugin_data_set command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-plugin-dir-get`

</td>
<td>

Enables the plugin_dir_get command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-plugin-dir-get`

</td>
<td>

Denies the plugin_dir_get command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-plugin-get`

</td>
<td>

Enables the plugin_get command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-plugin-get`

</td>
<td>

Denies the plugin_get command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-plugin-inspect-from-url`

</td>
<td>

Enables the plugin_inspect_from_url command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-plugin-inspect-from-url`

</td>
<td>

Denies the plugin_inspect_from_url command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-plugin-inspect-package`

</td>
<td>

Enables the plugin_inspect_package command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-plugin-inspect-package`

</td>
<td>

Denies the plugin_inspect_package command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-plugin-install-builtin`

</td>
<td>

Enables the plugin_install_builtin command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-plugin-install-builtin`

</td>
<td>

Denies the plugin_install_builtin command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-plugin-install-from-cached`

</td>
<td>

Enables the plugin_install_from_cached command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-plugin-install-from-cached`

</td>
<td>

Denies the plugin_install_from_cached command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-plugin-install-from-path`

</td>
<td>

Enables the plugin_install_from_path command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-plugin-install-from-path`

</td>
<td>

Denies the plugin_install_from_path command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-plugin-list-catalog`

</td>
<td>

Enables the plugin_list_catalog command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-plugin-list-catalog`

</td>
<td>

Denies the plugin_list_catalog command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-plugin-list-installed`

</td>
<td>

Enables the plugin_list_installed command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-plugin-list-installed`

</td>
<td>

Denies the plugin_list_installed command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-plugin-logs`

</td>
<td>

Enables the plugin_logs command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-plugin-logs`

</td>
<td>

Denies the plugin_logs command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-plugin-market-index`

</td>
<td>

Enables the plugin_market_index command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-plugin-market-index`

</td>
<td>

Denies the plugin_market_index command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-plugin-read-asset`

</td>
<td>

Enables the plugin_read_asset command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-plugin-read-asset`

</td>
<td>

Denies the plugin_read_asset command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-plugin-record-log`

</td>
<td>

Enables the plugin_record_log command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-plugin-record-log`

</td>
<td>

Denies the plugin_record_log command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-plugin-report-error`

</td>
<td>

Enables the plugin_report_error command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-plugin-report-error`

</td>
<td>

Denies the plugin_report_error command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-plugin-rollback`

</td>
<td>

Enables the plugin_rollback command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-plugin-rollback`

</td>
<td>

Denies the plugin_rollback command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-plugin-session-create`

</td>
<td>

Enables the plugin_session_create command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-plugin-session-create`

</td>
<td>

Denies the plugin_session_create command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-plugin-set-enabled`

</td>
<td>

Enables the plugin_set_enabled command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-plugin-set-enabled`

</td>
<td>

Denies the plugin_set_enabled command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-plugin-set-permissions`

</td>
<td>

Enables the plugin_set_permissions command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-plugin-set-permissions`

</td>
<td>

Denies the plugin_set_permissions command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-plugin-sidecar-request`

</td>
<td>

Enables the plugin_sidecar_request command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-plugin-sidecar-request`

</td>
<td>

Denies the plugin_sidecar_request command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-plugin-sidecar-start`

</td>
<td>

Enables the plugin_sidecar_start command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-plugin-sidecar-start`

</td>
<td>

Denies the plugin_sidecar_start command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-plugin-sidecar-status`

</td>
<td>

Enables the plugin_sidecar_status command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-plugin-sidecar-status`

</td>
<td>

Denies the plugin_sidecar_status command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-plugin-sidecar-stop`

</td>
<td>

Enables the plugin_sidecar_stop command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-plugin-sidecar-stop`

</td>
<td>

Denies the plugin_sidecar_stop command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-plugin-uninstall`

</td>
<td>

Enables the plugin_uninstall command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-plugin-uninstall`

</td>
<td>

Denies the plugin_uninstall command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-plugin-update-builtin`

</td>
<td>

Enables the plugin_update_builtin command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-plugin-update-builtin`

</td>
<td>

Denies the plugin_update_builtin command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-plugin-update-from-path`

</td>
<td>

Enables the plugin_update_from_path command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-plugin-update-from-path`

</td>
<td>

Denies the plugin_update_from_path command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-plugin-verify-integrity`

</td>
<td>

Enables the plugin_verify_integrity command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-plugin-verify-integrity`

</td>
<td>

Denies the plugin_verify_integrity command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-plugin-versions`

</td>
<td>

Enables the plugin_versions command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-plugin-versions`

</td>
<td>

Denies the plugin_versions command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-probe-layout`

</td>
<td>

Enables the probe_layout command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-probe-layout`

</td>
<td>

Denies the probe_layout command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-project-scenario-run-stats`

</td>
<td>

Enables the project_scenario_run_stats command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-project-scenario-run-stats`

</td>
<td>

Denies the project_scenario_run_stats command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-read-text-file`

</td>
<td>

Enables the read_text_file command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-read-text-file`

</td>
<td>

Denies the read_text_file command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-recover-test-batches`

</td>
<td>

Enables the recover_test_batches command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-recover-test-batches`

</td>
<td>

Denies the recover_test_batches command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-rename-test-case-folder`

</td>
<td>

Enables the rename_test_case_folder command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-rename-test-case-folder`

</td>
<td>

Denies the rename_test_case_folder command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-render-heartbeat`

</td>
<td>

Enables the render_heartbeat command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-render-heartbeat`

</td>
<td>

Denies the render_heartbeat command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-reorder-scenario-folders`

</td>
<td>

Enables the reorder_scenario_folders command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-reorder-scenario-folders`

</td>
<td>

Denies the reorder_scenario_folders command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-reorder-scenarios`

</td>
<td>

Enables the reorder_scenarios command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-reorder-scenarios`

</td>
<td>

Denies the reorder_scenarios command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-reorder-test-cases`

</td>
<td>

Enables the reorder_test_cases command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-reorder-test-cases`

</td>
<td>

Denies the reorder_test_cases command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-reorder-test-suite-items`

</td>
<td>

Enables the reorder_test_suite_items command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-reorder-test-suite-items`

</td>
<td>

Denies the reorder_test_suite_items command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-report-startup-failure`

</td>
<td>

Enables the report_startup_failure command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-report-startup-failure`

</td>
<td>

Denies the report_startup_failure command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-report-startup-stage`

</td>
<td>

Enables the report_startup_stage command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-report-startup-stage`

</td>
<td>

Denies the report_startup_stage command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-reset-data-dir`

</td>
<td>

Enables the reset_data_dir command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-reset-data-dir`

</td>
<td>

Denies the reset_data_dir command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-resume-test-batch`

</td>
<td>

Enables the resume_test_batch command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-resume-test-batch`

</td>
<td>

Denies the resume_test_batch command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-run-history-trend`

</td>
<td>

Enables the run_history_trend command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-run-history-trend`

</td>
<td>

Denies the run_history_trend command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-run-saved-java-method`

</td>
<td>

Enables the run_saved_java_method command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-run-saved-java-method`

</td>
<td>

Denies the run_saved_java_method command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-run-scenario`

</td>
<td>

Enables the run_scenario command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-run-scenario`

</td>
<td>

Denies the run_scenario command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-run-scenario-matrix`

</td>
<td>

Enables the run_scenario_matrix command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-run-scenario-matrix`

</td>
<td>

Denies the run_scenario_matrix command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-run-test-batch`

</td>
<td>

Enables the run_test_batch command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-run-test-batch`

</td>
<td>

Denies the run_test_batch command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-save-endpoint`

</td>
<td>

Enables the save_endpoint command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-save-endpoint`

</td>
<td>

Denies the save_endpoint command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-save-environment`

</td>
<td>

Enables the save_environment command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-save-environment`

</td>
<td>

Denies the save_environment command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-save-example`

</td>
<td>

Enables the save_example command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-save-example`

</td>
<td>

Denies the save_example command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-save-folder`

</td>
<td>

Enables the save_folder command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-save-folder`

</td>
<td>

Denies the save_folder command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-save-global-params`

</td>
<td>

Enables the save_global_params command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-save-global-params`

</td>
<td>

Denies the save_global_params command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-save-global-variables`

</td>
<td>

Enables the save_global_variables command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-save-global-variables`

</td>
<td>

Denies the save_global_variables command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-save-java-folder`

</td>
<td>

Enables the save_java_folder command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-save-java-folder`

</td>
<td>

Denies the save_java_folder command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-save-java-project`

</td>
<td>

Enables the save_java_project command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-save-java-project`

</td>
<td>

Denies the save_java_project command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-save-mock-rule`

</td>
<td>

Enables the save_mock_rule command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-save-mock-rule`

</td>
<td>

Denies the save_mock_rule command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-save-project`

</td>
<td>

Enables the save_project command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-save-project`

</td>
<td>

Denies the save_project command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-save-request-example`

</td>
<td>

Enables the save_request_example command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-save-request-example`

</td>
<td>

Denies the save_request_example command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-save-saved-java-method`

</td>
<td>

Enables the save_saved_java_method command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-save-saved-java-method`

</td>
<td>

Denies the save_saved_java_method command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-save-scenario`

</td>
<td>

Enables the save_scenario command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-save-scenario`

</td>
<td>

Denies the save_scenario command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-save-scenario-folder`

</td>
<td>

Enables the save_scenario_folder command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-save-scenario-folder`

</td>
<td>

Denies the save_scenario_folder command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-save-test-case`

</td>
<td>

Enables the save_test_case command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-save-test-case`

</td>
<td>

Denies the save_test_case command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-save-test-suite`

</td>
<td>

Enables the save_test_suite command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-save-test-suite`

</td>
<td>

Denies the save_test_suite command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-save-text-file`

</td>
<td>

Enables the save_text_file command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-save-text-file`

</td>
<td>

Denies the save_text_file command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-set-active-environment`

</td>
<td>

Enables the set_active_environment command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-set-active-environment`

</td>
<td>

Denies the set_active_environment command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-set-active-project`

</td>
<td>

Enables the set_active_project command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-set-active-project`

</td>
<td>

Denies the set_active_project command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-set-ai-settings`

</td>
<td>

Enables the set_ai_settings command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-set-ai-settings`

</td>
<td>

Denies the set_ai_settings command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-set-data-dir`

</td>
<td>

Enables the set_data_dir command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-set-data-dir`

</td>
<td>

Denies the set_data_dir command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-set-http-proxy`

</td>
<td>

Enables the set_http_proxy command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-set-http-proxy`

</td>
<td>

Denies the set_http_proxy command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-set-http-timeout-ms`

</td>
<td>

Enables the set_http_timeout_ms command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-set-http-timeout-ms`

</td>
<td>

Denies the set_http_timeout_ms command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-set-log-retention-days`

</td>
<td>

Enables the set_log_retention_days command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-set-log-retention-days`

</td>
<td>

Denies the set_log_retention_days command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-set-mcp-enabled`

</td>
<td>

Enables the set_mcp_enabled command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-set-mcp-enabled`

</td>
<td>

Denies the set_mcp_enabled command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-set-mcp-permissions`

</td>
<td>

Enables the set_mcp_permissions command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-set-mcp-permissions`

</td>
<td>

Denies the set_mcp_permissions command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-set-mcp-port`

</td>
<td>

Enables the set_mcp_port command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-set-mcp-port`

</td>
<td>

Denies the set_mcp_port command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-set-mcp-tool-enabled`

</td>
<td>

Enables the set_mcp_tool_enabled command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-set-mcp-tool-enabled`

</td>
<td>

Denies the set_mcp_tool_enabled command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-set-mock-bind`

</td>
<td>

Enables the set_mock_bind command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-set-mock-bind`

</td>
<td>

Denies the set_mock_bind command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-set-scenarios-favorite`

</td>
<td>

Enables the set_scenarios_favorite command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-set-scenarios-favorite`

</td>
<td>

Denies the set_scenarios_favorite command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-set-sensitive-patterns`

</td>
<td>

Enables the set_sensitive_patterns command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-set-sensitive-patterns`

</td>
<td>

Denies the set_sensitive_patterns command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-set-seq-counter`

</td>
<td>

Enables the set_seq_counter command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-set-seq-counter`

</td>
<td>

Denies the set_seq_counter command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-set-test-case-folder`

</td>
<td>

Enables the set_test_case_folder command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-set-test-case-folder`

</td>
<td>

Denies the set_test_case_folder command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-set-test-suite-item-enabled`

</td>
<td>

Enables the set_test_suite_item_enabled command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-set-test-suite-item-enabled`

</td>
<td>

Denies the set_test_suite_item_enabled command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-set-tls-settings`

</td>
<td>

Enables the set_tls_settings command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-set-tls-settings`

</td>
<td>

Denies the set_tls_settings command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-sse-connect`

</td>
<td>

Enables the sse_connect command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-sse-connect`

</td>
<td>

Denies the sse_connect command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-sse-disconnect`

</td>
<td>

Enables the sse_disconnect command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-sse-disconnect`

</td>
<td>

Denies the sse_disconnect command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-sync-import-project`

</td>
<td>

Enables the sync_import_project command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-sync-import-project`

</td>
<td>

Denies the sync_import_project command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-sync-pull-apply`

</td>
<td>

Enables the sync_pull_apply command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-sync-pull-apply`

</td>
<td>

Denies the sync_pull_apply command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-sync-pull-preview`

</td>
<td>

Enables the sync_pull_preview command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-sync-pull-preview`

</td>
<td>

Denies the sync_pull_preview command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-sync-push`

</td>
<td>

Enables the sync_push command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-sync-push`

</td>
<td>

Denies the sync_push command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-sync-remote-create`

</td>
<td>

Enables the sync_remote_create command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-sync-remote-create`

</td>
<td>

Denies the sync_remote_create command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-sync-remote-delete`

</td>
<td>

Enables the sync_remote_delete command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-sync-remote-delete`

</td>
<td>

Denies the sync_remote_delete command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-sync-remote-list`

</td>
<td>

Enables the sync_remote_list command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-sync-remote-list`

</td>
<td>

Denies the sync_remote_list command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-sync-remote-list-projects`

</td>
<td>

Enables the sync_remote_list_projects command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-sync-remote-list-projects`

</td>
<td>

Denies the sync_remote_list_projects command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-test-collection`

</td>
<td>

Enables the test_collection command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-test-collection`

</td>
<td>

Denies the test_collection command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-test-endpoint`

</td>
<td>

Enables the test_endpoint command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-test-endpoint`

</td>
<td>

Denies the test_endpoint command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-test-http-proxy`

</td>
<td>

Enables the test_http_proxy command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-test-http-proxy`

</td>
<td>

Denies the test_http_proxy command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-update-projects-order`

</td>
<td>

Enables the update_projects_order command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-update-projects-order`

</td>
<td>

Denies the update_projects_order command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-update-team`

</td>
<td>

Enables the update_team command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-update-team`

</td>
<td>

Denies the update_team command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-update-test-case-content`

</td>
<td>

Enables the update_test_case_content command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-update-test-case-content`

</td>
<td>

Denies the update_test_case_content command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-update-test-case-meta`

</td>
<td>

Enables the update_test_case_meta command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-update-test-case-meta`

</td>
<td>

Denies the update_test_case_meta command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-update-test-case-status`

</td>
<td>

Enables the update_test_case_status command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-update-test-case-status`

</td>
<td>

Denies the update_test_case_status command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-ws-connect`

</td>
<td>

Enables the ws_connect command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-ws-connect`

</td>
<td>

Denies the ws_connect command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-ws-disconnect`

</td>
<td>

Enables the ws_disconnect command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-ws-disconnect`

</td>
<td>

Denies the ws_disconnect command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:allow-ws-send`

</td>
<td>

Enables the ws_send command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`miyo-tauri:deny-ws-send`

</td>
<td>

Denies the ws_send command without any pre-configured scope.

</td>
</tr>
</table>
