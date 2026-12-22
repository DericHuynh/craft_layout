//! CSV, as in RFC 4180: quoted fields may hold commas, quotes and newlines.

/// The rows of `text`.
pub fn parse(text: &str) -> Result<Vec<Vec<String>>, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let (mut rows, mut row, mut field) = (Vec::new(), Vec::new(), String::new());
    let mut chars = text.chars().peekable();
    let (mut line, mut quoted, mut begun) = (1, false, false);
    while let Some(c) = chars.next() {
        line += (c == '\n') as usize;
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            '"' if quoted => quoted = false,
            _ if quoted => field.push(c),
            '"' if field.is_empty() => (quoted, begun) = (true, true),
            ',' => {
                row.push(std::mem::take(&mut field));
                begun = true;
            }
            '\r' if chars.peek() == Some(&'\n') => {}
            '\n' => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
                begun = false;
            }
            _ => {
                field.push(c);
                begun = true;
            }
        }
    }
    if quoted {
        return Err(format!("a quoted field is not closed (line {line})"));
    }
    if begun {
        row.push(field);
        rows.push(row);
    }
    Ok(rows)
}

/// One field, quoted if it has to be.
pub fn field(text: &str) -> String {
    if text.contains([',', '"', '\n', '\r']) { format!("\"{}\"", text.replace('"', "\"\"")) } else { text.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_round_trip() {
        let text = "a,\"b,\"\"c\"\"\nd\",\r\n,\"\",=1+1\n\nlast";
        let rows = parse(text).unwrap();
        assert_eq!(rows, [vec!["a", "b,\"c\"\nd", ""], vec!["", "", "=1+1"], vec![""], vec!["last"]]);
        let again: Vec<String> = rows.iter().map(|r| r.iter().map(|f| field(f)).collect::<Vec<_>>().join(",")).collect();
        assert_eq!(parse(&again.join("\n")).unwrap(), rows);
        assert!(parse("a,\"b").is_err());
    }
}
