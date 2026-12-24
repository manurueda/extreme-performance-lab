use super::*;

fn screen(cols: u16, rows: u16, bytes: &str) -> Screen {
    let mut screen = Screen::new(Size::new(cols, rows));
    screen.feed(bytes.as_bytes());
    screen
}

#[test]
fn letters_wrap_and_scroll() {
    let one = screen(5, 3, "abcdefg\r\nh\r\ni\r\nj");
    assert_eq!(one.text(), "h\ni\nj");
    assert_eq!(one.cursor(), (2, 1));
    // The last letter of a line does not move to the next one until there is another letter.
    let full = screen(5, 3, "abcde");
    assert_eq!((full.text().as_str(), full.cursor()), ("abcde", (0, 4)));
    assert_eq!(screen(5, 3, "abcde\x1b[Kf").text(), "abcde\nf", "erasing does not take the last letter");
    assert_eq!(screen(5, 3, "\x1b[?7labcdefgh").text(), "abcdh");
}

#[test]
fn a_wide_letter_is_whole_or_it_is_not() {
    assert_eq!(screen(5, 2, "abcd字x").text(), "abcd\n字x");
    let cut = screen(6, 1, "a字b\x1b[3G-");
    assert_eq!(cut.text(), "a -b");
    assert_eq!(cut.line(0)[1].wide, Wide::Single);
    for sequence in
        ["\x1b[2G\x1b[P", "\x1b[3G\x1b[P", "\x1b[3G\x1b[@", "\x1b[3G\x1b[K", "\x1b[2G\x1b[X", "\x1b[3G\x1b[1J"]
    {
        let cut = screen(6, 1, &format!("a字b字{sequence}"));
        for at in 0..6 {
            match cut.line(0)[at].wide {
                Wide::Lead => assert_eq!(cut.line(0)[at + 1].wide, Wide::Tail, "{sequence:?}"),
                Wide::Tail => assert_eq!(cut.line(0)[at - 1].wide, Wide::Lead, "{sequence:?}"),
                Wide::Single => {}
            }
        }
    }
}

#[test]
fn accents_go_over_the_letter_before() {
    let one = screen(4, 2, "e\u{301}字\u{301}");
    assert_eq!(one.line(0)[0].marks(), "\u{301}");
    assert_eq!(one.line(0)[1].marks(), "\u{301}");
    assert_eq!(one.text(), "e\u{301}字\u{301}");
}

#[test]
fn a_region_scrolls_alone() {
    let lines = "1\r\n2\r\n3\r\n4\r\n5";
    assert_eq!(screen(3, 5, &format!("{lines}\x1b[2;4r\x1b[4;1H\n")).text(), "1\n3\n4\n\n5");
    assert_eq!(screen(3, 5, &format!("{lines}\x1b[2;4r\x1b[2;1H\x1bM")).text(), "1\n\n2\n3\n5");
    assert_eq!(screen(3, 5, &format!("{lines}\x1b[2;4r\x1b[3;1H\x1b[L")).text(), "1\n2\n\n3\n5");
    assert_eq!(screen(3, 5, &format!("{lines}\x1b[2;4r\x1b[2;1H\x1b[2M")).text(), "1\n4\n\n\n5");
    // In origin mode lines are counted from the region, and nobody leaves it.
    let origin = screen(3, 5, &format!("{lines}\x1b[2;4r\x1b[?6h\x1b[99;1Hx\x1b[6n"));
    assert_eq!(origin.text(), "1\n2\n3\nx\n5");
    let mut origin = origin;
    assert_eq!(origin.take_answers(), b"\x1b[3;2R");
    // Up and down stop at the edge of the region that they are in.
    assert_eq!(screen(3, 5, "\x1b[2;4r\x1b[3;1H\x1b[9A").cursor(), (1, 0));
    assert_eq!(screen(3, 5, "\x1b[2;4r\x1b[3;1H\x1b[9B").cursor(), (3, 0));
    assert_eq!(screen(3, 5, "\x1b[2;4r\x1b[5;1H\x1b[9B").cursor(), (4, 0));
}

#[test]
fn the_alternate_screen_leaves_the_other_one_as_it_was() {
    let mut one = screen(20, 3, "shell\x1b[?1049h\reditor");
    assert!(one.is_alternate());
    assert_eq!(one.text(), "editor");
    one.feed(b"\x1b[?1049l$");
    assert_eq!(one.text(), "shell$");
}

