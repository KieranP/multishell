use std::path::PathBuf;

use super::value::parse_bool;

/// The `background-image` settings.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BackgroundImage {
    pub(crate) path: Option<PathBuf>,
    /// Of `background-opacity`, so 1 is as opaque as the background is.
    pub(crate) opacity: f32,
    pub(crate) fit: ImageFit,
    pub(crate) position: ImagePosition,
    pub(crate) repeats: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ImageFit {
    Contain,
    Cover,
    Stretch,
    Unscaled,
}

/// The share of the space left over that goes before the image, across and down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ImagePosition {
    pub(crate) across: f32,
    pub(crate) down: f32,
}

impl Default for BackgroundImage {
    fn default() -> Self {
        BackgroundImage {
            path: None,
            opacity: 1.0,
            fit: ImageFit::Contain,
            position: ImagePosition {
                across: 0.5,
                down: 0.5,
            },
            repeats: false,
        }
    }
}

impl BackgroundImage {
    /// The path is absolute by now; the file that names it says where from.
    pub(crate) fn apply(&mut self, key: &str, value: &str) -> Option<()> {
        let defaults = BackgroundImage::default();
        let is_empty = value.is_empty();
        match key {
            "background-image" => self.path = (!is_empty).then(|| value.into()),
            "background-image-opacity" if is_empty => self.opacity = defaults.opacity,
            "background-image-opacity" => {
                self.opacity = value
                    .parse()
                    .ok()
                    .filter(|it: &f32| it.is_finite() && *it >= 0.0)?;
            }
            "background-image-fit" if is_empty => self.fit = defaults.fit,
            "background-image-fit" => self.fit = ImageFit::parse(value)?,
            "background-image-position" if is_empty => self.position = defaults.position,
            "background-image-position" => self.position = ImagePosition::parse(value)?,
            "background-image-repeat" if is_empty => self.repeats = defaults.repeats,
            "background-image-repeat" => self.repeats = parse_bool(value)?,
            _ => return None,
        }
        Some(())
    }
}

impl ImageFit {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "contain" => Some(Self::Contain),
            "cover" => Some(Self::Cover),
            "stretch" => Some(Self::Stretch),
            "none" => Some(Self::Unscaled),
            _ => None,
        }
    }
}

impl ImagePosition {
    fn parse(value: &str) -> Option<Self> {
        let (down, across) = match value {
            "center" => ("center", "center"),
            _ => value.split_once('-')?,
        };
        Some(ImagePosition {
            across: match across {
                "left" => 0.0,
                "center" => 0.5,
                "right" => 1.0,
                _ => return None,
            },
            down: match down {
                "top" => 0.0,
                "center" => 0.5,
                "bottom" => 1.0,
                _ => return None,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_corner_puts_all_the_space_left_over_on_the_other_side() {
        let corner = ImagePosition::parse("bottom-left").unwrap();
        assert_eq!((corner.across, corner.down), (0.0, 1.0));
        assert_eq!(ImagePosition::parse("left"), None);
    }

    #[test]
    fn an_empty_value_puts_a_key_back_and_an_empty_path_draws_none() {
        let mut image = BackgroundImage::default();
        image.apply("background-image", "/a.png").unwrap();
        image.apply("background-image-fit", "cover").unwrap();
        image.apply("background-image", "").unwrap();
        image.apply("background-image-fit", "").unwrap();
        assert_eq!(image, BackgroundImage::default());
    }
}
