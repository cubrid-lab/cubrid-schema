//! Minimal reader for the foreign-key clauses of `SHOW CREATE TABLE`.
//!
//! On CUBRID 11.4.7 `db_index` does not report a foreign key's target or
//! rules, while `SHOW CREATE TABLE` prints them as
//! `CONSTRAINT [fk] FOREIGN KEY ([x], [y]) REFERENCES [owner.table] ([a], [b]) ON DELETE CASCADE ON UPDATE RESTRICT`.
//! Only that clause is read; everything else in the statement is skipped.

use crate::model::QualifiedName;

/// One foreign-key clause.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedForeignKey {
    /// Constraint name.
    pub name: String,
    /// Key columns in order.
    pub columns: Vec<String>,
    /// Referenced table; the owner is upper-cased to match `db_user`.
    pub target: QualifiedName,
    /// Referenced columns in order.
    pub target_columns: Vec<String>,
    /// `ON DELETE` action.
    pub on_delete: Option<String>,
    /// `ON UPDATE` action.
    pub on_update: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Ident(String),
    Word(String),
    Open,
    Close,
    Comma,
    Other,
}

fn tokenize(text: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '[' => {
                let mut ident = String::new();
                for inner in chars.by_ref() {
                    if inner == ']' {
                        break;
                    }
                    ident.push(inner);
                }
                tokens.push(Token::Ident(ident));
            }
            '\'' => {
                // Skip a string literal, honouring doubled quotes.
                loop {
                    match chars.next() {
                        None => break,
                        Some('\'') if chars.peek() == Some(&'\'') => {
                            chars.next();
                        }
                        Some('\'') => break,
                        Some(_) => {}
                    }
                }
                tokens.push(Token::Other);
            }
            '(' => tokens.push(Token::Open),
            ')' => tokens.push(Token::Close),
            ',' => tokens.push(Token::Comma),
            c if c.is_ascii_alphabetic() || c == '_' => {
                let mut word = String::from(c);
                while let Some(&n) = chars.peek() {
                    if n.is_ascii_alphanumeric() || n == '_' {
                        word.push(n);
                        chars.next();
                    } else {
                        break;
                    }
                }
                tokens.push(Token::Word(word.to_ascii_uppercase()));
            }
            c if c.is_whitespace() => {}
            _ => tokens.push(Token::Other),
        }
    }
    tokens
}

fn ident_list(tokens: &[Token], mut i: usize) -> Option<(Vec<String>, usize)> {
    if tokens.get(i) != Some(&Token::Open) {
        return None;
    }
    i += 1;
    let mut names = Vec::new();
    loop {
        match tokens.get(i)? {
            Token::Ident(name) => names.push(name.clone()),
            _ => return None,
        }
        i += 1;
        match tokens.get(i)? {
            Token::Comma => i += 1,
            Token::Close => return Some((names, i + 1)),
            _ => return None,
        }
    }
}

fn is_word(token: Option<&Token>, word: &str) -> bool {
    matches!(token, Some(Token::Word(w)) if w == word)
}

/// Read an action such as `CASCADE`, `NO ACTION` or `SET NULL`.
fn action(tokens: &[Token], mut i: usize) -> (Option<String>, usize) {
    let mut words = Vec::new();
    while let Some(Token::Word(w)) = tokens.get(i) {
        if w == "ON" {
            break;
        }
        words.push(w.clone());
        i += 1;
    }
    if words.is_empty() {
        (None, i)
    } else {
        (Some(words.join(" ")), i)
    }
}

fn split_target(target: &str) -> Option<QualifiedName> {
    let (owner, name) = target.split_once('.')?;
    if owner.is_empty() || name.is_empty() {
        return None;
    }
    Some(QualifiedName::new(owner.to_ascii_uppercase(), name))
}

/// Read every foreign-key clause. A clause that does not match the expected
/// shape is returned by name in the second list so the caller can report it.
pub fn foreign_keys(ddl: &str) -> (Vec<ParsedForeignKey>, Vec<String>) {
    let tokens = tokenize(ddl);
    let mut parsed = Vec::new();
    let mut unparsed = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let is_fk = is_word(tokens.get(i), "CONSTRAINT")
            && matches!(tokens.get(i + 1), Some(Token::Ident(_)))
            && is_word(tokens.get(i + 2), "FOREIGN")
            && is_word(tokens.get(i + 3), "KEY");
        if !is_fk {
            i += 1;
            continue;
        }
        let Some(Token::Ident(name)) = tokens.get(i + 1) else {
            unreachable!("checked above")
        };
        match parse_clause(&tokens, i + 4) {
            Some((mut fk, next)) => {
                fk.name = name.clone();
                parsed.push(fk);
                i = next;
            }
            None => {
                unparsed.push(name.clone());
                i += 4;
            }
        }
    }
    (parsed, unparsed)
}

