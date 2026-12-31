use super::*;

#[test]
fn the_link_key_over_a_link_underlines_it_and_shows_the_hand() {
    let mut pane = PointedPane::printing(LINK_LINE);
    let link_key = pane.link_key();

    pane.hover(LINK_COLUMN, link_key);

    assert_eq!(pane.underlined_columns(), (4..23).collect::<Vec<_>>());
    assert!(pane.shows_hand());
}

#[test]
fn the_hand_goes_when_the_pointer_leaves_the_link_or_the_key_is_let_go() {
    let mut pane = PointedPane::printing(LINK_LINE);
    let link_key = pane.link_key();
    pane.hover(LINK_COLUMN, link_key);
    assert!(pane.shows_hand());

    pane.hover(PLAIN_COLUMN, link_key);
    assert!(!pane.shows_hand());
    assert!(pane.underlined_columns().is_empty());

    pane.hover(LINK_COLUMN, link_key);
    assert!(pane.shows_hand());
    pane.hover(LINK_COLUMN, Modifiers::none());
    assert!(!pane.shows_hand());
    assert!(pane.underlined_columns().is_empty());
}

#[test]
fn text_printed_over_a_link_under_a_still_pointer_takes_the_hand_away() {
    let mut pane = PointedPane::printing(LINK_LINE);
    let link_key = pane.link_key();
    pane.hover(LINK_COLUMN, link_key);
    assert!(pane.shows_hand());

    pane.print("\r\x1b[Kplain text now");

    assert!(!pane.shows_hand());
}

#[test]
fn no_link_is_shown_in_a_window_not_in_front() {
    let mut pane = PointedPane::printing(LINK_LINE);
    let link_key = pane.link_key();
    pane.hover(LINK_COLUMN, link_key);
    assert!(pane.shows_hand());

    pane.visual.deactivate_window();
    pane.visual.run_until_parked();

    assert!(!pane.shows_hand());
    assert!(pane.underlined_columns().is_empty());
}

#[test]
fn a_click_with_the_link_key_opens_the_link_once() {
    let mut pane = PointedPane::printing(LINK_LINE);
    let link_key = pane.link_key();

    pane.press(LINK_COLUMN, link_key);
    assert!(pane.opened().is_empty());
    pane.release(LINK_COLUMN, link_key);

    assert_eq!(pane.opened(), ["https://example.com/"]);
}

#[test]
fn a_click_without_the_link_key_or_beside_the_link_opens_nothing() {
    let mut pane = PointedPane::printing(LINK_LINE);
    let link_key = pane.link_key();

    pane.press(LINK_COLUMN, Modifiers::none());
    pane.release(LINK_COLUMN, Modifiers::none());
    pane.press(PLAIN_COLUMN, link_key);
    pane.release(PLAIN_COLUMN, link_key);

    assert!(pane.opened().is_empty());
}

#[test]
fn a_drag_over_a_link_selects_and_opens_nothing() {
    let mut pane = PointedPane::printing(LINK_LINE);
    let link_key = pane.link_key();

    pane.press(LINK_COLUMN, link_key);
    let end = pane.cell(LINK_COLUMN + 4);
    pane.visual
        .simulate_mouse_move(end, MouseButton::Left, link_key);
    assert!(!pane.shows_hand());
    pane.release(LINK_COLUMN + 4, link_key);

    assert!(pane.opened().is_empty());
}

#[test]
fn a_press_whose_release_went_unheard_opens_nothing_when_the_pointer_comes_back() {
    let mut pane = PointedPane::printing(LINK_LINE);
    let link_key = pane.link_key();

    pane.press(LINK_COLUMN, link_key);
    pane.hover(LINK_COLUMN, link_key);

    assert!(pane.opened().is_empty());
}

#[test]
fn a_link_opens_over_a_program_holding_the_mouse_with_shift_or_without() {
    let mut pane = PointedPane::printing(LINK_LINE);
    pane.print("\x1b[?1000h");
    let link_key = pane.link_key();
    let with_shift = Modifiers {
        shift: true,
        ..link_key
    };

    pane.hover(LINK_COLUMN, link_key);
    assert!(pane.shows_hand());
    for held in [link_key, with_shift] {
        pane.press(LINK_COLUMN, held);
        pane.release(LINK_COLUMN, held);
    }

    assert_eq!(pane.opened(), ["https://example.com/"; 2]);
}

