//! タブと, 分割した画面の状態を持ちます.
//!
//! 画面 (葉) は番号だけを持つ. 番号とシェルの対応は, 使う側で持つ.

/// 分割の割合の下限. 小さくしすぎて, 画面が見えなくならないようにする.
pub const MIN_RATIO: f32 = 0.1;
/// 分割の割合の既定値.
pub const DEFAULT_RATIO: f32 = 0.5;

/// 分割の向き.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// 左右に並べる.
    Row,
    /// 上下に並べる.
    Column,
}

/// 分割した画面の木の節.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    /// 画面 1 つ. 値は画面の番号.
    Leaf(u64),
    /// 2 つに分けた枝.
    Split {
        /// 分割の向き.
        direction: Direction,
        /// 先 (左か上) が占める割合.
        ratio: f32,
        /// 左か上.
        first: Box<Node>,
        /// 右か下.
        second: Box<Node>,
    },
}

impl Node {
    /// 画面の番号を, 左 (上) から順に並べます.
    pub fn leaves(&self) -> Vec<u64> {
        match self {
            Node::Leaf(id) => vec![*id],
            Node::Split { first, second, .. } => {
                let mut ids = first.leaves();
                ids.extend(second.leaves());
                ids
            }
        }
    }

    /// 画面 `id` を 2 つに分けて, 後ろに画面 `new` を置きます.
    fn split(&mut self, id: u64, direction: Direction, new: u64) {
        match self {
            Node::Leaf(leaf) if *leaf == id => {
                *self = Node::Split {
                    direction,
                    ratio: DEFAULT_RATIO,
                    first: Box::new(Node::Leaf(id)),
                    second: Box::new(Node::Leaf(new)),
                };
            }
            Node::Leaf(_) => {}
            Node::Split { first, second, .. } => {
                first.split(id, direction, new);
                second.split(id, direction, new);
            }
        }
    }

    /// 根からの道筋 (先の子は `false`, 後の子は `true`) にある枝の割合を変えます.
    fn set_ratio(&mut self, path: &[bool], value: f32) {
        if let Node::Split {
            ratio,
            first,
            second,
            ..
        } = self
        {
            match path.split_first() {
                None => *ratio = value,
                Some((false, rest)) => first.set_ratio(rest, value),
                Some((true, rest)) => second.set_ratio(rest, value),
            }
        }
    }

    /// 画面 `id` を取り除いた木. 画面が無くなったら [`None`].
    fn without(self, id: u64) -> Option<Node> {
        match self {
            Node::Leaf(leaf) => (leaf != id).then_some(Node::Leaf(leaf)),
            Node::Split {
                direction,
                ratio,
                first,
                second,
            } => match (first.without(id), second.without(id)) {
                (Some(first), Some(second)) => Some(Node::Split {
                    direction,
                    ratio,
                    first: Box::new(first),
                    second: Box::new(second),
                }),
                (first, second) => first.or(second),
            },
        }
    }
}

/// タブ.
#[derive(Debug, Clone, PartialEq)]
pub struct Tab {
    /// タブの番号.
    pub id: u64,
    /// 分割した画面の木.
    pub root: Node,
    /// キー入力を受ける画面の番号.
    pub active_pane: u64,
    /// 手で付けた名前.
    pub name: Option<String>,
    /// ピン留めしたか. ピン留めしたタブは, 左端に並べる.
    pub pinned: bool,
}

/// タブと画面を変える操作.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// 新しいタブを作る.
    NewTab,
    /// タブを閉じる.
    CloseTab(u64),
    /// このタブより右のタブを閉じる.
    CloseRight(u64),
    /// このタブと, ピン留めしたタブ以外を閉じる.
    CloseOthers(u64),
    /// タブをピン留めするか, 外す.
    TogglePin(u64),
    /// タブを選ぶ.
    SelectTab(u64),
    /// 選んでいるタブを, 前後へ移す (端では回り込む).
    Cycle(isize),
    /// タブを, 指定の位置へ動かす.
    MoveTab(u64, usize),
    /// 選んでいるタブを, 左右へ動かす (端では何もしない).
    MoveActive(isize),
    /// タブの名前を変える. 空なら, 手で付けた名前を外す.
    Rename(u64, String),
    /// 分割の割合を変える.
    Resize {
        /// タブの番号.
        tab: u64,
        /// 根から枝までの道筋.
        path: Vec<bool>,
        /// 新しい割合.
        ratio: f32,
    },
    /// 選んでいる画面を分割する.
    Split(Direction),
    /// 画面を閉じる.
    ClosePane(u64),
    /// 選んでいる画面を閉じる.
    CloseActivePane,
    /// 画面を選ぶ.
    SelectPane(u64),
}

/// タブの一覧. 常にタブが 1 つ以上ある.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    tabs: Vec<Tab>,
    active: u64,
    /// 次に使う番号 (タブと画面で共通).
    next: u64,
}

impl Default for Layout {
    fn default() -> Self {
        let mut layout = Self {
            tabs: Vec::new(),
            active: 0,
            next: 1,
        };
        layout.new_tab();
        layout
    }
}

impl Layout {
    /// ピン留めしたタブの数.
    fn pinned_count(&self) -> usize {
        self.tabs.iter().filter(|tab| tab.pinned).count()
    }

    /// 並べた順のタブ.
    pub fn tabs(&self) -> &[Tab] {
        &self.tabs
    }

