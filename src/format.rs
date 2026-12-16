//! Format strings: `{name}` is a placeholder, `[...]` is dropped when any
//! placeholder inside it has no value, and a backslash makes the next
//! character literal.
//! A missing placeholder outside every group drops the whole line.

#[derive(Debug, PartialEq)]
enum Node {
    Text(String),
    Var(String),
    Group(Vec<Node>),
}

#[derive(Debug)]
pub struct Template(Vec<Node>);

impl Template {
    pub fn parse(src: &str) -> Result<Template, String> {
        let mut chars = src.chars().peekable();
        let nodes = parse_nodes(&mut chars, false)?;
        Ok(Template(nodes))
    }

    pub fn render<'a>(&self, get: &impl Fn(&str) -> Option<&'a str>) -> Option<String> {
        let mut out = String::new();
        eval(&self.0, get, &mut out).then_some(out)
    }

    /// Placeholders outside any `[ ]`: the ones a line can't do without.
    pub fn required(&self) -> Vec<&str> {
        self.0
            .iter()
            .filter_map(|n| match n {
                Node::Var(v) => Some(v.as_str()),
                _ => None,
            })
            .collect()
    }
}

fn parse_nodes(
    chars: &mut std::iter::Peekable<std::str::Chars>,
    in_group: bool,
) -> Result<Vec<Node>, String> {
    let mut nodes = Vec::new();
    let mut text = String::new();
    while let Some(c) = chars.next() {
        match c {
            '\\' => text.push(chars.next().unwrap_or('\\')),
            '[' => {
                flush(&mut text, &mut nodes);
                nodes.push(Node::Group(parse_nodes(chars, true)?));
            }
            ']' if in_group => {
                flush(&mut text, &mut nodes);
                return Ok(nodes);
            }
            ']' => return Err("`]` without a matching `[` (write `\\]` for a literal one)".into()),
            '{' => {
                flush(&mut text, &mut nodes);
                let mut name = String::new();
                loop {
                    match chars.next() {
                        Some('}') => break,
                        Some(c) => name.push(c),
                        None => return Err(format!("`{{{name}` is never closed")),
                    }
                }
                nodes.push(Node::Var(name.trim().to_string()));
            }
            '}' => return Err("`}` without a matching `{` (write `\\}` for a literal one)".into()),
            _ => text.push(c),
        }
    }
    if in_group {
        return Err("`[` is never closed (write `\\[` for a literal one)".into());
    }
    flush(&mut text, &mut nodes);
    Ok(nodes)
}

fn flush(text: &mut String, nodes: &mut Vec<Node>) {
    if !text.is_empty() {
        nodes.push(Node::Text(std::mem::take(text)));
    }
}

fn eval<'a>(nodes: &[Node], get: &impl Fn(&str) -> Option<&'a str>, out: &mut String) -> bool {
    for node in nodes {
        match node {
            Node::Text(t) => out.push_str(t),
            Node::Var(name) => match get(name).filter(|v| !v.is_empty()) {
                Some(v) => out.push_str(v),
                None => return false,
            },
            Node::Group(inner) => {
                let mut part = String::new();
                if eval(inner, get, &mut part) {
                    out.push_str(&part);
                }
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(tpl: &str, vars: &[(&str, &str)]) -> Option<String> {
        let t = Template::parse(tpl).unwrap();
        t.render(&|k| vars.iter().find(|(n, _)| *n == k).map(|(_, v)| *v))
    }

    #[test]
    fn placeholders_and_groups() {
        let vars = [("name", "Fedora"), ("version", "45"), ("empty", "")];
        assert_eq!(run("{name} {version}", &vars).unwrap(), "Fedora 45");
        assert_eq!(run("{name}[ ({edition})]", &vars).unwrap(), "Fedora");
        assert_eq!(run("{name}[ ({empty})]", &vars).unwrap(), "Fedora");
        assert_eq!(
            run("{name}[ v{version}[ {nope}]]", &vars).unwrap(),
            "Fedora v45"
        );
        assert_eq!(run("{nope} {name}", &vars), None);
    }

    #[test]
    fn escapes() {
        let vars = [("kind", "Discrete")];
        assert_eq!(run(r"[ \[{kind}\]]", &vars).unwrap(), " [Discrete]");
        assert_eq!(run(r"\{x\}", &vars).unwrap(), "{x}");
        assert_eq!(run(r"a\\b", &vars).unwrap(), r"a\b");
    }

    #[test]
    fn errors() {
        assert!(Template::parse("[open").is_err());
        assert!(Template::parse("close]").is_err());
        assert!(Template::parse("{open").is_err());
    }
}
