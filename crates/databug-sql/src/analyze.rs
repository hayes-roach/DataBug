//! Lightweight semantic analysis over tokens: table references and aliases,
//! statement classification, safety checks and catalog-backed inspections.

use crate::lexer::{tokenize, TokKind, Token};
use crate::split::split_statements;
use std::ops::Range;
use databug_core::{Catalog, Dialect, ObjectKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableRef {
    /// The database of a `db.schema.table` (or `server.db.schema.table`)
    /// name: another database than the console's, as far as DataBug knows.
    pub database: Option<String>,
    pub schema: Option<String>,
    pub name: String,
    pub alias: Option<String>,
    /// Byte range of the name (relative to the analyzed text).
    pub span: Range<usize>,
    /// Defined by a CTE (`WITH name AS (...)`) rather than the catalog.
    pub is_cte: bool,
}

impl TableRef {
    pub fn matches_qualifier(&self, q: &str) -> bool {
        match &self.alias {
            Some(a) => a.eq_ignore_ascii_case(q),
            None => self.name.eq_ignore_ascii_case(q),
        }
    }
}

pub fn unquote(s: &str) -> String {
    let b = s.as_bytes();
    if b.len() >= 2 {
        let (f, l) = (b[0], b[b.len() - 1]);
        if (f == b'"' && l == b'"') || (f == b'`' && l == b'`') || (f == b'[' && l == b']') {
            return s[1..s.len() - 1].to_string();
        }
    }
    s.to_string()
}

/// The possibly qualified object name the byte offset `at` is on, as
/// `(schema, name)` without quotes: `dbo.usp_load`, `[etl].[load]`,
/// `public."Orders"`. A database prefix (`db.schema.name`) is dropped.
pub fn name_at(src: &str, at: usize, dialect: Dialect) -> Option<(Option<String>, String)> {
    let toks: Vec<Token> = tokenize(src, dialect).into_iter().filter(|t| t.kind != TokKind::Whitespace && t.kind != TokKind::Comment).collect();
    let is_name = |t: &Token| matches!(t.kind, TokKind::Ident | TokKind::QuotedIdent | TokKind::Keyword);
    let is_dot = |t: &Token| t.kind == TokKind::Punct && t.text(src) == ".";
    // the name token under the cursor, or just before it (cursor at its end)
    let i = toks.iter().position(|t| is_name(t) && t.start <= at && at < t.end).or_else(|| toks.iter().position(|t| is_name(t) && t.end == at))?;
    // extend to the whole dotted chain
    let mut a = i;
    while a >= 2 && is_dot(&toks[a - 1]) && is_name(&toks[a - 2]) && toks[a - 1].start == toks[a - 2].end && toks[a].start == toks[a - 1].end {
        a -= 2;
    }
    let mut b = i;
    while b + 2 < toks.len() && is_dot(&toks[b + 1]) && is_name(&toks[b + 2]) && toks[b + 1].start == toks[b].end && toks[b + 2].start == toks[b + 1].end {
        b += 2;
    }
    let parts: Vec<String> = (a..=b).step_by(2).map(|k| unquote(toks[k].text(src))).collect();
    let n = parts.len();
    let name = parts[n - 1].clone();
    let schema = (n >= 2).then(|| parts[n - 2].clone());
    Some((schema, name))
}

pub(crate) fn significant(toks: &[Token]) -> Vec<Token> {
    toks.iter().copied().filter(|t| !t.is_trivia()).collect()
}

const REF_INTRO: &[&str] = &["FROM", "JOIN", "UPDATE", "INTO", "TABLE"];
const ALIAS_STOP: &[&str] = &[
    "WHERE", "ON", "JOIN", "INNER", "LEFT", "RIGHT", "FULL", "CROSS", "GROUP", "ORDER", "LIMIT",
    "SET", "VALUES", "USING", "HAVING", "UNION", "EXCEPT", "INTERSECT", "WINDOW", "OFFSET",
    "FETCH", "FOR", "NATURAL", "LATERAL", "RETURNING", "SELECT", "OUTER", "WITH",
];

/// All table references in one statement, plus CTE names.
pub fn table_refs(src: &str, dialect: Dialect) -> Vec<TableRef> {
    let toks = significant(&tokenize(src, dialect));
    let mut refs = Vec::new();

    // CTE names: WITH [RECURSIVE] name [(cols)] AS (
    let mut i = 0;
    if toks.first().map(|t| t.is_kw(src, "WITH")).unwrap_or(false) {
        i = 1;
        if toks.get(i).map(|t| t.is_kw(src, "RECURSIVE")).unwrap_or(false) {
            i += 1;
        }
        while let Some(name) = toks.get(i).filter(|t| t.is_name()) {
            refs.push(TableRef {
                database: None,
                schema: None,
                name: unquote(name.text(src)),
                alias: None,
                span: name.start..name.end,
                is_cte: true,
            });
            i += 1;
            if toks.get(i).map(|t| t.is_punct(src, "(")).unwrap_or(false) {
                i = skip_parens(&toks, src, i);
            }
            if !toks.get(i).map(|t| t.is_kw(src, "AS")).unwrap_or(false) {
                break;
            }
            i += 1;
            while toks.get(i).map(|t| t.is_kw(src, "NOT") || t.text(src).eq_ignore_ascii_case("MATERIALIZED")).unwrap_or(false) {
                i += 1;
            }
            if !toks.get(i).map(|t| t.is_punct(src, "(")).unwrap_or(false) {
                break;
            }
            i = skip_parens(&toks, src, i);
            if toks.get(i).map(|t| t.is_punct(src, ",")).unwrap_or(false) {
                i += 1;
                continue;
            }
            break;
        }
    }
    let _ = i;

    let mut k = 0;
    while k < toks.len() {
        let t = toks[k];
        let intro = t.kind == TokKind::Keyword && REF_INTRO.iter().any(|kw| t.text(src).eq_ignore_ascii_case(kw));
        if !intro {
            k += 1;
            continue;
        }
        let is_from = t.is_kw(src, "FROM");
        k += 1;
        loop {
            // skip `ONLY`, `IF EXISTS`, `LATERAL`
            while toks.get(k).map(|t| t.is_kw(src, "ONLY") || t.is_kw(src, "LATERAL") || t.is_kw(src, "IF") || t.is_kw(src, "NOT") || t.is_kw(src, "EXISTS")).unwrap_or(false) {
                k += 1;
            }
            let Some(first) = toks.get(k).copied() else { break };
            if first.is_punct(src, "(") {
                // subquery: skip it, then an optional alias
                k = skip_parens(&toks, src, k);
                if toks.get(k).map(|t| t.is_kw(src, "AS")).unwrap_or(false) {
                    k += 1;
                }
                if toks.get(k).map(|t| t.is_name()).unwrap_or(false) {
                    k += 1;
                }
            } else if first.is_name() {
                let mut parts = vec![first];
                k += 1;
                while toks.get(k).map(|t| t.is_punct(src, ".")).unwrap_or(false) {
                    match toks.get(k + 1) {
                        Some(n) if n.is_name() || n.kind == TokKind::Keyword => {
                            parts.push(*n);
                            k += 2;
                        }
                        _ => {
                            k += 1;
                            break;
                        }
                    }
                }
                // table-valued function call: name(...)
                if toks.get(k).map(|t| t.is_punct(src, "(")).unwrap_or(false) && !is_from_insert_cols(&toks, src, k) {
                    k = skip_parens(&toks, src, k);
                    parts.clear();
                }
                let mut alias = None;
                if toks.get(k).map(|t| t.is_kw(src, "AS")).unwrap_or(false) {
                    k += 1;
                }
                if let Some(a) = toks.get(k) {
                    if a.is_name() && !ALIAS_STOP.iter().any(|s| a.text(src).eq_ignore_ascii_case(s)) {
                        alias = Some(unquote(a.text(src)));
                        k += 1;
                    }
                }
                if let Some(last) = parts.last() {
                    let name = unquote(last.text(src));
                    let schema = if parts.len() >= 2 { Some(unquote(parts[parts.len() - 2].text(src))) } else { None };
                    let database = if parts.len() >= 3 { Some(unquote(parts[parts.len() - 3].text(src))) } else { None };
                    let is_cte = schema.is_none() && refs.iter().any(|r: &TableRef| r.is_cte && r.name.eq_ignore_ascii_case(&name));
                    refs.push(TableRef { database, schema, name, alias, span: last.start..last.end, is_cte });
                }
            } else {
                break;
            }
            if is_from && toks.get(k).map(|t| t.is_punct(src, ",")).unwrap_or(false) {
                k += 1;
                continue;
            }
            break;
        }
    }
    // CTE definitions are listed first; drop references that merely name a CTE.
    let mut seen_defs = Vec::new();
    refs.retain(|r| {
        if r.is_cte && !seen_defs.iter().any(|n: &String| n.eq_ignore_ascii_case(&r.name)) {
            seen_defs.push(r.name.clone());
            return true;
        }
        !r.is_cte
    });
    refs
}

/// Index just past the paren group opening at `i`.
pub(crate) fn skip_parens(toks: &[Token], src: &str, mut i: usize) -> usize {
    let mut depth = 0;
    while i < toks.len() {
        match toks[i].text(src) {
            "(" => depth += 1,
            ")" => {
                depth -= 1;
                if depth <= 0 {
                    return i + 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    i
}

fn is_from_insert_cols(toks: &[Token], src: &str, k: usize) -> bool {
    // INSERT INTO t (a, b) — parens list columns, not a function call.
    toks[..k].iter().rev().find(|t| t.kind == TokKind::Keyword).map(|t| t.is_kw(src, "INTO") || t.is_kw(src, "TABLE")).unwrap_or(false)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatementKind {
    Read,
    Write,
    Ddl,
    Transaction,
    Other,
}

impl StatementKind {
    /// Whether the statement may change data or schema.
    pub fn modifies(self) -> bool {
        matches!(self, StatementKind::Write | StatementKind::Ddl | StatementKind::Other)
    }
}

fn is_begin_transaction(stmt: &str, toks: &[Token]) -> bool {
    match toks.get(1).map(|t| t.text(stmt).to_ascii_uppercase()) {
        None => true,
        Some(w) => matches!(
            w.as_str(),
            ";" | "TRAN" | "TRANSACTION" | "WORK" | "DEFERRED" | "IMMEDIATE" | "EXCLUSIVE" | "ISOLATION" | "READ" | "DEFERRABLE" | "NOT" | "DISTRIBUTED"
        ),
    }
}

fn has_read_write_mode(stmt: &str, toks: &[Token]) -> bool {
    toks.windows(2).any(|w| w[0].text(stmt).eq_ignore_ascii_case("READ") && w[1].text(stmt).eq_ignore_ascii_case("WRITE"))
}

/// If `toks` starts with `EXPLAIN ANALYZE` (or `EXPLAIN (ANALYZE, ...)` where
/// `ANALYZE` is enabled), return the inner statement slice that will execute.
fn explain_analyze_inner<'a>(stmt: &'a str, toks: &[Token]) -> Option<&'a str> {
    if !toks.first().is_some_and(|t| t.text(stmt).eq_ignore_ascii_case("EXPLAIN")) {
        return None;
    }
    let next = toks.get(1)?;
    if next.is_punct(stmt, "(") {
        let after = skip_parens(toks, stmt, 1);
        if after >= toks.len() || after < 3 {
            return None;
        }
        let opts = &toks[2..after - 1];
        let mut analyze = false;
        let mut start = 0;
        let mut depth = 0i32;
        for i in 0..=opts.len() {
            let is_comma = i == opts.len() || (depth == 0 && opts[i].is_punct(stmt, ","));
            if !is_comma {
                match opts[i].text(stmt) {
                    "(" => depth += 1,
                    ")" => depth -= 1,
                    _ => {}
                }
                continue;
            }
            if start < i {
                let opt = &opts[start..i];
                let name = opt[0].text(stmt);
                if name.eq_ignore_ascii_case("ANALYZE") || name.eq_ignore_ascii_case("ANALYSE") {
                    analyze = match opt.get(1) {
                        None => true,
                        Some(val) => {
                            let v = val.text(stmt).trim_matches('\'');
                            !(v.eq_ignore_ascii_case("FALSE") || v.eq_ignore_ascii_case("OFF") || v == "0")
                        }
                    };
                }
            }
            start = i + 1;
        }
        return analyze.then(|| &stmt[toks[after].start..]);
    }

    let mut analyze = false;
    let mut i = 1;
    while i < toks.len() {
        let u = toks[i].text(stmt).to_ascii_uppercase();
        match u.as_str() {
            "ANALYZE" | "ANALYSE" => {
                analyze = true;
                i += 1;
            }
            "VERBOSE" | "COSTS" | "BUFFERS" | "TIMING" | "SUMMARY" | "SETTINGS" | "EXTENDED" | "PARTITIONS" => {
                i += 1;
            }
            "FORMAT" => {
                i += 1;
                if toks.get(i).is_some_and(|t| t.text(stmt) == "=") {
                    i += 1;
                }
                if i < toks.len() {
                    i += 1;
                }
            }
            "QUERY" if toks.get(i + 1).is_some_and(|t| t.text(stmt).eq_ignore_ascii_case("PLAN")) => {
                i += 2;
            }
            _ => break,
        }
    }
    (analyze && i < toks.len()).then(|| &stmt[toks[i].start..])
}

fn has_top_level_into(stmt: &str, toks: &[Token]) -> bool {
    let mut depth = 0i32;
    for t in toks {
        match t.text(stmt) {
            "(" => depth += 1,
            ")" => depth -= 1,
            _ if depth == 0 && t.is_kw(stmt, "INTO") => return true,
            _ => {}
        }
    }
    false
}

fn has_mysql_into_file(stmt: &str, toks: &[Token]) -> bool {
    toks.windows(2).any(|w| {
        w[0].is_kw(stmt, "INTO")
            && (w[1].text(stmt).eq_ignore_ascii_case("OUTFILE") || w[1].text(stmt).eq_ignore_ascii_case("DUMPFILE"))
    })
}

fn classify_pragma(stmt: &str, toks: &[Token]) -> StatementKind {
    let Some(first) = toks.get(1) else {
        return StatementKind::Other;
    };
    let (name_tok, next_idx) = if toks.get(2).is_some_and(|t| t.is_punct(stmt, ".")) {
        match toks.get(3) {
            Some(n) => (n, 4),
            None => return StatementKind::Other,
        }
    } else {
        (first, 2)
    };
    let name = unquote(name_tok.text(stmt)).to_ascii_lowercase();
    match toks.get(next_idx) {
        Some(t) if t.kind == TokKind::Operator && t.text(stmt) == "=" => StatementKind::Other,
        Some(t) if t.is_punct(stmt, "(") => {
            const READ_ONLY_ARG_PRAGMAS: &[&str] = &[
                "table_info",
                "table_xinfo",
                "table_list",
                "index_list",
                "index_info",
                "index_xinfo",
                "foreign_key_list",
                "foreign_key_check",
                "integrity_check",
                "quick_check",
            ];
            if READ_ONLY_ARG_PRAGMAS.contains(&name.as_str()) {
                StatementKind::Read
            } else {
                StatementKind::Other
            }
        }
        _ => {
            if matches!(name.as_str(), "wal_checkpoint" | "incremental_vacuum" | "optimize") {
                StatementKind::Other
            } else {
                StatementKind::Read
            }
        }
    }
}

pub fn classify(stmt: &str, dialect: Dialect) -> StatementKind {
    if dialect == Dialect::Mongo {
        return crate::mongo::classify(stmt);
    }
    if dialect == Dialect::Redis {
        return crate::redis::classify(stmt);
    }
    let toks = significant(&tokenize(stmt, dialect));
    let Some(first) = toks.first() else { return StatementKind::Other };
    let w = first.text(stmt).to_ascii_uppercase();
    match w.as_str() {
        "SELECT" | "WITH" | "VALUES" | "TABLE" => {
            let writes = toks.iter().any(|t| {
                t.kind == TokKind::Keyword && ["INSERT", "UPDATE", "DELETE", "MERGE"].iter().any(|k| t.text(stmt).eq_ignore_ascii_case(k))
            });
            let into = matches!(w.as_str(), "SELECT" | "WITH")
                && match dialect {
                    Dialect::MsSql | Dialect::Postgres => has_top_level_into(stmt, &toks),
                    Dialect::MySql => has_mysql_into_file(stmt, &toks),
                    _ => false,
                };
            if writes || into {
                StatementKind::Write
            } else {
                StatementKind::Read
            }
        }
        "EXPLAIN" => match explain_analyze_inner(stmt, &toks) {
            Some(inner) => classify(inner, dialect),
            None => StatementKind::Read,
        },
        "SHOW" | "DESCRIBE" | "DESC" => StatementKind::Read,
        // T-SQL variables: declaring, assigning and printing them changes nothing
        "DECLARE" if dialect == Dialect::MsSql => {
            let writes = toks.iter().any(|t| {
                t.kind == TokKind::Keyword
                    && ["INSERT", "UPDATE", "DELETE", "MERGE", "DROP", "TRUNCATE", "CREATE", "ALTER", "EXEC", "EXECUTE", "BEGIN"]
                        .iter()
                        .any(|k| t.text(stmt).eq_ignore_ascii_case(k))
            });
            if writes {
                StatementKind::Other
            } else {
                StatementKind::Read
            }
        }
        "PRINT" if dialect == Dialect::MsSql => StatementKind::Read,
        "SET" if dialect == Dialect::MsSql && toks.get(1).map(|t| t.kind == TokKind::Param).unwrap_or(false) => {
            let writes = toks.iter().any(|t| t.kind == TokKind::Keyword && ["INSERT", "UPDATE", "DELETE", "MERGE"].iter().any(|k| t.text(stmt).eq_ignore_ascii_case(k)));
            if writes {
                StatementKind::Write
            } else {
                StatementKind::Read
            }
        }
        "PRAGMA" => classify_pragma(stmt, &toks),
        "INSERT" | "UPDATE" | "DELETE" | "MERGE" | "REPLACE" | "UPSERT" | "COPY" | "CALL" | "EXEC" | "EXECUTE" => StatementKind::Write,
        "CREATE" | "ALTER" | "DROP" | "TRUNCATE" | "GRANT" | "REVOKE" | "RENAME" | "COMMENT" => StatementKind::Ddl,
        // `BEGIN … END` blocks (PL/SQL, T-SQL `BEGIN TRY`) aren't transactions
        "BEGIN" => {
            if is_begin_transaction(stmt, &toks) {
                if has_read_write_mode(stmt, &toks) {
                    StatementKind::Write
                } else {
                    StatementKind::Transaction
                }
            } else {
                StatementKind::Other
            }
        }
        "START" => {
            if has_read_write_mode(stmt, &toks) {
                StatementKind::Write
            } else {
                StatementKind::Transaction
            }
        }
        "COMMIT" | "ROLLBACK" | "SAVEPOINT" | "RELEASE" | "END" => StatementKind::Transaction,
        _ => StatementKind::Other,
    }
}

/// Whether running `stmt` may add, change or remove something the explorer
/// shows, so the schema should be reloaded afterwards: DDL, `SELECT … INTO`
/// (SQL Server / PostgreSQL), procedures that rename or create objects, and on
/// Redis and MongoDB any write (it can create or remove a key or collection).
pub fn changes_schema(stmt: &str, dialect: Dialect) -> bool {
    let kind = classify(stmt, dialect);
    match dialect {
        Dialect::Mongo | Dialect::Redis => matches!(kind, StatementKind::Ddl | StatementKind::Write),
        _ => match kind {
            StatementKind::Ddl => true,
            StatementKind::Write => {
                let toks = significant(&tokenize(stmt, dialect));
                let inner = explain_analyze_inner(stmt, &toks).unwrap_or(stmt);
                let inner_toks = if inner.len() == stmt.len() { toks } else { significant(&tokenize(inner, dialect)) };
                let first = inner_toks.first().map(|t| t.text(inner).to_ascii_uppercase()).unwrap_or_default();
                match first.as_str() {
                    // SELECT … INTO creates a table
                    "SELECT" | "WITH" => matches!(dialect, Dialect::MsSql | Dialect::Postgres) && has_top_level_into(inner, &inner_toks),
                    // stored procedures may create, rename or drop objects
                    // (sp_rename, sp_addextendedproperty, a migration procedure…)
                    "EXEC" | "EXECUTE" | "CALL" => true,
                    _ => false,
                }
            }
            // anonymous blocks (`BEGIN … END`, `DO $$ … $$`) may run DDL
            StatementKind::Other => true,
            StatementKind::Read | StatementKind::Transaction => false,
        },
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Danger {
    DeleteWithoutWhere,
    UpdateWithoutWhere,
    Drop,
    Truncate,
}

impl Danger {
    pub fn message(&self) -> &'static str {
        match self {
            Danger::DeleteWithoutWhere => "DELETE without WHERE removes every row in the table",
            Danger::UpdateWithoutWhere => "UPDATE without WHERE changes every row in the table",
            Danger::Drop => "DROP permanently removes the object",
            Danger::Truncate => "TRUNCATE removes every row in the table",
        }
    }
}

fn unquote_sql_string(s: &str) -> Option<String> {
    if let Some(after_dollar) = s.strip_prefix('$') {
        let end = after_dollar.find('$')?;
        let tag_len = end + 2;
        let tag = &s[..tag_len];
        let rest = &s[tag_len..];
        let body = rest.strip_suffix(tag).unwrap_or(rest);
        return Some(body.to_string());
    }
    let body = if let Some(r) = s.strip_prefix('\'') {
        r
    } else if s.len() >= 2 && matches!(s.as_bytes()[0], b'E' | b'e' | b'N' | b'n') && s.as_bytes()[1] == b'\'' {
        &s[2..]
    } else {
        return None;
    };
    let body = body.strip_suffix('\'').unwrap_or(body);
    Some(body.replace("''", "'"))
}

fn single_statement_dangers(stmt: &str, toks: &[Token], out: &mut Vec<Danger>) {
    let first = toks.iter().find(|t| t.kind == TokKind::Keyword).map(|t| t.text(stmt).to_ascii_uppercase());
    // find the main verb (skipping a leading CTE)
    let mut depth = 0i32;
    let mut verb: Option<String> = None;
    let mut has_where = false;
    for t in toks {
        let s = t.text(stmt);
        if s == "(" {
            depth += 1;
        } else if s == ")" {
            depth -= 1;
        } else if depth == 0 && t.kind == TokKind::Keyword {
            let up = s.to_ascii_uppercase();
            if verb.is_none() && matches!(up.as_str(), "DELETE" | "UPDATE" | "SELECT" | "INSERT") {
                verb = Some(up);
            } else if up == "WHERE" {
                has_where = true;
            }
        }
    }
    match verb.as_deref() {
        Some("DELETE") if !has_where => out.push(Danger::DeleteWithoutWhere),
        Some("UPDATE") if !has_where => out.push(Danger::UpdateWithoutWhere),
        _ => {}
    }
    match first.as_deref() {
        Some("DROP") => out.push(Danger::Drop),
        Some("TRUNCATE") => out.push(Danger::Truncate),
        _ => {}
    }
}

fn scan_block_clause(src: &str, slice: &[Token], dialect: Dialect, depth: u8, out: &mut Vec<Danger>) {
    let mut paren_depth = 0i32;
    let mut case_depth = 0i32;
    let mut stmt_start = 0;
    for (idx, t) in slice.iter().enumerate() {
        let s = t.text(src);
        if s == "(" {
            paren_depth += 1;
        } else if s == ")" {
            paren_depth -= 1;
        } else if paren_depth == 0 {
            if t.is_kw(src, "CASE") {
                case_depth += 1;
            } else if t.is_kw(src, "END") && case_depth > 0 {
                case_depth -= 1;
            } else if case_depth == 0
                && ["BEGIN", "TRY", "CATCH", "ATOMIC", "THEN", "ELSE", "LOOP"]
                    .iter()
                    .any(|kw| s.eq_ignore_ascii_case(kw))
            {
                stmt_start = idx + 1;
            }
        }
    }
    let sub = &slice[stmt_start..];
    let Some(first) = sub.first() else { return };
    let head = first.text(src);
    if head.eq_ignore_ascii_case("EXPLAIN") || head.eq_ignore_ascii_case("DO") {
        let end = sub.last().map(|t| t.end).unwrap_or(first.end);
        dangers_inner(&src[first.start..end], dialect, depth + 1, out);
    } else if (head.eq_ignore_ascii_case("EXECUTE") || head.eq_ignore_ascii_case("EXEC"))
        && sub.get(1).is_some_and(|t| t.kind == TokKind::String)
    {
        if let Some(body) = unquote_sql_string(sub[1].text(src)) {
            scan_block_dangers(&body, dialect, depth + 1, out);
        }
    } else {
        single_statement_dangers(src, sub, out);
    }
}

fn scan_block_dangers(src: &str, dialect: Dialect, depth: u8, out: &mut Vec<Danger>) {
    if depth > 4 {
        return;
    }
    let toks = significant(&tokenize(src, dialect));
    let mut start = 0;
    let mut paren_depth = 0i32;
    for i in 0..=toks.len() {
        let is_semi = i == toks.len() || (paren_depth == 0 && toks[i].is_punct(src, ";"));
        if !is_semi {
            match toks[i].text(src) {
                "(" => paren_depth += 1,
                ")" => paren_depth -= 1,
                _ => {}
            }
            continue;
        }
        if start < i {
            scan_block_clause(src, &toks[start..i], dialect, depth, out);
        }
        start = i + 1;
    }
}

fn dangers_inner(stmt: &str, dialect: Dialect, depth: u8, out: &mut Vec<Danger>) {
    if depth > 4 {
        return;
    }
    let toks = significant(&tokenize(stmt, dialect));
    let Some(first) = toks.first() else { return };
    let head = first.text(stmt).to_ascii_uppercase();
    match head.as_str() {
        "EXPLAIN" => {
            if let Some(inner) = explain_analyze_inner(stmt, &toks) {
                dangers_inner(inner, dialect, depth + 1, out);
            }
        }
        "DO" => {
            for t in &toks[1..] {
                if t.kind == TokKind::String {
                    if let Some(body) = unquote_sql_string(t.text(stmt)) {
                        scan_block_dangers(&body, dialect, depth + 1, out);
                    }
                }
            }
        }
        "BEGIN" if !is_begin_transaction(stmt, &toks) => {
            scan_block_dangers(stmt, dialect, depth + 1, out);
        }
        "DECLARE" if toks.iter().any(|t| t.is_kw(stmt, "BEGIN")) => {
            scan_block_dangers(stmt, dialect, depth + 1, out);
        }
        _ => single_statement_dangers(stmt, &toks, out),
    }
}

pub fn dangers(stmt: &str, dialect: Dialect) -> Vec<Danger> {
    if dialect == Dialect::Mongo {
        return crate::mongo::dangers(stmt);
    }
    if dialect == Dialect::Redis {
        return crate::redis::dangers(stmt);
    }
    let mut raw = Vec::new();
    dangers_inner(stmt, dialect, 0, &mut raw);
    let mut out = Vec::with_capacity(raw.len());
    for d in raw {
        if !out.contains(&d) {
            out.push(d);
        }
    }
    out
}

/// If the statement is a plain single-table SELECT (so its rows can be edited
/// in the grid), return that table.
pub fn single_table_source(stmt: &str, dialect: Dialect) -> Option<TableRef> {
    if classify(stmt, dialect) != StatementKind::Read || matches!(dialect, Dialect::Mongo | Dialect::Redis) {
        return None;
    }
    let toks = significant(&tokenize(stmt, dialect));
    if !toks.first()?.is_kw(stmt, "SELECT") {
        return None;
    }
    let blocked = ["JOIN", "GROUP", "DISTINCT", "UNION", "EXCEPT", "INTERSECT", "HAVING"];
    if toks.iter().any(|t| t.kind == TokKind::Keyword && blocked.iter().any(|b| t.text(stmt).eq_ignore_ascii_case(b))) {
        return None;
    }
    let refs = table_refs(stmt, dialect);
    if refs.len() == 1 && !refs[0].is_cte {
        refs.into_iter().next()
    } else {
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone)]
pub struct Diagnostic {
    pub range: Range<usize>,
    pub message: String,
    pub severity: Severity,
}

/// Inspections over a whole script: unknown tables and columns (when a
/// catalog is loaded) and risky statements.
pub fn inspect(src: &str, catalog: Option<&Catalog>, dialect: Dialect) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    if matches!(dialect, Dialect::Mongo | Dialect::Redis) {
        return out;
    }
    // routines this script creates: not in the catalog yet, but not unknown
    let created = created_routines(src, dialect);
    for range in split_statements(src, dialect) {
        let stmt = &src[range.clone()];
        let base = range.start;
        for d in dangers(stmt, dialect) {
            let verb_end = stmt.find(char::is_whitespace).unwrap_or(stmt.len());
            out.push(Diagnostic { range: base..base + verb_end, message: d.message().into(), severity: Severity::Warning });
        }
        let Some(cat) = catalog else { continue };
        if cat.schemas.is_empty() {
            continue;
        }
        let refs = table_refs(stmt, dialect);
        let creating = classify(stmt, dialect) == StatementKind::Ddl;
        for r in &refs {
            // another database (db.schema.table): its schema isn't loaded here
            if r.is_cte || creating || r.database.is_some() {
                continue;
            }
            if r.schema.as_deref().map(|s| cat.schema(s).is_none()).unwrap_or(false) {
                continue; // other database / unknown schema: don't guess
            }
            if cat.find_table(r.schema.as_deref(), &r.name).is_none() {
                out.push(Diagnostic {
                    range: base + r.span.start..base + r.span.end,
                    message: format!("Unknown table '{}'", r.name),
                    severity: Severity::Error,
                });
            }
        }
        // procedures and functions that don't exist
        let toks = significant(&tokenize(stmt, dialect));
        unknown_routines(stmt, base, &toks, &refs, cat, dialect, &created, &mut out);
        // qualified column references: alias.column
        // only queries and DML qualify columns with aliases (not EXEC schema.proc)
        let first = toks.first().map(|t| t.text(stmt).to_ascii_uppercase()).unwrap_or_default();
        let dml = matches!(classify(stmt, dialect), StatementKind::Read | StatementKind::Write) && matches!(first.as_str(), "SELECT" | "WITH" | "INSERT" | "UPDATE" | "DELETE" | "MERGE");
        for (k, w) in toks.windows(3).enumerate() {
            if !(w[0].is_name() && w[1].is_punct(stmt, ".") && w[2].is_name()) {
                continue;
            }
            let q = unquote(w[0].text(stmt));
            let col = unquote(w[2].text(stmt));
            let Some(r) = refs.iter().find(|r| r.matches_qualifier(&q) && !r.is_cte) else {
                if dml && unknown_qualifier(stmt, &toks, k, &q, &refs, cat) {
                    out.push(Diagnostic { range: base + w[0].start..base + w[0].end, message: format!("Unknown table or alias '{q}'"), severity: Severity::Error });
                }
                continue;
            };
            if r.span.start == w[0].start || r.span.start == w[2].start {
                continue; // schema.table itself
            }
            if let Some(t) = cat.find_table(r.schema.as_deref(), &r.name).filter(|_| r.database.is_none()) {
                if t.kind != databug_core::ObjectKind::Collection && t.column(&col).is_none() {
                    out.push(Diagnostic {
                        range: base + w[2].start..base + w[2].end,
                        message: format!("Unknown column '{}' in '{}'", col, t.name),
                        severity: Severity::Error,
                    });
                }
            }
        }
    }
    out
}

/// Whether the qualifier of `q.column` (at token `k`) names nothing this
/// statement defines. Conservative: anything that could be an alias (the
/// name appears in the statement other than before a dot), a schema, a
/// table, a CTE, a pseudo-table (`inserted`, `excluded`, `NEW`…) or a method
/// call (`geo.STDistance(…)`) counts as defined.
fn unknown_qualifier(stmt: &str, toks: &[Token], k: usize, q: &str, refs: &[TableRef], cat: &Catalog) -> bool {
    const PSEUDO: &[&str] = &["inserted", "deleted", "excluded", "new", "old", "sys", "information_schema", "pg_catalog", "dual", "mysql", "performance_schema", "dbo"];
    if PSEUDO.iter().any(|p| p.eq_ignore_ascii_case(q)) {
        return false;
    }
    // part of a longer name (db.schema.table, a.b.c) or a call (x.f(…))
    if k > 0 && toks[k - 1].is_punct(stmt, ".") {
        return false;
    }
    if toks.get(k + 3).map(|t| t.is_punct(stmt, ".") || t.is_punct(stmt, "(")).unwrap_or(false) {
        return false;
    }
    if cat.schema(q).is_some() || refs.iter().any(|r| r.name.eq_ignore_ascii_case(q) || r.schema.as_deref().map(|s| s.eq_ignore_ascii_case(q)).unwrap_or(false)) {
        return false;
    }
    // defined somewhere in the statement: `FROM t AS q`, `(SELECT …) q`,
    // `CROSS APPLY f(…) q`, `JOIN t q`, a CTE `WITH q AS (…)`
    let defined = toks.iter().enumerate().any(|(i, t)| t.is_name() && unquote(t.text(stmt)).eq_ignore_ascii_case(q) && !toks.get(i + 1).map(|n| n.is_punct(stmt, ".")).unwrap_or(false));
    !defined
}

fn is_routine(k: ObjectKind) -> bool {
    matches!(
        k,
        ObjectKind::Procedure | ObjectKind::Function | ObjectKind::TableFunction | ObjectKind::ClrProcedure | ObjectKind::ClrFunction | ObjectKind::ClrTableFunction | ObjectKind::ClrAggregate
    )
}

/// Flag `EXEC name` / `CALL name` of a procedure, and `schema.name(…)` calls
/// of a function, that the catalog doesn't have. Only when the catalog lists
/// routines at all (some engines' introspection doesn't), never for names in
/// another database, and never for unqualified function calls (built-ins
/// like `COUNT(…)` aren't in the catalog) or system procedures (`sp_…`).
#[allow(clippy::too_many_arguments)]
fn unknown_routines(stmt: &str, base: usize, toks: &[Token], refs: &[TableRef], cat: &Catalog, dialect: Dialect, created: &[String], out: &mut Vec<Diagnostic>) {
    let has_routines = cat.schemas.iter().any(|s| s.objects.iter().any(|o| is_routine(o.kind)));
    if !has_routines {
        return;
    }
    let exists = |schema: Option<&str>, name: &str| -> bool {
        if created.iter().any(|c| c.eq_ignore_ascii_case(name)) {
            return true;
        }
        let found = |s: &databug_core::SchemaInfo| s.objects.iter().any(|o| is_routine(o.kind) && o.name.eq_ignore_ascii_case(name)) || s.table(name).is_some();
        match schema {
            Some(sc) => cat.schema(sc).map(found).unwrap_or(true), // unknown schema: don't guess
            None => cat.schemas.iter().any(found),
        }
    };
    let mut flag = |start: usize, end: usize, what: &str, name: &str| {
        if !out.iter().any(|d| d.range.start <= base + start && base + end <= d.range.end) {
            out.push(Diagnostic { range: base + start..base + end, message: format!("Unknown {what} '{name}'"), severity: Severity::Error });
        }
    };
    let mut i = 0;
    while i < toks.len() {
        let t = &toks[i];
        let verb = t.text(stmt).to_ascii_uppercase();
        let calls = match dialect {
            Dialect::MsSql => verb == "EXEC" || verb == "EXECUTE",
            _ => verb == "CALL",
        };
        if calls && t.kind == TokKind::Keyword {
            let mut j = i + 1;
            // EXEC @status = dbo.proc …
            if toks.get(j).map(|x| x.kind == TokKind::Param).unwrap_or(false) && toks.get(j + 1).map(|x| x.text(stmt) == "=").unwrap_or(false) {
                j += 2;
            }
            // a qualified name: up to three parts
            let mut parts: Vec<&Token> = Vec::new();
            while let Some(n) = toks.get(j).filter(|n| n.is_name()) {
                parts.push(n);
                if toks.get(j + 1).map(|x| x.is_punct(stmt, ".")).unwrap_or(false) {
                    j += 2;
                } else {
                    j += 1;
                    break;
                }
            }
            if let (Some(first), Some(last)) = (parts.first(), parts.last()) {
                let name = unquote(last.text(stmt));
                let schema = (parts.len() == 2).then(|| unquote(first.text(stmt)));
                let system = name.to_ascii_lowercase().starts_with("sp_") || name.to_ascii_lowercase().starts_with("xp_");
                if parts.len() <= 2 && !system && !exists(schema.as_deref(), &name) {
                    flag(first.start, last.end, "procedure", &name);
                }
            }
            i = j.max(i + 1);
            continue;
        }
        // schema.function( … ): only qualified calls, in a schema we know
        if t.is_name()
            && toks.get(i + 1).map(|x| x.is_punct(stmt, ".")).unwrap_or(false)
            && toks.get(i + 2).map(|x| x.is_name()).unwrap_or(false)
            && toks.get(i + 3).map(|x| x.is_punct(stmt, "(")).unwrap_or(false)
            && !(i > 0 && toks[i - 1].is_punct(stmt, "."))
        {
            let schema = unquote(t.text(stmt));
            let name = unquote(toks[i + 2].text(stmt));
            let is_ref = refs.iter().any(|r| r.span.start <= t.start && toks[i + 2].end <= r.span.end);
            if cat.schema(&schema).is_some() && !is_ref && !exists(Some(&schema), &name) {
                flag(t.start, toks[i + 2].end, "function", &name);
            }
            i += 3;
            continue;
        }
        i += 1;
    }
}

/// Names of the procedures and functions `src` creates or alters
/// (`CREATE [OR ALTER | OR REPLACE] FUNCTION [dbo].[name]` …), without schema.
fn created_routines(src: &str, dialect: Dialect) -> Vec<String> {
    let toks = significant(&tokenize(src, dialect));
    let word = |t: &Token| t.text(src).to_ascii_uppercase();
    let mut out = Vec::new();
    for (i, t) in toks.iter().enumerate() {
        if i == 0 || !matches!(word(t).as_str(), "FUNCTION" | "PROCEDURE" | "PROC" | "AGGREGATE") || !matches!(word(&toks[i - 1]).as_str(), "CREATE" | "ALTER" | "REPLACE") {
            continue;
        }
        // the name: the last part of schema.name
        let mut j = i + 1;
        let mut last = None;
        while let Some(n) = toks.get(j).filter(|n| n.is_name()) {
            last = Some(unquote(n.text(src)));
            if toks.get(j + 1).is_some_and(|x| x.is_punct(src, ".")) {
                j += 2;
            } else {
                break;
            }
        }
        out.extend(last);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routines_being_created_are_not_unknown() {
        use databug_core::{DbObject, SchemaInfo};
        let proc_ = DbObject { name: "existing".into(), kind: ObjectKind::Procedure, detail: String::new(), ident: String::new(), table: None };
        let cat = Catalog { vocabulary: None, default_schema: "dbo".into(), introspected_at: 1, schemas: vec![SchemaInfo { name: "dbo".into(), tables: vec![], objects: vec![proc_] }] };
        let errs = |sql: &str| inspect(sql, Some(&cat), Dialect::MsSql).into_iter().filter(|d| d.severity == Severity::Error).count();
        assert_eq!(errs("CREATE OR ALTER FUNCTION [dbo].[_fGetVariableIntervals](@x int) RETURNS int AS BEGIN RETURN dbo._fGetVariableIntervals(@x - 1) END"), 0);
        assert_eq!(errs("CREATE PROCEDURE dbo.load_all AS SELECT 1\nGO\nEXEC dbo.load_all"), 0);
        // something else that doesn't exist still is
        assert_eq!(errs("SELECT dbo.nope(1)"), 1);
    }

    #[test]
    fn other_databases_are_not_checked_here() {
        use databug_core::{SchemaInfo, TableInfo};
        let cat = Catalog { vocabulary: None, default_schema: "dbo".into(), introspected_at: 1, schemas: vec![
            SchemaInfo { name: "dbo".into(), tables: vec![TableInfo::new("orders", ObjectKind::Table)], objects: vec![] },
            SchemaInfo { name: "sales".into(), tables: vec![TableInfo::new("monthly_revenue", ObjectKind::View)], objects: vec![] },
        ] };
        let errs = |sql: &str| inspect(sql, Some(&cat), Dialect::MsSql).into_iter().filter(|d| d.severity == Severity::Error).count();
        // another schema of this database, by name: checked, and found
        assert_eq!(errs("SELECT * FROM sales.monthly_revenue"), 0);
        // another database (or linked server): its schema isn't loaded here, so no marks
        for sql in ["SELECT * FROM otherdb.dbo.customers", "SELECT c.name FROM otherdb.dbo.customers c", "SELECT * FROM [otherdb].[dbo].[customers]", "SELECT * FROM srv.otherdb.dbo.customers"] {
            assert_eq!(errs(sql), 0, "{sql}");
        }
        // this database still is
        assert_eq!(errs("SELECT * FROM dbo.nope"), 1);
        let r = table_refs("SELECT * FROM otherdb.dbo.customers c", Dialect::MsSql);
        assert_eq!((r[0].database.as_deref(), r[0].schema.as_deref(), r[0].name.as_str(), r[0].alias.as_deref()), (Some("otherdb"), Some("dbo"), "customers", Some("c")));
    }

    #[test]
    fn unknown_aliases() {
        use databug_core::{ColumnInfo, SchemaInfo, TableInfo};
        let mut orders = TableInfo::new("orders", ObjectKind::Table);
        for c in ["id", "total", "customer_id"] {
            orders.columns.push(ColumnInfo { name: c.into(), data_type: "int".into(), nullable: true, primary_key: c == "id", default: None });
        }
        let mut customers = TableInfo::new("customers", ObjectKind::Table);
        for c in ["id", "name"] {
            customers.columns.push(ColumnInfo { name: c.into(), data_type: "int".into(), nullable: true, primary_key: c == "id", default: None });
        }
        let cat = Catalog { vocabulary: None, default_schema: "dbo".into(), introspected_at: 1, schemas: vec![SchemaInfo { name: "dbo".into(), tables: vec![orders, customers], objects: vec![] }] };
        let errs = |sql: &str| inspect(sql, Some(&cat), Dialect::MsSql).into_iter().filter(|d| d.severity == Severity::Error).map(|d| (sql[d.range].to_string(), d.message)).collect::<Vec<_>>();
        assert_eq!(errs("SELECT x.name FROM customers c"), vec![("x".to_string(), "Unknown table or alias 'x'".to_string())]);
        assert_eq!(errs("SELECT o.total, z.id FROM orders o JOIN customers c ON c.id = o.customer_id"), vec![("z".to_string(), "Unknown table or alias 'z'".to_string())]);
        for ok in [
            "SELECT c.name FROM customers c",
            "SELECT customers.name FROM customers",
            "SELECT d.total FROM (SELECT total FROM orders) d",
            "SELECT d.total FROM (SELECT total FROM orders) AS d",
            "WITH big AS (SELECT * FROM orders) SELECT big.total FROM big",
            "SELECT j.value FROM orders o CROSS APPLY OPENJSON(o.total) j",
            "SELECT o.id FROM orders o WHERE EXISTS (SELECT 1 FROM customers c WHERE c.id = o.customer_id)",
            "SELECT inserted.id FROM orders",
            "SELECT dbo.orders.id FROM dbo.orders",
            "SELECT o.total.ToString() FROM orders o",
            "SELECT * FROM sys.objects",
            "CREATE VIEW v AS SELECT q.id FROM orders",
        ] {
            assert!(errs(ok).is_empty(), "{ok}: {:?}", errs(ok));
        }
    }

    #[test]
    fn missing_tables_and_routines() {
        use databug_core::{DbObject, SchemaInfo, TableInfo};
        let obj = |name: &str, kind: ObjectKind| DbObject { name: name.into(), kind, detail: String::new(), ident: String::new(), table: None };
        let cat = Catalog { vocabulary: None,
            default_schema: "dbo".into(),
            introspected_at: 1,
            schemas: vec![
                SchemaInfo { name: "dbo".into(), tables: vec![TableInfo::new(String::from("orders"), ObjectKind::Table)], objects: vec![obj("add_order", ObjectKind::Procedure), obj("fn_total", ObjectKind::Function)] },
                SchemaInfo { name: "sales".into(), tables: vec![], objects: vec![obj("close_month", ObjectKind::Procedure)] },
            ],
        };
        let errs = |sql: &str| inspect(sql, Some(&cat), Dialect::MsSql).into_iter().filter(|d| d.severity == Severity::Error).map(|d| (sql[d.range].to_string(), d.message)).collect::<Vec<_>>();
        assert_eq!(errs("SELECT * FROM nope"), vec![("nope".to_string(), "Unknown table 'nope'".to_string())]);
        assert_eq!(errs("EXEC dbo.missing_proc 1"), vec![("dbo.missing_proc".to_string(), "Unknown procedure 'missing_proc'".to_string())]);
        assert_eq!(errs("EXEC @rc = gone"), vec![("gone".to_string(), "Unknown procedure 'gone'".to_string())]);
        assert_eq!(errs("SELECT dbo.fn_nope(1) FROM orders"), vec![("dbo.fn_nope".to_string(), "Unknown function 'fn_nope'".to_string())]);
        // all of these exist, are built in, or can't be checked
        for ok in [
            "EXEC dbo.add_order 1",
            "EXEC add_order",
            "EXECUTE sales.close_month",
            "EXEC sp_rename 'a', 'b'",
            "EXEC other_db.dbo.anything",
            "EXEC nosuchschema.p",
            "EXEC ('SELECT 1')",
            "SELECT dbo.fn_total(1), COUNT(*), UPPER('a') FROM orders",
        ] {
            assert!(errs(ok).is_empty(), "{ok}: {:?}", errs(ok));
        }
        // an engine whose catalog lists no routines: no procedure checks
        let mut bare = cat.clone();
        for s in &mut bare.schemas {
            s.objects.clear();
        }
        assert!(inspect("CALL whatever()", Some(&bare), Dialect::Postgres).is_empty());
    }

    #[test]
    fn what_changes_the_schema() {
        let yes = |sql: &str, d: Dialect| assert!(changes_schema(sql, d), "{sql}");
        let no = |sql: &str, d: Dialect| assert!(!changes_schema(sql, d), "{sql}");
        yes("CREATE OR ALTER PROCEDURE dbo.p AS SELECT 1", Dialect::MsSql);
        yes("DROP TABLE t", Dialect::Postgres);
        yes("ALTER TABLE t ADD c int", Dialect::MySql);
        yes("SELECT * INTO dbo.copy FROM dbo.t", Dialect::MsSql);
        yes("EXEC sp_rename 'dbo.a', 'b'", Dialect::MsSql);
        yes("DO $$ BEGIN EXECUTE 'CREATE TABLE x (a int)'; END $$", Dialect::Postgres);
        yes("SET k v", Dialect::Redis);
        yes("DEL k", Dialect::Redis);
        yes("db.orders.insertOne({a: 1})", Dialect::Mongo);
        yes("db.orders.drop()", Dialect::Mongo);
        no("SELECT * FROM t", Dialect::MsSql);
        no("INSERT INTO t VALUES (1)", Dialect::Postgres);
        no("UPDATE t SET a = 1", Dialect::MsSql);
        no("DELETE FROM t", Dialect::MySql);
        no("BEGIN TRANSACTION", Dialect::MsSql);
        no("GET k", Dialect::Redis);
        no("db.orders.find({})", Dialect::Mongo);
    }

    #[test]
    fn refs_with_aliases() {
        let s = "SELECT * FROM sales.orders o, items i JOIN customers AS c ON c.id = o.customer_id";
        let r = table_refs(s, Dialect::Postgres);
        assert_eq!(r.len(), 3);
        assert_eq!(r[0].schema.as_deref(), Some("sales"));
        assert_eq!(r[0].alias.as_deref(), Some("o"));
        assert_eq!(r[2].alias.as_deref(), Some("c"));
    }

    #[test]
    fn refs_skip_where() {
        let r = table_refs("select * from t where x = 1", Dialect::Postgres);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].alias, None);
    }

    #[test]
    fn cte_refs() {
        let r = table_refs("WITH x AS (SELECT * FROM a) SELECT * FROM x JOIN b ON true", Dialect::Postgres);
        let names: Vec<_> = r.iter().map(|r| (r.name.as_str(), r.is_cte)).collect();
        assert!(names.contains(&("x", true)));
        assert!(names.contains(&("a", false)));
        assert!(names.contains(&("b", false)));
        assert_eq!(names.iter().filter(|n| n.0 == "x").count(), 1);
    }

    #[test]
    fn safety() {
        assert_eq!(dangers("DELETE FROM t", Dialect::Postgres), vec![Danger::DeleteWithoutWhere]);
        assert!(dangers("DELETE FROM t WHERE id = 1", Dialect::Postgres).is_empty());
        assert_eq!(dangers("update t set a = (select 1 where true)", Dialect::Postgres), vec![Danger::UpdateWithoutWhere]);
        assert_eq!(classify("with x as (select 1) delete from t", Dialect::Postgres), StatementKind::Write);
        assert_eq!(classify("select 1", Dialect::Postgres), StatementKind::Read);
        assert_eq!(classify("BEGIN", Dialect::Postgres), StatementKind::Transaction);
        assert_eq!(classify("BEGIN TRANSACTION", Dialect::MsSql), StatementKind::Transaction);
        assert_eq!(classify("BEGIN\n  UPDATE t SET a = 1;\nEND", Dialect::Postgres), StatementKind::Other);
        assert_eq!(classify("BEGIN TRY SELECT 1; END TRY BEGIN CATCH END CATCH", Dialect::MsSql), StatementKind::Other);
    }

    #[test]
    fn explain_analyze_classifies_and_flags_inner_statement() {
        assert_eq!(classify("EXPLAIN DELETE FROM t", Dialect::Postgres), StatementKind::Read);
        assert!(dangers("EXPLAIN DELETE FROM t", Dialect::Postgres).is_empty());
        assert_eq!(classify("EXPLAIN (FORMAT JSON) DELETE FROM t", Dialect::Postgres), StatementKind::Read);
        assert_eq!(classify("EXPLAIN (ANALYZE false) DELETE FROM t", Dialect::Postgres), StatementKind::Read);
        assert_eq!(classify("EXPLAIN (ANALYZE off, FORMAT JSON) DROP TABLE t", Dialect::Postgres), StatementKind::Read);
        assert!(dangers("EXPLAIN (ANALYZE false) DROP TABLE t", Dialect::Postgres).is_empty());

        assert_eq!(classify("EXPLAIN ANALYZE SELECT 1", Dialect::Postgres), StatementKind::Read);
        assert_eq!(classify("EXPLAIN ANALYZE DELETE FROM t", Dialect::Postgres), StatementKind::Write);
        assert_eq!(dangers("EXPLAIN ANALYZE DELETE FROM t", Dialect::Postgres), vec![Danger::DeleteWithoutWhere]);
        assert!(dangers("EXPLAIN ANALYZE DELETE FROM t WHERE id = 1", Dialect::Postgres).is_empty());
        assert_eq!(classify("EXPLAIN ANALYSE UPDATE t SET a = 1", Dialect::Postgres), StatementKind::Write);
        assert_eq!(dangers("EXPLAIN ANALYSE UPDATE t SET a = 1", Dialect::Postgres), vec![Danger::UpdateWithoutWhere]);
        assert_eq!(classify("EXPLAIN (ANALYZE, BUFFERS) INSERT INTO t VALUES (1)", Dialect::Postgres), StatementKind::Write);
        assert_eq!(classify("EXPLAIN (FORMAT JSON, ANALYZE true) DROP TABLE t", Dialect::Postgres), StatementKind::Ddl);
        assert_eq!(dangers("EXPLAIN (FORMAT JSON, ANALYZE true) DROP TABLE t", Dialect::Postgres), vec![Danger::Drop]);
        assert_eq!(classify("EXPLAIN ANALYZE TRUNCATE TABLE t", Dialect::Postgres), StatementKind::Ddl);
        assert_eq!(dangers("EXPLAIN ANALYZE TRUNCATE TABLE t", Dialect::Postgres), vec![Danger::Truncate]);
        assert_eq!(classify("EXPLAIN VERBOSE ANALYZE DELETE FROM t", Dialect::Postgres), StatementKind::Write);
        assert_eq!(classify("EXPLAIN ANALYZE FORMAT=TREE DELETE FROM t", Dialect::MySql), StatementKind::Write);
        assert_eq!(dangers("EXPLAIN ANALYZE FORMAT=TREE DELETE FROM t", Dialect::MySql), vec![Danger::DeleteWithoutWhere]);
        assert!(changes_schema("EXPLAIN ANALYZE DROP TABLE t", Dialect::Postgres));
    }

    #[test]
    fn select_into_classification() {
        assert_eq!(classify("SELECT * INTO backup_t FROM t", Dialect::Postgres), StatementKind::Write);
        assert_eq!(classify("SELECT * INTO TEMP TABLE tmp FROM t", Dialect::Postgres), StatementKind::Write);
        assert_eq!(classify("WITH c AS (SELECT 1) SELECT * INTO new_t FROM c", Dialect::Postgres), StatementKind::Write);
        assert!(changes_schema("SELECT * INTO backup_t FROM t", Dialect::Postgres));
        assert_eq!(classify("SELECT \"into\" FROM t", Dialect::Postgres), StatementKind::Read);
        assert_eq!(classify("SELECT 'into' FROM t", Dialect::Postgres), StatementKind::Read);

        assert_eq!(classify("SELECT * FROM t INTO OUTFILE '/tmp/x.csv'", Dialect::MySql), StatementKind::Write);
        assert_eq!(classify("SELECT * INTO OUTFILE '/tmp/x.csv' FROM t", Dialect::MySql), StatementKind::Write);
        assert_eq!(classify("SELECT * FROM t INTO DUMPFILE '/tmp/x.bin'", Dialect::MySql), StatementKind::Write);
        assert_eq!(classify("WITH c AS (SELECT 1) SELECT * FROM c INTO OUTFILE '/tmp/x'", Dialect::MySql), StatementKind::Write);
        assert!(!changes_schema("SELECT * FROM t INTO OUTFILE '/tmp/x.csv'", Dialect::MySql));
        assert_eq!(classify("SELECT a INTO @myvar FROM t", Dialect::MySql), StatementKind::Read);
    }

    #[test]
    fn sqlite_pragma_classification() {
        for ro in [
            "PRAGMA database_list",
            "PRAGMA journal_mode",
            "PRAGMA foreign_keys",
            "PRAGMA table_info(users)",
            "PRAGMA main.table_info(\"users\")",
            "PRAGMA table_xinfo('users')",
            "PRAGMA table_list(users)",
            "PRAGMA index_list(users)",
            "PRAGMA index_info(idx_users)",
            "PRAGMA index_xinfo(idx_users)",
            "PRAGMA foreign_key_list(orders)",
            "PRAGMA foreign_key_check(orders)",
            "PRAGMA integrity_check(10)",
            "PRAGMA quick_check(10)",
            "PRAGMA table_info(users) -- a=b",
        ] {
            assert_eq!(classify(ro, Dialect::Sqlite), StatementKind::Read, "{ro}");
        }
        for rw in [
            "PRAGMA journal_mode = WAL",
            "PRAGMA journal_mode(WAL)",
            "PRAGMA foreign_keys(ON)",
            "PRAGMA user_version(42)",
            "PRAGMA main.user_version(42)",
            "PRAGMA writable_schema(ON)",
            "PRAGMA wal_checkpoint(TRUNCATE)",
            "PRAGMA wal_checkpoint",
            "PRAGMA incremental_vacuum",
            "PRAGMA optimize",
        ] {
            assert!(classify(rw, Dialect::Sqlite).modifies(), "{rw}");
        }
    }

    #[test]
    fn block_dangers_in_do_and_begin_end() {
        assert_eq!(dangers("DO $$ BEGIN DROP TABLE users; END $$", Dialect::Postgres), vec![Danger::Drop]);
        assert_eq!(dangers("DO $tag$ BEGIN TRUNCATE TABLE orders; END $tag$", Dialect::Postgres), vec![Danger::Truncate]);
        assert_eq!(dangers("DO $fn$ BEGIN DELETE FROM orders; END $fn$", Dialect::Postgres), vec![Danger::DeleteWithoutWhere]);
        assert!(dangers("DO $$ BEGIN DELETE FROM orders WHERE id = 1; END $$", Dialect::Postgres).is_empty());
        assert_eq!(dangers("DO $$ BEGIN IF true THEN DROP TABLE t; END IF; END $$", Dialect::Postgres), vec![Danger::Drop]);
        assert_eq!(dangers("DO $$ BEGIN EXECUTE 'DROP TABLE users'; END $$", Dialect::Postgres), vec![Danger::Drop]);
        assert!(dangers("DO $$ BEGIN PERFORM 'DROP TABLE fake'; END $$", Dialect::Postgres).is_empty());
        assert_eq!(dangers("DO 'BEGIN TRUNCATE t; END'", Dialect::Postgres), vec![Danger::Truncate]);

        assert_eq!(dangers("BEGIN DROP TABLE t; TRUNCATE u; END", Dialect::Postgres), vec![Danger::Drop, Danger::Truncate]);
        assert_eq!(dangers("BEGIN SELECT 1 FROM t WHERE id = 1; DELETE FROM u; END", Dialect::Postgres), vec![Danger::DeleteWithoutWhere]);
        assert_eq!(dangers("BEGIN UPDATE t SET a = 1; END", Dialect::Postgres), vec![Danger::UpdateWithoutWhere]);
        assert!(dangers("BEGIN DELETE FROM t WHERE x = CASE WHEN a THEN 1 ELSE 2 END; END", Dialect::Postgres).is_empty());
        assert_eq!(dangers("DECLARE v NUMBER; BEGIN DROP TABLE t; END", Dialect::Postgres), vec![Danger::Drop]);
        assert_eq!(dangers("BEGIN TRY DELETE FROM t; END TRY BEGIN CATCH SELECT 1; END CATCH", Dialect::MsSql), vec![Danger::DeleteWithoutWhere]);
        assert!(dangers("BEGIN TRANSACTION", Dialect::Postgres).is_empty());
    }

    #[test]
    fn begin_and_start_transaction_read_write_are_writes() {
        for rw in [
            "BEGIN READ WRITE",
            "BEGIN TRANSACTION READ WRITE",
            "BEGIN WORK READ WRITE",
            "BEGIN ISOLATION LEVEL SERIALIZABLE, READ WRITE",
            "BEGIN ISOLATION LEVEL READ COMMITTED READ WRITE",
            "START TRANSACTION READ WRITE",
            "START TRANSACTION WITH CONSISTENT SNAPSHOT, READ WRITE",
        ] {
            assert_eq!(classify(rw, Dialect::Postgres), StatementKind::Write, "{rw}");
            assert_eq!(classify(rw, Dialect::MySql), StatementKind::Write, "{rw}");
        }
        for tx in [
            "BEGIN",
            "BEGIN TRANSACTION",
            "BEGIN READ ONLY",
            "BEGIN ISOLATION LEVEL SERIALIZABLE, READ ONLY",
            "START TRANSACTION",
            "START TRANSACTION READ ONLY",
        ] {
            assert_eq!(classify(tx, Dialect::Postgres), StatementKind::Transaction, "{tx}");
            assert_eq!(classify(tx, Dialect::MySql), StatementKind::Transaction, "{tx}");
        }
    }

    #[test]
    fn editable_source() {
        assert!(single_table_source("select * from t where a = 1", Dialect::Postgres).is_some());
        assert!(single_table_source("select * from t join u on true", Dialect::Postgres).is_none());
        assert!(single_table_source("select count(*) from t group by a", Dialect::Postgres).is_none());
    }

    #[test]
    fn names_under_the_cursor() {
        let src = "EXEC [etl].[load] @id = 1; SELECT dbo.fn_total(3), x FROM db.public.\"Orders\"";
        assert_eq!(name_at(src, 8, Dialect::MsSql), Some((Some("etl".into()), "load".into())));
        assert_eq!(name_at(src, src.find("fn_total").unwrap() + 2, Dialect::MsSql), Some((Some("dbo".into()), "fn_total".into())));
        assert_eq!(name_at(src, src.find("dbo").unwrap(), Dialect::MsSql), Some((Some("dbo".into()), "fn_total".into())));
        assert_eq!(name_at(src, src.len() - 2, Dialect::Postgres), Some((Some("public".into()), "Orders".into())));
        assert_eq!(name_at(src, src.find(", x").unwrap() + 2, Dialect::MsSql), Some((None, "x".into())));
        assert_eq!(name_at(src, src.find("= 1").unwrap() + 2, Dialect::MsSql), None);
    }
}
