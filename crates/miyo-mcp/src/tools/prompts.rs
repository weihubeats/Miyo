//! MCP Prompts：测试设计、场景编排与失败分析提示模板。

use super::*;

/// Prompt 模板清单（纯文本生成，不读项目数据——无数据泄露面）。
pub(super) fn prompts_list() -> Value {
    json!({
        "prompts": [
            {
                "name": "design-api-tests",
                "description": "为指定接口设计测试用例（正向 / 负向 / 边界值 / 安全性），并可直接创建为 Miyo 测试用例",
                "arguments": [
                    { "name": "endpointId", "description": "接口 UUID（list_endpoints 获取）", "required": true }
                ]
            },
            {
                "name": "author-scenario",
                "description": "编排一个集成测试场景（接口链路 + 变量提取 + 断言），创建后先校验再运行",
                "arguments": [
                    { "name": "goal", "description": "业务目标描述（如「下单后用订单号支付」）", "required": true },
                    { "name": "projectId", "description": "可选，项目 UUID（缺省用当前唯一 / 激活项目）", "required": false }
                ]
            },
            {
                "name": "analyze-failure",
                "description": "分析一次场景运行的失败原因，给出可执行的修复建议",
                "arguments": [
                    { "name": "runId", "description": "运行 UUID（run_scenario / get_run_result 返回）", "required": true }
                ]
            }
        ]
    })
}

/// prompts/get：模板展开为 user 消息。参数缺失 / 未知 prompt → -32602。
pub(super) fn prompts_get(params: &Value) -> Result<Value, String> {
    let name = params["name"].as_str().unwrap_or_default();
    let arg = |k: &str| {
        params["arguments"][k]
            .as_str()
            .unwrap_or_default()
            .trim()
            .to_string()
    };
    let text = match name {
        "design-api-tests" => {
            let endpoint_id = arg("endpointId");
            if endpoint_id.is_empty() {
                return Err("缺少必填参数 endpointId".to_string());
            }
            format!(
                "请为 Miyo 中的接口（endpointId={endpoint_id}）设计测试用例。步骤：\n                 1. 用 get_endpoint 读取接口定义（方法 / 路径 / 参数 / Body 形态）；\n                 2. 用 list_test_cases 查看已有用例，避免重复；\n                 3. 设计覆盖：正向（合法输入 → 预期 2xx 与关键字段断言）、负向（缺参 / 非法值 → 预期 4xx）、边界值（空串 / 超长 / 极值）、安全性（未授权 → 预期 401/403）；\n                 4. 每条用例给出：name、category（正向/负向/边界值/安全性/其他）、request 快照与断言；\n                 5. 与我确认后用 create_test_case 逐条创建（创建是落库操作，未经确认不要执行）。\n                 不要编造接口没有的字段；信息不足先提问。"
            )
        }
        "author-scenario" => {
            let goal = arg("goal");
            if goal.is_empty() {
                return Err("缺少必填参数 goal".to_string());
            }
            let project_id = arg("projectId");
            let project_hint = if project_id.is_empty() {
                "用 list_projects / get_context 确认目标项目".to_string()
            } else {
                format!("目标项目 projectId={project_id}")
            };
            format!(
                "请把以下业务目标编排为 Miyo 集成测试场景：{goal}\n\n                 步骤：\n                 1. {project_hint}；\n                 2. 用 list_endpoints 列出可用接口，选出链路所需的接口并逐个 get_endpoint 了解参数与响应形态；\n                 3. 用 create_scenario 一次创建完整 steps：步骤名用 name 或 stepName（与 get_scenario 回读一致）；每步含内联请求或接口引用、变量提取（extractors）、断言（source/operator，op 与 operator 等价）；前一步提取的值在后续步骤用 {{{{变量名}}}} 引用；同秒可能重复的单号用 {{{{$timestampMs}}}} 而不是 {{{{$timestamp}}}}；需要跨步骤复用同一个动态单号时，在 create_scenario 的 variables 里声明一次（如 merchantOrderNo = ORD_{{{{$timestampMs}}}}），步骤里写 {{{{merchantOrderNo}}}}，不要在每步各写一遍内置变量；\n                 4. 用 preview_scenario 看合并后的最终请求（不发 HTTP，核对 bodySource），再用 validate_scenario 校验。未知 {{{{$...}}}} 会被拒绝；\n                 5. 运行前向我确认目标环境（生产环境必须显式确认）；写操作场景建议开 autoIdempotency。失败后续跑用 run_scenario 的 stepIndices + reuseVariablesFromRunId，不要为此改调 send_endpoint。"
            )
        }
        "analyze-failure" => {
            let run_id = arg("runId");
            if run_id.is_empty() {
                return Err("缺少必填参数 runId".to_string());
            }
            format!(
                "请分析 Miyo 场景运行（runId={run_id}）的失败原因。步骤：\n                 1. 用 get_run_result 获取整体结果（哪几步失败 / cancelled / blocked）；\n                 2. 用 analyze_run_failure 得到规则化归因（错误类型 / 可能原因 / 建议）；\n                 3. 对关键失败步用 get_step_result 核对原始请求与响应（断言 expected vs actual）；\n                 4. 输出：结论（根因推断）+ 证据（具体步骤与字段）+ 可执行修复建议（区分「场景配置问题」与「被测服务问题」）。\n                 analyze_run_failure 的输出是启发式推测，必须用原始响应验证后再下结论。"
            )
        }
        other => return Err(format!("未知 prompt：{other}")),
    };
    Ok(json!({
        "description": "Miyo 标准化工作流模板",
        "messages": [
            { "role": "user", "content": { "type": "text", "text": text } }
        ]
    }))
}

// ---------- 工具调用 ----------
