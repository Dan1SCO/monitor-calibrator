//! Turning a setting and a value into a request for a brand's TV, and a TV's answer into a value. Everything that is
//! particular to a brand is in `data/tv.toml`; this is the one generic piece that reads it.

use super::config::{Call, Setting};
use super::link::Body;
use crate::changes::Value;
use anyhow::{Context, Result, bail};
use serde_json::Value as Json;
use std::collections::BTreeMap;

/// What a template can name.
#[derive(Debug, Clone, Default)]
pub struct Vars {
    pub key: String,
    pub value: Option<Value>,
    pub input: String,
    pub mode: String,
    pub extra: BTreeMap<String, String>,
}

/// A value as the text the TV takes: a number is its digits, a switch is "true" or "false", text is itself.
pub fn text_of(v: &Value) -> String {
    match v {
        Value::Num(n) => n.to_string(),
        Value::Text(s) => s.clone(),
        Value::Switch(b) => b.to_string(),
        Value::None => String::new(),
    }
}

/// A value as JSON text: a number bare, anything else quoted.
fn json_of(v: &Value, signed_number: bool) -> String {
    match v {
        Value::Num(n) => n.to_string(),
        Value::Text(s) if signed_number && s.parse::<i64>().is_ok() => s.clone(),
        Value::Switch(b) => b.to_string(),
        Value::Text(s) => Json::String(s.clone()).to_string(),
        Value::None => "null".to_string(),
    }
}

pub fn render(template: &str, v: &Vars, signed: bool) -> String {
    let mut s = template
        .replace("<key>", &v.key)
        .replace("<input>", &v.input)
        .replace("<mode>", &v.mode);
    if let Some(val) = &v.value {
        s = s
            .replace("<value>", &json_of(val, signed))
            .replace("<text>", &text_of(val));
    }
    for (k, x) in &v.extra {
        s = s.replace(&format!("<{k}>"), x);
    }
    s
}

fn json(template: &str, v: &Vars, signed: bool) -> Result<Json> {
    let t = render(template, v, signed);
    serde_json::from_str(&t)
        .with_context(|| format!("the request template does not make JSON: {t}"))
}

/// The request a call template makes.
pub fn build(c: &Call, v: &Vars, signed: bool) -> Result<Body> {
    Ok(match c.call.as_str() {
        "ssap" => Body::Ssap {
            uri: c.uri.clone().context("an ssap call needs a uri")?,
            payload: json(c.payload.as_deref().unwrap_or("{}"), v, signed)?,
        },
        "luna" => Body::Luna {
            target: c.target.clone().context("a luna call needs a target")?,
            params: json(c.params.as_deref().unwrap_or("{}"), v, signed)?,
        },
        "rest" => Body::Rest {
            service: c.service.clone().context("a rest call needs a service")?,
            method: c.method.clone().context("a rest call needs a method")?,
            version: c.version.clone().unwrap_or_else(|| "1.0".into()),
            params: json(c.params.as_deref().unwrap_or("[]"), v, signed)?,
        },
        "rpc" => Body::Rpc {
            method: render(
                c.method.as_deref().context("an rpc call needs a method")?,
                v,
                signed,
            ),
            params: json(c.params.as_deref().unwrap_or("{}"), v, signed)?,
        },
        other => bail!("{other} is not a call that reads a setting"),
    })
}

/// The ADB argument lists of a switch: on (install then start) or off (stop then remove).
pub fn adb_steps(c: &Call, on: bool, v: &Vars) -> Vec<Vec<String>> {
    let (a, b) = if on {
        (&c.on, &c.on_then)
    } else {
        (&c.off, &c.off_then)
    };
    [a, b]
        .into_iter()
        .filter(|l| !l.is_empty())
        .map(|l| l.iter().map(|x| render(x, v, false)).collect())
        .collect()
}