#[test]
fn colours_are_kept_as_they_were_said() {
    let one = screen(20, 1, "\x1b[31;1ma\x1b[38;5;1mb\x1b[38;2;1;2;3mc\x1b[38:2::4:5:6md\x1b[92;4:3;58:5:9me\x1b[mf");
    let look = |at: usize| (one.line(0)[at].fg, one.line(0)[at].attrs.0);
    assert_eq!(look(0), (Color::Named(1), Attrs::BOLD));
    assert_eq!(look(1), (Color::Indexed(1), Attrs::BOLD));
    assert_eq!(look(2), (Color::Rgb(1, 2, 3), Attrs::BOLD));
    assert_eq!(look(3), (Color::Rgb(4, 5, 6), Attrs::BOLD));
    assert_eq!(look(4), (Color::Named(10), Attrs::BOLD | 3));
    assert_eq!(one.line(0)[4].underline_color(), Color::Indexed(9));
    assert_eq!(one.line(0)[5], Cell { ch: 'f', ..Cell::default() });
}

#[test]
fn it_answers_as_a_terminal() {
    let mut one = screen(80, 24, "ab\r\n\x1b[5n\x1b[6n\x1b[c\x1b[?2026$p\x1b[18t\x1b[?69$p");
    assert_eq!(
        String::from_utf8(one.take_answers()).unwrap(),
        "\x1b[0n\x1b[2;1R\x1b[?62;22c\x1b[?2026;2$y\x1b[8;24;80t\x1b[?69;0$y"
    );
    assert!(one.take_answers().is_empty());
}

#[test]
fn what_it_does_not_do_is_counted() {
    let one = screen(10, 1, "\x1bPq#0;2;0;0;0\x1b\\\x1b[?69h\x1b[1;2;3y\x1b[1;2;3yok");
    assert_eq!(one.text(), "ok");
    let names: Vec<_> = one.dropped().iter().map(|(name, count)| (name.as_str(), *count)).collect();
    assert_eq!(names, [("CSI y", 2), ("DCS q", 1), ("mode ?69", 1)]);
}

#[test]
fn a_string_without_an_end_does_not_take_all_the_memory_nor_the_rest_of_the_session() {
    let mut one = Screen::new(Size::new(10, 1));
    one.feed(b"\x1b]0;");
    let piece = vec![b'x'; 1 << 20];
    (0..9).for_each(|_| one.feed(&piece));
    one.feed(b"\x1b\\\r\x1b[Kback");
    assert_eq!(one.text(), "back");
}

#[test]
fn no_size_breaks_it() {
    let bytes = "字e\u{301}\t\x1b[5@\x1b[3P\x1b[4X\n\x1bM\x1b[2;9r\x1b[9L\x1b[9M\x1b[9S\x1b[9T\x1b[9b\x1b[4h字x\x1b[?1049h字\x1b[1J\x1b[r";
    for (cols, rows) in [(1, 1), (1, 5), (2, 1), (3, 2), (2000, 1)] {
        let mut one = screen(cols, rows, bytes);
        for (cols, rows) in [(7, 3), (1, 1), (2, 9), (40, 2)] {
            one.resize(Size::new(cols, rows));
            one.feed(bytes.as_bytes());
            assert_eq!(one.line(0).len(), usize::from(cols));
        }
    }
}

#[test]
fn it_does_not_matter_where_the_bytes_are_cut() {
    let bytes = "é7Â漢a字\x1b[31m🚀b\u{301}é\x1b]0;é字\x07é7é".as_bytes();
    let mut broken = bytes.to_vec();
    broken.extend(b"\xe5\x1b[1mz\xf0\x9f\xe5\xad\x97\xff\x85x\xc3\xc3\xa9");
    let end = |pieces: &[&[u8]]| {
        let mut one = Screen::new(Size::new(30, 3));
        pieces.iter().for_each(|piece| one.feed(piece));
        (one.text(), one.cursor())
    };
    for bytes in [bytes, &broken] {
        let whole = end(&[bytes]);
        for one in 0..=bytes.len() {
            for two in one..=bytes.len() {
                assert_eq!(end(&[&bytes[..one], &bytes[one..two], &bytes[two..]]), whole, "{one} {two}");
            }
        }
    }
    assert_eq!(end(&[bytes]).0, "é7Â漢a字🚀b\u{301}éé7é");
}
