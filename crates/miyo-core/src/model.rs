//! 领域模型：与 SPEC 第 8~12 节保持一致。

use std::collections::HashMap;
use std::fmt;
use std::str::FromStr;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::AppError;

/// 请求方法（HTTP 七种 + Grpc / Java 独立协议维度）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum HttpMethod {
    GET,
    POST,
    PUT,
    DELETE,
    PATCH,
    HEAD,
    OPTIONS,
    /// gRPC 调试端点（独立协议，不走 HTTP 引擎；不入 all() 方法下拉，
    /// 由前端方法下拉单独提供入口，历史/徽标展示走 all_with_grpc）。
    Grpc,
    /// Java 方法调用（miyo-java 调试协议；仅用于集成测试 Java 步骤与
    /// 历史展示，不走 HTTP 引擎）。wire 值 `JAVA`。
    Java,
}

impl HttpMethod {
    /// HTTP 专用方法列表（方法下拉数据源；不含 Grpc——gRPC 是独立协议维度）。
    pub fn all() -> &'static [HttpMethod] {
        &[
            HttpMethod::GET,
            HttpMethod::POST,
            HttpMethod::PUT,
            HttpMethod::DELETE,
            HttpMethod::PATCH,
            HttpMethod::HEAD,
            HttpMethod::OPTIONS,
        ]
    }

    /// 全量方法（含 Grpc；历史/徽标等展示场景用）。
    pub fn all_with_grpc() -> &'static [HttpMethod] {
        &[
            HttpMethod::GET,
            HttpMethod::POST,
            HttpMethod::PUT,
            HttpMethod::DELETE,
            HttpMethod::PATCH,
            HttpMethod::HEAD,
            HttpMethod::OPTIONS,
            HttpMethod::Grpc,
        ]
    }

    /// 是否为 gRPC 端点（执行链路据此分流到 miyo-grpc）。
    pub fn is_grpc(&self) -> bool {
        matches!(self, HttpMethod::Grpc)
    }

    /// 是否为 Java 方法调用步骤（执行链路据此分流到 miyo-java 执行器）。
    pub fn is_java(&self) -> bool {
        matches!(self, HttpMethod::Java)
    }

    /// 是否为标准 HTTP 方法（Java / Grpc 之外的七种）。
    pub fn is_http(&self) -> bool {
        !matches!(self, HttpMethod::Java | HttpMethod::Grpc)
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            HttpMethod::GET => "GET",
            HttpMethod::POST => "POST",
            HttpMethod::PUT => "PUT",
            HttpMethod::DELETE => "DELETE",
            HttpMethod::PATCH => "PATCH",
            HttpMethod::HEAD => "HEAD",
            HttpMethod::OPTIONS => "OPTIONS",
            HttpMethod::Grpc => "GRPC",
            HttpMethod::Java => "JAVA",
        }
    }
}

impl fmt::Display for HttpMethod {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for HttpMethod {
    type Err = AppError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_uppercase().as_str() {
            "GET" => Ok(HttpMethod::GET),
            "POST" => Ok(HttpMethod::POST),
            "PUT" => Ok(HttpMethod::PUT),
            "DELETE" => Ok(HttpMethod::DELETE),
            "PATCH" => Ok(HttpMethod::PATCH),
            "HEAD" => Ok(HttpMethod::HEAD),
            "OPTIONS" => Ok(HttpMethod::OPTIONS),
            "GRPC" => Ok(HttpMethod::Grpc),
            "JAVA" => Ok(HttpMethod::Java),
            other => Err(AppError::Validation(format!("不支持的 HTTP 方法：{other}"))),
        }
    }
}

/// 接口状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum EndpointStatus {
    Designing,
    #[default]
    Developing,
    Testing,
    Released,
    Deprecated,
}

impl EndpointStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            EndpointStatus::Designing => "designing",
            EndpointStatus::Developing => "developing",
            EndpointStatus::Testing => "testing",
            EndpointStatus::Released => "released",
            EndpointStatus::Deprecated => "deprecated",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            EndpointStatus::Designing => "设计中",
            EndpointStatus::Developing => "开发中",
            EndpointStatus::Testing => "测试中",
            EndpointStatus::Released => "已发布",
            EndpointStatus::Deprecated => "已废弃",
        }
    }
}

/// 参数字段类型（接口设计页的 Schema 标注；旧数据缺省为 String）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum FieldType {
    #[default]
    String,
    Number,
    Boolean,
    Object,
}

/// 键值对：用于 Query / Header / Path 变量等。
///
/// `field_type` / `required` / `example` 为接口设计的参数元数据，
/// serde 带默认值：旧持久化 JSON 缺省这些字段时照常反序列化。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct KeyValue {
    pub key: String,
    pub value: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub field_type: FieldType,
    #[serde(default = "default_true")]
    pub required: bool,
    #[serde(default)]
    pub example: String,
}

fn default_fault_status() -> u16 {
    500
}

fn default_trigger() -> String {
    "manual".to_string()
}

fn default_true() -> bool {
    true
}

impl KeyValue {
    pub fn new(key: impl Into<String>, value: impl Into<String>) -> Self {
        KeyValue {
            key: key.into(),
            value: value.into(),
            enabled: true,
            description: String::new(),
            field_type: FieldType::default(),
            required: true,
            example: String::new(),
        }
    }
}

/// API Key 放置位置。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum ApiKeyLocation {
    Header,
    Query,
}

/// 签名算法。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
// 显式 rename：`rename_all = "snake_case"` 会把连续大写当作单词边界，
// 导致 `MD5`→`m_d5`、`SHA256`→`s_h_a256`、`HmacSHA256`→`hmac_s_h_a256`，
// 与前端传参 `md5` / `sha256` / `hmac_sha256` 不匹配（IPC 报 unknown variant）。
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum SignatureAlgorithm {
    #[default]
    #[serde(rename = "md5")]
    MD5,
    #[serde(rename = "sha256")]
    SHA256,
    /// HMAC-SHA256：`app_secret` 作为 HMAC 密钥，载荷为被签消息。
    #[serde(rename = "hmac_sha256")]
    HmacSHA256,
}

/// 摘要字节 → 传输字符串的编码方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum SignatureEncoding {
    #[default]
    HexLower,
    HexUpper,
    Base64,
}

/// 动态签名鉴权配置（`App-Key` / `App-Secret` / `App-Timestamp` / `App-Sig`）。
///
/// - `app_secret` 属敏感数据：持久化前须经 AES-256-GCM 加密（见 miyo-secret）。
/// - `payload_template` 是签名载荷模板，`{{$key}}` / `{{$secret}}` / `{{$timestamp}}`
///   为内置占位符，由后端在发送前最后一刻替换（保证时间戳实时性）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DynamicSignatureConfig {
    #[serde(default)]
    pub app_key: String,
    #[serde(default)]
    pub app_secret: String,
    /// App-Key 请求头名（默认 "App-Key"）。
    #[serde(default = "default_key_header")]
    pub key_header: String,
    /// App-Timestamp 请求头名（默认 "App-Timestamp"）。
    #[serde(default = "default_timestamp_header")]
    pub timestamp_header: String,
    /// App-Sig 请求头名（默认 "App-Sig"）。
    #[serde(default = "default_sig_header")]
    pub sig_header: String,
    #[serde(default)]
    pub algorithm: SignatureAlgorithm,
    #[serde(default)]
    pub encoding: SignatureEncoding,
    /// 签名载荷模板（默认 `{{$key}}{{$secret}}{{$timestamp}}`）。
    #[serde(default = "default_payload_template")]
    pub payload_template: String,
}

fn default_key_header() -> String {
    "App-Key".into()
}
fn default_timestamp_header() -> String {
    "App-Timestamp".into()
}
fn default_sig_header() -> String {
    "App-Sig".into()
}
fn default_payload_template() -> String {
    "{{$key}}{{$secret}}{{$timestamp}}".into()
}

impl Default for DynamicSignatureConfig {
    fn default() -> Self {
        Self {
            app_key: String::new(),
            app_secret: String::new(),
            key_header: default_key_header(),
            timestamp_header: default_timestamp_header(),
            sig_header: default_sig_header(),
            algorithm: SignatureAlgorithm::default(),
            encoding: SignatureEncoding::default(),
            payload_template: default_payload_template(),
        }
    }
}

/// OAuth2 授权模式：authorization_code（浏览器授权，默认）/ client_credentials /
/// password（非交互式，向 token_url 直接换取令牌）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum OAuth2Grant {
    #[default]
    AuthorizationCode,
    ClientCredentials,
    Password,
}

