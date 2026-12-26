use eframe::egui::{pos2, vec2, Rect};
use rs_terminal_native::panes::{arrange, DIVIDER};
use rs_terminal_native::tabbar::{index_at, label, tab_rects, HEIGHT, TAB_WIDTH};
use rs_terminal_native_core::language::Language;
use rs_terminal_native_core::layout::{Command, Direction, Layout};

#[test]
fn arranges_split_panes() {
    let mut layout = Layout::default();
    layout.apply(Command::Split(Direction::Row));
    layout.apply(Command::Split(Direction::Column));
    let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(204.0, 104.0));
    let arrangement = arrange(&layout.active_tab().root, area);
    let rects: Vec<Rect> = arrangement.panes.iter().map(|(_, rect)| *rect).collect();
    assert_eq!(
        rects,
        [
            Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 104.0)),
            Rect::from_min_size(pos2(104.0, 0.0), vec2(100.0, 50.0)),
            Rect::from_min_size(pos2(104.0, 54.0), vec2(100.0, 50.0)),
        ]
    );
    let [row, column] = &arrangement.dividers[..] else {
        panic!("境界は 2 つ");
    };
    assert_eq!((row.rect.width(), column.rect.height()), (DIVIDER, DIVIDER));
    assert_eq!(row.path, Vec::<bool>::new());
    assert_eq!(column.path, [true]);
    assert_eq!(row.ratio_at(pos2(51.0, 0.0)), 0.25);
    assert_eq!(column.ratio_at(pos2(0.0, 78.0)), 0.75);
}

#[test]
fn places_and_names_tabs() {
    let bar = Rect::from_min_size(pos2(0.0, 0.0), vec2(456.0, HEIGHT));
    let rects = tab_rects(bar, 1);
    assert_eq!(rects[0].width(), TAB_WIDTH);
    // 多いときは縮める
    let rects = tab_rects(bar, 4);
    assert_eq!((rects[3].left(), rects[3].width()), (300.0, 100.0));
    assert_eq!(index_at(-5.0, &rects), 0);
    assert_eq!(index_at(150.0, &rects), 1);
    assert_eq!(index_at(900.0, &rects), 3);
    assert_eq!(index_at(1.0, &[]), 0);

    assert_eq!(label(Some("a"), Some("b"), Language::Japanese), "a");
    assert_eq!(label(None, Some(" b "), Language::Japanese), "b");
    assert_eq!(label(None, Some("  "), Language::Japanese), "ターミナル");
    assert_eq!(label(None, None, Language::Japanese), "ターミナル");
}