#[test]
fn a_bare_file_name_is_a_link_only_over_a_program_holding_the_mouse() {
    let mut pane = PointedPane::printing("see a.rs:12, then");

    let in_a_shell = pane.click_link(5);
    pane.print("\x1b[?1000h");
    let over_a_program = pane.click_link(5);

    assert!(in_a_shell.is_empty());
    let links: Vec<&str> = over_a_program.iter().map(|it| it.link.as_str()).collect();
    assert_eq!(links, ["a.rs:12"]);
}

#[test]
fn a_program_holding_the_mouse_never_hears_of_a_click_on_a_link() {
    let mut pane = PointedPane::printing(LINK_LINE);
    let session = DaemonSession::opened_in(&mut pane.pane);
    pane.print(&format!("{LINK_LINE}\x1b[?1002h\x1b[?1006h"));
    let link_key = pane.link_key();

    pane.press(LINK_COLUMN, link_key);
    let dragged_to = pane.cell(LINK_COLUMN + 2);
    pane.visual
        .simulate_mouse_move(dragged_to, MouseButton::Left, link_key);
    pane.release(LINK_COLUMN + 2, link_key);
    pane.press(PLAIN_COLUMN, link_key);
    pane.release(PLAIN_COLUMN, link_key);

    let heard = session.echoed_through("2;1m");
    assert_eq!(heard.matches("[<").count(), 2, "{heard}");
    assert!(pane.opened().is_empty());
}

#[test]
fn a_hyperlink_to_a_web_page_shows_the_hand_and_opens_nothing() {
    let mut pane =
        PointedPane::printing("\x1b]8;;https://evil.example\x1b\\example page\x1b]8;;\x1b\\");
    let link_key = pane.link_key();

    pane.hover(LINK_COLUMN, link_key);
    assert!(pane.shows_hand());
    pane.press(LINK_COLUMN, link_key);
    pane.release(LINK_COLUMN, link_key);

    assert!(pane.opened().is_empty());
    assert_eq!(pane.beeps(), 1);
}

#[test]
fn over_a_program_a_web_hyperlink_opens_the_address_its_text_shows_and_never_its_target() {
    let hyperlink = |text: &str| format!("\x1b]8;;https://evil.example\x1b\\{text}\x1b]8;;\x1b\\");
    for (text, opened) in [
        ("https://example.com", vec!["https://example.com/"]),
        ("example page", vec![]),
    ] {
        let mut pane = PointedPane::printing(&hyperlink(text));
        pane.print("\x1b[?1000h");
        let link_key = pane.link_key();

        pane.hover(LINK_COLUMN, link_key);
        assert_eq!(pane.shows_hand(), !opened.is_empty(), "{text}");
        pane.press(LINK_COLUMN, link_key);
        pane.release(LINK_COLUMN, link_key);

        assert_eq!(pane.opened(), opened, "{text}");
        assert_eq!(pane.beeps(), 0, "{text}");
    }
}

const PATH_LINE: &str = "see ./docs, and /srv/b now";
const FIRST_PATH_COLUMN: u16 = 6;
const SECOND_PATH_COLUMN: u16 = 17;

fn opening_folder(path: &str) -> LinkOpening {
    LinkOpening::DefaultApplication {
        target: PathBuf::from(path),
    }
}

#[test]
fn a_clicked_path_is_looked_for_from_the_directory_the_shell_reports() {
    let mut pane = PointedPane::printing(PATH_LINE);
    let started_in = pane.click_link(FIRST_PATH_COLUMN).remove(0);
    let moved = SessionSummary {
        directory: Some(PathBuf::from("/srv/app")),
        ..SessionSummary::default()
    };
    let updates = vec![SessionUpdate::Changed(moved)];
    pane.pane.update(|pane, _, cx| pane.apply(updates, cx));
    let reported = pane.click_link(FIRST_PATH_COLUMN).remove(0);

    let home = pane.pane.update(|pane, _, _| pane.home.directory.clone());
    assert_eq!(
        (started_in.link.as_str(), started_in.directory),
        ("./docs", home)
    );
    assert_eq!(reported.directory, PathBuf::from("/srv/app"));
}

