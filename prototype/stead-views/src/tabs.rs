//! PROTOTYPE: a Thread's tabs and splits (soodoh/stead#53). Part of the Thread's Open items, so
//! in real stead steady stores this and every Device restores it.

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

/// Tab 0 is the Conversation tab: the Conversation, plus an optional terminal pane beside or
/// below it (`Split { a: Conv, b: panel }`) that can be hidden and shown again.
#[derive(Clone, Debug)]
pub struct ThreadLayout {
    pub tabs: Vec<Tab>,
    pub active: usize,
    /// The Conversation tab's terminal pane while hidden; its Terminals keep running.
    pub panel_hidden: Option<Node>,
    pub panel_right: bool,
}

impl Default for ThreadLayout {
    fn default() -> Self {
        ThreadLayout { tabs: vec![Tab::of(Leaf::Conv)], active: 0, panel_hidden: None, panel_right: false }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Dir {
    Left,
    Down,
    Up,
    Right,
}

impl Node {
    /// Where each leaf sits in `area`, splitting in halves (as the renderer does).
    pub fn rects(&self, area: ratatui::layout::Rect) -> Vec<(Leaf, ratatui::layout::Rect)> {
        use ratatui::layout::Rect;
        match self {
            Node::Leaf(l) => vec![(*l, area)],
            Node::Split { right, a, b } => {
                let (ra, rb) = if *right {
                    let w = area.width / 2;
                    (Rect { width: w, ..area }, Rect { x: area.x + w + 1, width: area.width - w - 1, ..area })
                } else {
                    let h = area.height / 2;
                    (Rect { height: h, ..area }, Rect { y: area.y + h, height: area.height - h, ..area })
                };
                [a.rects(ra), b.rects(rb)].concat()
            }
        }
    }

    /// The leaf you land on entering this tree from the given side.
    pub fn entry(&self, from: Dir) -> Leaf {
        let r = self.rects(ratatui::layout::Rect::new(0, 0, 1000, 1000));
        let key = |x: &(Leaf, ratatui::layout::Rect)| -> i32 {
            match from {
                Dir::Left => x.1.x as i32 * 10 + x.1.y as i32 / 100,
                Dir::Right => -(x.1.x as i32 + x.1.width as i32) * 10 + x.1.y as i32 / 100,
                Dir::Up => x.1.y as i32 * 10 + x.1.x as i32 / 100,
                Dir::Down => -(x.1.y as i32 + x.1.height as i32) * 10 + x.1.x as i32 / 100,
            }
        };
        r.iter().min_by_key(|x| key(x)).map(|x| x.0).unwrap_or(Leaf::Conv)
    }

    /// The neighbour of `cur` in `dir`; with `wrap`, the far side when there is none.
    pub fn neighbour(&self, cur: Leaf, dir: Dir, wrap: bool) -> Option<Leaf> {
        use ratatui::layout::Rect;
        let rs = self.rects(Rect::new(0, 0, 1000, 1000));
        let (_, c) = *rs.iter().find(|x| x.0 == cur)?;
        let (cx, cy) = (c.x as i32 + c.width as i32 / 2, c.y as i32 + c.height as i32 / 2);
        let centre = |r: &Rect| (r.x as i32 + r.width as i32 / 2, r.y as i32 + r.height as i32 / 2);
        let beyond = |r: &Rect| match dir {
            Dir::Right => r.x >= c.x + c.width,
            Dir::Left => r.x + r.width <= c.x,
            Dir::Down => r.y >= c.y + c.height,
            Dir::Up => r.y + r.height <= c.y,
        };
        let horiz = matches!(dir, Dir::Left | Dir::Right);
        let cost = |r: &Rect| {
            let (x, y) = centre(r);
            if horiz { (x - cx).abs() + 3 * (y - cy).abs() } else { 3 * (x - cx).abs() + (y - cy).abs() }
        };
        if let Some(n) = rs.iter().filter(|x| x.0 != cur && beyond(&x.1)).min_by_key(|x| cost(&x.1)) {
            return Some(n.0);
        }
        if !wrap {
            return None;
        }
        // wrap: the farthest pane the other way, on the same row or column
        let opposite = |r: &Rect| match dir {
            Dir::Right => r.x as i32,
            Dir::Left => -(r.x as i32 + r.width as i32),
            Dir::Down => r.y as i32,
            Dir::Up => -(r.y as i32 + r.height as i32),
        };
        rs.iter().filter(|x| x.0 != cur).min_by_key(|x| {
            let (x2, y2) = centre(&x.1);
            opposite(&x.1) * 4 + if horiz { (y2 - cy).abs() } else { (x2 - cx).abs() }
        }).map(|x| x.0)
    }
}

impl ThreadLayout {
    pub fn panel_shown(&self) -> bool {
        matches!(self.tabs[0].root, Node::Split { .. })
    }

    /// The Conversation tab's terminal pane, shown or hidden.
    pub fn panel(&self) -> Option<&Node> {
        match &self.tabs[0].root {
            Node::Split { b, .. } => Some(b),
            _ => self.panel_hidden.as_ref(),
        }
    }

    pub fn hide_panel(&mut self) {
        let root = std::mem::replace(&mut self.tabs[0].root, Node::Leaf(Leaf::Conv));
        if let Node::Split { right, b, .. } = root {
            self.panel_hidden = Some(*b);
            self.panel_right = right;
        }
        self.tabs[0].focus = Leaf::Conv;
        self.tabs[0].zoom = false;
    }

    /// Shows the hidden pane (or `fresh`), beside or below the Conversation; focuses it.
    pub fn show_panel(&mut self, right: bool, fresh: Option<Leaf>) {
        let node = match (self.panel_hidden.take(), fresh) {
            (Some(n), _) => n,
            (None, Some(l)) => Node::Leaf(l),
            (None, None) => return,
        };
        self.panel_right = right;
        self.tabs[0].focus = node.leaves()[0];
        self.tabs[0].root = Node::Split { right, a: Box::new(Node::Leaf(Leaf::Conv)), b: Box::new(node) };
        self.tabs[0].zoom = false;
    }

    pub fn find(&self, l: Leaf) -> Option<usize> {
        self.tabs.iter().position(|t| t.root.contains(l))
    }

    pub fn terms(&self) -> Vec<usize> {
        self.tabs.iter().flat_map(|t| t.root.leaves()).chain(self.panel_hidden.iter().flat_map(|n| n.leaves())).filter_map(|l| if let Leaf::Term(i) = l { Some(i) } else { None }).collect()
    }

    /// Removes a Terminal from wherever it is; drops a tab left empty.
    pub fn remove_term(&mut self, id: usize) {
        if let Some(h) = self.panel_hidden.take() {
            self.panel_hidden = h.remove(Leaf::Term(id));
        }
        let Some(ti) = self.find(Leaf::Term(id)) else { return };
        let tab = &mut self.tabs[ti];
        let root = std::mem::replace(&mut tab.root, Node::Leaf(Leaf::Conv));
        match root.remove(Leaf::Term(id)) {
            Some(r) => {
                tab.focus = if tab.focus == Leaf::Term(id) { r.leaves().into_iter().rev().find(|l| *l != Leaf::Conv).unwrap_or(r.leaves()[0]) } else { tab.focus };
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
    }
}
