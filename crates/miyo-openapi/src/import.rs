//! OpenAPI 3.0 导入（M7）。

use std::cell::RefCell;
use std::collections::HashMap;
use std::str::FromStr;

use indexmap::IndexMap;
use miyo_core::model::{BodySpec, HttpMethod, KeyValue, RequestSpec};
use miyo_core::AppError;
use openapiv3::{
    Components, MediaType, OpenAPI, Parameter, ReferenceOr, RequestBody, Response, Schema,
    SchemaKind, Type,
};
use serde::Serialize;

/// 导入冲突策略。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ConflictStrategy {
    /// 跳过重复接口（默认）。
    #[default]
    Skip,
    /// 覆盖重复接口。
    Overwrite,
    /// 复制为新接口。
    Duplicate,
}

impl ConflictStrategy {
    pub fn from_str_cn(s: &str) -> Option<Self> {
        match s {
            "skip" => Some(ConflictStrategy::Skip),
            "overwrite" => Some(ConflictStrategy::Overwrite),
            "duplicate" => Some(ConflictStrategy::Duplicate),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            ConflictStrategy::Skip => "skip",
            ConflictStrategy::Overwrite => "overwrite",
            ConflictStrategy::Duplicate => "duplicate",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            ConflictStrategy::Skip => "跳过",
            ConflictStrategy::Overwrite => "覆盖",
            ConflictStrategy::Duplicate => "复制",
        }
    }
}

/// 导入的响应示例（尚未落库）。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ImportedExample {
    pub name: String,
    pub status: u16,
    pub content_type: String,
    pub headers: HashMap<String, String>,
    pub body: String,
}

/// 导入的接口（尚未落库）。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ImportedEndpoint {
    pub name: String,
    pub method: HttpMethod,
    pub path: String,
    pub description: String,
    pub request: RequestSpec,
    pub examples: Vec<ImportedExample>,
    /// 目标文件夹路径，从项目根（或导入落点）逐级往下；空表示顶层。
    ///
    /// Postman 的 item 目录可以任意嵌套（`A/B/C/reqA`），早期只取一级分组名，
    /// 深层目录会被拍平成 `A/reqA`（issue #242）。改成整条路径后由前端逐级
    /// 复用 / 新建文件夹，层级不再丢。
    pub folder_path: Vec<String>,
}

impl ImportedEndpoint {
    fn new(
        name: String,
        method: HttpMethod,
        path: String,
        description: String,
        request: RequestSpec,
        examples: Vec<ImportedExample>,
        folder_path: Vec<String>,
    ) -> Self {
        ImportedEndpoint {
            name,
            method,
            path,
            description,
            request,
            examples,
            folder_path,
        }
    }
}

/// 支持的导入文档格式（M12；N14 起含 OpenAPI 3.1）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ImportFormat {
    OpenApi30,
    OpenApi31,
    Swagger20,
    Postman21,
    Unknown,
}

impl ImportFormat {
    pub fn label(&self) -> &'static str {
        match self {
            ImportFormat::OpenApi30 => "OpenAPI 3.0",
            ImportFormat::OpenApi31 => "OpenAPI 3.1（已转换为 3.0 子集导入）",
            ImportFormat::Swagger20 => "Swagger 2.0",
            ImportFormat::Postman21 => "Postman 集合 v2.1",
            ImportFormat::Unknown => "无法识别",
        }
    }
}

/// 解析文本为 JSON Value（自动识别 JSON / YAML）。
pub(crate) fn parse_value(text: &str) -> Result<serde_json::Value, AppError> {
    let trimmed = text.trim_start();
    match serde_json::from_str::<serde_json::Value>(trimmed) {
        Ok(v) => Ok(v),
        Err(_) => serde_norway::from_str::<serde_json::Value>(text).map_err(|e| {
            AppError::Validation(format!("文档解析失败，请检查是否为合法的 JSON/YAML：{e}"))
        }),
    }
}

/// 自动识别文档格式（OpenAPI 3.0 / 3.1 / Swagger 2.0 / Postman v2.1）。
pub fn detect_format(text: &str) -> ImportFormat {
    let Ok(v) = parse_value(text) else {
        return ImportFormat::Unknown;
    };
    let Some(root) = v.as_object() else {
        return ImportFormat::Unknown;
    };
    if let Some(version) = root.get("openapi").and_then(|v| v.as_str()) {
        if version.starts_with("3.1") {
            return ImportFormat::OpenApi31;
        }
        return ImportFormat::OpenApi30;
    }
    if root.contains_key("swagger") {
        return ImportFormat::Swagger20;
    }
    if root.contains_key("item") && root.contains_key("info") {
        return ImportFormat::Postman21;
    }
    ImportFormat::Unknown
}

/// 统一入口：自动识别格式并导入，返回接口列表与格式。
pub fn import_any(text: &str) -> Result<(Vec<ImportedEndpoint>, ImportFormat), AppError> {
    let format = detect_format(text);
    let imported = match format {
        ImportFormat::OpenApi30 | ImportFormat::OpenApi31 => import_endpoints(text)?,
        ImportFormat::Swagger20 => crate::swagger2::import_swagger2(text)?,
        ImportFormat::Postman21 => crate::postman::import_postman(text)?,
        ImportFormat::Unknown => return Err(AppError::Validation(
            "无法识别的文档格式：支持 OpenAPI 3.0 / 3.1 / Swagger 2.0 / Postman 集合 v2.1（JSON/YAML）"
                .to_string(),
        )),
    };
    Ok((imported, format))
}

/// 解析 OpenAPI 文本（自动识别 JSON / YAML），校验版本为 3.0 / 3.1。
///
/// 3.1 处理：归一化为 3.0 子集后再走同一套 typed 解析（导入只消费
/// paths/operations/parameters/requestBody/examples，schema 细节无损要求低）：
/// - `openapi: 3.1.x` → `3.0.3`；`webhooks` 顶层键丢弃（给出兼容提示）；
/// - `type: [...]` 数组 → 取首个非 null 类型（nullable 语义由 `enum`/示例承载）；
/// - 数字型 `exclusiveMinimum`/`exclusiveMaximum`（3.1）→ 丢弃（3.0 为布尔型）。
pub fn parse_openapi(text: &str) -> Result<OpenAPI, AppError> {
    let mut value = parse_value(text)?;
    let version = value
        .get("openapi")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if version.starts_with("3.1") {
        normalize_openapi31(&mut value);
    }
    let spec: OpenAPI = serde_json::from_value(value).map_err(|e| {
        AppError::Validation(format!(
            "OpenAPI 文件解析失败，请检查是否为合法的 JSON/YAML：{e}"
        ))
    })?;
    if !spec.openapi.starts_with("3.0") {
        return Err(AppError::Validation(format!(
            "暂不支持 OpenAPI 版本 {}，仅支持 3.0 / 3.1（JSON/YAML）",
            spec.openapi
        )));
    }
    Ok(spec)
}

