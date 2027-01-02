pub mod curl_parser;
pub mod error;
pub mod model;
pub mod paths;
pub mod perf;
pub mod render;
pub mod sensitive;
pub mod text;
pub mod util;
pub mod variable;

pub use curl_parser::{parse_curl, CurlParsed};
pub use error::{not_found, openapi_error, script_error, validation, ws_error, AppError};
pub use model::*;
pub use render::{
    apply_global_params, apply_step_overrides, prepare_rendered, prepare_request, render_kv,
    render_spec, render_spec_typed,
};
pub use util::*;
pub use variable::{
    collect_dollar_refs, collect_var_refs, is_known_builtin, merge_variables, resolve_variables,
    resolve_variables_with, VariableMap, BUILTIN_CATALOG,
};

pub type Result<T> = std::result::Result<T, AppError>;
