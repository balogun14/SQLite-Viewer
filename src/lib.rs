// Deny usage of print and eprint as it won't have same result
// in WASI as if doing in standard program, you must really know
// what you are doing to disable that lint (and you don't know)
#![deny(clippy::print_stdout)]
#![deny(clippy::print_stderr)]

use std::collections::HashMap;

use anyhow::Result;
use lapce_plugin::{
    psp_types::{
        lsp_types::{
            notification::{
                DidChangeTextDocument, DidOpenTextDocument, DidSaveTextDocument, Initialized,
            },
            request::{Completion, HoverRequest, Initialize},
            CompletionItem, CompletionItemKind, CompletionList, CompletionResponse,
            DidChangeTextDocumentParams, DidOpenTextDocumentParams, DidSaveTextDocumentParams,
            Hover, HoverContents, HoverParams, HoverProviderCapability, InitializeParams,
            InitializeResult, MarkupContent, MarkupKind, MessageType, Position, ServerCapabilities,
            ServerInfo, TextDocumentSyncCapability, TextDocumentSyncKind, Url,
        },
        Notification, Request,
    },
    register_plugin, LapcePlugin, PLUGIN_RPC,
};
use serde_json::Value;

/// SQLite keywords for completion.
const SQLITE_KEYWORDS: &[&str] = &[
    "SELECT", "FROM", "WHERE", "INSERT", "UPDATE", "DELETE", "CREATE", "TABLE",
    "INDEX", "VIEW", "TRIGGER", "DROP", "ALTER", "JOIN", "LEFT", "RIGHT", "INNER",
    "OUTER", "ON", "GROUP", "ORDER", "BY", "HAVING", "LIMIT", "OFFSET", "VALUES",
    "INTO", "SET", "AND", "OR", "NOT", "NULL", "IS", "IN", "BETWEEN", "LIKE",
    "EXISTS", "CASE", "WHEN", "THEN", "ELSE", "END", "AS", "DISTINCT", "ALL",
    "UNION", "EXCEPT", "INTERSECT", "WITH", "RECURSIVE", "PRAGMA", "VACUUM",
    "ANALYZE", "ATTACH", "DETACH", "BEGIN", "COMMIT", "ROLLBACK", "SAVEPOINT",
    "RELEASE", "EXPLAIN", "QUERY", "PLAN",
];

/// SQLite functions for completion.
const SQLITE_FUNCTIONS: &[&str] = &[
    "abs", "changes", "char", "coalesce", "date", "datetime", "floor", "glob",
    "hex", "ifnull", "iif", "instr", "json", "json_array", "json_object",
    "last_insert_rowid", "length", "like", "lower", "ltrim", "max", "min",
    "nullif", "printf", "quote", "random", "randomblob", "replace", "round",
    "rtrim", "soundex", "sqlite_version", "strftime", "substr", "sum", "time",
    "total", "trim", "typeof", "upper", "zeroblob",
];

/// A small hover blurb for common SQLite functions.
fn function_doc(name: &str) -> Option<&'static str> {
    match name {
        "abs" => Some("`abs(X)` returns the absolute value of numeric argument X."),
        "coalesce" => Some("`coalesce(X, Y, ...)` returns the first non-NULL argument."),
        "ifnull" => Some("`ifnull(X, Y)` returns X if it is not NULL, otherwise Y."),
        "length" => Some("`length(X)` returns the number of characters (string) or bytes (blob)."),
        "lower" => Some("`lower(X)` returns a lower-case copy of string X."),
        "upper" => Some("`upper(X)` returns an upper-case copy of string X."),
        "max" => Some("`max(X, Y, ...)` returns the largest argument."),
        "min" => Some("`min(X, Y, ...)` returns the smallest argument."),
        "nullif" => Some("`nullif(X, Y)` returns X if X != Y, otherwise NULL."),
        "quote" => Some("`quote(X)` returns a SQL-literal rendering of X."),
        "round" => Some("`round(X, Y)` rounds X to Y decimal places."),
        "substr" => Some("`substr(X, Y, Z)` returns a substring of X starting at Y with length Z."),
        "trim" => Some("`trim(X, Y)` removes characters in Y from both ends of X."),
        "typeof" => Some("`typeof(X)` returns the storage class of X."),
        "strftime" => Some("`strftime(fmt, ...)` formats dates/times."),
        "sqlite_version" => Some("`sqlite_version()` returns the version string of SQLite."),
        "last_insert_rowid" => Some("`last_insert_rowid()` returns the rowid of the last insert."),
        _ => None,
    }
}