/// 认证方式。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum AuthSpec {
    #[default]
    None,
    Bearer {
        token: String,
    },
    Basic {
        username: String,
        password: String,
    },
    #[serde(rename = "apikey")]
    ApiKey {
        key: String,
        value: String,
        #[serde(rename = "in")]
        location: ApiKeyLocation,
    },
    /// 动态签名鉴权（Key + Secret + Timestamp 拼接算签名，发送前最后一刻生成）。
    #[serde(rename = "dynamic_signature")]
    DynamicSignature {
        config: DynamicSignatureConfig,
    },
    /// OAuth2 授权码流（Authorization Code Grant）。
    ///
    /// 浏览器跳转 `auth_url` 完成授权 → 本地回调服务器（127.0.0.1:9090）收到 code →
    /// `token_url` 换取 access_token / refresh_token → 存入 `token`。
    /// 过期后由 `miyo-oauth` 用 refresh_token 静默刷新。
    #[serde(rename = "oauth2")]
    OAuth2 {
        client_id: String,
        client_secret: String,
        /// 授权页地址（GET，追加 response_type=code / state / redirect_uri / scope）。
        /// 仅 authorization_code 模式需要。
        auth_url: String,
        /// 换取与刷新 token 的地址（POST，form 编码）。
        token_url: String,
        scope: String,
        /// 回调地址，须与授权服务注册的一致（默认 http://127.0.0.1:9090/callback）。
        /// 仅 authorization_code 模式需要。
        redirect_uri: String,
        /// 授权模式（缺省 = authorization_code，旧数据零迁移）。
        #[serde(default)]
        grant: OAuth2Grant,
        /// password 模式：资源所有者用户名（其他模式忽略）。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        username: Option<String>,
        /// password 模式：资源所有者密码（其他模式忽略）。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        password: Option<String>,
        /// 已获取的令牌；授权成功后写入，刷新后由缓存回填。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        token: Option<OAuth2Token>,
        /// 授权码流是否启用 PKCE（RFC 7636，S256）。
        /// 缺省 / Some(true) = 启用（防授权码截获，现代 IdP 均支持）；
        /// Some(false) = 关闭（兼容极少数不认 code_challenge 参数的旧 IdP）。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        use_pkce: Option<bool>,
    },
    /// HTTP Digest 认证（RFC 7616）。
    ///
    /// 发送时先不带凭据；收到 `401 + WWW-Authenticate: Digest …` 后按质询
    /// 计算应答并自动重发一次（支持 MD5 / MD5-sess / SHA-256，qop=auth）。
    Digest {
        username: String,
        password: String,
    },
    /// Hawk 认证（Hawk 协议，HMAC-SHA-256）。
    ///
    /// 每次发送用递增时间戳 + 随机 nonce 计算 `mac`，有 body 时附带 payload `hash`。
    Hawk {
        /// 凭证标识（`id`）。
        key_id: String,
        /// 共享密钥（`key`）。
        key: String,
    },
    /// AWS Signature V4（兼容华为云 / 阿里云等 SigV4 风格网关）。
    ///
    /// 按区域 + 服务名做四步密钥派生，对方法 / 路径 / 排序后查询串 /
    /// `host;x-amz-date[;x-amz-security-token]` 头做规范签名。
    #[serde(rename = "awsv4")]
    AwsV4 {
        access_key: String,
        secret_key: String,
        region: String,
        service: String,
        /// 临时凭证配套；为空时不发送 `x-amz-security-token`。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        session_token: Option<String>,
    },
    /// 通用 HMAC AK-SK 加签（时间戳 + 随机数 + 方法 + 路径）。
    ///
    /// 发送 `X-Access-Key / X-Timestamp / X-Nonce / X-Signature` 四个头，
    /// `X-Signature = hex(HMAC-SHA256(secret, "ak\\nts\\nnonce\\nMETHOD\\npath_query"))`。
    #[serde(rename = "hmac")]
    Hmac {
        access_key: String,
        secret_key: String,
    },
}

/// OAuth2 令牌（access + refresh + 过期时刻）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct OAuth2Token {
    pub access_token: String,
    #[serde(default = "default_token_type")]
    pub token_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    /// 过期时刻（UTC）。
    pub expires_at: chrono::DateTime<chrono::Utc>,
}

fn default_token_type() -> String {
    "Bearer".to_string()
}

impl OAuth2Token {
    /// 已过期（`expires_at` 早于当前时间）。
    pub fn is_expired(&self) -> bool {
        self.expires_at <= chrono::Utc::now()
    }

    /// 距过期不足 `threshold` 视为即将过期（用于提前静默刷新）。
    pub fn expires_within(&self, threshold: chrono::Duration) -> bool {
        self.expires_at - chrono::Utc::now() <= threshold
    }
}

/// OAuth2 授权状态（供 UI 状态指示器）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OAuth2Status {
    /// 未授权（无 token 或无 refresh_token）。
    Unauthorized,
    /// 已授权，token 有效且未临近过期。
    Valid,
    /// 即将过期（≤ 60 秒），请求时将自动刷新。
    ExpiringSoon,
    /// 已过期（但仍有 refresh_token，请求时将自动刷新）。
    Expired,
}

impl AuthSpec {
    /// 若为 OAuth2，返回其授权状态。
    pub fn oauth2_status(&self) -> Option<OAuth2Status> {
        let AuthSpec::OAuth2 { token, .. } = self else {
            return None;
        };
        let Some(token) = token else {
            return Some(OAuth2Status::Unauthorized);
        };
        if token.is_expired() {
            return Some(OAuth2Status::Expired);
        }
        if token.expires_within(chrono::Duration::seconds(60)) {
            return Some(OAuth2Status::ExpiringSoon);
        }
        Some(OAuth2Status::Valid)
    }
}

/// Multipart 值类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum MultipartValueType {
    Text,
    FilePath,
}

/// Multipart 字段。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct MultipartField {
    pub key: String,
    pub value_type: MultipartValueType,
    pub value: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

/// GraphQL 请求。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GraphQLSpec {
    pub query: String,
    /// 变量 JSON 文本（空串或 "{}" 表示无变量）。
    pub variables: String,
    pub operation_name: String,
}

/// gRPC 调用配置（BodySpec::Grpc 的载荷）。
///
/// 地址（host:port，可含 {{变量}}）存 `Endpoint.path`；metadata 复用
/// RequestSpec.headers（gRPC 元数据即 HTTP/2 头）；`{{变量}}` 由执行层
/// 与 HTTP 同口径渲染。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GrpcSpec {
    /// 全限定服务名，如 `user.v1.UserService`。
    pub service: String,
    /// 方法名，如 `GetUser`。
    pub method: String,
    /// 请求消息（protobuf-JSON 文本；空串或 "{}" 表示空消息）。
    pub message: String,
    /// 是否使用 TLS（false = 明文 h2c）。
    pub use_tls: bool,
    /// 引用的项目级 proto 文件 id（空 = 使用服务端反射）。
    pub proto_ids: Vec<String>,
}

/// 项目级 proto 文件（gRPC 端点引用；protox 运行时编译的输入）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ProtoFile {
    pub id: Uuid,
    pub project_id: Uuid,
    /// 文件名（import 路径相对名，如 `user/v1/user.proto`）。
    pub name: String,
    /// .proto 源文本。
    pub content: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// GraphQL 错误位置（errors[].locations[]）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GraphQLErrorLocation {
    pub line: u64,
    pub column: u64,
}

/// GraphQL 错误条目（errors[]）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GraphQLError {
    pub message: String,
    pub locations: Option<Vec<GraphQLErrorLocation>>,
    // TS 侧对齐旧前端契约（宽松数组），避免递归 JsonValue 进入 UnwrapRef
    #[cfg_attr(
        feature = "ts",
        ts(type = "(string | number | boolean | null)[] | null")
    )]
    pub path: Option<Vec<serde_json::Value>>,
}

/// 解析后的 GraphQL 响应：`data` 与 `errors` 并存或互斥。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GraphQLResponse {
    #[cfg_attr(feature = "ts", ts(type = "unknown | null"))]
    pub data: Option<serde_json::Value>,
    pub errors: Vec<GraphQLError>,
}

impl GraphQLResponse {
    /// 是否存在错误。
    pub fn has_errors(&self) -> bool {
        !self.errors.is_empty()
    }
}

/// 请求 Body。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "mode", rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum BodySpec {
    #[default]
    None,
    Json {
        raw: String,
    },
    Text {
        raw: String,
    },
    #[serde(rename = "urlencoded")]
    UrlEncoded {
        fields: Vec<KeyValue>,
    },
    Multipart {
        fields: Vec<MultipartField>,
    },
    /// 显式对齐前端的 `mode: "graphql"`：serde 对 `GraphQL` 的 snake_case
    /// 转换产物是 `graph_q_l`，会导致独立 GraphQL 视图 execute_request 报
    /// unknown variant（v0.0.26 起可复现）。
    #[serde(rename = "graphql")]
    GraphQL {
        spec: GraphQLSpec,
    },
    /// 二进制文件请求体：发送时由执行器读取 `path` 指向文件的原始字节，
    /// Content-Type 默认 application/octet-stream（用户显式设置的请求头优先）。
    Binary {
        path: String,
    },
    /// gRPC 调用（unary / 服务端流）：地址在 Endpoint.path，metadata 复用请求头。
    /// `Grpc` 的 snake_case 产物即 `grpc`，无 GraphQL 的重命名陷阱，仍显式声明固定 wire 值。
    #[serde(rename = "grpc")]
    Grpc {
        spec: GrpcSpec,
    },
}

impl BodySpec {
    /// 当前 body 模式的内部名称（用于 UI 下拉框）。
    pub fn mode_name(&self) -> &'static str {
        match self {
            BodySpec::None => "none",
            BodySpec::Json { .. } => "json",
            BodySpec::Text { .. } => "text",
            BodySpec::UrlEncoded { .. } => "urlencoded",
            BodySpec::Multipart { .. } => "multipart",
            BodySpec::GraphQL { .. } => "graphql",
            BodySpec::Binary { .. } => "binary",
            BodySpec::Grpc { .. } => "grpc",
        }
    }

    pub fn is_none(&self) -> bool {
        matches!(self, BodySpec::None)
    }
}

/// JSON Body / 响应示例的字段文档（设计页结构化编辑器的注释 sidecar）。
///
/// key 为 RFC6901 JSON Pointer 路径（如 `/user/name`、数组样本元素用 `/0`），
/// 与前端 `jsonTree` 编辑器生成的 path 一一对应；发送 / Mock 均忽略此数据。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct FieldDoc {
    /// 字段说明（展示用注释）。
    #[serde(default)]
    pub description: String,
    /// 是否必填（结构化编辑器勾选；样本推断默认为 true）。
    #[serde(default = "default_true")]
    pub required: bool,
}

/// 测试配置（pre_request / extract / assertions），存储为 JSON。
pub type TestConfig = serde_json::Value;

/// Pre / Post 请求脚本（Postman 风格 `pm.*` API，引擎见 miyo-http 脚本沙箱）。
/// 两段均为空时序列化整体省略（`Option::is_none`），旧数据零迁移。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ScriptsSpec {
    /// 请求发送前执行：可改请求头（`pm.request.headers.*`）、读写变量。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub pre_request: String,
    /// 响应到达后执行：可断言（`pm.test`）、读响应、读写变量（变量不落库，仅本次运行可见）。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub post_response: String,
}

