//! `Tx::hover_repeat_after`: the element the pointer rests on hears `on_hover` again after the
//! delay it asked for, until the pointer leaves it.

use super::*;

fn band_state() -> Vec<bool> {
    Vec::new()
}

fn band_view(_: &Vec<bool>, _: &mut Cx<Vec<bool>>) -> El {
    col()
        .w_full()
        .h_full()
        .child(el().key("band").size(100.0, 40.0).on_hover_tx(|s: &mut Vec<bool>, tx: &mut Tx| {
            s.push(tx.hover_repeat());
            tx.hover_repeat_after(std::time::Duration::from_millis(if tx.hover_repeat() {
                50
            } else {
                300
            }));
        }))
        .child(el().key("below").size(100.0, 40.0))
}

fn repeats(rt: &Runtime<Vec<bool>>) -> usize {
    rt.state.iter().filter(|&&repeat| repeat).count()
}

#[test]
fn a_hovered_element_hears_its_hover_again_until_the_pointer_leaves() {
    let mut rt = Runtime::new(band_state(), band_view, (200.0, 200.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.pointer_move(10.0, 10.0);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state, vec![false], "entering hears the pointer's own hover");
    assert!(rt.wake_deadline().is_some(), "a still window wakes for the repeat");

    for _ in 0..15 {
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(repeats(&rt), 0, "not before the delay");
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(repeats(&rt), 1, "the pointer resting hears the repeat: {:?}", rt.state);
    assert_eq!(rt.state.last(), Some(&true));

    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    assert!(repeats(&rt) >= 2, "then every interval it asked for: {:?}", rt.state);

    // Moving within the element is not an enter: every call after the first is a repeat.
    rt.pointer_move(20.0, 12.0);
    rt.frame(1.0 / 60.0);
    assert!(
        rt.state.iter().skip(1).all(|&repeat| repeat),
        "a move inside the element re-enters nothing: {:?}",
        rt.state
    );
}

#[test]
fn the_repeat_stops_when_the_pointer_leaves_or_moves_on() {
    let mut rt = Runtime::new(band_state(), band_view, (200.0, 200.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.pointer_move(10.0, 10.0);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state, vec![false]);

    // Out before the delay: the arm goes with the hover.
    rt.pointer_move(10.0, 100.0);
    rt.frame(1.0 / 60.0);
    for _ in 0..30 {
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(repeats(&rt), 0, "a hover that moved on repeats nothing: {:?}", rt.state);

    // Back on, then the pointer rests past one repeat and leaves.
    rt.pointer_move(10.0, 10.0);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.last(), Some(&false), "the enter again");
    for _ in 0..24 {
        rt.frame(1.0 / 60.0);
    }
    let repeats_before_leave = repeats(&rt);
    assert!(repeats_before_leave >= 1, "{:?}", rt.state);
    rt.pointer_move(10.0, 100.0);
    rt.frame(1.0 / 60.0);
    let heard = rt.state.len();
    for _ in 0..30 {
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(rt.state.len(), heard, "leaving ends it");
    assert_eq!(repeats(&rt), repeats_before_leave);
}