#[derive(Default)]
struct State {
    /// Path to the sqlite3 executable (from config or default).
    sqlite3_path: String,
    /// Optional path to a database used when executing SQL on save.
    database_path: String,
    /// Whether to run the SQL file against `database_path` on save.
    execute_on_save: bool,
    /// Cached document contents keyed by URI.
    documents: HashMap<Url, String>,
}

register_plugin!(State);

impl State {
    fn initialize(&mut self, id: u64, params: Value) -> Result<()> {
        let params: InitializeParams = serde_json::from_value(params)?;

        if let Some(options) = params.initialization_options.as_ref() {
            if let Some(sqlite) = options.get("sqlite") {
                if let Some(path) = sqlite.get("sqlite3Path").and_then(|v| v.as_str()) {
                    if !path.is_empty() {
                        self.sqlite3_path = path.to_string();
                    }
                }
                if let Some(path) = sqlite.get("databasePath").and_then(|v| v.as_str()) {
                    self.database_path = path.to_string();
                }
                if let Some(exec) = sqlite.get("executeOnSave").and_then(|v| v.as_bool()) {
                    self.execute_on_save = exec;
                }
            }
        }

        let result = InitializeResult {
            capabilities: ServerCapabilities {
                text_document_sync: Some(TextDocumentSyncCapability::Kind(
                    TextDocumentSyncKind::FULL,
                )),
                completion_provider: Some(lapce_plugin::psp_types::lsp_types::CompletionOptions {
                    resolve_provider: Some(false),
                    trigger_characters: Some(vec![".".to_string()]),
                    ..Default::default()
                }),
                hover_provider: Some(HoverProviderCapability::Simple(true)),
                ..Default::default()
            },
            server_info: Some(ServerInfo {
                name: "SQLite Viewer".to_string(),
                version: Some(env!("CARGO_PKG_VERSION").to_string()),
            }),
            offset_encoding: None,
        };

        PLUGIN_RPC.host_success(id, result)?;
        Ok(())
    }

    fn completion(&self, id: u64, _params: Value) -> Result<()> {
        let mut items: Vec<CompletionItem> = Vec::new();

        for kw in SQLITE_KEYWORDS {
            items.push(CompletionItem {
                label: kw.to_string(),
                kind: Some(CompletionItemKind::KEYWORD),
                insert_text: Some(kw.to_string()),
                ..Default::default()
            });
        }

        for func in SQLITE_FUNCTIONS {
            items.push(CompletionItem {
                label: func.to_string(),
                kind: Some(CompletionItemKind::FUNCTION),
                insert_text: Some(format!("{}($0)", func)),
                ..Default::default()
            });
        }

        PLUGIN_RPC.host_success(
            id,
            CompletionResponse::List(CompletionList {
                is_incomplete: false,
                items,
            }),
        )?;
        Ok(())
    }

    fn hover(&self, id: u64, params: Value) -> Result<()> {
        let params: HoverParams = serde_json::from_value(params)?;
        let uri = &params.text_document_position_params.text_document.uri;
        let position = params.text_document_position_params.position;

        let mut contents = MarkupContent {
            kind: MarkupKind::Markdown,
            value: "SQLite support for Lapce.\n\nCompletions and hover hints are provided for common SQLite keywords and functions.".to_string(),
        };

        if let Some(text) = self.documents.get(uri) {
            if let Some(word) = word_at_position(text, position) {
                if let Some(doc) = function_doc(&word) {
                    contents.value = doc.to_string();
                }
            }
        }

        PLUGIN_RPC.host_success(
            id,
            Hover {
                contents: HoverContents::Markup(contents),
                range: None,
            },
        )?;
        Ok(())
    }

