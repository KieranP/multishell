use multishell_core::shared::terminal::TerminalSize;

use super::super::screen::Screen;
use super::*;

fn reading() -> NamedImages {
    let mut images = NamedImages::default();
    images.set_rules(&TerminalRules {
        reads_named_images: true,
        ..TerminalRules::default()
    });
    images
}

/// `output` split, with `<name>` where an image is named.
fn marked(images: &mut NamedImages, output: &str) -> String {
    let output = output.as_bytes().to_vec();
    let pieces = images.split(output);
    let written = pieces.into_iter().map(|piece| match piece {
        OutputPiece::AsWritten(output) => String::from_utf8(output).unwrap(),
        OutputPiece::NamedImage(image) => {
            format!("<{}>", String::from_utf8(image.name).unwrap())
        }
    });
    written.collect()
}

fn naming(keys: &str, name: &str) -> String {
    format!("\x1b_G{keys};{}\x1b\\", STANDARD.encode(name))
}

fn commands(keys: &str, contents: Contents) -> Vec<String> {
    let keys = NamedKeys::parse(keys.as_bytes()).unwrap();
    ImageInCommands::new(keys, contents)
        .map(|command| String::from_utf8(command).unwrap())
        .collect()
}

#[test]
fn images_named_in_any_of_the_three_ways_are_taken_out_of_the_output_around_them() {
    let output = [
        "before",
        &naming("a=T,t=f,f=100", "/one"),
        &naming("t=t,f=24,s=1,v=1", "/two"),
        "between",
        &naming("a=q,t=s,i=3", "three"),
        "\x1b[0mafter",
    ]
    .concat();

    assert_eq!(
        marked(&mut reading(), &output),
        "before</one></two>between<three>\x1b[0mafter"
    );
}

#[test]
fn a_command_is_found_however_the_reads_cut_it() {
    let output = format!("a{}b", naming("a=T,t=f", "/some/image"));
    for cut in 0..=output.len() {
        let mut images = reading();
        let (first, second) = output.split_at(cut);

        let found = marked(&mut images, first) + &marked(&mut images, second);

        assert_eq!(found, "a</some/image>b", "cut at {cut}");
        assert!(images.take_held().is_empty());
    }
}

#[test]
fn output_that_names_no_image_is_passed_on_without_a_copy() {
    let output = b"\x1b[31mred\x1b[0m \x1b_Ga=d,d=I,i=1\x1b\\ and after".to_vec();
    let written_at = output.as_ptr();

    let pieces = reading().split(output);

    let [OutputPiece::AsWritten(passed_on)] = pieces.as_slice() else {
        panic!("{pieces:?}");
    };
    assert_eq!(passed_on.as_ptr(), written_at);
}

#[test]
fn output_cut_anywhere_draws_the_same_screen() {
    let output = format!(
        "\x1b]133;A;cl=line\x07\u{e9}t\u{e9} \x1b]133;B\x1b\\\u{6f22}\u{5b57} {}\x1b[1;32m\u{1f642}\x1b[0m\r\nend",
        naming("a=T,t=f", "/some/image")
    );
    let drawn = |cuts: &[&[u8]]| {
        let size = TerminalSize {
            columns: 20,
            rows: 4,
            cell_width: 8,
            cell_height: 16,
        };
        let mut screen = Screen::new(size).unwrap();
        let mut images = reading();
        for cut in cuts {
            let cut = cut.to_vec();
            for piece in images.split(cut) {
                if let OutputPiece::AsWritten(written) = piece {
                    screen.write(&written);
                }
            }
        }
        assert!(images.take_held().is_empty());
        screen.snapshot().unwrap()
    };
    let whole = drawn(&[output.as_bytes()]);

    for cut in 1..output.len() {
        let (first, second) = output.as_bytes().split_at(cut);
        assert!(drawn(&[first, second]) == whole, "cut at {cut}");
    }
}

#[test]
fn every_other_command_goes_on_as_it_was_written() {
    for output in [
        "\x1b_Ga=T,f=24,s=1,v=1;/wAA\x1b\\".to_owned(),
        "\x1b_Ga=T,t=d,f=24;/wAA\x1b\\".to_owned(),
        "\x1b_Ga=d,d=I,i=1\x1b\\".to_owned(),
        naming("a=d,t=f", "/kept"),
        naming("a=T,t=x", "/kept"),
        naming("a=T,t=f,nonsense", "/kept"),
        "\x1b_Ga=T,t=f;not base64!\x1b\\".to_owned(),
        "\x1b_Ga=T,t=f;L29uZQ\x1b[0m".to_owned(),
        "\x1b]0;a title\x07\x1b[31mred".to_owned(),
    ] {
        let mut images = reading();

        assert_eq!(marked(&mut images, &output), output);
        assert!(images.take_held().is_empty(), "{output:?}");
    }
}

