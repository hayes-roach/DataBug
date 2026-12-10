//! Detection and safe substitution of unbound query parameters
//! (`:name`, `@name`, `$1`) outside strings, comments and `::type` casts.

use crate::lexer::{tokenize, TokKind};
use databug_core::Dialect;
use std::collections::{HashMap, HashSet};
use std::ops::Range;

/// One occurrence of an unbound parameter in a SQL string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParamOccurrence {
    /// Full parameter token as written (e.g. `:user_id`, `@name`, `$1`).
    pub name: String,
    /// Byte range of the parameter token in the source string.
    pub range: Range<usize>,
}

fn is_single_at_param(text: &str) -> bool {
    text.starts_with('@') && !text.starts_with("@@") && text.len() > 1
}

fn is_stmt_boundary_kw(tok: &crate::lexer::Token, sql: &str) -> bool {
    const BOUNDARIES: &[&str] = &[
        "SELECT", "INSERT", "UPDATE", "DELETE", "MERGE", "WITH", "SET", "IF", "ELSE", "WHILE",
        "BEGIN", "END", "RETURN", "EXEC", "EXECUTE", "PRINT", "CREATE", "ALTER", "DROP",
        "TRUNCATE", "DECLARE", "GO", "TRY", "CATCH", "THROW", "RAISERROR", "COMMIT", "ROLLBACK",
    ];
    BOUNDARIES.iter().any(|kw| tok.is_kw(sql, kw))
}

