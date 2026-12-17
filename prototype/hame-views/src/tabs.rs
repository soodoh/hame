//! PROTOTYPE: a Thread's tabs and splits (soodoh/hame#53). Part of the Thread's Open items, so
//! in real hame stead stores this and every Device restores it.

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Leaf {
    Conv,
    Term(usize),
}

#[derive(Clone, Debug)]
pub enum Node {
    Leaf(Leaf),
    /// `right`: side by side (a | b); otherwise stacked (a over b).
    Split { right: bool, a: Box<Node>, b: Box<Node> },
}

impl Node {
    pub fn leaves(&self) -> Vec<Leaf> {
        match self {
            Node::Leaf(l) => vec![*l],
            Node::Split { a, b, .. } => [a.leaves(), b.leaves()].concat(),
        }
    }
    pub fn contains(&self, l: Leaf) -> bool {
        self.leaves().contains(&l)
    }
    pub fn split(&mut self, at: Leaf, new: Leaf, right: bool) -> bool {
        match self {
            Node::Leaf(l) if *l == at => {
                *self = Node::Split { right, a: Box::new(Node::Leaf(at)), b: Box::new(Node::Leaf(new)) };
                true
            }
            Node::Leaf(_) => false,
            Node::Split { a, b, .. } => a.split(at, new, right) || b.split(at, new, right),
        }
    }
    /// Removes a leaf; `None` when nothing is left.
    pub fn remove(self, l: Leaf) -> Option<Node> {
        match self {
            Node::Leaf(x) if x == l => None,
            Node::Leaf(_) => Some(self),
            Node::Split { right, a, b } => match (a.remove(l), b.remove(l)) {
                (Some(a), Some(b)) => Some(Node::Split { right, a: Box::new(a), b: Box::new(b) }),
                (Some(x), None) | (None, Some(x)) => Some(x),
                (None, None) => None,
            },
        }
    }
    pub fn encode(&self, title: &dyn Fn(usize) -> String) -> String {
        match self {
            Node::Leaf(Leaf::Conv) => "C".into(),
            Node::Leaf(Leaf::Term(id)) => format!("T[{}]", title(*id).replace(['[', ']', '(', ')', ',', ';', '"'], "")),
            Node::Split { right, a, b } => format!("{}({},{})", if *right { "R" } else { "D" }, a.encode(title), b.encode(title)),
        }
    }
    /// Parses `encode`'s output; `mk` turns a saved title into a fresh Terminal id.
    pub fn decode<'a>(s: &'a str, mk: &mut dyn FnMut(&str) -> usize) -> Option<(Node, &'a str)> {
        if let Some(r) = s.strip_prefix('C') {
            return Some((Node::Leaf(Leaf::Conv), r));
        }
        if let Some(r) = s.strip_prefix("T[") {
            let end = r.find(']')?;
            return Some((Node::Leaf(Leaf::Term(mk(&r[..end]))), &r[end + 1..]));
        }
        let right = s.starts_with('R');
        let r = s.strip_prefix("R(").or_else(|| s.strip_prefix("D("))?;
        let (a, r) = Node::decode(r, mk)?;
        let r = r.strip_prefix(',')?;
        let (b, r) = Node::decode(r, mk)?;
        let r = r.strip_prefix(')')?;
        Some((Node::Split { right, a: Box::new(a), b: Box::new(b) }, r))
    }
}

#[derive(Clone, Debug)]
pub struct Tab {
    pub root: Node,
    pub focus: Leaf,
    pub zoom: bool,
}

impl Tab {
    pub fn of(l: Leaf) -> Self {
        Tab { root: Node::Leaf(l), focus: l, zoom: false }
    }
}

/// Tab 0 always holds the Conversation. In variant D it is the main column and tabs 1.. live
/// in the drawer.
#[derive(Clone, Debug)]
pub struct ThreadLayout {
    pub tabs: Vec<Tab>,
    pub active: usize,
    /// Variant D: which terminal tab the drawer shows while the conversation has focus.
    pub drawer_tab: usize,
}

impl Default for ThreadLayout {
    fn default() -> Self {
        ThreadLayout { tabs: vec![Tab::of(Leaf::Conv)], active: 0, drawer_tab: 1 }
    }
}

impl ThreadLayout {
    /// Variants T and D: the Conversation tab never splits, so terminals beside it move out
    /// into their own tab.
    pub fn normalize_conv_alone(&mut self) {
        let root = std::mem::replace(&mut self.tabs[0].root, Node::Leaf(Leaf::Conv));
        if let Some(rest) = root.remove(Leaf::Conv) {
            let focus = rest.leaves()[0];
            self.tabs.insert(1, Tab { root: rest, focus, zoom: false });
            if self.active >= 1 {
                self.active += 1;
            }
        }
        self.tabs[0].focus = Leaf::Conv;
        self.tabs[0].zoom = false;
    }

    pub fn find(&self, l: Leaf) -> Option<usize> {
        self.tabs.iter().position(|t| t.root.contains(l))
    }

    pub fn terms(&self) -> Vec<usize> {
        self.tabs.iter().flat_map(|t| t.root.leaves()).filter_map(|l| if let Leaf::Term(i) = l { Some(i) } else { None }).collect()
    }

    /// Removes a Terminal from wherever it is; drops a tab left empty.
    pub fn remove_term(&mut self, id: usize) {
        let Some(ti) = self.find(Leaf::Term(id)) else { return };
        let tab = &mut self.tabs[ti];
        let root = std::mem::replace(&mut tab.root, Node::Leaf(Leaf::Conv));
        match root.remove(Leaf::Term(id)) {
            Some(r) => {
                tab.focus = if tab.focus == Leaf::Term(id) { r.leaves()[0] } else { tab.focus };
                tab.root = r;
                tab.zoom = false;
            }
            None => {
                self.tabs.remove(ti);
                if self.active >= self.tabs.len() || self.active > ti {
                    self.active = self.active.saturating_sub(1);
                }
            }
        }
        if self.drawer_tab >= self.tabs.len() {
            self.drawer_tab = self.tabs.len().saturating_sub(1).max(1);
        }
    }
}