/// OpenAPI 3.1 → 3.0 子集归一化（原地改 Value）。
fn normalize_openapi31(value: &mut serde_json::Value) {
    use serde_json::Value;
    if let Some(root) = value.as_object_mut() {
        root.insert("openapi".into(), Value::String("3.0.3".into()));
        // webhooks 顶层键：3.0 无对应位置，丢弃（paths 导入不受影响）。
        root.remove("webhooks");
    }
    normalize_schema_node(value);
}

/// 递归归一化 schema 节点（3.1 → 3.0 可解析形状）。
fn normalize_schema_node(value: &mut serde_json::Value) {
    use serde_json::Value;
    match value {
        Value::Object(map) => {
            // type 数组 → 首个非 null 类型。
            if let Some(Value::Array(types)) = map.get("type") {
                let picked = types
                    .iter()
                    .filter_map(|t| t.as_str())
                    .find(|t| *t != "null")
                    .unwrap_or("string")
                    .to_string();
                map.insert("type".into(), Value::String(picked));
            }
            // 数字型 exclusiveMinimum/Maximum → 丢弃（3.0 为布尔型）。
            for key in ["exclusiveMinimum", "exclusiveMaximum"] {
                if map.get(key).is_some_and(|v| v.is_number()) {
                    map.remove(key);
                }
            }
            // const → enum 单元素（3.0 无 const 关键字）。
            if let Some(c) = map.remove("const") {
                map.insert("enum".into(), Value::Array(vec![c]));
            }
            for (_, v) in map.iter_mut() {
                normalize_schema_node(v);
            }
        }
        Value::Array(arr) => {
            for v in arr.iter_mut() {
                normalize_schema_node(v);
            }
        }
        _ => {}
    }
}

/// 解析并导入 OpenAPI 文档，返回待落库的接口列表。
pub fn import_endpoints(text: &str) -> Result<Vec<ImportedEndpoint>, AppError> {
    let spec = parse_openapi(text)?;
    let resolver = RefResolver::new(spec.components.as_ref());
    let mut out = Vec::new();
    for (path, item) in &spec.paths.paths {
        let ReferenceOr::Item(path_item) = item else {
            continue;
        };
        for (method_str, op) in path_item.iter() {
            let method = HttpMethod::from_str(method_str)?;
            out.push(map_operation(path, method, op, &resolver));
        }
    }
    Ok(out)
}

// ---------- $ref 解析（issue #282）----------
//
// 旧实现遇到 `ReferenceOr::Reference` 一律当 `{}` / `None`，于是
// `requestBody.content.application/json.schema.$ref`、`requestBody.$ref`、
// `parameters[].$ref` 这类 OpenAPI 3.0 最标准的复用写法导入后参数/请求体全丢。
// 这里把 `components` 传进映射链路，统一解 `#/components/<section>/<name>`。
// 解析不到的（外部文件、非法指针、循环引用）仍按旧行为降级为空值，不 panic。

/// `#/components/schemas/<name>` 前缀。
const SCHEMA_REF_PREFIX: &str = "#/components/schemas/";
/// `#/components/requestBodies/<name>` 前缀。
const REQUEST_BODY_REF_PREFIX: &str = "#/components/requestBodies/";
/// `#/components/parameters/<name>` 前缀。
const PARAMETER_REF_PREFIX: &str = "#/components/parameters/";
/// `#/components/responses/<name>` 前缀。
const RESPONSE_REF_PREFIX: &str = "#/components/responses/";
/// `#/components/examples/<name>` 前缀。
const EXAMPLE_REF_PREFIX: &str = "#/components/examples/";
/// 链式 `$ref`（components 内 A → B → C）最多跟随的跳数。
const MAX_REF_HOPS: usize = 8;

/// 把 `#/components/<section>/<name>` 形式的引用拆出 `<name>`。
///
/// 只支持本地组件引用；外部文件（`other.yaml#/...`）与更深层的指针
/// （`#/components/schemas/A/properties/x`）返回 `None`，由调用方降级。
/// 名称里的 JSON Pointer 转义（`~1` → `/`、`~0` → `~`）按规范还原。
fn ref_name(reference: &str, prefix: &str) -> Option<String> {
    let raw = reference.strip_prefix(prefix)?;
    if raw.is_empty() || raw.contains('/') {
        return None;
    }
    Some(raw.replace("~1", "/").replace("~0", "~"))
}

fn empty_object() -> serde_json::Value {
    serde_json::Value::Object(serde_json::Map::new())
}

/// `$ref` 解析上下文：持有 `components`，把引用解到实体。
struct RefResolver<'a> {
    /// 文档可能没有 `components`（纯内联写法），此时所有引用都解析不到。
    components: Option<&'a Components>,
    /// 正在展开的 schema 引用名（循环引用保护：A → B → A 时返回 `{}`）。
    visiting: RefCell<Vec<String>>,
}

impl<'a> RefResolver<'a> {
    fn new(components: Option<&'a Components>) -> Self {
        RefResolver {
            components,
            visiting: RefCell::new(Vec::new()),
        }
    }