/// 统一请求结构。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct RequestSpec {
    #[serde(default)]
    pub params: Vec<KeyValue>,
    #[serde(default)]
    pub headers: Vec<KeyValue>,
    #[serde(default)]
    pub path_variables: Vec<KeyValue>,
    #[serde(default)]
    pub auth: AuthSpec,
    #[serde(default)]
    pub body: BodySpec,
    /// 编辑器配置 Tab（params/auth/headers/body/...）：用户最近一次停留位置。
    /// 为空时前端按 HTTP Method 智能默认（POST 系 → body，其余 → params）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_tab: Option<String>,
    /// 请求超时（毫秒）。`None` = 使用全局默认（设置中的请求超时）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
    #[serde(default = "default_true")]
    pub follow_redirects: bool,
    // TS 侧用 unknown 而非 JsonValue：tests 是 miyo-test 方言 JSON（前端以
    // 紧类型断言消费），JsonValue 递归 union 会把方言对象的可选属性判为不兼容。
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(type = "unknown | null"))]
    pub tests: Option<TestConfig>,
    /// 禁用 Cookie 自动回放（默认 false = 携带 jar 中的同域 Cookie）。
    #[serde(default)]
    pub disable_cookies: bool,
    /// JSON Body 字段文档（JSON Pointer → 注释；设计页结构化编辑器用，发送时忽略）。
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub body_docs: HashMap<String, FieldDoc>,
    /// Pre / Post 脚本（pm.* 沙箱执行；None / 空 = 不执行）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scripts: Option<ScriptsSpec>,
}

impl Default for RequestSpec {
    fn default() -> Self {
        RequestSpec {
            params: Vec::new(),
            headers: Vec::new(),
            path_variables: Vec::new(),
            auth: AuthSpec::None,
            body: BodySpec::None,
            active_tab: None,
            timeout_ms: None,
            follow_redirects: true,
            tests: None,
            disable_cookies: false,
            body_docs: HashMap::new(),
            scripts: None,
        }
    }
}

/// 默认团队 id：与迁移 0015 中插入的固定 id 一致，勿改。
pub const DEFAULT_TEAM_ID: Uuid = Uuid::from_u128(1);

/// 团队：现阶段仅作为项目的容器（schema 预留，后续扩展成员/权限）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Team {
    pub id: Uuid,
    pub name: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// 场景步骤的内联请求定义（步骤自持请求配置，不引用接口）。
///
/// 存 `steps_json` JSON 透传；`method` 用宽松字符串（未知方法运行时报错，
/// 前端徽章兜底中性灰）；`url` 保留 `{{var}}` 模板（执行期二次渲染）；
/// `spec` 与接口的 RequestSpec 同构（params / headers / body / auth / 超时）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ScenarioInlineRequest {
    pub method: String,
    pub url: String,
    #[serde(default)]
    pub spec: RequestSpec,
}

/// 步骤重试策略：**显式配置才启用**——无默认重试。
///
/// 副作用操作（POST / 支付 / 创建订单）不配置重试就绝不重发；配置了重试的
/// 写操作步骤，执行期自动注入步骤级幂等键（`Idempotency-Key`，同一步骤的
/// 全部尝试共用一键），配合服务端幂等实现「重试不重复执行业务」。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct StepRetry {
    /// 最大尝试次数（含首次；1..=10）。
    pub max_attempts: u32,
    /// 重试间隔毫秒（0..=60_000；指数退避时为首 interval）。
    #[serde(default)]
    pub interval_ms: u64,
    /// 指数退避：第 n 次重试延迟 = interval_ms × 2^(n-1)，上限 30s。
    #[serde(default)]
    pub exponential: bool,
    /// 可重试的 HTTP 状态码（如 [502, 503, 504]；2xx / 断言失败不在此列）。
    #[serde(default)]
    pub retry_on_status: Vec<u16>,
    /// 网络错误（连接失败 / 超时 / DNS）是否重试。
    #[serde(default)]
    pub retry_on_network: bool,
}

impl StepRetry {
    pub const MAX_ATTEMPTS: u32 = 10;
    pub const MAX_INTERVAL_MS: u64 = 60_000;
    /// 指数退避的单次延迟上限。
    pub const MAX_BACKOFF_MS: u64 = 30_000;

    /// 收钳到安全范围（执行 / 校验共用）。
    pub fn sanitized(mut self) -> Self {
        self.max_attempts = self.max_attempts.clamp(1, Self::MAX_ATTEMPTS);
        self.interval_ms = self.interval_ms.min(Self::MAX_INTERVAL_MS);
        self.retry_on_status.retain(|s| (100..=599).contains(s));
        self
    }

    /// 第 `attempt` 次重试（1-based）前的等待毫秒。
    pub fn delay_ms(&self, retry_no: u32) -> u64 {
        if !self.exponential || self.interval_ms == 0 {
            return self.interval_ms;
        }
        let shift = retry_no.saturating_sub(1).min(16);
        self.interval_ms
            .saturating_mul(1u64 << shift)
            .min(Self::MAX_BACKOFF_MS)
    }

    /// 是否合法可执行（max_attempts > 1 才有重试语义）。
    pub fn effective_attempts(&self) -> u32 {
        self.max_attempts.clamp(1, Self::MAX_ATTEMPTS)
    }
}

/// 数据驱动测试的数据集来源。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum DataSetSource {
    /// 手动配置：行内联（对象数组，每行即一组变量）。
    Inline { rows: Vec<serde_json::Value> },
    /// JSON 文本（顶层数组，每元素一组变量）。
    Json { text: String },
    /// CSV 文本（首行表头；逗号分隔，双引号转义）。
    Csv { text: String },
    /// 环境变量表作为唯一一行数据（键 → 值）。
    Environment,
}

/// 场景级变量：每次运行开始时按声明顺序求值一次。
///
/// `value` 是模板，可含 `{{$timestampMs}}` / `{{$uuid}}` / 环境变量。
/// 求值结果写入本次运行的变量池，后续步骤用 `{{name}}` 复用同一个值。
/// 同名键若已在变量池中（环境、数据集行、重跑快照）则保留原值，不再展开。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ScenarioVariable {
    pub name: String,
    pub value: String,
}

/// 数据驱动测试的一组数据集。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DataSet {
    pub id: Uuid,
    #[serde(default)]
    pub name: String,
    pub source: DataSetSource,
    /// 组内排序。
    #[serde(default)]
    pub sort_order: i64,
}

impl DataSet {
    /// 解析数据集为变量行（每行 = 一组独立执行的变量注入；键值均字符串化）。
    /// JSON / CSV 解析失败返回空（调用方报校验错误），不静默造行。
    pub fn rows(&self) -> Result<Vec<std::collections::HashMap<String, String>>, String> {
        fn row_map(v: &serde_json::Value) -> std::collections::HashMap<String, String> {
            match v {
                serde_json::Value::Object(map) => map
                    .iter()
                    .map(|(k, v)| {
                        (
                            k.clone(),
                            match v {
                                serde_json::Value::String(s) => s.clone(),
                                other => other.to_string(),
                            },
                        )
                    })
                    .collect(),
                _ => std::collections::HashMap::new(),
            }
        }
        match &self.source {
            DataSetSource::Inline { rows } => Ok(rows.iter().map(row_map).collect()),
            DataSetSource::Json { text } => {
                let parsed: serde_json::Value = serde_json::from_str(text)
                    .map_err(|e| format!("数据集「{}」JSON 解析失败：{e}", self.name))?;
                let arr = parsed
                    .as_array()
                    .ok_or_else(|| format!("数据集「{}」顶层必须是数组", self.name))?;
                Ok(arr.iter().map(row_map).collect())
            }
            DataSetSource::Csv { text } => parse_csv_rows(text)
                .ok_or_else(|| format!("数据集「{}」CSV 解析失败（首行需为表头）", self.name)),
            DataSetSource::Environment => Ok(Vec::new()),
        }
    }
}

/// CSV 解析（RFC 4180）：首行表头，逗号分隔，双引号包裹转义，
/// **引号内换行 / 逗号**作为字段内容（跨行记录按引号状态切分）。
/// 解析失败（无表头 / 列数不齐）返回 None。
pub fn parse_csv_rows(text: &str) -> Option<Vec<std::collections::HashMap<String, String>>> {
    /// 全文状态机切分为记录（每记录 = Vec<字段>；引号内逗号 / 换行是内容）。
    fn split_records(text: &str) -> Vec<Vec<String>> {
        let mut records: Vec<Vec<String>> = vec![Vec::new()];
        let mut cur = String::new();
        let mut in_quotes = false;
        // 刚关闭引号后又出现 `"`：RFC 4180 转义对（""）的收尾——重新进入
        // 引号态（`say ""hi""` → say "hi"）。
        let mut just_closed = false;
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            if in_quotes {
                if c == '"' {
                    if chars.peek() == Some(&'"') {
                        cur.push('"');
                        chars.next();
                    } else {
                        in_quotes = false;
                    }
                } else {
                    cur.push(c);
                }
            } else if c == '"' && (cur.is_empty() || just_closed) {
                just_closed = false;
                in_quotes = true;
            } else if c == ',' {
                just_closed = false;
                if let Some(last) = records.last_mut() {
                    last.push(std::mem::take(&mut cur));
                }
            } else if c == '\n' || c == '\r' {
                just_closed = false;
                // \r\n 成对时只切一次（裸 \r 同样按行结束）。
                if c == '\r' && chars.peek() == Some(&'\n') {
                    chars.next();
                }
                if let Some(last) = records.last_mut() {
                    last.push(std::mem::take(&mut cur));
                }
                records.push(Vec::new());
            } else {
                just_closed = false;
                cur.push(c);
            }
        }
        if !cur.is_empty() || records.last().is_some_and(|r| !r.is_empty()) {
            if let Some(last) = records.last_mut() {
                last.push(cur);
            }
        }
        records
            .into_iter()
            .filter(|r| !r.is_empty() && !(r.len() == 1 && r[0].trim().is_empty()))
            .collect()
    }
    let mut records = split_records(text);
    if records.is_empty() {
        return None;
    }
    let header: Vec<String> = records
        .remove(0)
        .into_iter()
        .map(|h| h.trim().to_string())
        .collect();
    if header.is_empty() || header.iter().any(|h| h.is_empty()) {
        return None;
    }
    let mut rows = Vec::new();
    for cells in records {
        if cells.len() != header.len() {
            return None;
        }
        rows.push(header.iter().cloned().zip(cells).collect());
    }
    Some(rows)
}