/// Find every occurrence of an unbound query parameter (`:name`, `@name`, `$1`)
/// in `sql`, ignoring strings (single/double/dollar-quoted), comments (`--`, `/* */`),
/// `::type` casts, `@@system_vars`, MySQL `@user_vars`, PostgreSQL array slices,
/// and T-SQL `DECLARE` lists, `CREATE/ALTER PROCEDURE|FUNCTION` params, and `EXEC @p = ...` named args.
pub fn find_param_occurrences(sql: &str, dialect: Dialect) -> Vec<ParamOccurrence> {
    if matches!(dialect, Dialect::Mongo | Dialect::Redis) {
        return Vec::new();
    }
    let tokens = tokenize(sql, dialect);
    let nt: Vec<usize> = tokens
        .iter()
        .enumerate()
        .filter_map(|(i, t)| (!t.is_trivia()).then_some(i))
        .collect();

    let mut declared: HashSet<String> = HashSet::new();
    let mut exec_named_args: HashSet<usize> = HashSet::new();
    let mut prepare_dollar_params: HashSet<usize> = HashSet::new();

    let mut in_declare = false;
    let mut expect_declare_var = false;
    let mut declare_paren: usize = 0;

    let mut in_routine_header = false;
    let mut routine_paren: usize = 0;

    let mut in_exec = false;
    let mut exec_paren: usize = 0;

    let mut in_prepare_header = false;
    let mut prepare_paren: usize = 0;
    let mut in_prepare_body = false;

    for (k, &tok_idx) in nt.iter().enumerate() {
        let tok = &tokens[tok_idx];
        let text = tok.text(sql);

        if in_declare {
            if text == "(" {
                declare_paren += 1;
                expect_declare_var = false;
            } else if text == ")" {
                declare_paren = declare_paren.saturating_sub(1);
                expect_declare_var = false;
            } else if declare_paren == 0 && (text == ";" || is_stmt_boundary_kw(tok, sql)) {
                in_declare = false;
                expect_declare_var = false;
            } else if declare_paren == 0 && text == "," {
                expect_declare_var = true;
            } else if expect_declare_var && tok.kind == TokKind::Param && is_single_at_param(text) {
                declared.insert(text.to_ascii_lowercase());
                expect_declare_var = false;
            } else {
                expect_declare_var = false;
            }
        }
        if tok.is_kw(sql, "DECLARE") {
            in_declare = true;
            expect_declare_var = true;
            declare_paren = 0;
            continue;
        }

        if dialect == Dialect::MsSql {
            if in_routine_header {
                if text == "(" {
                    routine_paren += 1;
                } else if text == ")" {
                    routine_paren = routine_paren.saturating_sub(1);
                } else if routine_paren == 0
                    && (text == ";"
                        || tok.is_kw(sql, "AS")
                        || tok.is_kw(sql, "RETURNS")
                        || tok.is_kw(sql, "BEGIN"))
                {
                    in_routine_header = false;
                } else if tok.kind == TokKind::Param && is_single_at_param(text) {
                    declared.insert(text.to_ascii_lowercase());
                }
            } else if tok.is_kw(sql, "CREATE") || tok.is_kw(sql, "ALTER") {
                let mut next_k = k + 1;
                if nt
                    .get(next_k)
                    .is_some_and(|&i| tokens[i].is_kw(sql, "OR"))
                    && nt
                        .get(next_k + 1)
                        .is_some_and(|&i| tokens[i].is_kw(sql, "ALTER"))
                {
                    next_k += 2;
                }
                if nt.get(next_k).is_some_and(|&i| {
                    tokens[i].is_kw(sql, "PROCEDURE")
                        || tokens[i].is_kw(sql, "PROC")
                        || tokens[i].is_kw(sql, "FUNCTION")
                }) {
                    in_routine_header = true;
                    routine_paren = 0;
                }
            }

            if in_exec {
                if text == "(" {
                    exec_paren += 1;
                } else if text == ")" {
                    exec_paren = exec_paren.saturating_sub(1);
                } else if exec_paren == 0 && (text == ";" || is_stmt_boundary_kw(tok, sql)) {
                    in_exec = false;
                } else if tok.kind == TokKind::Param
                    && is_single_at_param(text)
                    && nt.get(k + 1).is_some_and(|&next_i| tokens[next_i].text(sql) == "=")
                {
                    exec_named_args.insert(tok_idx);
                }
            }
            if tok.is_kw(sql, "EXEC") || tok.is_kw(sql, "EXECUTE") {
                in_exec = true;
                exec_paren = 0;
            }
        }

        if dialect == Dialect::Postgres {
            if in_prepare_header {
                if text == "(" {
                    prepare_paren += 1;
                } else if text == ")" {
                    prepare_paren = prepare_paren.saturating_sub(1);
                } else if prepare_paren == 0 && text == ";" {
                    in_prepare_header = false;
                } else if prepare_paren == 0 && tok.is_kw(sql, "AS") {
                    in_prepare_header = false;
                    in_prepare_body = true;
                }
            } else if in_prepare_body {
                if text == ";" {
                    in_prepare_body = false;
                } else if tok.kind == TokKind::Param && text.starts_with('$') {
                    prepare_dollar_params.insert(tok_idx);
                }
            } else if matches!(tok.kind, TokKind::Keyword | TokKind::Ident)
                && text.eq_ignore_ascii_case("PREPARE")
                && (k == 0 || tokens[nt[k - 1]].text(sql) == ";")
            {
                in_prepare_header = true;
                prepare_paren = 0;
            }
        }
    }

    let bytes = sql.as_bytes();
    let mut out = Vec::new();
    for (idx, tok) in tokens.iter().enumerate() {
        if tok.kind != TokKind::Param {
            continue;
        }
        let text = tok.text(sql);
        if !is_unbound_param_token(text) {
            continue;
        }
        // Guard against `::cast` and PostgreSQL array slices (`a[lo:hi]`, `a[1:hi]`, `a[:hi]`).
        if text.starts_with(':') {
            if tok.start > 0 && bytes[tok.start - 1] == b':' {
                continue;
            }
            if idx > 0 {
                let prev = &tokens[idx - 1];
                if prev.end == tok.start
                    && (matches!(
                        prev.kind,
                        TokKind::Ident | TokKind::QuotedIdent | TokKind::Number
                    ) || (dialect == Dialect::Postgres && prev.text(sql) == "["))
                {
                    continue;
                }
            }
        }
        // MySQL `@var` are session/user variables, not bind parameters.
        if text.starts_with('@') {
            if dialect == Dialect::MySql {
                continue;
            }
            // Guard against `table@dblink` or `'a'@'%'` where `@` is immediately
            // attached to the previous non-whitespace token.
            if idx > 0 {
                let prev = &tokens[idx - 1];
                if prev.end == tok.start
                    && matches!(
                        prev.kind,
                        TokKind::Ident | TokKind::QuotedIdent | TokKind::String | TokKind::Number
                    )
                {
                    continue;
                }
            }
            if declared.contains(&text.to_ascii_lowercase()) || exec_named_args.contains(&idx) {
                continue;
            }
        }
        if text.starts_with('$') && prepare_dollar_params.contains(&idx) {
            continue;
        }
        out.push(ParamOccurrence {
            name: text.to_string(),
            range: tok.start..tok.end,
        });
    }
    out
}

/// Return the unique unbound parameter names in order of first appearance.
pub fn find_params(sql: &str, dialect: Dialect) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut names = Vec::new();
    for occ in find_param_occurrences(sql, dialect) {
        if seen.insert(occ.name.clone()) {
            names.push(occ.name);
        }
    }
    names
}

/// Return unique unbound parameter names across multiple statements in order of
/// first appearance.
pub fn find_params_in_stmts<S: AsRef<str>>(stmts: &[S], dialect: Dialect) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut names = Vec::new();
    for s in stmts {
        for name in find_params(s.as_ref(), dialect) {
            if seen.insert(name.clone()) {
                names.push(name);
            }
        }
    }
    names
}