    fn execute_sql(&self, text: &str) -> Result<()> {
        if self.database_path.is_empty() || !self.execute_on_save {
            return Ok(());
        }

        let result = PLUGIN_RPC.execute_process(
            self.sqlite3_path.clone(),
            vec![self.database_path.clone(), text.to_string()],
        )?;

        if result.success {
            let stdout = result.stdout.unwrap_or_default();
            let message = String::from_utf8_lossy(&stdout);
            let message = if message.trim().is_empty() {
                "SQL executed successfully.".to_string()
            } else {
                format!("SQL result:\n{}", message)
            };
            PLUGIN_RPC.window_log_message(MessageType::INFO, message)?;
        } else {
            let stderr = result.stderr.unwrap_or_default();
            let message = String::from_utf8_lossy(&stderr);
            PLUGIN_RPC.window_log_message(
                MessageType::ERROR,
                format!("SQL execution failed:\n{}", message),
            )?;
        }

        Ok(())
    }
}

impl LapcePlugin for State {
    fn handle_request(&mut self, id: u64, method: String, params: Value) {
        let result = match method.as_str() {
            Initialize::METHOD => self.initialize(id, params),
            Completion::METHOD => self.completion(id, params),
            HoverRequest::METHOD => self.hover(id, params),
            _ => Ok(()),
        };

        if let Err(e) = result {
            let _ = PLUGIN_RPC.window_show_message(
                MessageType::ERROR,
                format!("SQLite plugin error: {e}"),
            );
            let _ = PLUGIN_RPC.host_error(id, &e.to_string());
        }
    }

    fn handle_notification(&mut self, method: String, params: Value) {
        match method.as_str() {
            Initialized::METHOD => {}
            DidOpenTextDocument::METHOD => {
                if let Ok(params) = serde_json::from_value::<DidOpenTextDocumentParams>(params) {
                    let uri = params.text_document.uri.clone();
                    let text = params.text_document.text;
                    self.documents.insert(uri, text);
                }
            }
            DidChangeTextDocument::METHOD => {
                if let Ok(params) = serde_json::from_value::<DidChangeTextDocumentParams>(params) {
                    let uri = params.text_document.uri.clone();
                    if let Some(change) = params.content_changes.last() {
                        self.documents.insert(uri, change.text.clone());
                    }
                }
            }
            DidSaveTextDocument::METHOD => {
                if let Ok(params) = serde_json::from_value::<DidSaveTextDocumentParams>(params) {
                    let uri = &params.text_document.uri;
                    if let Some(text) = self.documents.get(uri) {
                        let _ = self.execute_sql(text);
                    }
                    let _ = PLUGIN_RPC.window_log_message(
                        MessageType::INFO,
                        format!("Saved SQL file: {uri}"),
                    );
                }
            }
            _ => {}
        }
    }
}

/// Extract the identifier at the given 0-based position.
fn word_at_position(text: &str, position: Position) -> Option<String> {
    let line = text.lines().nth(position.line as usize)?;
    let char_idx = line
        .char_indices()
        .nth(position.character as usize)
        .map(|(i, _)| i)
        .unwrap_or(line.len());

    let before = &line[..char_idx];
    let after = &line[char_idx..];

    let start = before
        .rfind(|c: char| !is_identifier_char(c))
        .map(|i| i + 1)
        .unwrap_or(0);
    let end_offset = after
        .find(|c: char| !is_identifier_char(c))
        .unwrap_or(after.len());

    let word = format!("{}{}", &before[start..], &after[..end_offset]);
    if word.is_empty() {
        None
    } else {
        Some(word.to_lowercase())
    }
}

fn is_identifier_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}
