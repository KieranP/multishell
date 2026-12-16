use super::*;

fn worktree(path: &str) -> ImageAddress {
    ImageAddress::Worktree(path.to_owned())
}

#[test]
fn a_page_asks_for_nothing_but_worktree_images_and_those_the_remote_client_fetches() {
    let page = TestPage::markdown(
        "![](docs/a.png) ![](https://img.example/b.png) ![](http://img.example/c.png)\n\n\
         <p style=\"background:url(https://img.example/d.png)\">x</p>\n\
         <p style=\"background:url(http://127.0.0.1/e.png)\">x</p>\n\
         <p style=\"list-style-image:url(https://h/f.png);cursor:url(https://h/g.png),auto\">x</p>\n\
         <p style=\"mask-image:url(https://h/h.png);border-image:url(https://h/i.png)\">x</p>\n\
         <p style=\"content:url(https://h/j.png);background:url(file:///etc/passwd)\">x</p>\n\
         <object data=\"https://h/k.svg\"></object><embed src=\"http://h/l.svg\">\n\
         <video poster=\"https://h/m.png\" src=\"http://h/n.mp4\" autoplay></video>\n\
         <audio src=\"http://h/o.mp3\" autoplay></audio><input type=\"image\" src=\"http://h/p.png\">\n\
         <iframe src=\"https://h/q\"></iframe><link rel=\"stylesheet\" href=\"https://h/r.css\">\n\
         <style>@import url(https://h/s.css);</style><script src=\"https://h/t.js\"></script>\n\
         <svg><image href=\"https://h/u.png\"/><image xlink:href=\"file:///etc/passwd\"/>\
         <use href=\"https://h/v.svg#a\"/></svg>\n\
         <table background=\"https://h/w.png\"><td>x</td></table>\n",
    );
    page.painted_whole();

    assert_eq!(
        page.asked(),
        [
            worktree("docs/a.png"),
            ImageAddress::Remote("multishell-remote://img.example/b.png".to_owned()),
        ]
    );
}

#[test]
fn an_svg_opens_no_file_it_names() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("red.png");
    std::fs::write(&file, red_png(10, 10)).unwrap();
    let path = file.to_str().unwrap();
    let svg = |address: &str| {
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" \
             xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"20\" height=\"20\">\
             <image width=\"20\" height=\"20\" href=\"{address}\"/>\
             <image width=\"20\" height=\"20\" xlink:href=\"{address}\"/></svg>"
        )
    };
    let draws_red = |svg: &str| {
        [
            svg_page(svg, &plain_style(true)),
            markdown_page(svg, &plain_style(true)),
        ]
        .map(|html| TestPage::without_images(html).painted_whole().has(RED))
    };

    for address in [path.to_owned(), format!("file://{path}")] {
        assert_eq!(draws_red(&svg(&address)), [false, false], "{address}");
    }
    use base64::Engine;
    let written = base64::engine::general_purpose::STANDARD.encode(red_png(10, 10));
    let inside = svg(&format!("data:image/png;base64,{written}"));
    assert_eq!(draws_red(&inside), [true, true]);
}

#[test]
fn a_page_shows_what_it_holds_for_a_reader_without_scripts() {
    let shown = Places::markdown("<noscript><b>no scripts</b></noscript>");

    assert!(shown.of_element("noscript b").width > 0.0);
}