    /// 選んでいるタブ.
    pub fn active_tab(&self) -> &Tab {
        &self.tabs[self.active_index()]
    }

    /// 全てのタブの, 画面の番号.
    pub fn panes(&self) -> Vec<u64> {
        self.tabs.iter().flat_map(|tab| tab.root.leaves()).collect()
    }

    /// 操作を行います. 対象が無いときは, 何も変えません.
    pub fn apply(&mut self, command: Command) {
        match command {
            Command::NewTab => self.new_tab(),
            Command::CloseTab(id) => {
                if let Some(index) = self.index(id) {
                    self.remove(index);
                }
            }
            Command::CloseRight(id) => {
                if let Some(index) = self.index(id) {
                    self.tabs.truncate(index + 1);
                    self.keep_active(id);
                }
            }
            Command::CloseOthers(id) => {
                if self.index(id).is_some() {
                    self.tabs.retain(|tab| tab.id == id || tab.pinned);
                    self.active = id;
                }
            }
            Command::SelectTab(id) => {
                if self.index(id).is_some() {
                    self.active = id;
                }
            }
            Command::Cycle(delta) => {
                let count = self.tabs.len() as isize;
                let next = (self.active_index() as isize + delta).rem_euclid(count);
                self.active = self.tabs[next as usize].id;
            }
            Command::MoveTab(id, to) => {
                if let Some(from) = self.index(id) {
                    let tab = self.tabs.remove(from);
                    // ピン留めしたタブと, ほかのタブは, 混ぜない
                    let pinned = self.pinned_count();
                    let (first, last) = if tab.pinned {
                        (0, pinned)
                    } else {
                        (pinned, self.tabs.len())
                    };
                    self.tabs.insert(to.clamp(first, last), tab);
                }
            }
            Command::MoveActive(delta) => {
                let target = self.active_index() as isize + delta;
                if (0..self.tabs.len() as isize).contains(&target) {
                    self.apply(Command::MoveTab(self.active, target as usize));
                }
            }
            Command::TogglePin(id) => {
                if let Some(index) = self.index(id) {
                    let mut tab = self.tabs.remove(index);
                    tab.pinned = !tab.pinned;
                    // 留めたら留めたタブの末尾へ, 外したら残りのタブの先頭へ移す
                    self.tabs.insert(self.pinned_count(), tab);
                }
            }
            Command::Rename(id, name) => {
                if let Some(index) = self.index(id) {
                    let name = name.trim();
                    self.tabs[index].name = (!name.is_empty()).then(|| name.to_string());
                }
            }
            Command::Resize { tab, path, ratio } => {
                if let Some(index) = self.index(tab) {
                    if ratio.is_finite() {
                        let ratio = ratio.clamp(MIN_RATIO, 1.0 - MIN_RATIO);
                        self.tabs[index].root.set_ratio(&path, ratio);
                    }
                }
            }
            Command::Split(direction) => {
                let new = self.next;
                self.next += 1;
                let index = self.active_index();
                let tab = &mut self.tabs[index];
                tab.root.split(tab.active_pane, direction, new);
                tab.active_pane = new;
            }
            Command::ClosePane(id) => self.close_pane(id),
            Command::CloseActivePane => self.close_pane(self.active_tab().active_pane),
            Command::SelectPane(id) => {
                if let Some(index) = self.index_of_pane(id) {
                    self.tabs[index].active_pane = id;
                    self.active = self.tabs[index].id;
                }
            }
        }
    }

    /// タブの位置.
    fn index(&self, id: u64) -> Option<usize> {
        self.tabs.iter().position(|tab| tab.id == id)
    }

    /// 画面を持つタブの位置.
    fn index_of_pane(&self, pane: u64) -> Option<usize> {
        self.tabs
            .iter()
            .position(|tab| tab.root.leaves().contains(&pane))
    }

    /// 選んでいるタブの位置.
    fn active_index(&self) -> usize {
        // 選んでいるタブは, 常に一覧にある
        self.index(self.active).unwrap_or(0)
    }

    /// 画面が 1 つのタブを, 後ろに足して選ぶ.
    fn new_tab(&mut self) {
        let (id, pane) = (self.next, self.next + 1);
        self.next += 2;
        self.tabs.push(Tab {
            id,
            root: Node::Leaf(pane),
            active_pane: pane,
            name: None,
            pinned: false,
        });
        self.active = id;
    }

    /// タブを取り除く. 最後のタブなら, 新しいタブを作る.
    fn remove(&mut self, index: usize) {
        let removed = self.tabs.remove(index);
        if self.tabs.is_empty() {
            self.new_tab();
        } else if removed.id == self.active {
            self.active = self.tabs[index.min(self.tabs.len() - 1)].id;
        }
    }

    /// 選んでいるタブが無くなっていたら, `fallback` を選ぶ.
    fn keep_active(&mut self, fallback: u64) {
        if self.index(self.active).is_none() {
            self.active = fallback;
        }
    }

    /// 画面を閉じる. タブの最後の画面なら, タブを閉じる.
    fn close_pane(&mut self, pane: u64) {
        let Some(index) = self.index_of_pane(pane) else {
            return;
        };
        let tab = &mut self.tabs[index];
        match tab.root.clone().without(pane) {
            None => self.remove(index),
            Some(root) => {
                if tab.active_pane == pane {
                    tab.active_pane = root.leaves()[0];
                }
                tab.root = root;
            }
        }
    }
}
