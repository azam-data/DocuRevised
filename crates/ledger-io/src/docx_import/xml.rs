//! Small helpers over `roxmltree`. Word's XML is matched by local name only.

use roxmltree::Node;

pub type N<'a> = Node<'a, 'a>;

pub fn is(n: N, name: &str) -> bool {
    n.is_element() && n.tag_name().name() == name
}

/// The first child element called `name`.
pub fn child<'a>(n: N<'a>, name: &str) -> Option<N<'a>> {
    n.children().find(|c| is(*c, name))
}

pub fn path<'a>(n: N<'a>, names: &[&str]) -> Option<N<'a>> {
    names.iter().try_fold(n, |n, name| child(n, name))
}

pub fn children<'a, 'b: 'a>(n: N<'a>, name: &'b str) -> impl Iterator<Item = N<'a>> {
    n.children().filter(move |c| is(*c, name))
}

/// Every element called `name` below `n`.
pub fn all<'a, 'b: 'a>(n: N<'a>, name: &'b str) -> impl Iterator<Item = N<'a>> {
    n.descendants().filter(move |c| is(*c, name))
}

/// An attribute by local name (`w:val` is `val`).
pub fn attr<'a>(n: N<'a>, name: &str) -> Option<&'a str> {
    n.attributes().find(|a| a.name() == name).map(|a| a.value())
}

pub fn val<'a>(n: N<'a>) -> Option<&'a str> {
    attr(n, "val")
}

pub fn num(n: N, name: &str) -> Option<f64> {
    attr(n, name)?.parse().ok()
}

/// The text of the `w:val` child `name`.
pub fn child_val<'a>(n: N<'a>, name: &str) -> Option<&'a str> {
    child(n, name).and_then(val)
}

/// A switch such as `<w:b/>` (on) or `<w:b w:val="0"/>` (off).
pub fn on(n: N, name: &str) -> Option<bool> {
    child(n, name).map(|c| !matches!(val(c), Some("0" | "false" | "off" | "none")))
}
