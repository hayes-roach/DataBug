//! ClickHouse's language: the statements, clauses and keywords from its SQL
//! reference (clickhouse.com/docs/reference/statements, /syntax,
//! /operators), and the server's own lists of functions, types, engines,
//! formats and settings. A connected server's lists (read from its `system`
//! tables into `Catalog::vocabulary`) replace the built-in ones, which come
//! from `clickhouse_words.txt`.

use databug_core::{Vocabulary, Word};
use std::sync::OnceLock;

/// Statements, as the console offers them at the start of a statement.
pub const STATEMENTS: &[&str] = &[
    "SELECT", "WITH", "INSERT INTO", "UPDATE", "DELETE FROM", "ALTER TABLE", "CREATE TABLE",
    "CREATE OR REPLACE TABLE", "CREATE TABLE IF NOT EXISTS", "CREATE TEMPORARY TABLE", "CREATE VIEW", "CREATE OR REPLACE VIEW",
    "CREATE MATERIALIZED VIEW", "CREATE DATABASE", "CREATE DICTIONARY", "CREATE FUNCTION", "CREATE USER", "CREATE ROLE",
    "CREATE ROW POLICY", "CREATE QUOTA", "CREATE SETTINGS PROFILE", "CREATE NAMED COLLECTION", "REPLACE TABLE", "DROP TABLE",
    "DROP TABLE IF EXISTS", "DROP VIEW", "DROP DATABASE", "DROP DICTIONARY", "DROP FUNCTION", "DROP USER", "DROP ROLE",
    "TRUNCATE TABLE", "RENAME TABLE", "RENAME DATABASE", "EXCHANGE TABLES", "ATTACH TABLE", "DETACH TABLE", "UNDROP TABLE",
    "OPTIMIZE TABLE", "CHECK TABLE", "DESCRIBE TABLE", "EXISTS TABLE", "SHOW TABLES", "SHOW DATABASES",
    "SHOW CREATE TABLE", "SHOW COLUMNS FROM", "SHOW INDEXES FROM", "SHOW DICTIONARIES", "SHOW PROCESSLIST", "SHOW GRANTS",
    "SHOW USERS", "SHOW ROLES", "SHOW SETTINGS LIKE", "SHOW CHANGED SETTINGS LIKE", "SHOW SETTING", "SHOW ENGINES",
    "SHOW FUNCTIONS", "SHOW MERGES", "SHOW CLUSTERS", "SHOW ACCESS", "GRANT", "REVOKE", "SET", "SET ROLE", "USE",
    "KILL QUERY WHERE", "KILL MUTATION WHERE", "EXPLAIN", "EXPLAIN AST", "EXPLAIN SYNTAX", "EXPLAIN QUERY TREE",
    "EXPLAIN PLAN", "EXPLAIN PIPELINE", "EXPLAIN ESTIMATE", "EXPLAIN TABLE OVERRIDE", "SYSTEM RELOAD DICTIONARIES",
    "SYSTEM RELOAD DICTIONARY", "SYSTEM FLUSH LOGS", "SYSTEM DROP DNS CACHE", "SYSTEM DROP MARK CACHE",
    "SYSTEM DROP UNCOMPRESSED CACHE", "SYSTEM DROP QUERY CACHE", "SYSTEM STOP MERGES", "SYSTEM START MERGES",
    "SYSTEM STOP TTL MERGES", "SYSTEM START TTL MERGES", "SYSTEM STOP MOVES", "SYSTEM START MOVES", "SYSTEM SYNC REPLICA",
    "SYSTEM RESTART REPLICA", "SYSTEM REFRESH VIEW", "SYSTEM FLUSH DISTRIBUTED", "SYSTEM RELOAD CONFIG", "WATCH", "MOVE",
];

