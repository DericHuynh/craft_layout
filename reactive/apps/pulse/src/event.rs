//! Request logs, a line each: `ts=1734840000.25 svc=api route=/cart status=200 ms=41`.

use std::sync::Arc;

#[derive(Clone, PartialEq, Debug)]
pub struct Event {
    /// Seconds since the epoch.
    pub ts: f64,
    pub service: Arc<str>,
    pub route: Arc<str>,
    pub failed: bool,
    pub ms: f64,
}

impl Event {
    /// Fields in any order; others are ignored. A value may be quoted.
    pub fn parse(line: &str) -> Result<Event, String> {
        let (mut ts, mut service, mut route, mut status, mut ms) = (None, None, None, None, None);
        for (key, value) in fields(line) {
            match key {
                "ts" => ts = Some(number(key, value)?),
                "svc" | "service" => service = Some(value),
                "route" | "path" => route = Some(value),
                "status" => status = Some(number(key, value)?),
                "ms" => ms = Some(number(key, value)?),
                _ => {}
            }
        }
        let status = status.ok_or("no status")?;
        Ok(Event {
            ts: ts.ok_or("no ts")?,
            service: service.filter(|s| !s.is_empty()).ok_or("no svc")?.into(),
            route: pattern(route.unwrap_or("-")).into(),
            failed: status >= 500.0,
            ms: ms.unwrap_or(0.0),
        })
    }
}

fn number(key: &str, value: &str) -> Result<f64, String> {
    value.parse().ok().filter(|n: &f64| n.is_finite() && *n >= 0.0).ok_or_else(|| format!("{key} is not a number: {value}"))
}

fn fields(line: &str) -> impl Iterator<Item = (&str, &str)> {
    let mut rest = line;
    std::iter::from_fn(move || {
        rest = rest.trim_start();
        let (key, after) = rest.split_once('=')?;
        // A bare word before the key is skipped.
        let key = key.rsplit(char::is_whitespace).next().unwrap_or(key);
        let value;
        (value, rest) = match after.strip_prefix('"') {
            Some(quoted) => quoted.split_once('"').unwrap_or((quoted, "")),
            None => after.split_once(char::is_whitespace).unwrap_or((after, "")),
        };
        Some((key, value))
    })
}

/// `/users/812/cart?x=1` is `/users/:n/cart`: a route per endpoint, not per
/// request.
fn pattern(path: &str) -> String {
    let path = path.split('?').next().unwrap_or(path);
    let id = |part: &str| part.len() >= 16 && part.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-');
    let part = |p: &str| if !p.is_empty() && (p.bytes().all(|b| b.is_ascii_digit()) || id(p)) { ":n".to_string() } else { p.to_string() };
    path.split('/').map(part).collect::<Vec<_>>().join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines() {
        let e = Event::parse("INFO ts=10.5 ms=41 svc=api route=\"/users/812/cart?x=1\" status=503 trace=a=b").unwrap();
        assert_eq!(e, Event { ts: 10.5, service: "api".into(), route: "/users/:n/cart".into(), failed: true, ms: 41.0 });
        assert_eq!(pattern("/o/0f8fad5b-d9cb-469f-a165-70867728950e"), "/o/:n");
        for (line, want) in [("", "no status"), ("svc=a status=200", "no ts"), ("ts=1 status=x", "not a number"), ("ts=NaN status=200", "not a number"), ("ts=1 status=200 svc=", "no svc")] {
            assert!(Event::parse(line).unwrap_err().contains(want), "{line}");
        }
    }
}