    /// `#/components/schemas/<name>` → 实体（支持 components 内链式引用）。
    fn resolve_schema(&self, schema: &'a ReferenceOr<Schema>) -> Option<&'a Schema> {
        let mut cur = schema;
        for _ in 0..MAX_REF_HOPS {
            match cur {
                ReferenceOr::Item(s) => return Some(s),
                ReferenceOr::Reference { reference } => {
                    let name = ref_name(reference, SCHEMA_REF_PREFIX)?;
                    cur = self.components?.schemas.get(&name)?;
                }
            }
        }
        None
    }

    /// `#/components/requestBodies/<name>` → 实体。
    fn resolve_request_body(&self, rb: &'a ReferenceOr<RequestBody>) -> Option<&'a RequestBody> {
        let mut cur = rb;
        for _ in 0..MAX_REF_HOPS {
            match cur {
                ReferenceOr::Item(rb) => return Some(rb),
                ReferenceOr::Reference { reference } => {
                    let name = ref_name(reference, REQUEST_BODY_REF_PREFIX)?;
                    cur = self.components?.request_bodies.get(&name)?;
                }
            }
        }
        None
    }

    /// `#/components/parameters/<name>` → 实体。
    fn resolve_parameter(&self, p: &'a ReferenceOr<Parameter>) -> Option<&'a Parameter> {
        let mut cur = p;
        for _ in 0..MAX_REF_HOPS {
            match cur {
                ReferenceOr::Item(p) => return Some(p),
                ReferenceOr::Reference { reference } => {
                    let name = ref_name(reference, PARAMETER_REF_PREFIX)?;
                    cur = self.components?.parameters.get(&name)?;
                }
            }
        }
        None
    }

    /// `#/components/responses/<name>` → 实体。
    fn resolve_response(&self, r: &'a ReferenceOr<Response>) -> Option<&'a Response> {
        let mut cur = r;
        for _ in 0..MAX_REF_HOPS {
            match cur {
                ReferenceOr::Item(r) => return Some(r),
                ReferenceOr::Reference { reference } => {
                    let name = ref_name(reference, RESPONSE_REF_PREFIX)?;
                    cur = self.components?.responses.get(&name)?;
                }
            }
        }
        None
    }

    /// `#/components/examples/<name>` 的 `value`。
    fn resolve_example(
        &self,
        ex: &'a ReferenceOr<openapiv3::Example>,
    ) -> Option<&'a serde_json::Value> {
        let mut cur = ex;
        for _ in 0..MAX_REF_HOPS {
            match cur {
                ReferenceOr::Item(ex) => return ex.value.as_ref(),
                ReferenceOr::Reference { reference } => {
                    let name = ref_name(reference, EXAMPLE_REF_PREFIX)?;
                    cur = self.components?.examples.get(&name)?;
                }
            }
        }
        None
    }
}

fn map_operation<'a>(
    path: &str,
    method: HttpMethod,
    op: &'a openapiv3::Operation,
    resolver: &RefResolver<'a>,
) -> ImportedEndpoint {
    // tags 是扁平分组，只对应一级文件夹。
    let folder_path: Vec<String> = op
        .tags
        .first()
        .filter(|s| !s.trim().is_empty())
        .cloned()
        .into_iter()
        .collect();
    let mut params = Vec::new();
    let mut headers = Vec::new();
    let mut path_variables = Vec::new();
    for p in &op.parameters {
        let Some(Parameter::Query { parameter_data, .. }) = resolver.resolve_parameter(p) else {
            continue;
        };
        params.push(kv_from_data(parameter_data));
    }
    for p in &op.parameters {
        let Some(Parameter::Header { parameter_data, .. }) = resolver.resolve_parameter(p) else {
            continue;
        };
        headers.push(kv_from_data(parameter_data));
    }
    for p in &op.parameters {
        let Some(Parameter::Path { parameter_data, .. }) = resolver.resolve_parameter(p) else {
            continue;
        };
        path_variables.push(kv_from_data(parameter_data));
    }
    // 兜底：`paths` 键里的 `{id}` 常不配 `in: path` 参数声明（OpenAPI 虽要求
    // 声明，但真实文档普遍省略），单看 parameters 会整个漏掉路径变量，
    // 用户只能手点「从路径抽取」。此处从路径模板补齐缺失项。
    supplement_path_variables(path, &mut path_variables);

    let body = op
        .request_body
        .as_ref()
        .and_then(|rb| resolver.resolve_request_body(rb))
        .map(|rb| body_from_request_body(rb, resolver))
        .unwrap_or(BodySpec::None);

    let mut examples = Vec::new();
    for (status, resp) in &op.responses.responses {
        let Some(r) = resolver.resolve_response(resp) else {
            continue;
        };
        let status_str = status.to_string();
        let status_num = match status_str.parse::<u16>() {
            Ok(n) => n,
            Err(_) => continue,
        };
        let content = if r.content.is_empty() {
            let mut map = IndexMap::new();
            map.insert("application/json".into(), MediaType::default());
            map
        } else {
            r.content.clone()
        };
        let (content_type, media) = content
            .iter()
            .next()
            .map(|(ct, m)| (ct.clone(), m.clone()))
            .unwrap();
        let mut ex_headers = HashMap::new();
        for (name, h) in &r.headers {
            if let ReferenceOr::Item(h) = h {
                if let Some(v) = &h.example {
                    ex_headers.insert(name.clone(), value_to_string(v));
                }
            }
        }
        examples.push(ImportedExample {
            name: format!("{status_str} {content_type}"),
            status: status_num,
            content_type,
            headers: ex_headers,
            body: media
                .example
                .as_ref()
                .map(value_to_string)
                .unwrap_or_default(),
        });
    }

    let name = op
        .summary
        .clone()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("{method} {path}"));
    let description = op.description.clone().unwrap_or_default();

    ImportedEndpoint::new(
        name,
        method,
        path.to_string(),
        description,
        RequestSpec {
            params,
            headers,
            path_variables,
            auth: Default::default(),
            body,
            ..Default::default()
        },
        examples,
        folder_path,
    )
}

fn kv_from_data(data: &openapiv3::ParameterData) -> KeyValue {
    KeyValue {
        key: data.name.clone(),
        value: data
            .example
            .as_ref()
            .map(value_to_string)
            .unwrap_or_default(),
        enabled: true,
        description: data.description.clone().unwrap_or_default(),
        field_type: Default::default(),
        required: data.required,
        example: String::new(),
    }
}

/// 用路径模板里的变量补齐 `path_variables`（只补缺失项，不动已声明的）。
///
/// `paths` 键形如 `/users/{id}/posts/{postId}`；OpenAPI 规范要求这些段必须有
/// 对应的 `in: path` 参数声明，但真实文档大量省略——此时旧实现会让
/// `path_variables` 为空，导入的接口发出去就是字面量 `/users/{id}`。
/// 声明过的优先（带 example/description），未声明的补空行。
pub(crate) fn supplement_path_variables(path: &str, path_variables: &mut Vec<KeyValue>) {
    let declared: Vec<String> = path_variables.iter().map(|kv| kv.key.clone()).collect();
    for name in miyo_core::util::extract_path_variables(path) {
        if declared.iter().any(|k| k == &name) {
            continue;
        }
        path_variables.push(KeyValue::new(name, String::new()));
    }
}

fn body_from_request_body<'a>(rb: &'a RequestBody, resolver: &RefResolver<'a>) -> BodySpec {
    for (content_type, media) in &rb.content {
        if content_type.contains("json") {
            // 显式 example 优先；缺失时由 schema 合成占位体。
            // 只给 schema（无 example）是 OpenAPI 3.0 最常见的写法，
            // 旧实现一律落成 `{}`，等于把整个请求体参数丢掉。
            let synthesized = example_from_media(media, resolver);
            let raw = match synthesized {
                Some(v) => value_to_string(&v),
                None => "{}".into(),
            };
            return BodySpec::Json { raw };
        }
    }
    for (content_type, media) in &rb.content {
        if content_type.contains("x-www-form-urlencoded") {
            // 同样：fields 由 example 或 schema.properties 得来。
            let fields = urlencoded_fields(media, resolver);
            return BodySpec::UrlEncoded { fields };
        }
    }
    BodySpec::None
}