/// Clauses and keywords offered in an expression or after a clause.
pub const CLAUSES: &[&str] = &[
    "FROM", "FINAL", "SAMPLE", "ARRAY JOIN", "LEFT ARRAY JOIN", "PREWHERE", "WHERE", "GROUP BY", "WITH ROLLUP", "WITH CUBE",
    "WITH TOTALS", "GROUPING SETS", "HAVING", "WINDOW", "QUALIFY", "ORDER BY", "WITH FILL", "INTERPOLATE", "LIMIT", "LIMIT BY",
    "WITH TIES", "OFFSET", "SETTINGS", "FORMAT", "INTO OUTFILE", "UNION ALL", "UNION DISTINCT", "EXCEPT", "INTERSECT", "JOIN",
    "INNER JOIN", "LEFT JOIN", "RIGHT JOIN", "FULL JOIN", "CROSS JOIN", "LEFT ANY JOIN", "LEFT SEMI JOIN", "LEFT ANTI JOIN",
    "ASOF JOIN", "ASOF LEFT JOIN", "GLOBAL JOIN", "GLOBAL IN", "GLOBAL NOT IN", "PASTE JOIN", "ON", "USING", "AND", "OR",
    "NOT", "IN", "NOT IN", "IS NULL", "IS NOT NULL", "IS DISTINCT FROM", "IS NOT DISTINCT FROM", "LIKE", "NOT LIKE",
    "ILIKE", "NOT ILIKE", "REGEXP", "SIMILAR TO", "BETWEEN", "AS", "DISTINCT", "DISTINCT ON", "CASE", "WHEN", "THEN",
    "ELSE", "END", "EXISTS", "ASC", "DESC", "NULLS FIRST", "NULLS LAST", "COLLATE", "INTERVAL", "AT TIME ZONE", "NULL",
    "TRUE", "FALSE", "VALUES", "SET", "APPLY", "REPLACE", "COLUMNS", "ON CLUSTER", "IN PARTITION", "IF NOT EXISTS",
    "IF EXISTS", "ENGINE", "PARTITION BY", "PRIMARY KEY", "SAMPLE BY", "TTL", "CODEC", "DEFAULT", "MATERIALIZED",
    "ALIAS", "EPHEMERAL", "COMMENT", "INDEX", "TYPE", "GRANULARITY", "PROJECTION", "CONSTRAINT", "CHECK", "ASSUME",
    "ADD COLUMN", "DROP COLUMN", "MODIFY COLUMN", "RENAME COLUMN", "CLEAR COLUMN", "COMMENT COLUMN", "ADD INDEX",
    "DROP INDEX", "MATERIALIZE INDEX", "CLEAR INDEX", "ADD PROJECTION", "DROP PROJECTION", "MATERIALIZE PROJECTION",
    "ADD CONSTRAINT", "DROP CONSTRAINT", "MODIFY TTL", "REMOVE TTL", "MODIFY SETTING", "RESET SETTING", "MODIFY ORDER BY",
    "MODIFY SAMPLE BY", "MODIFY QUERY", "MODIFY COMMENT", "DETACH PARTITION", "ATTACH PARTITION", "DROP PARTITION",
    "FREEZE PARTITION", "UNFREEZE PARTITION", "MOVE PARTITION", "REPLACE PARTITION", "FETCH PARTITION", "APPLY DELETED MASK",
    "APPLY PATCHES", "DEDUPLICATE",
];

/// ClickHouse keywords highlighted on top of the shared SQL ones. Only
/// words that are clauses or statement words: in ClickHouse, `day`,
/// `name` or `key` are keywords too, but they're common column names, and
/// marking them would break completion's sense of where the cursor is.
pub const HIGHLIGHT: &[&str] = &[
    "AFTER", "ALIAS", "ANTI", "APPLY", "ARRAY", "ASOF", "ASSUME", "ATTACH", "CLUSTER", "CODEC", "COMMENT", "CUBE", "DEDUPLICATE",
    "DETACH", "DICTIONARY", "ENGINE", "EPHEMERAL", "EXCHANGE", "FILL", "FINAL", "FORMAT", "FREEZE", "GLOBAL", "GRANULARITY",
    "INTERPOLATE", "INTERVAL", "KILL", "LIVE", "MATERIALIZE", "MATERIALIZED", "MODIFY", "MUTATION", "OPTIMIZE", "OUTFILE",
    "PASTE", "PREWHERE", "PROJECTION", "QUALIFY", "REGEXP", "ROLLUP", "SAMPLE", "SEMI", "SETTINGS", "SIMILAR", "SYSTEM",
    "TIES", "TOTALS", "TTL", "UNDROP", "WATCH",
];

pub fn is_highlight_keyword(word: &str) -> bool {
    HIGHLIGHT.iter().any(|k| k.eq_ignore_ascii_case(word))
}

/// The built-in vocabulary, from `clickhouse_words.txt`.
pub fn builtin() -> &'static Vocabulary {
    static V: OnceLock<Vocabulary> = OnceLock::new();
    V.get_or_init(|| parse_words(include_str!("clickhouse_words.txt")))
}