/// Java 方法调用步骤定义（与 HTTP 步骤互斥；三态互斥：
/// `endpoint_id` / `request` / `java_invocation`）。
///
/// 参数 JSON 数组元素内支持 `{{var}}` 引用——与前序 HTTP / Java 步骤的
/// 提取值共享同一变量上下文（如：Java 步 createOrder 提取 orderNo，
/// HTTP 步 `POST /pay` 引用 `{{orderNo}}`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ScenarioJavaInvocation {
    /// Java 调试项目 id（java_projects.id）。
    pub java_project_id: Uuid,
    /// 目标类全限定名（展示用；权威定位走 method_id）。
    pub class_name: String,
    /// 稳定方法标识 `Class#method(ParamTypes)`（重载消歧唯一依据）。
    pub method_id: String,
    /// 参数 JSON 数组（元素内支持 {{var}}；执行期渲染）。
    #[serde(default)]
    pub arguments: serde_json::Value,
    /// 本步超时（毫秒；None 用 Java 项目默认）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
}

/// 场景步骤：引用一个接口（`request = None`）或内联请求（`request = Some`）
/// 或 Java 方法调用（`java_invocation = Some`）+ 步骤级提取 / 断言。
///
/// 引用式（而非接口快照）：URL / 头 / 体用接口当前配置，接口更新后场景
/// 自动跟随；内联式（2026-11 集成测试工作流）：请求定义自持，导入导出 /
/// 脱离接口集合独立编辑。`extract` / `assertions` 与接口 `tests` 里的对应
/// 字段同构（miyo-test 的 ExtractSpec / AssertionSpec 数组），JSON 透传、
/// 运行时解析。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ScenarioStep {
    /// 引用式步骤的接口 id；内联步骤为 `None`。
    #[serde(default)]
    pub endpoint_id: Option<Uuid>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub extract: serde_json::Value,
    #[serde(default)]
    pub assertions: serde_json::Value,
    /// 步骤名（内联步骤必填；引用步骤缺省用接口名展示）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// 内联请求定义；`None` = 引用式步骤（endpoint_id 必有）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request: Option<ScenarioInlineRequest>,
    /// Java 方法调用定义；`None` = HTTP 步骤（引用式或内联式）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub java_invocation: Option<ScenarioJavaInvocation>,
    /// 执行条件（miyo-test `StepCondition` 形状 JSON 透传；不满足 → skipped 不发送）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<serde_json::Value>,
    /// 循环配置（miyo-test `StepLoop` 形状 JSON 透传；轮询 / 重复执行）。
    #[serde(default, rename = "loop", skip_serializing_if = "Option::is_none")]
    pub r#loop: Option<serde_json::Value>,
    /// 执行前等待毫秒（0..=60_000；限速 / 等待上游就绪）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait_ms: Option<u64>,
    /// 与相邻的 parallel 步骤成批并发执行（批内共享变量池，提取按完成序合并）。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub parallel: bool,
    /// 引用式步骤的请求参数覆盖（JSON 透传，键：url / params / headers /
    /// path_variables / body）——未覆盖的项沿用接口当前配置。内联步骤忽略。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overrides: Option<serde_json::Value>,
    /// 步骤重试策略（显式配置才启用；None = 不重试）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry: Option<StepRetry>,
    /// 分支分组（同一场景里的平行链路，如「新卡 / 钱包」）。
    /// 空 = 共享步骤：按 `groups` 过滤运行时仍会执行。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
}

impl Default for ScenarioStep {
    fn default() -> Self {
        ScenarioStep {
            endpoint_id: None,
            enabled: true,
            extract: serde_json::Value::Null,
            assertions: serde_json::Value::Null,
            name: None,
            request: None,
            java_invocation: None,
            condition: None,
            r#loop: None,
            wait_ms: None,
            parallel: false,
            overrides: None,
            retry: None,
            group: None,
        }
    }
}

impl ScenarioStep {
    /// 引用式步骤（接口 id + 提取 / 断言）。
    pub fn referenced(endpoint_id: Uuid) -> Self {
        ScenarioStep {
            endpoint_id: Some(endpoint_id),
            ..Default::default()
        }
    }

    /// 步骤显示名：内联步骤用步骤名，引用步骤无覆盖名时返回 `None`
    /// （展示层回退接口名）。
    pub fn display_name(&self) -> Option<&str> {
        self.name.as_deref().filter(|s| !s.trim().is_empty())
    }
}

/// 集成测试场景：项目级接口链路。
///
/// 按步骤顺序串行执行：前一步提取的变量（runtime）与环境静态变量合并后
/// 渲染下一步的 URL / 规格，`{{var}}` 即成链路数据流。
/// `variables` 在每次运行开始时求值一次，供全部步骤复用同一个动态值。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Scenario {
    pub id: Uuid,
    pub project_id: Uuid,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// 分类标签（场景库过滤用；空 = 未分类）。
    #[serde(default)]
    pub category: String,
    /// 所属业务目录（None = 未分类）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_id: Option<Uuid>,
    /// 标签（场景库过滤 / 批量打标用；空 = 无标签）。
    #[serde(default)]
    pub tags: Vec<String>,
    /// 收藏标记（场景库列表置顶）。
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub sort_order: i64,
    #[serde(default)]
    pub steps: Vec<ScenarioStep>,
    /// 自定义脚本（脚本视图编辑后的持久化版本）；None / 空 = 未自定义，
    /// 脚本视图实时由 steps 生成。手动步骤始终是执行真源。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<String>,
    /// Setup 步骤（主步骤之前执行；失败 → 主步骤全部跳过，Teardown 仍执行）。
    #[serde(default)]
    pub setup: Vec<ScenarioStep>,
    /// Teardown 步骤（主步骤结束后执行；失败 / 超时 / 取消时尽可能执行；
    /// 写操作自动注入幂等键防重复清理副作用）。
    #[serde(default)]
    pub teardown: Vec<ScenarioStep>,
    /// Teardown 自动清理开关（false = 不自动执行 Teardown，需手动触发）。
    #[serde(default = "default_true")]
    pub teardown_enabled: bool,
    /// 数据驱动测试的数据集（多组数据独立执行、变量隔离）。
    #[serde(default)]
    pub data_sets: Vec<DataSet>,
    /// 单次运行变量（每次运行开始时求值一次，后续步骤复用）。
    #[serde(default)]
    pub variables: Vec<ScenarioVariable>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// 同步远端类型（存储层枚举，与 miyo-sync::RemoteKind 对应）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum SyncRemoteKind {
    Git,
    S3,
    Db,
}

/// Mock 请求日志条目（Mock 服务内存环形缓冲，最近 N 条；命中可见化 + 未匹配诊断）。
///
/// `source` 为稳定键（rule | example | default），展示文案由前端按语言映射；
/// 未匹配请求 `matched = false` 且 status 恒为 404。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct MockRequestLog {
    pub at: DateTime<Utc>,
    pub method: String,
    pub path: String,
    pub status: u16,
    pub matched: bool,
    pub source: String,
    pub rule_id: Option<Uuid>,
    /// 规则名（示例 / 默认来源为接口的 method+path）。
    pub source_name: String,
}

/// 团队同步远端：团队绑定的快照仓库（git / S3 / db）。
///
/// 一个团队一个远端路径（不同团队可复用同一路径）；推/拉按项目触发，
/// 同一仓库内按 `projects/{project_id}.json` 分文件存放各项目快照。
/// `config` 为 RemoteConfig（miyo-sync）的 JSON（含 kind tag），存储层不解析内容。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SyncRemote {
    pub id: Uuid,
    pub team_id: Uuid,
    pub kind: SyncRemoteKind,
    pub config: serde_json::Value,
    /// 上次成功同步的远端 revision。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_synced_revision: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// 项目。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Project {
    pub id: Uuid,
    pub name: String,
    pub description: String,
    pub variables: HashMap<String, String>,
    /// 所属团队：None 视为默认团队（兼容无团队信息的旧备份 v3）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team_id: Option<Uuid>,
    /// 该项目 Mock 服务的固定端口。None = 下次启动时自动分配并写回。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mock_port: Option<u16>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// 文件夹。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Folder {
    pub id: Uuid,
    pub project_id: Uuid,
    pub parent_id: Option<Uuid>,
    pub name: String,
    pub sort_order: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// 集成测试业务目录（多级文件夹）。
///
/// 与接口 Folder 结构同形但独立成表：接口树与场景目录的组织方式互不影响，
/// 删除场景目录不应波及接口，反之亦然。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ScenarioFolder {
    pub id: Uuid,
    pub project_id: Uuid,
    pub parent_id: Option<Uuid>,
    pub name: String,
    pub sort_order: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// 接口。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Endpoint {
    pub id: Uuid,
    pub project_id: Uuid,
    pub folder_id: Option<Uuid>,
    pub name: String,
    pub method: HttpMethod,
    pub path: String,
    pub description: String,
    pub status: EndpointStatus,
    pub sort_order: i64,
    pub request: RequestSpec,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// 接口摘要：接口树 / 搜索 / 分页列表使用的轻量 DTO（不含 RequestSpec）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct EndpointSummary {
    pub id: Uuid,
    pub project_id: Uuid,
    pub folder_id: Option<Uuid>,
    pub name: String,
    pub method: HttpMethod,
    pub path: String,
    pub description: String,
    pub status: EndpointStatus,
    pub sort_order: i64,
}