fn is_unbound_param_token(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    let rest = chars.as_str();
    if rest.is_empty() {
        return false;
    }
    match first {
        ':' => {
            let mut r = rest.chars();
            let start_ok = r.next().is_some_and(|c| c.is_alphabetic() || c == '_');
            start_ok && r.all(|c| c.is_alphanumeric() || c == '_')
        }
        '@' => {
            if rest.starts_with('@') {
                return false;
            }
            let mut r = rest.chars();
            let start_ok = r.next().is_some_and(|c| c.is_alphabetic() || c == '_');
            start_ok && r.all(|c| c.is_alphanumeric() || c == '_')
        }
        '$' => rest.bytes().all(|b| b.is_ascii_digit()),
        _ => false,
    }
}

fn is_sql_number(s: &str) -> bool {
    let s = s.strip_prefix('-').unwrap_or(s);
    if s.is_empty() {
        return false;
    }
    let (int_part, frac_part) = match s.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (s, None),
    };
    let int_ok = if int_part == "0" {
        true
    } else {
        int_part.starts_with(|c: char| ('1'..='9').contains(&c))
            && int_part.bytes().all(|b| b.is_ascii_digit())
    };
    if !int_ok {
        return false;
    }
    match frac_part {
        Some(f) => !f.is_empty() && f.bytes().all(|b| b.is_ascii_digit()),
        None => true,
    }
}

/// Format a user-supplied parameter value as a safe SQL literal for `dialect`.
///
/// `NULL`, `true`/`false`, and plain numeric literals are emitted unquoted;
/// everything else is safely quoted with `dialect.quote_literal`.
pub fn format_param_value(raw: &str, dialect: Dialect) -> String {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("null") {
        return "NULL".to_string();
    }
    if trimmed.eq_ignore_ascii_case("true") {
        return if dialect == Dialect::MsSql { "1" } else { "TRUE" }.to_string();
    }
    if trimmed.eq_ignore_ascii_case("false") {
        return if dialect == Dialect::MsSql { "0" } else { "FALSE" }.to_string();
    }
    if is_sql_number(trimmed) {
        return trimmed.to_string();
    }
    dialect.quote_literal(raw)
}