/// `[section]` headers, then one name per line with an optional tab and detail.
pub fn parse_words(text: &str) -> Vocabulary {
    let mut v = Vocabulary::default();
    let mut section = "";
    for line in text.lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        if let Some(s) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = match s {
                "keywords" => "keywords",
                "functions" => "functions",
                "aggregate_functions" => "aggregate_functions",
                "table_functions" => "table_functions",
                "combinators" => "combinators",
                "types" => "types",
                "table_engines" => "table_engines",
                "database_engines" => "database_engines",
                "formats" => "formats",
                "settings" => "settings",
                _ => "",
            };
            continue;
        }
        let (name, detail) = line.split_once('\t').unwrap_or((line, ""));
        let word = || Word { name: name.to_string(), detail: detail.trim().to_string() };
        match section {
            "keywords" => v.keywords.push(name.to_string()),
            "functions" => v.functions.push(word()),
            "aggregate_functions" => v.aggregate_functions.push(word()),
            "table_functions" => v.table_functions.push(word()),
            "combinators" => v.combinators.push(name.to_string()),
            "types" => v.types.push(name.to_string()),
            "table_engines" => v.table_engines.push(name.to_string()),
            "database_engines" => v.database_engines.push(name.to_string()),
            "formats" => v.formats.push(name.to_string()),
            "settings" => v.settings.push(word()),
            _ => {}
        }
    }
    v
}

