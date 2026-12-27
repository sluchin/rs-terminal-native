use rs_terminal_native_core::layout::{Command, Direction, Layout, Node};

/// タブの番号.
fn ids(layout: &Layout) -> Vec<u64> {
    layout.tabs().iter().map(|tab| tab.id).collect()
}

/// タブが 3 つの状態.
fn three() -> (Layout, Vec<u64>) {
    let mut layout = Layout::default();
    layout.apply(Command::NewTab);
    layout.apply(Command::NewTab);
    let ids = ids(&layout);
    (layout, ids)
}

/// 根の枝の割合.
fn ratio(node: &Node) -> f32 {
    match node {
        Node::Leaf(_) => panic!("分割していない"),
        Node::Split { ratio, .. } => *ratio,
    }
}

#[test]
fn selects_and_moves_tabs() {
    let (mut layout, t) = three();
    assert_eq!(layout.active_tab().id, t[2]);
    layout.apply(Command::Cycle(1));
    assert_eq!(layout.active_tab().id, t[0]);
    layout.apply(Command::Cycle(-1));
    assert_eq!(layout.active_tab().id, t[2]);
    layout.apply(Command::SelectTab(t[0]));
    layout.apply(Command::SelectTab(999));
    assert_eq!(layout.active_tab().id, t[0]);

    // 端のタブは, さらに端へは動かない
    layout.apply(Command::MoveActive(-1));
    assert_eq!(ids(&layout), t);
    layout.apply(Command::MoveActive(1));
    assert_eq!(ids(&layout), [t[1], t[0], t[2]]);
    layout.apply(Command::MoveTab(t[1], 99));
    assert_eq!(ids(&layout), [t[0], t[2], t[1]]);
    layout.apply(Command::MoveTab(999, 0));
    assert_eq!(ids(&layout), [t[0], t[2], t[1]]);
}

#[test]
fn closes_tabs() {
    let (mut layout, t) = three();
    layout.apply(Command::SelectTab(t[1]));
    layout.apply(Command::CloseTab(t[1]));
    assert_eq!(
        (ids(&layout), layout.active_tab().id),
        (vec![t[0], t[2]], t[2])
    );
    layout.apply(Command::CloseTab(t[0]));
    assert_eq!(layout.active_tab().id, t[2]);
    layout.apply(Command::CloseTab(999));
    // 最後のタブを閉じると, 新しいタブができる
    layout.apply(Command::CloseTab(t[2]));
    assert_eq!(layout.tabs().len(), 1);
    assert_ne!(layout.active_tab().id, t[2]);

    let (mut layout, t) = three();
    layout.apply(Command::CloseRight(t[0]));
    assert_eq!((ids(&layout), layout.active_tab().id), (vec![t[0]], t[0]));
    layout.apply(Command::CloseRight(999));

    let (mut layout, t) = three();
    layout.apply(Command::SelectTab(t[0]));
    layout.apply(Command::CloseRight(t[1]));
    assert_eq!(layout.active_tab().id, t[0]);
    layout.apply(Command::CloseOthers(t[1]));
    assert_eq!((ids(&layout), layout.active_tab().id), (vec![t[1]], t[1]));
    layout.apply(Command::CloseOthers(999));
    assert_eq!(ids(&layout), [t[1]]);
}

#[test]
fn renames_tabs() {
    let mut layout = Layout::default();
    let id = layout.active_tab().id;
    layout.apply(Command::Rename(id, " work ".to_string()));
    assert_eq!(layout.active_tab().name.as_deref(), Some("work"));
    layout.apply(Command::Rename(id, "  ".to_string()));
    layout.apply(Command::Rename(999, "x".to_string()));
    assert_eq!(layout.active_tab().name, None);
}

#[test]
fn splits_resizes_and_closes_panes() {
    let mut layout = Layout::default();
    let tab = layout.active_tab().id;
    let a = layout.active_tab().active_pane;
    layout.apply(Command::Split(Direction::Row));
    let b = layout.active_tab().active_pane;
    layout.apply(Command::Split(Direction::Column));
    let c = layout.active_tab().active_pane;
    assert_eq!(layout.panes(), [a, b, c]);
    // 先の子を分けても, 後の子は変わらない
    layout.apply(Command::SelectPane(a));
    layout.apply(Command::Split(Direction::Column));
    let d = layout.active_tab().active_pane;
    assert_eq!(layout.panes(), [a, d, b, c]);

    let resize = |path: &[bool], ratio| Command::Resize {
        tab,
        path: path.to_vec(),
        ratio,
    };
    layout.apply(resize(&[], 0.0));
    layout.apply(resize(&[false], 0.7));
    layout.apply(resize(&[true], 2.0));
    // 葉まで着く道筋と, 数でない割合は, 何もしない
    layout.apply(resize(&[false, false], 0.3));
    layout.apply(resize(&[], f32::NAN));
    layout.apply(Command::Resize {
        tab: 999,
        path: Vec::new(),
        ratio: 0.5,
    });
    let Node::Split { first, second, .. } = &layout.active_tab().root else {
        panic!("分割していない");
    };
    assert_eq!(ratio(&layout.active_tab().root), 0.1);
    assert_eq!(ratio(first), 0.7);
    assert_eq!(ratio(second), 0.9);

    // 選んでいない画面を閉じても, 選択は変わらない
    layout.apply(Command::ClosePane(b));
    assert_eq!(layout.active_tab().active_pane, d);
    layout.apply(Command::CloseActivePane);
    assert_eq!(layout.active_tab().active_pane, a);
    assert_eq!(layout.panes(), [a, c]);
    layout.apply(Command::ClosePane(999));
    layout.apply(Command::SelectPane(999));
    layout.apply(Command::ClosePane(c));
    layout.apply(Command::ClosePane(a));
    assert_eq!(layout.tabs().len(), 1);
    assert_ne!(layout.active_tab().id, tab);
}

#[test]
fn selects_a_pane_in_another_tab() {
    let mut layout = Layout::default();
    let (tab, pane) = (layout.active_tab().id, layout.active_tab().active_pane);
    layout.apply(Command::NewTab);
    layout.apply(Command::SelectPane(pane));
    assert_eq!(layout.active_tab().id, tab);
}

#[test]
fn keeps_pinned_tabs_at_the_left_and_open() {
    let mut layout = Layout::default();
    layout.apply(Command::NewTab);
    layout.apply(Command::NewTab);
    let ids = |layout: &Layout| layout.tabs().iter().map(|t| t.id).collect::<Vec<_>>();
    let t = ids(&layout);
    layout.apply(Command::TogglePin(t[2]));
    layout.apply(Command::TogglePin(t[1]));
    assert_eq!(ids(&layout), [t[2], t[1], t[0]]);
    // ピン留めの内と外は, 混ざらない
    layout.apply(Command::MoveTab(t[2], 2));
    assert_eq!(ids(&layout), [t[1], t[2], t[0]]);
    layout.apply(Command::MoveTab(t[0], 0));
    assert_eq!(ids(&layout), [t[1], t[2], t[0]]);
    layout.apply(Command::CloseOthers(t[0]));
    assert_eq!(layout.tabs().len(), 3);
    layout.apply(Command::CloseOthers(t[1]));
    assert_eq!(ids(&layout), [t[1], t[2]]);
    layout.apply(Command::TogglePin(t[1]));
    assert_eq!(ids(&layout), [t[2], t[1]]);
    assert!(!layout.tabs()[1].pinned);
    layout.apply(Command::TogglePin(999));
}