fn parse_clause(tokens: &[Token], i: usize) -> Option<(ParsedForeignKey, usize)> {
    let (columns, i) = ident_list(tokens, i)?;
    if !is_word(tokens.get(i), "REFERENCES") {
        return None;
    }
    let target = match tokens.get(i + 1)? {
        Token::Ident(t) => split_target(t)?,
        _ => return None,
    };
    let (target_columns, mut i) = ident_list(tokens, i + 2)?;
    let mut on_delete = None;
    let mut on_update = None;
    while is_word(tokens.get(i), "ON") {
        if is_word(tokens.get(i + 1), "DELETE") {
            let (a, next) = action(tokens, i + 2);
            on_delete = a;
            i = next;
        } else if is_word(tokens.get(i + 1), "UPDATE") {
            let (a, next) = action(tokens, i + 2);
            on_update = a;
            i = next;
        } else {
            break;
        }
    }
    if columns.len() != target_columns.len() {
        return None;
    }
    Some((
        ParsedForeignKey {
            name: String::new(),
            columns,
            target,
            target_columns,
            on_delete,
            on_update,
        },
        i,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHILD: &str = "CREATE TABLE [child] ([id] INTEGER AUTO_INCREMENT (1, 1) NOT NULL, \
        [y] CHARACTER VARYING(20) NOT NULL, [x] INTEGER NOT NULL, [qty] SMALLINT DEFAULT 1, \
        [descr] CHARACTER VARYING(50),  CONSTRAINT [pk_child_id] PRIMARY KEY  ([id]),  \
        CONSTRAINT [uq_child_xy] UNIQUE KEY  ([y], [x]),  INDEX [idx_child_qty_desc] ([qty] DESC, [id]),  \
        INDEX [idx_child_lower] ( lower([alice.child].[y])),  INDEX [idx_child_filtered] ([qty]) \
        WHERE [alice.child].qty>10,  INDEX [idx_child_prefix] ([descr](5)),  \
        CONSTRAINT [fk_child_parent] FOREIGN KEY  ([x], [y]) REFERENCES [alice.parent] ([a], [b]) \
        ON DELETE CASCADE ON UPDATE RESTRICT) REUSE_OID, COLLATE iso88591_bin";

    #[test]
    fn reads_the_composite_foreign_key_recorded_on_11_4_7() {
        let (fks, unparsed) = foreign_keys(CHILD);
        assert!(unparsed.is_empty());
        assert_eq!(
            fks,
            [ParsedForeignKey {
                name: "fk_child_parent".into(),
                columns: vec!["x".into(), "y".into()],
                target: QualifiedName::new("ALICE", "parent"),
                target_columns: vec!["a".into(), "b".into()],
                on_delete: Some("CASCADE".into()),
                on_update: Some("RESTRICT".into()),
            }]
        );
    }

    #[test]
    fn ignores_foreign_key_text_inside_literals_and_reads_multi_word_actions() {
        let ddl = "CREATE TABLE [t] ([c] VARCHAR(40) DEFAULT 'CONSTRAINT [x] FOREIGN KEY ([c]) REFERENCES [a.b] ([d])', \
            CONSTRAINT [fk_t] FOREIGN KEY ([c]) REFERENCES [carol.order item] ([k]) ON DELETE SET NULL ON UPDATE NO ACTION)";
        let (fks, unparsed) = foreign_keys(ddl);
        assert!(unparsed.is_empty());
        assert_eq!(fks.len(), 1);
        assert_eq!(fks[0].target, QualifiedName::new("CAROL", "order item"));
        assert_eq!(fks[0].on_delete.as_deref(), Some("SET NULL"));
        assert_eq!(fks[0].on_update.as_deref(), Some("NO ACTION"));
    }

    #[test]
    fn reports_a_clause_it_cannot_read() {
        let ddl = "CREATE TABLE [t] (CONSTRAINT [fk_t] FOREIGN KEY ([a], [b]) REFERENCES [unqualified] ([a]))";
        let (fks, unparsed) = foreign_keys(ddl);
        assert!(fks.is_empty());
        assert_eq!(unparsed, ["fk_t"]);
    }
}