/// 环境变量（支持远程 / 本地双值：本地值优先覆盖远程值）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct EnvironmentVariable {
    pub key: String,
    /// 远程 / 公共值。
    pub remote_value: String,
    /// 本地私有覆盖值。
    #[serde(default)]
    pub local_value: String,
    /// 是否参与注入（关闭后该变量不进入请求变量表）。
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// 本地覆盖开关（显式三态，允许区分「覆盖为空串」与「未设置覆盖」）：
    /// - `Some(true)`：启用覆盖，生效值取 local_value（允许显式空串）；
    /// - `Some(false)`：停用覆盖，生效值恒取 remote_value；
    /// - `None`：旧兼容行为——local_value 非空（trim 后）优先，否则回退 remote_value。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_override: Option<bool>,
    /// 密钥型变量标注（前端默认掩码 + 导出脱敏计数口径）：
    /// `None` = 未显式标注，UI / 导出回退键名启发式（is_sensitive_key）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sensitive: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// 全局参数注入位置。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum GlobalParamLocation {
    /// 拼入每个请求的 URL 查询参数。
    #[default]
    Query,
    /// 注入每个请求的请求头。
    Header,
}

/// 全局参数（注入制）：每个请求自动附加的 key/value。
///
/// 与「全局变量」的区别：
/// - 全局变量是「引用制」——请求里写 `{{name}}` 才按名替换；
/// - 全局参数是「注入制」——定义后每个请求自动并入 query / header，无需手动写。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GlobalParam {
    pub key: String,
    pub value: String,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub location: GlobalParamLocation,
}

/// 环境（项目维度）。
///
/// 环境按项目归属（哪个项目就编辑哪个项目的环境），每个环境持有
/// 单一前置 Base URL `base_url`（可包含 `{{变量}}`）与一组结构化
/// 环境变量 `variables`（本地值覆盖远程值）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Environment {
    pub id: Uuid,
    /// 归属项目（环境随项目删除级联清理）。
    pub project_id: Uuid,
    pub name: String,
    /// 前置 Base URL，如 `http://dev-test01.redotpay.inet:8092`（可包含 `{{变量}}`）。
    #[serde(default)]
    pub base_url: String,
    /// 结构化环境变量列表。
    #[serde(default)]
    pub variables: Vec<EnvironmentVariable>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl EnvironmentVariable {
    /// 生效值（本地覆盖三态）：
    /// - 显式启用覆盖 → 本地值（允许显式空串）；
    /// - 显式停用覆盖 → 远程值；
    /// - 未标注 → 旧兼容行为：本地值非空（trim 后）优先，否则远程值。
    pub fn effective_value(&self) -> &str {
        match self.local_override {
            Some(true) => self.local_value.trim(),
            Some(false) => self.remote_value.trim(),
            None => {
                let local = self.local_value.trim();
                if local.is_empty() {
                    self.remote_value.trim()
                } else {
                    local
                }
            }
        }
    }

    pub fn is_effective(&self) -> bool {
        self.enabled && !self.effective_value().is_empty()
    }
}

impl Environment {
    /// 生效环境变量扁平表（仅 enabled；本地值优先）。
    pub fn effective_variables(&self) -> HashMap<String, String> {
        self.variables
            .iter()
            .filter(|v| v.is_effective())
            .map(|v| (v.key.trim().to_string(), v.effective_value().to_string()))
            .collect()
    }
}

/// 响应示例。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ResponseExample {
    pub id: Uuid,
    pub endpoint_id: Uuid,
    pub name: String,
    pub status: u16,
    pub headers: HashMap<String, String>,
    pub body: String,
    pub content_type: String,
    /// 响应字段文档（JSON Pointer → 注释；设计页结构化编辑器用）。
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub docs: HashMap<String, FieldDoc>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// 请求用例（请求快照）。
///
/// 保存接口某次请求的完整 `RequestSpec`（参数 / 认证 / 请求头 / Body / 超时等），
/// 可一键回填编辑器复用，避免反复手工拼装。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct RequestExample {
    pub id: Uuid,
    pub endpoint_id: Uuid,
    pub name: String,
    pub request: RequestSpec,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// 测试用例运行状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum TestCaseStatus {
    Success,
    Failed,
    Untested,
}

impl TestCaseStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            TestCaseStatus::Success => "Success",
            TestCaseStatus::Failed => "Failed",
            TestCaseStatus::Untested => "Untested",
        }
    }

    pub fn parse(s: &str) -> Option<TestCaseStatus> {
        match s {
            "Success" => Some(TestCaseStatus::Success),
            "Failed" => Some(TestCaseStatus::Failed),
            "Untested" => Some(TestCaseStatus::Untested),
            _ => None,
        }
    }
}

/// 测试用例（Apifox 风格用例管理）。
///
/// 每个用例保存一次调用的独立快照：URL 路径 + 路径变量 + Query 参数 + 请求头 +
/// Body，可单独运行、一键回填调试页重新调用。`request_id` 关联主接口（`endpoints`）。
/// 断言 / 提取为引擎方言 JSON 数组透传（同场景步骤的 extract / assertions 形状），
/// 由 `miyo-test` 引擎求值；`auth` / `timeout_ms` / `disable_cookies` 为用例级
/// 执行控制覆盖（None / 0 = 沿用接口与全局默认）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TestCase {
    pub id: Uuid,
    /// 关联的主接口 ID（endpoints.id）。
    pub request_id: Uuid,
    pub name: String,
    /// 用例分组：正向 / 负向 / 边界值 / 安全性 / 其他。
    pub category: String,
    /// 用例文件夹（自由分组名，如「Dlocal 渠道」）；空 = 未分组。
    /// 单层分组：渠道 → 场景的归类需求，不需要独立实体与树形结构。
    #[serde(default)]
    pub folder: String,
    pub method: HttpMethod,
    pub url_path: String,
    /// URL 路径变量取值（`/users/{id}` 里的 id）。缺了它单跑会把字面量
    /// `{id}` 发出去，故与 params 同级随用例快照保存。
    #[serde(default)]
    pub path_variables: Vec<KeyValue>,
    pub params: Vec<KeyValue>,
    pub headers: Vec<KeyValue>,
    /// body 类型标识：json / form-data / raw / urlencoded / graphql / binary / none。
    pub body_type: String,
    pub body_content: String,
    /// 断言规则（miyo-test `AssertionSpec` 形状 JSON 数组透传；空 = 无断言，
    /// 维持「2xx-3xx 即通过」语义）。
    #[serde(default)]
    pub assertions: serde_json::Value,
    /// 变量提取规则（miyo-test `ExtractSpec` 形状 JSON 数组透传）。
    #[serde(default)]
    pub extractors: serde_json::Value,
    /// 用例级认证覆盖（None = 继承接口快照原状，即 none）。
    #[serde(default)]
    pub auth: Option<AuthSpec>,
    /// 用例级超时覆盖毫秒（None = 沿用接口 → 全局 → 300s 三重兜底）。
    #[serde(default)]
    pub timeout_ms: Option<u64>,
    /// 禁用 Cookie 回放。
    #[serde(default)]
    pub disable_cookies: bool,
    /// 组内排序（拖拽排序写回；同值按 created_at 稳定序）。
    #[serde(default)]
    pub sort_order: i64,
    pub last_run_status: TestCaseStatus,
    /// 最近一次执行时间（落执行历史时同步回写）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_run_at: Option<DateTime<Utc>>,
    /// 最近一次执行断言通过 / 失败数（无断言为 NULL）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_run_ok: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_run_fail: Option<u32>,
    pub created_at: DateTime<Utc>,
}

/// 测试用例执行历史（每次运行一行，append-only；修改用例不覆盖历史）。
///
/// `results_json` 为 `EndpointResult` 快照（正文 64KB 截断 + 敏感头/变量
/// 脱敏在写入方完成，与 scenario_runs 同口径）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TestCaseRun {
    pub id: Uuid,
    pub case_id: Uuid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endpoint_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment_id: Option<Uuid>,
    pub started_at: DateTime<Utc>,
    pub finished_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<f64>,
    pub status: TestCaseStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_code: Option<u16>,
    #[serde(default)]
    pub ok_count: u32,
    #[serde(default)]
    pub fail_count: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub results_json: String,
}

/// 用例执行历史列表摘要：不含 `results_json`（每条最大 64KB×步数，列表页
/// 不需要全文；详情走 `get_test_case_run` 按需取——与 scenario_runs 的
/// summary 范式一致）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TestCaseRunSummary {
    pub id: Uuid,
    pub case_id: Uuid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endpoint_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment_id: Option<Uuid>,
    pub started_at: DateTime<Utc>,
    pub finished_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<f64>,
    pub status: TestCaseStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_code: Option<u16>,
    #[serde(default)]
    pub ok_count: u32,
    #[serde(default)]
    pub fail_count: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl TestCaseRunSummary {
    /// 从完整记录提取摘要（丢弃 results_json 正文）。
    pub fn from_run(run: TestCaseRun) -> Self {
        TestCaseRunSummary {
            id: run.id,
            case_id: run.case_id,
            endpoint_id: run.endpoint_id,
            environment_id: run.environment_id,
            started_at: run.started_at,
            finished_at: run.finished_at,
            duration_ms: run.duration_ms,
            status: run.status,
            status_code: run.status_code,
            ok_count: run.ok_count,
            fail_count: run.fail_count,
            error: run.error,
        }
    }
}

/// Mock 匹配条件项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct MockMatchItem {
    pub key: String,
    pub value: String,
}

/// 自定义 Mock 规则。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct MockRule {
    pub id: Uuid,
    pub project_id: Uuid,
    pub endpoint_id: Option<Uuid>,
    pub name: String,
    pub method: HttpMethod,
    pub path: String,
    pub match_query: Vec<MockMatchItem>,
    pub match_headers: Vec<MockMatchItem>,
    pub response_status: u16,
    pub response_headers: HashMap<String, String>,
    pub response_body_template: String,
    pub delay_ms: u64,
    /// 故障注入：百分之多少的命中请求返回 fault_status（0 = 关闭）。
    #[serde(default)]
    pub fault_rate_pct: u8,
    /// 故障注入时的状态码（默认 500）。
    #[serde(default = "default_fault_status")]
    pub fault_status: u16,
    pub enabled: bool,
    pub priority: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// 单次测试运行结果。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TestRun {
    pub id: Uuid,
    pub project_id: Uuid,
    pub environment_id: Option<Uuid>,
    pub name: String,
    pub result_json: String,
    pub started_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
}