/// Substitute unbound parameters in `sql` using `values`, in a single left-to-right
/// pass so substituted values are never re-scanned for parameters.
pub fn substitute_params(sql: &str, dialect: Dialect, values: &HashMap<String, String>) -> String {
    let occs = find_param_occurrences(sql, dialect);
    if occs.is_empty() {
        return sql.to_string();
    }
    let mut out = String::with_capacity(sql.len() + 32);
    let mut last = 0;
    for occ in occs {
        out.push_str(&sql[last..occ.range.start]);
        if let Some(val) = values.get(&occ.name) {
            out.push_str(&format_param_value(val, dialect));
        } else {
            out.push_str(&sql[occ.range.clone()]);
        }
        last = occ.range.end;
    }
    out.push_str(&sql[last..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_colon_at_and_positional_params() {
        let sql = "SELECT * FROM orders WHERE user_id = :user_id AND status = @status AND total > $1 AND note = :user_id";
        assert_eq!(
            find_params(sql, Dialect::Postgres),
            vec![":user_id", "@status", "$1"]
        );
    }

    #[test]
    fn ignores_casts_strings_and_comments() {
        let sql = r#"
            -- line comment with :ignored_line @also_ignored $9
            /* block comment with :ignored_block @block $8 */
            SELECT
                id::int,
                created_at::timestamptz,
                ':not_a_param',
                '@not_a_param',
                '$1',
                "col:name",
                $$ :in_dollar_quote @nope $2 $$,
                $tag$ :in_tagged_dollar $tag$
            FROM users
            WHERE id = :real_id
              AND role = @role
              AND tenant_id = $1
        "#;
        assert_eq!(
            find_params(sql, Dialect::Postgres),
            vec![":real_id", "@role", "$1"]
        );
    }

    #[test]
    fn ignores_double_quoted_strings_and_user_vars_in_mysql() {
        let sql = r#"SET @x = 1; SELECT ":not_param", "@not_param", "$1", @x FROM t WHERE a = :a AND b = $1"#;
        assert_eq!(find_params(sql, Dialect::MySql), vec![":a", "$1"]);
    }

    #[test]
    fn ignores_tsql_declare_lists_procedures_and_exec_named_args() {
        assert_eq!(
            find_params(
                "DECLARE @a INT = 1, @b NVARCHAR(50) = 'x', @c INT; SELECT @a, @b, @c, @unbound",
                Dialect::MsSql,
            ),
            vec!["@unbound"]
        );
        assert!(find_params(
            "CREATE PROCEDURE dbo.get_user @id INT, @active BIT = 1 AS BEGIN SELECT @id, @active END",
            Dialect::MsSql,
        )
        .is_empty());
        assert!(find_params(
            "CREATE OR ALTER FUNCTION dbo.add_one(@x INT, @y INT) RETURNS INT AS BEGIN RETURN @x + @y END",
            Dialect::MsSql,
        )
        .is_empty());
        assert!(find_params(
            "EXEC dbo.get_user @id = 42, @active = 1",
            Dialect::MsSql,
        )
        .is_empty());
        assert_eq!(
            find_params(
                "EXEC dbo.get_user @id = @real_id, @active = 1",
                Dialect::MsSql,
            ),
            vec!["@real_id"]
        );
    }

    #[test]
    fn ignores_postgres_array_slices() {
        let sql = "SELECT a[lo:hi], a[1:hi], a[:hi] FROM t WHERE id = :id";
        assert_eq!(find_params(sql, Dialect::Postgres), vec![":id"]);
    }

    #[test]
    fn ignores_system_vars_declared_vars_and_non_sql_dialects() {
        assert!(find_params("SELECT @@VERSION, @@ROWCOUNT", Dialect::MsSql).is_empty());
        assert_eq!(
            find_params("DECLARE @local INT = 1; SELECT @local, @unbound", Dialect::MsSql),
            vec!["@unbound"]
        );
        assert!(find_params("SELECT * FROM t@dblink", Dialect::Postgres).is_empty());
        assert!(find_params("GET user:1", Dialect::Redis).is_empty());
        assert!(find_params("db.users.find({a: 1, $gt: 2})", Dialect::Mongo).is_empty());
    }

    #[test]
    fn substitutes_values_safely() {
        let sql = "SELECT * FROM users WHERE id = :id AND name = @name AND active = $1 AND deleted_at IS NOT :del AND code = :code";
        let values = HashMap::from([
            (":id".into(), "42".into()),
            ("@name".into(), "O'Brien; DROP TABLE users; --".into()),
            ("$1".into(), "true".into()),
            (":del".into(), "null".into()),
            (":code".into(), "007".into()),
        ]);
        let rendered = substitute_params(sql, Dialect::Postgres, &values);
        assert_eq!(
            rendered,
            "SELECT * FROM users WHERE id = 42 AND name = 'O''Brien; DROP TABLE users; --' AND active = TRUE AND deleted_at IS NOT NULL AND code = '007'"
        );
    }

    #[test]
    fn substitution_does_not_reexpand_parameter_values() {
        let sql = "SELECT :a, :b";
        let values = HashMap::from([
            (":a".into(), ":b".into()),
            (":b".into(), "second".into()),
        ]);
        assert_eq!(
            substitute_params(sql, Dialect::Postgres, &values),
            "SELECT ':b', 'second'"
        );
    }

    #[test]
    fn substitution_escapes_backslashes_in_mysql() {
        let sql = "SELECT :path";
        let values = HashMap::from([(":path".into(), r"C:\tmp\o'connor".into())]);
        assert_eq!(
            substitute_params(sql, Dialect::MySql, &values),
            r"SELECT 'C:\\tmp\\o''connor'"
        );
    }

    #[test]
    fn ignores_dollar_params_inside_postgres_prepare() {
        assert!(
            find_params("PREPARE p (int) AS SELECT * FROM t WHERE id = $1", Dialect::Postgres)
                .is_empty()
        );
        assert!(
            find_params(
                "PREPARE p (int, numeric(10, 2)) AS SELECT * FROM t WHERE id = $1 AND amt = $2;",
                Dialect::Postgres
            )
            .is_empty()
        );
        assert!(
            find_params("PREPARE p AS SELECT * FROM t WHERE id = $1", Dialect::Postgres).is_empty()
        );
        assert_eq!(
            find_params(
                "PREPARE p (int) AS SELECT * FROM t WHERE id = $1; SELECT * FROM t WHERE id = $1",
                Dialect::Postgres
            ),
            vec!["$1"]
        );
    }

    #[test]
    fn formats_mssql_booleans_as_bit_literals() {
        assert_eq!(format_param_value("true", Dialect::MsSql), "1");
        assert_eq!(format_param_value("FALSE", Dialect::MsSql), "0");
        let sql = "SELECT * FROM users WHERE active = @active AND archived = @archived";
        let values = HashMap::from([
            ("@active".into(), "true".into()),
            ("@archived".into(), "false".into()),
        ]);
        assert_eq!(
            substitute_params(sql, Dialect::MsSql, &values),
            "SELECT * FROM users WHERE active = 1 AND archived = 0"
        );
    }
}