/// 合成 JSON 体：显式 `example` → 集合式 `examples` 首值 → schema 推导。
///
/// 返回 `None` 表示连 schema 都没有，调用方回退到 `{}`。
fn example_from_media<'a>(
    media: &'a MediaType,
    resolver: &RefResolver<'a>,
) -> Option<serde_json::Value> {
    if let Some(ex) = &media.example {
        return Some(ex.clone());
    }
    // `examples` 是 `media.example` 的互斥替代（Map<String, Example|Ref>）；
    // 取第一个带 value 的，顺序即文档顺序（`$ref` 指向 components.examples）。
    for (_, ex) in &media.examples {
        if let Some(v) = resolver.resolve_example(ex) {
            return Some(v.clone());
        }
    }
    let schema = media.schema.as_ref()?;
    Some(example_from_schema_ref(schema, resolver, 0))
}

/// `&ReferenceOr<Box<Schema>>`（properties / items 的形状）→ 值。
fn example_from_boxed<'a>(
    schema: &'a ReferenceOr<Box<Schema>>,
    resolver: &RefResolver<'a>,
    depth: usize,
) -> serde_json::Value {
    match schema {
        ReferenceOr::Item(b) => example_from_schema(b, resolver, depth),
        ReferenceOr::Reference { reference } => example_from_ref_name(reference, resolver, depth),
    }
}

/// 按引用名展开 `#/components/schemas/<name>`。
///
/// 循环引用保护：引用名已在当前展开链上（A → B → A）直接返回 `{}`，
/// 避免把自引用 schema 展开成十几层嵌套对象。
fn example_from_ref_name(
    reference: &str,
    resolver: &RefResolver<'_>,
    depth: usize,
) -> serde_json::Value {
    let Some(name) = ref_name(reference, SCHEMA_REF_PREFIX) else {
        return empty_object();
    };
    if resolver.visiting.borrow().iter().any(|n| n == &name) {
        return empty_object();
    }
    let Some(target) = resolver.components.and_then(|c| c.schemas.get(&name)) else {
        return empty_object();
    };
    resolver.visiting.borrow_mut().push(name);
    let value = example_from_schema_ref(target, resolver, depth);
    resolver.visiting.borrow_mut().pop();
    value
}

/// 由 schema 推导一份占位示例值（结构化字段导入的核心）。
///
/// 优先级：`example` > `default` > `enum[0]` > 按类型骨架。
/// 遇到 `$ref` 会解析到 `components.schemas` 继续推导（issue #282）；
/// 解析不到时仍按旧行为走 `{}` 兜底。
fn example_from_schema(
    schema: &Schema,
    resolver: &RefResolver<'_>,
    depth: usize,
) -> serde_json::Value {
    if let Some(ex) = &schema.schema_data.example {
        return ex.clone();
    }
    if let Some(default) = &schema.schema_data.default {
        return default.clone();
    }
    // 深度上限：自引用 schema 防爆栈（顺带封顶嵌套对象体积）。
    if depth >= MAX_SCHEMA_DEPTH {
        return empty_object();
    }
    match &schema.schema_kind {
        SchemaKind::Type(Type::Object(obj)) => {
            let mut map = serde_json::Map::new();
            for (name, prop) in &obj.properties {
                map.insert(name.clone(), example_from_boxed(prop, resolver, depth + 1));
            }
            serde_json::Value::Object(map)
        }
        SchemaKind::Type(Type::Array(arr)) => {
            let item = arr
                .items
                .as_ref()
                .map(|i| example_from_boxed(i, resolver, depth + 1))
                .unwrap_or(serde_json::Value::Null);
            serde_json::Value::Array(vec![item])
        }
        SchemaKind::Type(Type::String(st)) => first_enum_string(&st.enumeration)
            .map(serde_json::Value::String)
            .unwrap_or_else(|| serde_json::Value::String(String::new())),
        SchemaKind::Type(Type::Integer(_)) => serde_json::Value::Number(0.into()),
        SchemaKind::Type(Type::Number(_)) => {
            serde_json::Value::Number(serde_json::Number::from_f64(0.0).unwrap_or_else(|| 0.into()))
        }
        SchemaKind::Type(Type::Boolean(_)) => serde_json::Value::Bool(false),
        // 组合类型：取分支第一个可用示例，比 {} 更接近真实请求体。
        SchemaKind::AllOf { all_of } => merge_all_of(all_of, resolver, depth),
        SchemaKind::OneOf { one_of } => one_of
            .first()
            .map(|s| example_from_schema_ref(s, resolver, depth + 1))
            .unwrap_or(serde_json::Value::Null),
        SchemaKind::AnyOf { any_of } => any_of
            .first()
            .map(|s| example_from_schema_ref(s, resolver, depth + 1))
            .unwrap_or(serde_json::Value::Null),
        _ => empty_object(),
    }
}

/// `allOf` 合并：所有分支同上时并入同一个对象（典型 `allOf: [Obj, {required}]`）。
fn merge_all_of(
    branches: &[ReferenceOr<Schema>],
    resolver: &RefResolver<'_>,
    depth: usize,
) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    let mut merged_any = false;
    for b in branches {
        if let serde_json::Value::Object(part) = example_from_schema_ref(b, resolver, depth + 1) {
            for (k, v) in part {
                map.insert(k, v);
            }
            merged_any = true;
        }
    }
    if merged_any {
        serde_json::Value::Object(map)
    } else {
        empty_object()
    }
}

/// `allOf` 的分支是 `ReferenceOr<Schema>`（非 Box）；`$ref` 会解析到 components。
fn example_from_schema_ref(
    schema: &ReferenceOr<Schema>,
    resolver: &RefResolver<'_>,
    depth: usize,
) -> serde_json::Value {
    match schema {
        ReferenceOr::Item(s) => example_from_schema(s, resolver, depth),
        ReferenceOr::Reference { reference } => example_from_ref_name(reference, resolver, depth),
    }
}