/// 场景运行历史（scenario_runs 表）：run_scenario 每次完成落一行，
/// 供结果面板回看与重开恢复；id 即前端生成的 run_id。
///
/// `results_json` / `variables_json` / `meta_json` 为 JSON 透传（与 IPC
/// 形状一致），schema 演进无需迁移；响应正文保留（64KB 上限，超限标记
/// `history_truncated`），敏感头 / 敏感变量落库前脱敏。
/// `meta_json`（迁移 0024）：`{startedAt, steps（配置快照）,
/// initialVars（脱敏）, stopOnFailure, warnings}` —— 历史基于当时配置
/// 快照回看 / 重跑；旧行 NULL 视为无快照。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ScenarioRun {
    pub id: Uuid,
    pub scenario_id: Uuid,
    pub environment_id: Option<Uuid>,
    /// 开始时刻（迁移 0038；旧行为 None）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<DateTime<Utc>>,
    /// 完成时刻（落库前取 now）。
    pub finished_at: DateTime<Utc>,
    /// 步骤耗时合计（毫秒）。
    pub duration_ms: Option<f64>,
    pub total_steps: i64,
    pub ok_count: i64,
    pub fail_count: i64,
    pub skipped_count: i64,
    pub cancelled: bool,
    pub stopped_on_failure: bool,
    pub results_json: String,
    pub variables_json: String,
    /// 运行时的场景名快照（场景改名后历史仍可读；迁移 0037）。
    #[serde(default)]
    pub scenario_name: String,
    /// 运行时的业务目录快照（迁移 0037）。
    #[serde(default)]
    pub folder_id: Option<Uuid>,
    /// 触发方式：manual / matrix / batch（迁移 0037）。
    #[serde(default = "default_trigger")]
    pub trigger: String,
    /// 所属批次（batch 触发；迁移 0037）。
    #[serde(default)]
    pub batch_id: Option<Uuid>,
    /// 失败分类（迁移 0037；无失败为 None）。
    #[serde(default)]
    pub failure_kind: Option<String>,
    /// 首个失败步骤位次（启用步骤 0-based；迁移 0039；旧行 / 成功为 None）。
    #[serde(default)]
    pub failed_step_index: Option<i64>,
    /// 首个失败步骤名称（迁移 0039；旧行 / 成功为 None）。
    #[serde(default)]
    pub failed_step_name: Option<String>,
    /// 运行元信息（迁移 0024；旧行为 NULL）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta_json: Option<String>,
}

// ---------------------------------------------------------------------------
// 测试套件与批量执行（Test Suite / Test Run Batch）
// ---------------------------------------------------------------------------

/// 测试套件：项目级「场景集合」，只保存场景引用 + 排序 + 启用，
/// 不复制场景步骤（同一场景可被多个套件引用）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TestSuite {
    pub id: Uuid,
    pub project_id: Uuid,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// 归属业务目录（复用场景目录树；None = 未分类）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// 套件成员：场景引用 + 套件内顺序 + 启用开关。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TestSuiteItem {
    pub id: Uuid,
    pub suite_id: Uuid,
    pub scenario_id: Uuid,
    #[serde(default)]
    pub sort_order: i64,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

/// 批次状态（七态；`interrupted` 专指应用异常退出 / 进程被杀后恢复标记，
/// 与用户主动取消、真实失败严格区分）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum TestBatchStatus {
    Pending,
    Running,
    Paused,
    Completed,
    Failed,
    Cancelled,
    Interrupted,
}

impl TestBatchStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            TestBatchStatus::Pending => "pending",
            TestBatchStatus::Running => "running",
            TestBatchStatus::Paused => "paused",
            TestBatchStatus::Completed => "completed",
            TestBatchStatus::Failed => "failed",
            TestBatchStatus::Cancelled => "cancelled",
            TestBatchStatus::Interrupted => "interrupted",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "pending" => TestBatchStatus::Pending,
            "running" => TestBatchStatus::Running,
            "paused" => TestBatchStatus::Paused,
            "completed" => TestBatchStatus::Completed,
            "failed" => TestBatchStatus::Failed,
            "cancelled" => TestBatchStatus::Cancelled,
            "interrupted" => TestBatchStatus::Interrupted,
            _ => return None,
        })
    }

    /// 终态（不可再恢复 / 续跑）。
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            TestBatchStatus::Completed
                | TestBatchStatus::Failed
                | TestBatchStatus::Cancelled
                | TestBatchStatus::Interrupted
        )
    }
}

/// 执行模式：串行（默认）/ 并行（受最大并发数约束）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum TestBatchMode {
    Serial,
    Parallel,
}

impl TestBatchMode {
    pub fn as_str(self) -> &'static str {
        match self {
            TestBatchMode::Serial => "serial",
            TestBatchMode::Parallel => "parallel",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "serial" => TestBatchMode::Serial,
            "parallel" => TestBatchMode::Parallel,
            _ => return None,
        })
    }
}

/// 失败处理策略。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum TestFailurePolicy {
    /// 失败后继续执行后续场景（默认）。
    Continue,
    /// 失败后立即停止，未执行的场景标记 skipped。
    Stop,
    /// 失败后按 retry_count 重试，仍失败则继续后续场景。
    Retry,
    /// 失败后跳过尚未开始的场景（批次按 completed 收尾，区分于 stop 的 failed）。
    SkipDependents,
}

impl TestFailurePolicy {
    pub fn as_str(self) -> &'static str {
        match self {
            TestFailurePolicy::Continue => "continue",
            TestFailurePolicy::Stop => "stop",
            TestFailurePolicy::Retry => "retry",
            TestFailurePolicy::SkipDependents => "skip_dependents",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "continue" => TestFailurePolicy::Continue,
            "stop" => TestFailurePolicy::Stop,
            "retry" => TestFailurePolicy::Retry,
            "skip_dependents" => TestFailurePolicy::SkipDependents,
            _ => return None,
        })
    }
}

/// 批次明细状态（与批次状态分开：明细没有 paused，新增 interrupted）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum TestBatchItemStatus {
    Pending,
    Running,
    Passed,
    Failed,
    Skipped,
    Cancelled,
    Interrupted,
}

impl TestBatchItemStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            TestBatchItemStatus::Pending => "pending",
            TestBatchItemStatus::Running => "running",
            TestBatchItemStatus::Passed => "passed",
            TestBatchItemStatus::Failed => "failed",
            TestBatchItemStatus::Skipped => "skipped",
            TestBatchItemStatus::Cancelled => "cancelled",
            TestBatchItemStatus::Interrupted => "interrupted",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "pending" => TestBatchItemStatus::Pending,
            "running" => TestBatchItemStatus::Running,
            "passed" => TestBatchItemStatus::Passed,
            "failed" => TestBatchItemStatus::Failed,
            "skipped" => TestBatchItemStatus::Skipped,
            "cancelled" => TestBatchItemStatus::Cancelled,
            "interrupted" => TestBatchItemStatus::Interrupted,
            _ => return None,
        })
    }

    pub fn is_terminal(self) -> bool {
        !matches!(
            self,
            TestBatchItemStatus::Pending | TestBatchItemStatus::Running
        )
    }
}

/// 批量执行批次（一次「运行套件 / 勾选场景 / 文件夹批量」的持久化记录）。
///
/// 计数列在每次明细状态变化后重算写回：列表页 / 崩溃恢复不依赖内存态。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TestRunBatch {
    pub id: Uuid,
    pub project_id: Uuid,
    /// 来源套件（None = 手动勾选 / 文件夹批量执行的临时批次）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suite_id: Option<Uuid>,
    /// 重跑来源批次（失败重试 / 整批重跑都会新建批次，不覆盖原记录）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_batch_id: Option<Uuid>,
    pub environment_id: Option<Uuid>,
    pub status: TestBatchStatus,
    pub mode: TestBatchMode,
    pub concurrency: i64,
    pub failure_policy: TestFailurePolicy,
    pub retry_count: i64,
    pub skip_disabled: bool,
    /// 套件级变量上下文（迁移 0040）：串行执行时前一个场景提取的变量
    /// 合并进下一个场景；默认 false（旧行为）。
    #[serde(default)]
    pub pass_vars: bool,
    pub total_count: i64,
    pub passed_count: i64,
    pub failed_count: i64,
    pub skipped_count: i64,
    pub cancelled_count: i64,
    pub running_count: i64,
    pub pending_count: i64,
    pub started_at: Option<DateTime<Utc>>,
    pub finished_at: Option<DateTime<Utc>>,
    pub duration_ms: Option<f64>,
    pub created_at: DateTime<Utc>,
}

/// 批次明细：单个场景在批次中的执行记录。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TestRunBatchItem {
    pub id: Uuid,
    pub batch_id: Uuid,
    pub scenario_id: Uuid,
    /// 场景名快照（场景改名 / 删除后报告仍可读）。
    #[serde(default)]
    pub scenario_name: String,
    pub status: TestBatchItemStatus,
    pub sort_order: i64,
    /// 已执行次数（失败重试策略下 > 1）。
    #[serde(default)]
    pub attempt: i64,
    pub duration_ms: Option<f64>,
    pub error_message: Option<String>,
    /// 对应的单场景执行记录（scenario_runs.id）。
    pub execution_record_id: Option<Uuid>,
    /// 首个失败步骤位次（启用步骤 0-based；迁移 0037）。
    #[serde(default)]
    pub failed_step_index: Option<i64>,
    /// 首个失败步骤名称（迁移 0037）。
    #[serde(default)]
    pub failed_step_name: Option<String>,
    /// 失败分类（迁移 0037；无失败为 None）。
    #[serde(default)]
    pub failure_kind: Option<String>,
    pub started_at: Option<DateTime<Utc>>,
    pub finished_at: Option<DateTime<Utc>>,
}

