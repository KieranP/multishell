use super::*;

const ARTICLE_LEFT: f64 = 32.0;
const ARTICLE_RIGHT: f64 = 768.0;

fn image(attributes: &str) -> String {
    format!("<img width=\"100\" height=\"40\" {attributes} src=\"a.png\">")
}

#[test]
fn a_centred_paragraph_heading_or_div_centres_the_images_in_it() {
    for tag in ["p", "h1", "div"] {
        for written in ["center", "CENTER"] {
            let html = format!("<{tag} align=\"{written}\">{}</{tag}>", image(""));
            let place = Places::markdown(&html).of_element("img");
            assert_eq!(place.x, 350.0, "{html}");
        }
    }
}

#[test]
fn a_right_aligned_paragraph_puts_its_image_at_the_right_edge() {
    let place = Places::markdown(&format!("<p align=\"right\">{}</p>", image("")));

    let image = place.of_element("img");
    assert_eq!(image.x + image.width, ARTICLE_RIGHT);
}

#[test]
fn a_centred_div_centres_the_table_in_it() {
    let place = Places::markdown("<div align=\"center\"><table><td>a</td></table></div>");

    let table = place.of_element("table");
    assert!(
        (table.x + table.width / 2.0 - 400.0).abs() < 1.0,
        "{}",
        table.x
    );
}

#[test]
fn a_centred_table_is_centred_and_its_text_is_not() {
    let place = Places::markdown(
        "<table align=\"center\"><tr><td width=\"300\"><b>a</b></td></tr></table>",
    );

    let table = place.of_element("table");
    assert!(
        (table.x + table.width / 2.0 - 400.0).abs() < 1.0,
        "{}",
        table.x
    );
    let cell = place.of_element("td");
    assert!(place.of_element("b").x - cell.x < 20.0);
}

#[test]
fn text_runs_beside_an_image_aligned_to_either_side() {
    let left = Places::markdown(&format!("<p>{}<b>a</b></p>", image("align=\"left\"")));
    assert_eq!(left.of_element("img").x, ARTICLE_LEFT);
    assert!(left.of_element("b").x >= ARTICLE_LEFT + 100.0);

    let right = Places::markdown(&format!("<p>{}<b>a</b></p>", image("align=\"right\"")));
    let image = right.of_element("img");
    assert_eq!(image.x + image.width, ARTICLE_RIGHT);
    assert_eq!(right.of_element("b").x, ARTICLE_LEFT);
    assert!(right.of_element("b").y < image.y + image.height);
}

#[test]
fn text_beside_an_image_aligned_to_the_middle_is_level_with_its_centre() {
    let place = Places::markdown(&format!("{}<b>a</b>", image("align=\"middle\"")));

    let image = place.of_element("img");
    let text = place.of_element("b");
    let apart = (image.y + image.height / 2.0) - (text.y + text.height / 2.0);
    assert!(apart.abs() < 8.0, "{apart}");
}

#[test]
fn a_markdown_tables_columns_take_the_alignment_written_for_them() {
    let place = Places::markdown(
        "| a much wider heading | a much wider heading |\n|:-:|--:|\n| *b* | **c** |\n",
    );

    let centred = place.of_element("td em");
    let cell = place.of_element("td");
    let apart = (centred.x + centred.width / 2.0) - (cell.x + cell.width / 2.0);
    assert!(apart.abs() <= 1.0, "{apart}");
    let right = place.of_element("td strong");
    let cell = place.of_element("td:last-child");
    assert!((cell.x + cell.width) - (right.x + right.width) < 16.0);
}
