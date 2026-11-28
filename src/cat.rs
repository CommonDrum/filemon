//! Filemon the kitten, full body, as dithered braille art.
//!
//! Each braille character is a 2x4 grid of dots. The art was made from a still
//! of the cartoon: cut out of the background, then ordered-dithered.

use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};

pub struct Cat {
    art: &'static [&'static str],
    /// Colour of each cell in `art`: o orange, w white, g green.
    ink: &'static [&'static str],
}

impl Cat {
    /// The biggest kitten that leaves room for answers and the panel above him.
    pub fn fitting(width: u16, height: u16) -> Option<&'static Cat> {
        if width >= 100 && height >= 30 {
            Some(&LARGE)
        } else if width >= 80 && height >= 22 {
            Some(&SMALL)
        } else {
            None
        }
    }

    pub fn width(&self) -> u16 {
        self.art[0].chars().count() as u16
    }

    pub fn height(&self) -> u16 {
        self.art.len() as u16
    }

    pub fn lines(&self) -> Vec<Line<'static>> {
        let color = |ink: char| match ink {
            'o' => Color::Rgb(240, 122, 20),
            'g' => Color::Rgb(60, 170, 95),
            _ => Color::Rgb(232, 232, 226),
        };
        self.art
            .iter()
            .zip(self.ink)
            .map(|(art, ink)| {
                let spans: Vec<Span> = art
                    .chars()
                    .zip(ink.chars())
                    .map(|(c, i)| Span::styled(c.to_string(), Style::new().fg(color(i))))
                    .collect();
                Line::from(spans)
            })
            .collect()
    }
}

const LARGE: Cat = Cat {
    art: &[
        "⣟⢷⢶⣦⣤⣄⣀⣀⣀⣠⡤⢤⠤⢤⠤⢤⠤⢄⣀⡀          ",
        "⢹⢅⢕⢍⠟⢿⣿⢍⢕⢥⢕⢵⢕⢵⢕⢵⢕⢥⢕⢍⠕⢦⠤⢤⠤⢤⣤⣴⠶⡶",
        "⠸⣇⢝⢵⢽⢥⠝⢇⢝⢽⢽⣿⢿⣿⢿⣿⢿⣿⢽⣵⢝⢕⢵⢕⠟⢍⢕⢅⢵⠃",
        " ⣇⠝⢽⢽⣵⢽⢵⢽⣽⢿⣿⢿⣿⢿⣿⢿⣿⢿⣿⢽⢵⢕⢵⢽⢵⠝⢥⠃ ",
        " ⢹⠕⢵⢽⣿⢿⣿⢿⣿⢿⣿⢿⣿⢿⣿⢿⣿⢿⣿⢿⣿⢿⣿⢽⢵⢕⡏  ",
        " ⢸⡗⢵⢽⢽⢿⣿⢿⣿⢿⣿⢿⣿⢿⣿⢿⣿⢿⣿⢿⣿⢿⢽⠝⢅⡟   ",
        "  ⡗⢵⢽⢽⢿⣿⢿⣿⢿⣿⢿⣿⢿⣿⢿⣿⢿⣿⢿⣿⢿⢵⠕⣽    ",
        "  ⣿⣅⢝⢽⠿⠋⣵⠞⢦⠹⢿⣿⢿⣿⠟⣩⣭⡝⢿⢿⢽⢵⢕⠇    ",
        " ⣾⠕⢷⡝⢽⢽⢤⢙⢶⢟⢀⢿⢿⢿⢏⠐⣧⣸⠇⢪⢽⠝⢥⠏     ",
        "⢰⣅⢝⢥⠝⢧⡝⢽⠝⢕⣝⣅⠙⠙⠙⢕⠝⢴⢴⢽⠝⢅⡵⠃      ",
        "⢸⣇⢝⢵⢝⢥⢔⢥⠥⠭⢻⣿⣿⣶⣿⣿⡿⢃⣙⣁⠛⠉        ",
        "⠈⣇⠝⣅⢝⢽⢽⢴⢕⢍⢅⢞⠿⣥⠿⢏⠝⢆⠔⡅          ",
        " ⢻⡕⢝⢷⣕⢝⢽⢽⢵⢽⢵⢕⢥⢕⢵⢝⢅⢵⠁          ",
        " ⠘⡗⢵⢕⢿⣷⣅⡝⢽⢽⢵⢝⣅⣵⣅⠝⢅⡏           ",
        "  ⡗⢵⢝⢅⢽⢍⣷⢕⢝⢅⢽⣿⠕⢵⠕⣽⠁           ",
        " ⢠⣗⣅⣝⣅⢽⢅⢿⢅⢝⢵⠝⣇⢝⢵⠕⣿            ",
        "⢠⣟⠟⢟⠟⢟⣽⣅⣿⢅⢝⢵⠕⣇⢝⢵⠕⢿⣀           ",
        "⠈⠳⠷⠥⠵⠗⠋⣼⢟⢵⢝⢅⢵⣧⣝⢕⠝⢅⢽⡆          ",
        "      ⠈⠓⠑⠁⠑⠁⠛ ⠈⠉⠉⠉⠉           ",
    ],
    ink: &[
        "ooooooooooooooooooow          ",
        "owwooooowwwwwwwwwwwooooooooooo",
        "oowwwwowwwwwwwwwwwwwwwoooowwoo",
        " owwwwwwwwwwwwwwwwwwwwwwwwwoo ",
        " owwwwwwwwwwwwwwwwwwwwwwwwwo  ",
        " oowwwwwwwwwwwwwwwwwwwwwwwo   ",
        "  owwwwwwwwwwwwwwwwwwwwwwo    ",
        "  owwwwwgggwwwwwwgggwwwwwo    ",
        " owowwwwgggwwwwwwgggwwwoo     ",
        "oowwoowwwwoowwwwwwwwwwoo      ",
        "oowwwwwwoooooooooooooo        ",
        "wowwwwwwwwwoooooowwo          ",
        " owoowwwwwwwwwwwwwow          ",
        " oowwooowwwwwooowwo           ",
        "  owwwooowwwoowwwow           ",
        " oooooowowwwwowwwo            ",
        "ooooooooowwwwowwwoo           ",
        "woooooooowwwooowwwoo          ",
        "      wowwwwo woooo           ",
    ],
};