/// 统一执行历史行（项目级 / 场景级历史页；不含完整 results_json）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct RunHistoryRow {
    pub id: Uuid,
    pub scenario_id: Uuid,
    /// 运行时的场景名快照（场景改名后历史仍可读）。
    pub scenario_name: String,
    /// 运行时所属业务目录快照。
    pub folder_id: Option<Uuid>,
    pub environment_id: Option<Uuid>,
    /// manual / matrix / batch。
    pub trigger: String,
    /// 所属批次（batch 触发）。
    pub batch_id: Option<Uuid>,
    /// ok / fail / cancelled。
    pub status: String,
    /// 开始时刻（旧行为 None）。
    pub started_at: Option<DateTime<Utc>>,
    pub finished_at: DateTime<Utc>,
    pub duration_ms: Option<f64>,
    pub total_steps: i64,
    pub ok_count: i64,
    pub fail_count: i64,
    pub skipped_count: i64,
    /// 失败分类（无失败为 None）。
    pub failure_kind: Option<String>,
    /// 首个失败步骤位次（迁移 0039；旧行 / 成功为 None）。
    #[serde(default)]
    pub failed_step_index: Option<i64>,
    /// 首个失败步骤名称（迁移 0039；旧行 / 成功为 None）。
    #[serde(default)]
    pub failed_step_name: Option<String>,
    /// 失败后是否已有更新的成功运行（「失败场景是否已修复」）。
    #[serde(default)]
    pub recovered: bool,
}

/// 执行历史分页结果 + 当前筛选下的聚合统计。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct RunHistoryPage {
    pub rows: Vec<RunHistoryRow>,
    pub total: i64,
    pub ok_count: i64,
    pub fail_count: i64,
    pub cancelled_count: i64,
    pub page: i64,
    pub page_size: i64,
}

/// 请求历史。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct RequestHistory {
    pub id: Uuid,
    pub project_id: Uuid,
    pub endpoint_id: Option<Uuid>,
    pub method: String,
    pub url: String,
    pub status: Option<u16>,
    pub duration_ms: Option<u64>,
    pub request_summary_json: String,
    pub response_summary_json: String,
    pub created_at: DateTime<Utc>,
}

/// 自增序列（`{{$seq:key}}`）；`value` 为下一次输出值。key 为空字符串表示全局 `{{$seq}}`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SeqCounter {
    pub key: String,
    pub value: u64,
}

/// WebSocket 待发消息类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum WsMessageType {
    Text,
    Binary,
    Ping,
}

impl WsMessageType {
    pub fn as_str(&self) -> &'static str {
        match self {
            WsMessageType::Text => "text",
            WsMessageType::Binary => "binary",
            WsMessageType::Ping => "ping",
        }
    }
}

/// 持久化的 WebSocket 待发消息（断线 / 队列溢出时落库）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct WsMessageRecord {
    pub id: Uuid,
    pub message_type: WsMessageType,
    /// Text 为原文；Binary / Ping 为 base64 编码。
    pub payload: String,
    pub created_at: DateTime<Utc>,
}

// ---------------------------------------------------------------------------
// Java 方法实时调试（miyo-java 调试协议；Runtime = 目标 JVM 内嵌 SDK 端点）
// ---------------------------------------------------------------------------

/// Java 调试项目：Runtime 连接配置 + 安全策略（连接状态是运行时数据，不落库）。
///
/// `project_id` 可空——Java 调试项目可独立存在；关联 Miyo 项目后复用其
/// 环境变量与集成测试上下文。token 存 `auth_json`（AES-GCM 加密），模型层
/// 只带明文生命周期于内存（`auth_token`），序列化到前端时由 Command 层清空。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct JavaDebugProject {
    pub id: Uuid,
    /// 关联的 Miyo 项目（可空）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<Uuid>,
    pub name: String,
    /// 连接模式：`runtime`（SDK 嵌入端点，v1 兼容）/ `attach`（本地 JVM 动态注入）。
    #[serde(default)]
    pub mode: String,
    /// attach 模式的目标进程 pid（runtime 模式 None）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attach_pid: Option<i64>,
    /// 目标 JVM 启动时刻（epoch ms；重启识别——pid 复用时 vm_start 变化即更新本行）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vm_start_ms: Option<i64>,
    /// Runtime 地址（含 scheme，如 `http://127.0.0.1:9918`；attach 模式为
    /// `attach://<pid>` 占位，不参与连接）。
    pub runtime_endpoint: String,
    /// 关联环境（可空；工作台展示 + 变量来源）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment_id: Option<Uuid>,
    /// Bearer Token（仅内存；落库前由存储层加密进 auth_json）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth_token: Option<String>,
    /// 默认调用超时（毫秒）。
    pub timeout_ms: u64,
    /// 返回值截断阈值（字节）。
    pub max_result_bytes: usize,
    /// 最大并发调用数（SDK 侧同样限流）。
    pub max_concurrent: u32,
    #[serde(default)]
    pub description: String,
    /// 最近一次成功连接时刻（RFC3339；探测成功时刷新）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_connected_at: Option<DateTime<Utc>>,
    /// 最近一次握手返回的 Runtime 信息缓存（非权威，连接时刷新）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_info: Option<serde_json::Value>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Java 调用执行记录（历史 / 审计；大字段截断落库）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct JavaInvocationRecord {
    pub id: Uuid,
    pub project_id: Uuid,
    /// 关联的已保存方法 id（项目级资产调用时写入，即席探测调用为 None）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved_method_id: Option<Uuid>,
    /// 类全限定名（冗余自 method_id，展示 / 过滤用）。
    pub class_name: String,
    /// 稳定方法标识 `Class#method(Types)`。
    pub method_id: String,
    /// 人类可读签名（调用时快照）。
    #[serde(default)]
    pub method_signature: String,
    /// 入参 JSON 数组（超限截断）。
    #[serde(default)]
    pub arguments: serde_json::Value,
    /// 执行状态（java::InvocationStatus 序列化字符串：success/failed/…）。
    pub status: String,
    /// 返回值 JSON（截断后）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<serde_json::Value>,
    #[serde(default)]
    pub result_truncated: bool,
    /// 异常详情 `{ exception_type, message, stack_trace, cause_chain }`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exception: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<String>,
    pub created_at: DateTime<Utc>,
}

fn default_java_instance_kind() -> String {
    "auto".to_string()
}

fn default_java_target_mode() -> String {
    "attach".to_string()
}

/// Java 方法目录（项目内树形组织，对标 HTTP Folder）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct JavaFolder {
    pub id: Uuid,
    pub project_id: Uuid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<Uuid>,
    pub name: String,
    #[serde(default)]
    pub sort_order: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// 已保存 Java 方法的参数元信息（支持离线表单渲染与重放）。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SavedJavaParam {
    pub name: String,
    pub type_name: String,
    #[serde(default)]
    pub generic_type: String,
    #[serde(default)]
    pub required: bool,
}

/// 项目级已保存 Java 方法（对标 HTTP Endpoint：定义与运行目标分离）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SavedJavaMethod {
    pub id: Uuid,
    pub project_id: Uuid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_id: Option<Uuid>,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub sort_order: i64,
    pub class_name: String,
    pub method_id: String,
    pub method_name: String,
    #[serde(default)]
    pub method_signature: String,
    #[serde(default)]
    pub return_type: String,
    #[serde(default)]
    pub return_generic: String,
    #[serde(default)]
    pub static_method: bool,
    #[serde(default)]
    pub params: Vec<SavedJavaParam>,
    #[serde(default)]
    pub param_types: Vec<String>,
    #[serde(default = "default_java_instance_kind")]
    pub instance_kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bean_name: Option<String>,
    #[serde(default)]
    pub default_args: serde_json::Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
    #[serde(default = "default_java_target_mode")]
    pub target_mode: String,
    #[serde(default)]
    pub target_hint: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_run_status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_run_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[cfg(test)]
