//! 分割した画面の, 配置を決めます.

use eframe::egui::{pos2, Pos2, Rect};
use rs_terminal_native_core::layout::{Direction, Node};

/// 境界の幅.
pub const DIVIDER: f32 = 4.0;

/// 分割した画面の境界.
#[derive(Debug, Clone, PartialEq)]
pub struct Divider {
    /// 根から枝までの道筋.
    pub path: Vec<bool>,
    /// 分割の向き.
    pub direction: Direction,
    /// 境界の範囲.
    pub rect: Rect,
    /// 分けている範囲全体.
    pub area: Rect,
}

impl Divider {
    /// 境界をドラッグした位置から決まる, 先の画面の割合.
    pub fn ratio_at(&self, pos: Pos2) -> f32 {
        match self.direction {
            Direction::Row => (pos.x - self.area.left()) / self.area.width(),
            Direction::Column => (pos.y - self.area.top()) / self.area.height(),
        }
    }
}

/// 画面の配置.
#[derive(Debug, Default, PartialEq)]
pub struct Arrangement {
    /// 画面の番号と, 表示する範囲.
    pub panes: Vec<(u64, Rect)>,
    /// 境界.
    pub dividers: Vec<Divider>,
}

/// 木を, 範囲 `area` に配置します.
pub fn arrange(node: &Node, area: Rect) -> Arrangement {
    let mut arrangement = Arrangement::default();
    place(node, area, &mut Vec::new(), &mut arrangement);
    arrangement
}

/// 節を配置して, 結果に足す.
fn place(node: &Node, area: Rect, path: &mut Vec<bool>, out: &mut Arrangement) {
    let (direction, ratio, first, second) = match node {
        Node::Leaf(id) => {
            out.panes.push((*id, area));
            return;
        }
        Node::Split {
            direction,
            ratio,
            first,
            second,
        } => (*direction, *ratio, first, second),
    };
    let (mut a, mut b) = (area, area);
    let rect = match direction {
        Direction::Row => {
            let at = area.left() + (area.width() - DIVIDER) * ratio;
            a.max = pos2(at, area.bottom());
            b.min = pos2(at + DIVIDER, area.top());
            Rect::from_min_max(pos2(at, area.top()), pos2(at + DIVIDER, area.bottom()))
        }
        Direction::Column => {
            let at = area.top() + (area.height() - DIVIDER) * ratio;
            a.max = pos2(area.right(), at);
            b.min = pos2(area.left(), at + DIVIDER);
            Rect::from_min_max(pos2(area.left(), at), pos2(area.right(), at + DIVIDER))
        }
    };
    out.dividers.push(Divider {
        path: path.clone(),
        direction,
        rect,
        area,
    });
    for (side, child, area) in [(false, first, a), (true, second, b)] {
        path.push(side);
        place(child, area, path, out);
        path.pop();
    }
}