const SMALL: Cat = Cat {
    art: &[
        "⡟⢷⢶⣦⣤⣤⠤⢤⠖⢖⠖⢖⠦⢤⢀       ",
        "⢹⢅⢕⢍⠿⣅⢕⢵⢽⢵⢽⢵⢕⢵⢕⢍⢕⣶⠼⢟⠟⡝",
        "⠘⣅⢝⢵⢕⢵⢽⢽⢿⣿⢿⣿⢿⣿⢽⢵⢝⢵⢕⢅⡽ ",
        " ⣇⢝⢽⢽⣽⢿⣿⢿⣿⢿⣿⢿⣿⢿⣽⢽⢽⠝⡵⠁ ",
        " ⢹⠕⢵⢽⣿⢿⣿⢿⣿⢿⣿⢿⣿⢿⣿⢝⢅⢵⠃  ",
        " ⣸⡕⢵⢽⠉⡷⢺⠻⢿⢿⢿⢫⢭⡻⢽⢝⢅⡍   ",
        "⢰⢇⠝⣅⠝⢵⢍⢭⠔⢽⠝⢥⢙⢞⢅⢴⢕⠝    ",
        "⢸⢅⢕⢍⢇⢁⡕⢳⣷⣦⣴⣷⣝⣅⡕⠓⠁     ",
        "⠸⣅⢝⢵⢝⢵⢕⢍⠞⢯⠟⢏⢖⢅⡅       ",
        " ⢧⠝⢷⣝⢕⢝⢵⢝⢕⠝⢵⠕⡽        ",
        " ⢸⠕⢅⢽⣟⡗⢵⠕⢿⠟⢅⢵⠇        ",
        " ⣼⣵⣥⣽⢇⡗⢵⠕⢽⠕⢅⢽         ",
        "⠸⣍⣕⣍⠽⢳⠗⢵⠕⢽⠕⢵⠝⢷⡀       ",
        "     ⠃⠑⠁⠑⠋⠉⠓⠓⠋        ",
    ],
    ink: &[
        "oooooooooooooow       ",
        "owwwoowwwwwwwwwwoooooo",
        "oowwwwwwwwwwwwwwwwwwo ",
        " owwwwwwwwwwwwwwwwwow ",
        " owwwwwwwwwwwwwwwwoo  ",
        " oowwwggwwwwggwwwwo   ",
        "oooowwggwwwwggwwwo    ",
        "owwwowoooooooowow     ",
        "oowwwwwooooowwo       ",
        " owoowwwwwwwwo        ",
        " owwooowwoowoo        ",
        " oooooowwowwo         ",
        "ooooooowwowwwow       ",
        "     owwwooooo        ",
    ],
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn art_and_colours_line_up() {
        for cat in [&LARGE, &SMALL] {
            assert_eq!(cat.art.len(), cat.ink.len());
            for (art, ink) in cat.art.iter().zip(cat.ink) {
                assert_eq!(art.chars().count(), cat.width() as usize);
                assert_eq!(ink.chars().count(), cat.width() as usize);
            }
        }
    }
}