mod tests {
    #[test]
    fn csv_quoted_newlines_and_commas() {
        // RFC 4180：引号内双引号转义为 ""（`say ""hi""` → say "hi"）。
        let text = "name,note\n\"a,b\",\"line1\nline2\"\nc,\"say \"\"hi\"\"\"";
        let rows = match parse_csv_rows(text) {
            Some(r) => r,
            None => panic!("parse failed for: {text:?}"),
        };
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["name"], "a,b");
        assert_eq!(rows[0]["note"], "line1\nline2");
        assert_eq!(rows[1]["note"], "say \"hi\"");
        // 列数不齐 → None
        assert!(parse_csv_rows("a,b\n1\n").is_none());
        // CRLF
        let crlf = parse_csv_rows("k,v\r\n1,x\r\n").unwrap();
        assert_eq!(crlf[0]["k"], "1");
    }

    use super::*;

    #[test]
    fn http_method_roundtrip() {
        for m in HttpMethod::all() {
            let s = serde_json::to_string(m).unwrap();
            assert_eq!(s, format!("\"{}\"", m.as_str()));
            let back: HttpMethod = serde_json::from_str(&s).unwrap();
            assert_eq!(back, *m);
            let parsed: HttpMethod = m.as_str().parse().unwrap();
            assert_eq!(parsed, *m);
        }
        assert!("TRACE".parse::<HttpMethod>().is_err());
    }

    #[test]
    fn status_serde() {
        let s = serde_json::to_string(&EndpointStatus::Developing).unwrap();
        assert_eq!(s, "\"developing\"");
        let back: EndpointStatus = serde_json::from_str("\"released\"").unwrap();
        assert_eq!(back, EndpointStatus::Released);
    }

    #[test]
    fn request_spec_default_json_shape() {
        let spec = RequestSpec::default();
        let json = serde_json::to_value(&spec).unwrap();
        assert_eq!(json["params"], serde_json::json!([]));
        assert_eq!(json["auth"]["type"], "none");
        assert_eq!(json["body"]["mode"], "none");
        assert_eq!(json["timeout_ms"], serde_json::Value::Null);
        assert_eq!(json["follow_redirects"], true);
    }

    #[test]
    fn keyvalue_design_metadata_roundtrip() {
        let kv = KeyValue {
            key: "userId".into(),
            value: "1".into(),
            enabled: true,
            description: "用户 ID".into(),
            field_type: FieldType::Number,
            required: false,
            example: "42".into(),
        };
        let json = serde_json::to_value(&kv).unwrap();
        assert_eq!(json["field_type"], "number");
        assert_eq!(json["required"], false);
        assert_eq!(json["example"], "42");
        let back: KeyValue = serde_json::from_value(json).unwrap();
        assert_eq!(back, kv);
    }

    /// 旧数据兼容：缺省 field_type / required / example 时按默认值反序列化。
    #[test]
    fn keyvalue_legacy_json_defaults() {
        let legacy = serde_json::json!({
            "key": "page", "value": "1", "enabled": true, "description": ""
        });
        let kv: KeyValue = serde_json::from_value(legacy).unwrap();
        assert_eq!(kv.field_type, FieldType::String);
        assert!(kv.required);
        assert_eq!(kv.example, "");
        // 新字段序列化后仍可被旧读取方忽略（未知字段不报错由 serde 默认保证）。
        let full = serde_json::to_string(&KeyValue::new("a", "1")).unwrap();
        assert!(full.contains("\"field_type\":\"string\""));
        assert!(full.contains("\"required\":true"));
    }

    fn var(
        key: &str,
        remote: &str,
        local: &str,
        local_override: Option<bool>,
    ) -> EnvironmentVariable {
        EnvironmentVariable {
            key: key.into(),
            remote_value: remote.into(),
            local_value: local.into(),
            enabled: true,
            local_override,
            sensitive: None,
            description: None,
        }
    }

    /// 本地覆盖三态：显式启用（含显式空串）/ 显式停用 / 未标注走旧推断。
    #[test]
    fn env_var_effective_value_tri_state() {
        // 未标注（旧行为）：本地非空优先，否则远程。
        let v = var("a", "remote", "local", None);
        assert_eq!(v.effective_value(), "local");
        let v = var("a", "remote", "   ", None);
        assert_eq!(v.effective_value(), "remote");

        // 显式启用覆盖：空串也生效（区分「覆盖为空串」与「未设置覆盖」）。
        let v = var("a", "remote", "", Some(true));
        assert_eq!(v.effective_value(), "");
        // 显式停用覆盖：本地有值也不参与生效。
        let v = var("a", "remote", "local", Some(false));
        assert_eq!(v.effective_value(), "remote");
        // 停用后 is_effective 只看远程值。
        let v = var("a", "", "local", Some(false));
        assert!(!v.is_effective());
    }

    /// 旧 JSON（无 local_override / sensitive 字段）反序列化走 None，序列化时
    /// Option::is_none 跳过字段——落库 JSON 保持与旧客户端互通。
    #[test]
    fn env_var_legacy_json_compat() {
        let legacy = serde_json::json!({
            "key": "token", "remote_value": "abc", "local_value": "", "enabled": true
        });
        let v: EnvironmentVariable = serde_json::from_value(legacy).unwrap();
        assert_eq!(v.local_override, None);
        assert_eq!(v.sensitive, None);
        let json = serde_json::to_value(&v).unwrap();
        assert!(json.get("local_override").is_none());
        assert!(json.get("sensitive").is_none());
    }

    #[test]
    fn body_spec_binary_json_shape() {
        let body = BodySpec::Binary {
            path: "/tmp/a.png".into(),
        };
        let json = serde_json::to_value(&body).unwrap();
        assert_eq!(json["mode"], "binary");
        assert_eq!(json["path"], "/tmp/a.png");
        let back: BodySpec = serde_json::from_value(json).unwrap();
        assert_eq!(back, body);
    }

    #[test]
    fn auth_bearer_json_shape() {
        let auth = AuthSpec::Bearer {
            token: "{{token}}".into(),
        };
        let json = serde_json::to_value(&auth).unwrap();
        assert_eq!(json["type"], "bearer");
        assert_eq!(json["token"], "{{token}}");
        let back: AuthSpec = serde_json::from_value(json).unwrap();
        assert_eq!(back, auth);
    }

    #[test]
    fn auth_apikey_json_shape() {
        let auth = AuthSpec::ApiKey {
            key: "X-API-KEY".into(),
            value: "{{api_key}}".into(),
            location: ApiKeyLocation::Header,
        };
        let json = serde_json::to_value(&auth).unwrap();
        assert_eq!(json["type"], "apikey");
        assert_eq!(json["in"], "header");
        let back: AuthSpec = serde_json::from_value(json).unwrap();
        assert_eq!(back, auth);
    }

    #[test]
    fn auth_signing_types_json_shape_and_roundtrip() {
        // tag 命名与前端 `AuthSpec` 联合类型严格对应。
        let cases: Vec<(AuthSpec, &str)> = vec![
            (
                AuthSpec::Digest {
                    username: "u".into(),
                    password: "p".into(),
                },
                "digest",
            ),
            (
                AuthSpec::Hawk {
                    key_id: "id-1".into(),
                    key: "k".into(),
                },
                "hawk",
            ),
            (
                AuthSpec::AwsV4 {
                    access_key: "AK".into(),
                    secret_key: "SK".into(),
                    region: "cn-north-1".into(),
                    service: "s3".into(),
                    session_token: None,
                },
                "awsv4",
            ),
            (
                AuthSpec::Hmac {
                    access_key: "ak".into(),
                    secret_key: "sk".into(),
                },
                "hmac",
            ),
        ];
        for (auth, tag) in cases {
            let json = serde_json::to_value(&auth).unwrap();
            assert_eq!(json["type"], tag);
            let back: AuthSpec = serde_json::from_value(json).unwrap();
            assert_eq!(back, auth);
        }
        // session_token 为空时不序列化（紧凑存储）。
        let json = serde_json::to_value(&AuthSpec::AwsV4 {
            access_key: String::new(),
            secret_key: String::new(),
            region: String::new(),
            service: String::new(),
            session_token: None,
        })
        .unwrap();
        assert!(json.get("session_token").is_none());
    }

    #[test]
    fn body_urlencoded_json_shape() {
        let body = BodySpec::UrlEncoded {
            fields: vec![KeyValue::new("a", "1")],
        };
        let json = serde_json::to_value(&body).unwrap();
        assert_eq!(json["mode"], "urlencoded");
        assert_eq!(json["fields"][0]["key"], "a");
        let back: BodySpec = serde_json::from_value(json).unwrap();
        assert_eq!(back, body);
    }

    #[test]
    fn oauth2_json_shape_and_roundtrip() {
        let auth = AuthSpec::OAuth2 {
            client_id: "my-client".into(),
            client_secret: "s3cret".into(),
            auth_url: "https://idp.example.com/authorize".into(),
            token_url: "https://idp.example.com/token".into(),
            scope: "openid profile".into(),
            redirect_uri: "http://127.0.0.1:9090/callback".into(),
            grant: OAuth2Grant::default(),
            username: None,
            password: None,
            token: Some(OAuth2Token {
                access_token: "at-1".into(),
                token_type: "Bearer".into(),
                refresh_token: Some("rt-1".into()),
                expires_at: chrono::Utc::now() + chrono::Duration::hours(1),
            }),
            use_pkce: None,
        };
        let json = serde_json::to_value(&auth).unwrap();
        assert_eq!(json["type"], "oauth2");
        assert_eq!(json["client_id"], "my-client");
        assert_eq!(json["token"]["access_token"], "at-1");
        let back: AuthSpec = serde_json::from_value(json).unwrap();
        assert_eq!(back, auth);
    }

    #[test]
    fn oauth2_without_token_serializes_compact() {
        let auth = AuthSpec::OAuth2 {
            client_id: "c".into(),
            client_secret: "s".into(),
            auth_url: String::new(),
            token_url: String::new(),
            scope: String::new(),
            redirect_uri: String::new(),
            grant: OAuth2Grant::default(),
            username: None,
            password: None,
            token: None,
            use_pkce: None,
        };
        let json = serde_json::to_value(&auth).unwrap();
        assert!(json.get("token").is_none());
    }

    #[test]
    fn oauth2_token_status_transitions() {
        let make = |hours: i64| AuthSpec::OAuth2 {
            client_id: String::new(),
            client_secret: String::new(),
            auth_url: String::new(),
            token_url: String::new(),
            scope: String::new(),
            redirect_uri: String::new(),
            grant: OAuth2Grant::default(),
            username: None,
            password: None,
            token: Some(OAuth2Token {
                access_token: String::new(),
                token_type: String::new(),
                refresh_token: None,
                expires_at: chrono::Utc::now() + chrono::Duration::hours(hours),
            }),
            use_pkce: None,
        };
        assert_eq!(make(1).oauth2_status(), Some(OAuth2Status::Valid));
        // 30 秒后过期 → 即将过期
        let soon = AuthSpec::OAuth2 {
            client_id: String::new(),
            client_secret: String::new(),
            auth_url: String::new(),
            token_url: String::new(),
            scope: String::new(),
            redirect_uri: String::new(),
            grant: OAuth2Grant::default(),
            username: None,
            password: None,
            token: Some(OAuth2Token {
                access_token: String::new(),
                token_type: String::new(),
                refresh_token: None,
                expires_at: chrono::Utc::now() + chrono::Duration::seconds(30),
            }),
            use_pkce: None,
        };
        assert_eq!(soon.oauth2_status(), Some(OAuth2Status::ExpiringSoon));
        // 已过期
        let expired = AuthSpec::OAuth2 {
            client_id: String::new(),
            client_secret: String::new(),
            auth_url: String::new(),
            token_url: String::new(),
            scope: String::new(),
            redirect_uri: String::new(),
            grant: OAuth2Grant::default(),
            username: None,
            password: None,
            token: Some(OAuth2Token {
                access_token: String::new(),
                token_type: String::new(),
                refresh_token: None,
                expires_at: chrono::Utc::now() - chrono::Duration::seconds(1),
            }),
            use_pkce: None,
        };
        assert_eq!(expired.oauth2_status(), Some(OAuth2Status::Expired));
        // 无 token
        let none = AuthSpec::OAuth2 {
            client_id: String::new(),
            client_secret: String::new(),
            auth_url: String::new(),
            token_url: String::new(),
            scope: String::new(),
            redirect_uri: String::new(),
            grant: OAuth2Grant::default(),
            username: None,
            password: None,
            token: None,
            use_pkce: None,
        };
        assert_eq!(none.oauth2_status(), Some(OAuth2Status::Unauthorized));
        assert_eq!(AuthSpec::None.oauth2_status(), None);
    }
}