/// Walk a dotted path through JSON; a number indexes a list.
pub fn pick<'a>(j: &'a Json, path: &str) -> Option<&'a Json> {
    let mut cur = j;
    for seg in path.split('.').filter(|s| !s.is_empty()) {
        cur = match seg.parse::<usize>() {
            Ok(i) if cur.is_array() => cur.get(i)?,
            _ => cur.get(seg)?,
        };
    }
    Some(cur)
}

/// The JSON that has `value` at `path` (the shape a TV's answer has), for the dry-run TV.
pub fn nest(path: &str, value: Json) -> Json {
    let segs: Vec<&str> = path.split('.').filter(|s| !s.is_empty()).collect();
    let mut cur = value;
    for seg in segs.iter().rev() {
        cur = match seg.parse::<usize>() {
            Ok(i) => {
                let mut v = vec![Json::Null; i + 1];
                v[i] = cur;
                Json::Array(v)
            }
            Err(_) => {
                let mut m = serde_json::Map::new();
                m.insert((*seg).to_string(), cur);
                Json::Object(m)
            }
        };
    }
    cur
}

// ---- values ---------------------------------------------------------------------------------------------------

/// Whether a setting's numbers can go below zero (the engine's number is unsigned, so these travel as text).
pub fn signed(s: &Setting) -> bool {
    s.kind == "num" && s.min.unwrap_or(0) < 0
}

pub fn num_value(s: &Setting, n: i64) -> Value {
    if signed(s) {
        Value::Text(n.to_string())
    } else {
        Value::Num(n.max(0) as u32)
    }
}

pub fn as_i64(v: &Value) -> Option<i64> {
    match v {
        Value::Num(n) => Some(i64::from(*n)),
        Value::Text(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// A TV's answer for one setting as a value.
pub fn value_from(s: &Setting, j: &Json) -> Result<Value> {
    match s.kind.as_str() {
        "num" => {
            let n = match j {
                Json::Number(n) => n.as_f64().map(|f| f.round() as i64),
                Json::String(t) => t.trim().parse::<f64>().ok().map(|f| f.round() as i64),
                _ => None,
            }
            .with_context(|| format!("{} is not a number: {j}", s.label))?;
            Ok(num_value(s, n))
        }
        "enum" => match j {
            Json::String(t) => Ok(Value::Text(t.clone())),
            Json::Bool(b) => Ok(Value::Text(if *b { "on" } else { "off" }.into())),
            other => bail!("{} is not a choice: {other}", s.label),
        },
        "switch" => match j {
            Json::Bool(b) => Ok(Value::Switch(*b)),
            Json::String(t) => Ok(Value::Switch(matches!(t.as_str(), "true" | "on"))),
            other => bail!("{} is not on or off: {other}", s.label),
        },
        "list" => Ok(Value::Text(j.to_string())),
        k => bail!("{k} is not a kind of setting"),
    }
}

/// The JSON a TV would answer with for a value (the dry-run TV).
pub fn json_from(s: &Setting, v: &Value) -> Json {
    match (s.kind.as_str(), v) {
        ("num", v) => {
            let n = as_i64(v).unwrap_or(0);
            if s.string {
                Json::String(n.to_string())
            } else {
                Json::from(n)
            }
        }
        ("switch", Value::Switch(b)) => Json::Bool(*b),
        ("list", Value::Text(t)) => serde_json::from_str(t).unwrap_or(Json::Null),
        (_, Value::Text(t)) => Json::String(t.clone()),
        _ => Json::Null,
    }
}

/// A setting's value from text typed in the data file ("off", "12").
pub fn value_of_text(s: &Setting, t: &str) -> Result<Value> {
    Ok(match s.kind.as_str() {
        "num" => num_value(s, t.trim().parse::<i64>().context("a number")?),
        "switch" => Value::Switch(matches!(t, "on" | "true" | "yes")),
        _ => Value::Text(t.to_string()),
    })
}
