use super::flow::{V, What};

#[derive(Debug)]
pub struct Query {
    pub verb: String,
    pub table: String,
    pub star: bool,
    pub upsert: bool,
    pub ignore: bool,
    pub reads: Vec<String>,
    pub columns: Vec<Column>,
    pub own: bool,
    pub changes: Vec<String>,
    pub asks: Vec<String>,
    pub waits: usize,
}

#[derive(Debug)]
pub struct Column {
    pub name: String,
    pub filter: bool,
    pub value: V,
}

impl Query {
    pub fn shows(&self, table: &str, column: &str) -> bool {
        self.verb == "SELECT" && self.table == table && (self.star || self.reads.iter().any(|c| c == column) || self.columns.iter().any(|c| c.name == column))
    }

    pub fn once(&self) -> bool {
        self.verb == "DELETE" || self.changes.iter().any(|c| self.asks.contains(c))
    }

    pub fn writes(&self) -> bool {
        matches!(self.verb.as_str(), "INSERT" | "REPLACE" | "UPDATE" | "DELETE")
    }
}

pub fn read(name: &str, args: &[V], waits: usize) -> Option<Query> {
    let text = args.first().and_then(V::str).unwrap_or_default();
    let words = tokens(text);
    let verb = words.first().map(|w| w.to_ascii_uppercase()).unwrap_or_default();
    let known = matches!(verb.as_str(), "SELECT" | "INSERT" | "REPLACE" | "UPDATE" | "DELETE");
    if !known && !super::sec03::query(name) {
        return None;
    }
    let mut query = Query { verb: if known { verb } else { String::new() }, table: String::new(), star: false, upsert: false, ignore: false, reads: Vec::new(), columns: Vec::new(), own: false, changes: Vec::new(), asks: Vec::new(), waits };
    if !known {
        return Some(query);
    }
    query.upsert = query.verb == "REPLACE" || words.iter().any(|w| w.eq_ignore_ascii_case("DUPLICATE"));
    query.ignore = words.get(1).is_some_and(|w| w.eq_ignore_ascii_case("IGNORE"));
    let (set, filter) = words.split_at(words.iter().position(|w| w.eq_ignore_ascii_case("WHERE")).unwrap_or(words.len()));
    if query.verb == "UPDATE" {
        query.changes = set.windows(2).filter(|w| w[1] == "=").map(|w| last(w[0])).collect();
    }
    query.asks = filter.iter().skip(1).filter(|w| w.starts_with(|c: char| c.is_ascii_alphabetic() || c == '`')).map(|w| last(w)).collect();
    query.star = words.get(1).is_some_and(|w| *w == "*");
    let at = words.iter().position(|w| ["FROM", "INTO", "UPDATE"].iter().any(|k| w.eq_ignore_ascii_case(k)));
    query.table = at.and_then(|i| words.get(i + 1)).map(|w| last(w)).unwrap_or_default();
    if query.verb == "SELECT" {
        query.reads = words[1..at.unwrap_or(words.len()).max(1)].iter().map(|w| last(w)).collect();
    }

    let mut inserted: Vec<String> = Vec::new();
    let (mut filter, mut values, mut column, mut nth, mut question) = (false, None::<usize>, String::new(), 0, 0);
    for (i, w) in words.iter().enumerate() {
        match w.to_ascii_uppercase().as_str() {
            "WHERE" => filter = true,
            "VALUES" | "VALUE" => (values, nth) = (Some(0), 0),
            "DUPLICATE" => values = None,
            "(" => values = values.map(|d| d + 1),
            ")" => {
                values = values.map(|d| d.saturating_sub(1));
                if values == Some(0) {
                    nth = 0;
                }
            }
            "," if values == Some(1) => nth += 1,
            "=" | "<" | ">" | "<=" | ">=" | "<>" | "!=" | "LIKE" | "IN" => column = words.get(i.wrapping_sub(1)).map(|w| last(w)).unwrap_or_default(),
            _ if values.is_none() && !filter && !matches!(*w, "," | "?") && matches!(query.verb.as_str(), "INSERT" | "REPLACE") && at.is_some_and(|t| i > t + 1) => {
                inserted.push(last(w));
            }
            _ => {}
        }
        let value = match w.as_bytes()[0] {
            b'?' => {
                question += 1;
                args.get(1).and_then(|p| p.field(&question.to_string()))
            }
            b'@' | b':' if w.len() > 1 => args.get(1).and_then(|p| p.field(w).or_else(|| p.field(&w[1..]))),
            b'0'..=b'9' if words.get(i.wrapping_sub(1)) == Some(&"=") => w.parse().ok().map(|n| V::of(What::Num(n))),
            _ => continue,
        };
        let name = if values.is_some() { inserted.get(nth).cloned().unwrap_or_default() } else { column.clone() };
        let mut value = value.unwrap_or_default();
        if value.db.as_ref().is_some_and(|q| q.columns.iter().any(|c| c.value.db.is_some())) {
            value.db = None;
        }
        query.columns.push(Column { name, filter, value });
    }
    query.own = query.columns.iter().any(|c| c.filter && c.value.is_own());
    Some(query)
}

fn last(word: &str) -> String {
    word.rsplit('.').next().unwrap_or_default().trim_matches(['`', '"', '\'']).to_ascii_lowercase()
}

fn tokens(text: &str) -> Vec<&str> {
    let (b, mut out, mut i) = (text.as_bytes(), Vec::new(), 0);
    while i < b.len() {
        let from = i;
        match b[i] {
            c if c.is_ascii_whitespace() || c == b';' => {
                i += 1;
                continue;
            }
            quote @ (b'\'' | b'"') => {
                i += 1;
                while i < b.len() && b[i] != quote {
                    i += 1;
                }
                i += 1;
                continue;
            }
            b'<' | b'>' | b'!' | b'=' => {
                i += 1;
                while i < b.len() && matches!(b[i], b'=' | b'>') {
                    i += 1;
                }
            }
            b'(' | b')' | b',' | b'?' | b'*' | b'+' | b'-' | b'/' | b'%' => i += 1,
            _ => {
                while i < b.len() && !b[i].is_ascii_whitespace() && !b"(),?*+-/%<>!=;'\"".contains(&b[i]) {
                    i += 1;
                }
            }
        }
        out.push(&text[from..i]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::tokens;

    #[test]
    fn splits_like_the_queries_in_scripts() {
        assert_eq!(tokens("UPDATE `users` SET money=money+? WHERE id >= @id AND x = 'a ? b';"), [
            "UPDATE", "`users`", "SET", "money", "=", "money", "+", "?", "WHERE", "id", ">=", "@id", "AND", "x", "="
        ]);
        for hostile in ["'", "\"abc", "é = ?", "==", "?"] {
            tokens(hostile);
        }
    }
}