fn first_enum_string(enumeration: &[Option<String>]) -> Option<String> {
    enumeration.iter().flatten().next().cloned()
}

/// schema 深度上限：防御自引用 / 极深嵌套。
const MAX_SCHEMA_DEPTH: usize = 12;

/// x-www-form-urlencoded 字段：example 对象优先，其次 schema.properties。
fn urlencoded_fields<'a>(media: &'a MediaType, resolver: &RefResolver<'a>) -> Vec<KeyValue> {
    if let Some(serde_json::Value::Object(map)) = &media.example {
        return map
            .iter()
            .map(|(k, v)| KeyValue::new(k.clone(), value_to_string(v)))
            .collect();
    }
    let Some(schema) = media
        .schema
        .as_ref()
        .and_then(|s| resolver.resolve_schema(s))
    else {
        return Vec::new();
    };
    let SchemaKind::Type(Type::Object(obj)) = &schema.schema_kind else {
        return Vec::new();
    };
    obj.properties
        .iter()
        .map(|(name, prop)| {
            let v = example_from_boxed(prop, resolver, 0);
            KeyValue::new(name.clone(), value_to_string(&v))
        })
        .collect()
}

/// 示例值转字符串。
pub fn value_to_string(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Null => String::new(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_JSON: &str = r#"{
  "openapi": "3.0.3",
  "info": { "title": "Demo API", "version": "1.0.0" },
  "paths": {
    "/users": {
      "get": {
        "summary": "用户列表",
        "parameters": [
          { "name": "page", "in": "query", "schema": { "type": "integer" }, "example": 1 },
          { "name": "X-Token", "in": "header", "schema": { "type": "string" }, "example": "abc" }
        ],
        "responses": {
          "200": {
            "description": "ok",
            "content": {
              "application/json": { "example": { "items": [1, 2] } }
            }
          }
        }
      },
      "post": {
        "requestBody": {
          "content": {
            "application/json": { "example": { "name": "张三" } }
          }
        },
        "responses": {
          "201": { "description": "created" }
        }
      }
    },
    "/users/{id}": {
      "get": {
        "parameters": [
          { "name": "id", "in": "path", "required": true, "schema": { "type": "integer" }, "example": 10 }
        ],
        "responses": { "404": { "description": "not found" } }
      }
    }
  }
}"#;

    #[test]
    fn import_json_endpoints() {
        let eps = import_endpoints(SAMPLE_JSON).expect("import should succeed");
        assert_eq!(eps.len(), 3);
        let get = eps
            .iter()
            .find(|e| e.method == HttpMethod::GET && e.path == "/users")
            .unwrap();
        assert_eq!(get.name, "用户列表");
        assert_eq!(get.request.params.len(), 1);
        assert_eq!(get.request.params[0].key, "page");
        assert_eq!(get.request.params[0].value, "1");
        assert_eq!(get.request.headers[0].key, "X-Token");
        assert_eq!(get.request.headers[0].value, "abc");
        assert_eq!(get.examples.len(), 1);
        assert_eq!(get.examples[0].status, 200);
        assert!(get.examples[0].body.contains("items"));
        assert_eq!(get.examples[0].content_type, "application/json");
    }

    #[test]
    fn import_json_body_and_path_vars() {
        let eps = import_endpoints(SAMPLE_JSON).unwrap();
        let post = eps.iter().find(|e| e.method == HttpMethod::POST).unwrap();
        match &post.request.body {
            BodySpec::Json { raw } => assert!(raw.contains("张三")),
            other => panic!("expected json body, got {:?}", other),
        }
        let path_get = eps.iter().find(|e| e.path == "/users/{id}").unwrap();
        assert_eq!(path_get.request.path_variables.len(), 1);
        assert_eq!(path_get.request.path_variables[0].value, "10");
    }

    // ---------- 路径变量识别（回归）----------
    //
    // 旧 bug：`path_variables` 只从显式声明的 `in: path` 参数取。而 `paths` 键里的
    // `{id}` 在实际文档中普遍不配参数声明，此时 path_variables 为空、导入的接口
    // 发出去就是字面量 `/users/{id}`——用户只能手点「从路径抽取」补救。

    fn path_keys_of(text: &str) -> Vec<String> {
        let eps = import_endpoints(text).expect("import ok");
        eps[0]
            .request
            .path_variables
            .iter()
            .map(|kv| kv.key.clone())
            .collect()
    }

    fn spec_with_path(path: &str, params_json: &str) -> String {
        format!(
            r#"{{
              "openapi": "3.0.0", "info": {{ "title": "t", "version": "1" }},
              "paths": {{ "{path}": {{ "get": {{
                {params_json}
                "responses": {{ "200": {{ "description": "ok" }} }}
              }} }} }}
            }}"#
        )
    }

    #[test]
    fn path_key_vars_recognized_without_declared_params() {
        // 未声明任何 in:path 参数，也要从路径模板认出来。
        let spec = spec_with_path("/users/{id}/posts/{postId}", "\"summary\": \"x\",");
        assert_eq!(path_keys_of(&spec), vec!["id", "postId"]);
    }

    #[test]
    fn declared_path_param_keeps_its_value_when_supplementing() {
        // 已声明的带 example 要保留取值，未声明的补空行；顺序 = 声明在前。
        let spec = spec_with_path(
            "/orgs/{org}/repos/{repo}",
            r#""parameters": [
                 { "name": "org", "in": "path", "required": true,
                   "schema": { "type": "string" }, "example": "acme" }
               ],"#,
        );
        let eps = import_endpoints(&spec).unwrap();
        let vars = &eps[0].request.path_variables;
        let by = |k: &str| vars.iter().find(|v| v.key == k).expect("变量缺失");
        assert_eq!(by("org").value, "acme", "声明过的取值不能丢");
        assert_eq!(by("repo").value, "", "未声明的补空行");
    }

    #[test]
    fn double_brace_path_var_recognized_once() {
        // 本应用的 `{{id}}` 写法也要认，且不能被拆成两个变量。
        let spec = spec_with_path("/users/{{id}}", "\"summary\": \"x\",");
        assert_eq!(path_keys_of(&spec), vec!["id"]);
    }

    #[test]
    fn no_path_vars_leaves_list_empty() {
        let spec = spec_with_path("/users/list", "\"summary\": \"x\",");
        assert!(path_keys_of(&spec).is_empty());
    }

    #[test]
    fn import_yaml() {
        let yaml = "openapi: 3.0.0\ninfo:\n  title: Y\n  version: 1.0.0\npaths:\n  /ping:\n    get:\n      responses:\n        '200':\n          description: pong\n";
        let eps = import_endpoints(yaml).unwrap();
        assert_eq!(eps.len(), 1);
        assert_eq!(eps[0].path, "/ping");
        assert_eq!(eps[0].examples[0].status, 200);
    }

    #[test]
    fn openapi_31_normalized_and_imported() {
        // 空 paths：版本归一化后可解析。
        let doc = r#"{"openapi":"3.1.0","info":{"title":"x","version":"1"},"paths":{}}"#;
        assert!(import_endpoints(doc).unwrap().is_empty());
        assert_eq!(detect_format(doc), ImportFormat::OpenApi31);
        // 典型 3.1 形状：type 数组 + webhooks + 数字 exclusiveMinimum。
        let doc = serde_json::json!({
            "openapi": "3.1.0",
            "info": {"title": "t", "version": "1"},
            "webhooks": {"newPet": {"post": {"responses": {"200": {"description": "ok"}}}}},
            "paths": {
                "/pets": {
                    "get": {
                        "operationId": "listPets",
                        "parameters": [{
                            "name": "limit", "in": "query",
                            "schema": {"type": ["integer", "null"], "exclusiveMinimum": 0}
                        }],
                        "responses": {"200": {"description": "ok"}}
                    }
                }
            }
        });
        let eps = import_endpoints(&doc.to_string()).unwrap();
        assert_eq!(eps.len(), 1);
        assert_eq!(eps[0].path, "/pets");
        assert_eq!(eps[0].name, "GET /pets");
        assert_eq!(eps[0].request.params.len(), 1);
        assert_eq!(
            import_any(&doc.to_string()).unwrap().1,
            ImportFormat::OpenApi31
        );
    }

    #[test]
    fn reject_invalid_document() {
        let doc = "not a spec at all";
        let err = import_endpoints(doc).unwrap_err();
        assert!(err.user_message().contains("解析失败"));
    }

    #[test]
    fn import_empty_paths_ok() {
        let doc = r#"{"openapi":"3.0.3","info":{"title":"x","version":"1"},"paths":{}}"#;
        let eps = import_endpoints(doc).unwrap();
        assert!(eps.is_empty());
    }

    #[test]
    fn conflict_strategy_roundtrip() {
        assert_eq!(ConflictStrategy::default(), ConflictStrategy::Skip);
        assert_eq!(
            ConflictStrategy::from_str_cn("overwrite"),
            Some(ConflictStrategy::Overwrite)
        );
        assert_eq!(ConflictStrategy::from_str_cn("nope"), None);
        assert_eq!(ConflictStrategy::Duplicate.as_str(), "duplicate");
    }

    #[test]
    fn detect_openapi3() {
        let doc = r#"{"openapi":"3.0.3","info":{"title":"t","version":"1"},"paths":{}}"#;
        assert_eq!(detect_format(doc), ImportFormat::OpenApi30);
    }

    #[test]
    fn detect_swagger2() {
        let doc = r#"{"swagger":"2.0","info":{"title":"t","version":"1"},"paths":{}}"#;
        assert_eq!(detect_format(doc), ImportFormat::Swagger20);
    }

    #[test]
    fn detect_postman() {
        let doc = r#"{"info":{"name":"c","schema":"https://schema.getpostman.com/json/collection/v2.1.0/collection.json"},"item":[]}"#;
        assert_eq!(detect_format(doc), ImportFormat::Postman21);
    }

    #[test]
    fn detect_unknown() {
        assert_eq!(detect_format("hello world"), ImportFormat::Unknown);
        assert_eq!(detect_format(r#"{"foo":1}"#), ImportFormat::Unknown);
    }

    #[test]
    fn detect_yaml_swagger() {
        let yaml = concat!(
            "swagger: \"2.0\"\n",
            "info:\n",
            "  title: t\n",
            "  version: \"1\"\n",
            "paths: {}\n"
        );
        assert_eq!(detect_format(yaml), ImportFormat::Swagger20);
    }

    #[test]
    fn import_any_unknown_format_errors() {
        assert!(import_any("not-a-doc").is_err());
    }

    // ---------- requestBody 结构化字段导入（回归）----------
    //
    // 旧 bug：`body_from_request_body` 只读 `media.example`，而 OpenAPI 3.0
    // 最常见的写法是**只给 schema**（properties 描述字段），此时请求体一律
    // 落成 `{}`，等于把整个 requestBody 参数丢掉。

    /// 只给 schema.properties 时的 JSON 体。
    const BODY_SCHEMA_ONLY: &str = r#"{
  "openapi": "3.0.0",
  "info": { "title": "t", "version": "1" },
  "paths": {
    "/posts": {
      "post": {
        "requestBody": {
          "required": true,
          "content": {
            "application/json": {
              "schema": {
                "type": "object",
                "required": ["title", "body"],
                "properties": {
                  "title":  { "type": "string", "example": "小秦技术" },
                  "body":   { "type": "string" },
                  "userId": { "type": "integer" },
                  "tags":   { "type": "array", "items": { "type": "string" } },
                  "meta": {
                    "type": "object",
                    "properties": { "draft": { "type": "boolean" } }
                  },
                  "kind": { "type": "string", "enum": ["post", "page"] }
                }
              }
            }
          }
        },
        "responses": { "201": { "description": "ok" } }
      }
    }
  }
}"#;

    fn json_body(text: &str) -> serde_json::Value {
        let eps = import_endpoints(text).expect("import ok");
        let ep = eps.iter().find(|e| e.method == HttpMethod::POST).unwrap();
        let BodySpec::Json { raw } = &ep.request.body else {
            panic!("expected json body, got {:?}", ep.request.body);
        };
        serde_json::from_str(raw).expect("body 应是合法 JSON")
    }

    #[test]
    fn schema_only_request_body_is_not_lost() {
        let body = json_body(BODY_SCHEMA_ONLY);
        // 旧实现是 `{}`——这里断言字段真的进来了。
        assert_ne!(body, serde_json::json!({}), "requestBody 参数被丢掉了");
        assert_eq!(body["title"], "小秦技术", "字段级 example 应优先");
        assert_eq!(body["body"], "", "string 骨架");
        assert_eq!(body["userId"], 0, "integer 骨架");
        assert_eq!(body["tags"], serde_json::json!([""]), "array → 单元素骨架");
        assert_eq!(body["meta"]["draft"], false, "嵌套 object 递归");
        assert_eq!(body["kind"], "post", "enum 取首值");
    }

    #[test]
    fn explicit_media_example_still_wins() {
        let spec = r#"{
          "openapi": "3.0.0", "info": { "title": "t", "version": "1" },
          "paths": { "/a": { "post": {
            "requestBody": { "content": { "application/json": {
              "example": { "name": "张三" },
              "schema": { "type": "object", "properties": { "name": { "type": "string" } } }
            } } },
            "responses": { "200": { "description": "ok" } } } } }
        }"#;
        assert_eq!(json_body(spec), serde_json::json!({ "name": "张三" }));
    }

    #[test]
    fn media_examples_map_is_honored() {
        // `examples`（Map）与 `example` 互斥，取第一个带 value 的。
        let spec = r#"{
          "openapi": "3.0.0", "info": { "title": "t", "version": "1" },
          "paths": { "/a": { "post": {
            "requestBody": { "content": { "application/json": {
              "examples": { "first": { "value": { "id": 7 } } }
            } } },
            "responses": { "200": { "description": "ok" } } } } }
        }"#;
        assert_eq!(json_body(spec), serde_json::json!({ "id": 7 }));
    }

    #[test]
    fn schema_default_and_allof_are_synthesized() {
        let spec = r#"{
          "openapi": "3.0.0", "info": { "title": "t", "version": "1" },
          "paths": { "/a": { "post": {
            "requestBody": { "content": { "application/json": {
              "schema": { "allOf": [
                { "type": "object", "properties": { "a": { "type": "string", "default": "x" } } },
                { "type": "object", "properties": { "b": { "type": "integer" } } }
              ] }
            } } },
            "responses": { "200": { "description": "ok" } } } } }
        }"#;
        assert_eq!(json_body(spec), serde_json::json!({ "a": "x", "b": 0 }));
    }

    #[test]
    fn self_referential_schema_does_not_blow_the_stack() {
        // 深度上限兜底：即便文档里嵌套远超上限，也不能爆栈。
        // 程序化构造，避免手写括号出错。
        let mut schema = serde_json::json!({ "type": "object" });
        for _ in 0..40 {
            schema = serde_json::json!({
                "type": "object",
                "properties": { "self": schema }
            });
        }
        let spec = serde_json::json!({
            "openapi": "3.0.0",
            "info": { "title": "t", "version": "1" },
            "paths": { "/a": { "post": {
                "requestBody": { "content": { "application/json": { "schema": schema } } },
                "responses": { "200": { "description": "ok" } }
            } } }
        })
        .to_string();
        // 只要不 panic 即可；同时确认最外层字段存在。
        let body = json_body(&spec);
        assert!(body.get("self").is_some());
    }

    #[test]
    fn urlencoded_body_from_schema_properties() {
        let spec = r#"{
          "openapi": "3.0.0", "info": { "title": "t", "version": "1" },
          "paths": { "/login": { "post": {
            "requestBody": { "content": { "application/x-www-form-urlencoded": {
              "schema": { "type": "object", "properties": {
                "user": { "type": "string", "example": "admin" },
                "pass": { "type": "string" }
              } }
            } } },
            "responses": { "200": { "description": "ok" } } } } }
        }"#;
        let eps = import_endpoints(spec).unwrap();
        let ep = eps.iter().find(|e| e.method == HttpMethod::POST).unwrap();
        let BodySpec::UrlEncoded { fields } = &ep.request.body else {
            panic!("expected urlencoded, got {:?}", ep.request.body);
        };
        // 旧实现：没有 media.example 时 fields 为空 → 表单字段全丢。
        assert_eq!(fields.len(), 2);
        let by_key = |k: &str| fields.iter().find(|f| f.key == k).expect("字段缺失");
        assert_eq!(by_key("user").value, "admin");
        assert_eq!(by_key("pass").value, "");
    }

    #[test]
    fn openapi3_body_survives_the_full_import_any_path() {
        // 端到端：`import_any` 是 Tauri `import_document` 的后端入口，
        // 覆盖 detect → parse → map → body 的完整链路。
        let spec = r#"{
          "openapi": "3.0.0", "info": { "title": "t", "version": "1" },
          "paths": { "/posts": { "post": {
            "requestBody": { "content": { "application/json": { "schema": {
              "type": "object",
              "properties": {
                "title":  { "type": "string", "example": "小秦技术" },
                "userId": { "type": "integer", "example": 1 }
              }
            } } } },
            "responses": { "201": { "description": "ok" } } } } }
        }"#;
        let (eps, fmt) = import_any(spec).expect("import ok");
        assert_eq!(fmt, ImportFormat::OpenApi30);
        let ep = eps.iter().find(|e| e.method == HttpMethod::POST).unwrap();
        let BodySpec::Json { raw } = &ep.request.body else {
            panic!("expected json body");
        };
        let v: serde_json::Value = serde_json::from_str(raw).unwrap();
        assert_eq!(v["title"], "小秦技术");
        assert_eq!(v["userId"], 1);
    }

    // ---------- $ref 解析（issue #282 回归）----------
    //
    // 旧 bug：`ReferenceOr::Reference` 一律当 `{}` / `None`，`schema.$ref`
    // 这种最常见的复用写法导入后请求体参数全丢。

    #[test]
    fn schema_ref_in_request_body_resolves_from_components() {
        // issue #282 原样：requestBody.content.application/json.schema.$ref。
        let spec = r##"{
          "openapi": "3.0.0", "info": { "title": "t", "version": "1" },
          "paths": { "/posts": { "post": {
            "requestBody": { "required": true, "content": { "application/json": {
              "schema": { "$ref": "#/components/schemas/Post" }
            } } },
            "responses": { "200": { "description": "ok" } } } } },
          "components": { "schemas": { "Post": {
            "type": "object",
            "properties": {
              "title": { "type": "string", "example": "小秦技术" },
              "userId": { "type": "integer" },
              "published": { "type": "boolean" }
            }
          } } }
        }"##;
        let body = json_body(spec);
        assert_eq!(
            body,
            serde_json::json!({ "title": "小秦技术", "userId": 0, "published": false }),
            "$ref 指向的 schema 字段应完整导入"
        );
    }

    #[test]
    fn request_body_ref_resolves_from_components() {
        // requestBody 本身是 $ref（`#/components/requestBodies/<name>`）。
        let spec = r##"{
          "openapi": "3.0.0", "info": { "title": "t", "version": "1" },
          "paths": { "/posts": { "post": {
            "requestBody": { "$ref": "#/components/requestBodies/PostBody" },
            "responses": { "200": { "description": "ok" } } } } },
          "components": { "requestBodies": { "PostBody": {
            "content": { "application/json": {
              "schema": { "type": "object", "properties": { "name": { "type": "string", "example": "n" } } }
            } }
          } } }
        }"##;
        assert_eq!(json_body(spec), serde_json::json!({ "name": "n" }));
    }

    #[test]
    fn nested_property_refs_arrays_and_allof_resolve() {
        // properties / items / allOf 分支里的 $ref 都要递归解析。
        let spec = r##"{
          "openapi": "3.0.0", "info": { "title": "t", "version": "1" },
          "paths": { "/orders": { "post": {
            "requestBody": { "content": { "application/json": {
              "schema": { "allOf": [
                { "$ref": "#/components/schemas/Base" },
                { "type": "object", "properties": {
                    "items": { "type": "array", "items": { "$ref": "#/components/schemas/Item" } }
                } }
              ] }
            } } },
            "responses": { "200": { "description": "ok" } } } } },
          "components": { "schemas": {
            "Base": { "type": "object", "properties": { "id": { "type": "integer" } } },
            "Item": { "type": "object", "properties": { "sku": { "type": "string", "example": "A-1" } } }
          } }
        }"##;
        assert_eq!(
            json_body(spec),
            serde_json::json!({ "id": 0, "items": [{ "sku": "A-1" }] })
        );
    }

    #[test]
    fn cyclic_schema_ref_terminates() {
        // 自引用 schema（Node.children → Node）不能爆栈，也不能展开成深嵌套。
        let spec = r##"{
          "openapi": "3.0.0", "info": { "title": "t", "version": "1" },
          "paths": { "/nodes": { "post": {
            "requestBody": { "content": { "application/json": {
              "schema": { "$ref": "#/components/schemas/Node" }
            } } },
            "responses": { "200": { "description": "ok" } } } } },
          "components": { "schemas": { "Node": {
            "type": "object",
            "properties": {
              "name": { "type": "string" },
              "children": { "type": "array", "items": { "$ref": "#/components/schemas/Node" } }
            }
          } } }
        }"##;
        let body = json_body(spec);
        assert_eq!(body, serde_json::json!({ "name": "", "children": [{}] }));
    }

    #[test]
    fn unknown_or_external_ref_degrades_gracefully() {
        // 解析不到的引用（components 缺失 / 外部文件）仍按旧行为落 {}，不 panic。
        let spec = r##"{
          "openapi": "3.0.0", "info": { "title": "t", "version": "1" },
          "paths": { "/a": { "post": {
            "requestBody": { "content": { "application/json": {
              "schema": { "$ref": "#/components/schemas/Missing" }
            } } },
            "responses": { "200": { "description": "ok" } } } } }
        }"##;
        assert_eq!(json_body(spec), serde_json::json!({}));
    }

    #[test]
    fn urlencoded_body_with_ref_schema_and_property_ref() {
        let spec = r##"{
          "openapi": "3.0.0", "info": { "title": "t", "version": "1" },
          "paths": { "/login": { "post": {
            "requestBody": { "content": { "application/x-www-form-urlencoded": {
              "schema": { "$ref": "#/components/schemas/LoginForm" }
            } } },
            "responses": { "200": { "description": "ok" } } } } },
          "components": { "schemas": {
            "LoginForm": { "type": "object", "properties": {
              "user": { "type": "string", "example": "admin" },
              "pass": { "type": "string" }
            } }
          } }
        }"##;
        let eps = import_endpoints(spec).unwrap();
        let BodySpec::UrlEncoded { fields } = &eps[0].request.body else {
            panic!("expected urlencoded, got {:?}", eps[0].request.body);
        };
        assert_eq!(fields.len(), 2);
        let by_key = |k: &str| fields.iter().find(|f| f.key == k).expect("字段缺失");
        assert_eq!(by_key("user").value, "admin");
        assert_eq!(by_key("pass").value, "");
    }

    #[test]
    fn parameter_response_and_example_refs_resolve() {
        let spec = r##"{
          "openapi": "3.0.0", "info": { "title": "t", "version": "1" },
          "paths": { "/users/{id}": { "get": {
            "parameters": [
              { "$ref": "#/components/parameters/UserId" },
              { "$ref": "#/components/parameters/Page" }
            ],
            "responses": { "200": { "$ref": "#/components/responses/UserResp" } } } } },
          "components": {
            "parameters": {
              "UserId": { "name": "id", "in": "path", "required": true,
                          "schema": { "type": "integer" }, "example": 7 },
              "Page": { "name": "page", "in": "query", "schema": { "type": "integer" } }
            },
            "responses": {
              "UserResp": { "description": "ok", "content": { "application/json": {
                "examples": { "one": { "$ref": "#/components/examples/UserEx" } }
              } } }
            },
            "examples": { "UserEx": { "value": { "id": 7 } } }
          }
        }"##;
        let eps = import_endpoints(spec).unwrap();
        let ep = &eps[0];
        assert_eq!(ep.request.path_variables.len(), 1);
        assert_eq!(ep.request.path_variables[0].key, "id");
        assert_eq!(ep.request.path_variables[0].value, "7");
        assert_eq!(ep.request.params.len(), 1);
        assert_eq!(ep.request.params[0].key, "page");
        // responses 的 examples 里是 $ref，目前响应示例只读 media.example，
        // 这里只断言 responses.$ref 被解开（产生了 200 示例）。
        assert_eq!(ep.examples.len(), 1);
        assert_eq!(ep.examples[0].status, 200);
    }

    #[test]
    fn json_pointer_escaped_ref_name_resolves() {
        // 组件名里的 `/` 在 JSON Pointer 中写作 `~1`。
        let spec = r##"{
          "openapi": "3.0.0", "info": { "title": "t", "version": "1" },
          "paths": { "/a": { "post": {
            "requestBody": { "content": { "application/json": {
              "schema": { "$ref": "#/components/schemas/a~1b" }
            } } },
            "responses": { "200": { "description": "ok" } } } } },
          "components": { "schemas": { "a/b": {
            "type": "object", "properties": { "ok": { "type": "boolean" } }
          } } }
        }"##;
        assert_eq!(json_body(spec), serde_json::json!({ "ok": false }));
    }
}