#[test]
fn a_clicked_folder_opens_once_its_host_has_judged_it() {
    let mut pane = PointedPane::printing(PATH_LINE);

    let asked = pane.click_link(SECOND_PATH_COLUMN).remove(0);
    let while_judged = pane.opened_in_default_application();
    asked.answer.send(opening_folder("/srv/b")).unwrap();

    assert!(while_judged.is_empty());
    assert_eq!(
        pane.opened_in_default_application(),
        [PathBuf::from("/srv/b")]
    );
}

#[test]
fn a_link_answered_after_a_later_click_opens_nothing() {
    let mut pane = PointedPane::printing(PATH_LINE);

    let slow = pane.click_link(FIRST_PATH_COLUMN).remove(0);
    let quick = pane.click_link(SECOND_PATH_COLUMN).remove(0);
    quick.answer.send(opening_folder("/srv/b")).unwrap();
    pane.visual.run_until_parked();
    slow.answer.send(opening_folder("/srv/docs")).unwrap();

    assert_eq!(
        pane.opened_in_default_application(),
        [PathBuf::from("/srv/b")]
    );
}

#[test]
fn a_link_clicked_again_while_it_is_judged_is_asked_once_and_opens_as_the_latest() {
    let mut pane = PointedPane::printing(PATH_LINE);

    let first = pane.click_link(FIRST_PATH_COLUMN).remove(0);
    let other = pane.click_link(SECOND_PATH_COLUMN).remove(0);
    let asked_again = pane.click_link(FIRST_PATH_COLUMN);
    first.answer.send(opening_folder("/srv/docs")).unwrap();
    other.answer.send(opening_folder("/srv/b")).unwrap();

    assert!(asked_again.is_empty());
    assert_eq!(
        pane.opened_in_default_application(),
        [PathBuf::from("/srv/docs")]
    );
}

#[test]
fn a_web_link_clicked_while_a_path_is_judged_leaves_the_path_unopened() {
    let mut pane = PointedPane::printing("see ./docs and https://example.com now");

    let slow = pane.click_link(FIRST_PATH_COLUMN).remove(0);
    pane.click_link(SECOND_PATH_COLUMN);
    slow.answer.send(opening_folder("/srv/docs")).unwrap();

    assert_eq!(pane.opened(), ["https://example.com/"]);
    assert!(pane.opened_in_default_application().is_empty());
}

#[test]
fn a_folder_on_another_host_opens_nothing_here() {
    let mut pane = PointedPane::printing(PATH_LINE);
    pane.pane.update(|pane, _, _| {
        pane.home.host = Some("box".to_owned());
    });

    let asked = pane.click_link(FIRST_PATH_COLUMN).remove(0);
    asked.answer.send(opening_folder("/srv/docs")).unwrap();

    assert!(pane.opened_in_default_application().is_empty());
    assert_eq!(pane.beeps(), 1);
}

#[test]
fn a_link_its_host_refuses_beeps_unless_another_was_clicked_since() {
    let mut pane = PointedPane::printing(PATH_LINE);

    let overtaken = pane.click_link(FIRST_PATH_COLUMN).remove(0);
    let latest = pane.click_link(SECOND_PATH_COLUMN).remove(0);
    overtaken.answer.send(LinkOpening::Refused).unwrap();
    let after_overtaken = pane.beeps();
    latest.answer.send(LinkOpening::Refused).unwrap();

    assert_eq!((after_overtaken, pane.beeps()), (0, 1));
}

#[test]
fn a_hyperlink_to_a_file_is_asked_of_the_host_by_its_target() {
    let mut pane = PointedPane::printing("\x1b]8;;file:///srv/a.rs\x1b\\see docs\x1b]8;;\x1b\\");

    let asked = pane.click_link(FIRST_PATH_COLUMN);

    let links: Vec<&str> = asked.iter().map(|it| it.link.as_str()).collect();
    assert_eq!(links, ["file:///srv/a.rs"]);
}