/// Types that take another type in parentheses: `Nullable(…)`, `Array(…)`.
pub fn wraps_types(name: &str) -> bool {
    matches!(name, "Nullable" | "LowCardinality" | "Array" | "Map" | "Tuple" | "Nested" | "Variant" | "SimpleAggregateFunction" | "AggregateFunction")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_words_load() {
        let v = builtin();
        assert!(v.keywords.iter().any(|k| k == "PREWHERE"));
        assert!(v.functions.iter().any(|f| f.name == "toStartOfDay" && f.detail.contains("toStartOfDay(")));
        assert!(v.aggregate_functions.iter().any(|f| f.name == "uniqExact"));
        assert!(v.table_functions.iter().any(|f| f.name == "numbers"));
        assert!(v.combinators.iter().any(|c| c == "If"));
        assert!(v.types.iter().any(|t| t == "LowCardinality"));
        assert!(v.table_engines.iter().any(|e| e == "ReplacingMergeTree"));
        assert!(v.database_engines.iter().any(|e| e == "Atomic"));
        assert!(v.formats.iter().any(|f| f == "JSONEachRow"));
        assert!(v.settings.iter().any(|s| s.name == "max_threads"));
    }

    use crate::lexer::{tokenize, TokKind};
    use databug_core::{Catalog, ColumnInfo, Dialect, ObjectKind, SchemaInfo, TableInfo};

    fn kinds(src: &str) -> Vec<(TokKind, String)> {
        tokenize(src, Dialect::ClickHouse).into_iter().filter(|t| t.kind != TokKind::Whitespace).map(|t| (t.kind, t.text(src).to_string())).collect()
    }

    #[test]
    fn lexes_clickhouse() {
        let k = kinds("SELECT a ? b : c, {id:UInt32}, x::String, \"Col\", 'it\\'s' # note\nFROM t // more\nPREWHERE y ~* 'z' FORMAT CSV");
        let find = |s: &str| k.iter().find(|(_, t)| t == s).map(|(k, _)| *k);
        assert_eq!(find("?"), Some(TokKind::Operator));
        assert_eq!(find("{id:UInt32}"), Some(TokKind::Param));
        assert_eq!(find("::"), Some(TokKind::Operator));
        assert_eq!(find("\"Col\""), Some(TokKind::QuotedIdent));
        assert_eq!(find("'it\\'s'"), Some(TokKind::String));
        assert_eq!(find("# note"), Some(TokKind::Comment));
        assert_eq!(find("// more"), Some(TokKind::Comment));
        assert_eq!(find("PREWHERE"), Some(TokKind::Keyword));
        assert_eq!(find("~*"), Some(TokKind::Operator));
        assert_eq!(find("FORMAT"), Some(TokKind::Keyword));
        // `day` and `name` stay names
        assert!(kinds("SELECT day, name FROM t").iter().any(|(k, t)| t == "day" && *k == TokKind::Ident));
        // a heredoc
        assert_eq!(kinds("SELECT $doc$ it's ' raw $doc$")[1].0, TokKind::String);
    }

    fn catalog() -> Catalog {
        let mut t = TableInfo::new("orders", ObjectKind::Table);
        for (n, ty) in [("id", "UInt64"), ("status", "LowCardinality(String)"), ("created", "DateTime")] {
            t.columns.push(ColumnInfo { name: n.into(), data_type: ty.into(), nullable: false, primary_key: n == "id", default: None });
        }
        Catalog { schemas: vec![SchemaInfo { name: "store".into(), tables: vec![t], objects: vec![] }], default_schema: "store".into(), introspected_at: 0, vocabulary: None }
    }

    fn labels(src: &str) -> Vec<String> {
        let cat = catalog();
        crate::complete(src, src.len(), Some(&cat), Dialect::ClickHouse).items.into_iter().map(|i| i.label).collect()
    }

    #[test]
    fn completes_where_the_cursor_is() {
        assert!(labels("").contains(&"CREATE MATERIALIZED VIEW".to_string()));
        assert!(labels("SYS").iter().any(|l| l == "SYSTEM FLUSH LOGS"));
        assert!(labels("SELECT * FROM orders FORMAT JSONE").contains(&"JSONEachRow".to_string()));
        assert!(labels("CREATE TABLE t (id UInt64, name Low").contains(&"LowCardinality".to_string()));
        assert!(labels("CREATE TABLE t (id Nullable(").contains(&"String".to_string()));
        assert!(labels("SELECT x::Date").contains(&"DateTime64".to_string()));
        assert!(labels("CREATE TABLE t (id UInt64) ENGINE = Replac").contains(&"ReplacingMergeTree".to_string()));
        assert!(labels("CREATE DATABASE d ENGINE = Ato").contains(&"Atomic".to_string()));
        assert!(labels("SELECT 1 SETTINGS max_thr").contains(&"max_threads".to_string()));
        assert!(labels("SET max_mem").iter().any(|l| l.starts_with("max_memory_usage")));
        let l = labels("SELECT toStartOf");
        assert!(l.contains(&"toStartOfDay".to_string()) && l.contains(&"toStartOfHour".to_string()));
        assert!(labels("SELECT uniqE").contains(&"uniqExact".to_string()));
        assert!(labels("SELECT sumI").contains(&"sumIf".to_string()));
        assert!(labels("SELECT * FROM numb").contains(&"numbers".to_string()));
        assert!(labels("SELECT * FROM orders PREW").contains(&"PREWHERE".to_string()));
        assert!(labels("SELECT st FROM orders").contains(&"status".to_string()) || labels("SELECT * FROM orders WHERE st").contains(&"status".to_string()));
        // functions insert with their case and an open paren
        let cat = catalog();
        let c = crate::complete("SELECT todate", 13, Some(&cat), Dialect::ClickHouse);
        assert_eq!(c.items.iter().find(|i| i.label == "toDate").map(|i| i.insert.as_str()), Some("toDate("));
    }

    #[test]
    fn server_words_replace_the_built_in_ones() {
        let mut cat = catalog();
        let mut v = builtin().clone();
        v.functions.push(Word { name: "myCustomFn".into(), detail: "myCustomFn(x)".into() });
        cat.vocabulary = Some(Box::new(v));
        let c = crate::complete("SELECT myCus", 12, Some(&cat), Dialect::ClickHouse);
        assert!(c.items.iter().any(|i| i.label == "myCustomFn"));
    }

    #[test]
    fn no_false_errors() {
        let cat = catalog();
        for sql in [
            "SELECT number FROM numbers(10)",
            "SELECT count() FROM system.numbers LIMIT 5",
            "SELECT id, status FROM orders FINAL PREWHERE status = 'shipped' WHERE id > {min:UInt64} ORDER BY id WITH FILL LIMIT 1 BY status SETTINGS max_threads = 2 FORMAT JSONEachRow",
            "SELECT id, tag FROM orders ARRAY JOIN ['a', 'b'] AS tag",
            "SELECT if(id > 1, 'x', 'y') AS v, id > 1 ? 'a' : 'b' FROM orders",
            "ALTER TABLE orders UPDATE status = 'shipped' WHERE id = 1 SETTINGS mutations_sync = 2",
            "DELETE FROM orders WHERE id = 1",
        ] {
            let d = crate::inspect(sql, Some(&cat), Dialect::ClickHouse);
            assert!(d.iter().all(|d| d.severity != crate::Severity::Error), "{sql}: {d:?}");
        }
    }
}