#[test]
fn a_command_that_never_ends_is_let_go_once_it_is_longer_than_any_path() {
    let mut images = reading();
    let start = "\x1b_Ga=T,t=f;";
    assert_eq!(marked(&mut images, start), "");

    let endless = "A".repeat(LONGEST_COMMAND);

    assert_eq!(marked(&mut images, &endless), format!("{start}{endless}"));
    assert!(images.take_held().is_empty());
}

#[test]
fn a_pane_of_another_machine_and_one_with_images_off_leave_named_images_as_they_are() {
    let named = naming("a=T,t=f", "/one");
    let remote = TerminalRules::default();
    let off = TerminalRules {
        reads_named_images: true,
        image_storage_limit: 0,
        ..TerminalRules::default()
    };
    for rules in [remote, off] {
        let mut images = NamedImages::default();
        images.set_rules(&rules);

        assert_eq!(marked(&mut images, &named), named);
    }
}

#[test]
fn rules_that_stop_the_reading_let_go_of_half_a_command() {
    let mut images = reading();
    assert_eq!(marked(&mut images, "\x1b_Ga=T,t=f;L2"), "");

    images.set_rules(&TerminalRules::default());

    assert_eq!(
        marked(&mut images, "9uZQ\x1b\\"),
        "\x1b_Ga=T,t=f;L29uZQ\x1b\\"
    );
}

#[test]
fn the_contents_take_the_names_place_and_every_other_key_is_kept() {
    let contents = Contents {
        bytes: vec![0xff, 0, 0],
        layout: None,
    };

    assert_eq!(
        commands("a=T,t=t,f=24,s=1,v=1,S=3,O=9,m=1,i=7,z=-1", contents),
        ["\x1b_Ga=T,f=24,s=1,v=1,i=7,z=-1,m=0;/wAA\x1b\\"]
    );
}

#[test]
fn contents_already_decoded_say_their_own_layout() {
    let contents = Contents {
        bytes: vec![0xff, 0, 0],
        layout: Some("f=24,s=1,v=1".to_owned()),
    };

    assert_eq!(
        commands("a=T,t=s,f=100,o=z,i=7", contents),
        ["\x1b_Ga=T,i=7,f=24,s=1,v=1,m=0;/wAA\x1b\\"]
    );
}

#[test]
fn long_contents_go_in_several_commands_and_an_animation_frames_each_say_so() {
    let bytes = vec![0; CONTENTS_IN_ONE_COMMAND + 1];
    let contents = || Contents {
        bytes: bytes.clone(),
        layout: None,
    };

    let image = commands("a=T,t=f,i=7", contents());
    let frame = commands("a=f,t=f,i=7", contents());

    assert!(image[0].starts_with("\x1b_Ga=T,i=7,m=1;"));
    assert_eq!(image[1..], ["\x1b_Gm=0;AA==\x1b\\"]);
    assert_eq!(frame[1..], ["\x1b_Ga=f,m=0;AA==\x1b\\"]);
}

#[tokio::test]
async fn an_image_that_cannot_be_read_is_sent_empty_for_the_terminal_to_refuse() {
    let pieces = reading().split(naming("a=T,t=f,f=24,s=1,v=1,i=7", "/no/such").into_bytes());
    let Some(OutputPiece::NamedImage(image)) = pieces.into_iter().next() else {
        panic!("no image");
    };

    let sent: Vec<_> = image.read(100).await.collect();

    assert_eq!(sent, [b"\x1b_Ga=T,f=24,s=1,v=1,i=7,m=0;\x1b\\".to_vec()]);
}

#[tokio::test]
async fn the_terminal_takes_a_long_named_image_and_refuses_an_unread_one_to_its_program() {
    let folder = tempfile::tempdir().unwrap();
    let long = folder.path().join("long");
    std::fs::write(&long, vec![7; 3 * 200 * 200]).unwrap();
    for (path, answer) in [
        (long.display().to_string(), "\x1b_Gi=7;OK\x1b\\"),
        (
            "/no/such".to_owned(),
            "\x1b_Gi=7;EINVAL: invalid data\x1b\\",
        ),
    ] {
        let size = TerminalSize {
            columns: 20,
            rows: 4,
            cell_width: 8,
            cell_height: 16,
        };
        let mut screen = Screen::new(size).unwrap();
        screen.set_rules(&TerminalRules::default()).unwrap();
        let command = naming("a=T,t=f,f=24,s=200,v=200,i=7", &path);
        let mut pieces = reading().split(command.into_bytes()).into_iter();
        let Some(OutputPiece::NamedImage(image)) = pieces.next() else {
            panic!("no image");
        };

        let read = image.read(1_000_000).await;
        let answers: Vec<u8> = read.flat_map(|command| screen.write(&command)).collect();

        assert_eq!(String::from_utf8(answers).unwrap(), answer);
    }
}
