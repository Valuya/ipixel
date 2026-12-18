//! Small hand-drawn pictures that ride along with text: `:cool:`, `:heart:`, `:star:`,
//! `:ghost:` in a scroller text become these sprites.

use image::Rgb;

/// Sprites are square, this many pixels a side.
pub const SPRITE_SIZE: u32 = 11;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sprite {
    CoolFace,
    Heart,
    Star,
    Ghost,
}

/// One row of a sprite drawing, one symbol per pixel (see [`symbol_color`]).
type SpriteRows = [&'static str; SPRITE_SIZE as usize];

const COOL_FACE: SpriteRows = [
    "...YYYYY...",
    ".YYYYYYYYY.",
    ".YYYYYYYYY.",
    "KKKKKKKKKKK",
    "YKWKKYKWKKY",
    "YKKKKYKKKKY",
    "YYKKYYYKKYY",
    "YYYYYYYYYYY",
    ".YKYYYYYKY.",
    ".YYKKKKKYY.",
    "...YYYYY...",
];

const HEART: SpriteRows = [
    ".RRR...RRR.",
    "RRPRR.RRRRR",
    "RPRRRRRRRRR",
    "RRRRRRRRRRR",
    "RRRRRRRRRRR",
    ".RRRRRRRRR.",
    "..RRRRRRR..",
    "...RRRRR...",
    "....RRR....",
    ".....R.....",
    "...........",
];

const STAR: SpriteRows = [
    ".....Y.....",
    ".....Y.....",
    "....YOY....",
    "YYYYYOYYYYY",
    ".YYYOOOYYY.",
    "..YYYOYYY..",
    "..YYYYYYY..",
    ".YYYY.YYYY.",
    ".YYY...YYY.",
    "YY.......YY",
    "...........",
];

const GHOST: SpriteRows = [
    "...MMMMM...",
    ".MMMMMMMMM.",
    "MMMMMMMMMMM",
    "MMWWMMMWWMM",
    "MMWBMMMWBMM",
    "MMMMMMMMMMM",
    "MMMMMMMMMMM",
    "MMMMMMMMMMM",
    "MMMMMMMMMMM",
    "MM.MM.MM.MM",
    "M..M...M..M",
];

impl Sprite {
    pub const ALL: [Sprite; 4] = [Sprite::CoolFace, Sprite::Heart, Sprite::Star, Sprite::Ghost];

    /// The name written between colons in a text, as in `:cool:`.
    pub fn shortcode(self) -> &'static str {
        match self {
            Sprite::CoolFace => "cool",
            Sprite::Heart => "heart",
            Sprite::Star => "star",
            Sprite::Ghost => "ghost",
        }
    }

    pub fn from_shortcode(name: &str) -> Option<Sprite> {
        Self::ALL
            .into_iter()
            .find(|sprite| sprite.shortcode() == name)
    }

    fn rows(self) -> &'static SpriteRows {
        match self {
            Sprite::CoolFace => &COOL_FACE,
            Sprite::Heart => &HEART,
            Sprite::Star => &STAR,
            Sprite::Ghost => &GHOST,
        }
    }

    /// Colour of a pixel; `None` where the sprite is transparent.
    pub fn pixel(self, column: u32, row: u32) -> Option<Rgb<u8>> {
        let line = self.rows().get(row as usize)?;
        let symbol = *line.as_bytes().get(column as usize)?;
        symbol_color(symbol)
    }
}

fn symbol_color(symbol: u8) -> Option<Rgb<u8>> {
    match symbol {
        b'Y' => Some(Rgb([255, 200, 0])),
        b'O' => Some(Rgb([255, 110, 0])),
        b'K' => Some(Rgb([70, 0, 160])),
        b'W' => Some(Rgb([255, 255, 255])),
        b'R' => Some(Rgb([255, 0, 40])),
        b'P' => Some(Rgb([255, 150, 180])),
        b'M' => Some(Rgb([255, 60, 200])),
        b'B' => Some(Rgb([0, 90, 255])),
        _ => None,
    }
}

/// A piece of scroller text: plain words, or a sprite named by its shortcode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextPiece {
    Words(String),
    Picture(Sprite),
}

/// Variation selector that asks for the colour form of an emoji (as in "❤️").
const EMOJI_PRESENTATION: char = '\u{FE0F}';

impl Sprite {
    /// The emoji the sprite stands for, as typed or shown in the app.
    pub fn emoji(self) -> &'static str {
        match self {
            Sprite::CoolFace => "😎",
            Sprite::Heart => "\u{2764}\u{FE0F}",
            Sprite::Star => "⭐",
            Sprite::Ghost => "👻",
        }
    }

    fn from_emoji_character(character: char) -> Option<Sprite> {
        Self::ALL
            .into_iter()
            .find(|sprite| sprite.emoji().starts_with(character))
    }
}

/// The text with every known `:shortcode:` replaced by its emoji; unknown ones stay.
pub fn replace_shortcodes(text: &str) -> String {
    let mut replaced = text.to_owned();
    for sprite in Sprite::ALL {
        replaced = replaced.replace(&format!(":{}:", sprite.shortcode()), sprite.emoji());
    }
    replaced
}

/// Splits `text` on the emojis and `:shortcode:` markers of the sprites; the rest stays
/// as words.
pub fn split_pieces(text: &str) -> Vec<TextPiece> {
    let mut pieces = Vec::new();
    let mut words = String::new();
    let replaced = replace_shortcodes(text);
    let mut characters = replaced.chars().peekable();
    while let Some(character) = characters.next() {
        let Some(sprite) = Sprite::from_emoji_character(character) else {
            words.push(character);
            continue;
        };
        characters.next_if_eq(&EMOJI_PRESENTATION);
        if !words.is_empty() {
            pieces.push(TextPiece::Words(std::mem::take(&mut words)));
        }
        pieces.push(TextPiece::Picture(sprite));
    }
    if !words.is_empty() {
        pieces.push(TextPiece::Words(words));
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sprite_is_square_and_uses_known_symbols() {
        for sprite in Sprite::ALL {
            for line in sprite.rows() {
                assert_eq!(line.len(), SPRITE_SIZE as usize, "{sprite:?}: {line}");
                assert!(
                    line.bytes()
                        .all(|symbol| symbol == b'.' || symbol_color(symbol).is_some()),
                    "{sprite:?}: {line}"
                );
            }
        }
    }

    #[test]
    fn shortcodes_become_pictures_and_the_rest_stays_text() {
        assert_eq!(
            split_pieces("Salut :cool: 12:30 :nope: :heart:"),
            vec![
                TextPiece::Words("Salut ".to_owned()),
                TextPiece::Picture(Sprite::CoolFace),
                TextPiece::Words(" 12:30 :nope: ".to_owned()),
                TextPiece::Picture(Sprite::Heart),
            ]
        );
    }

    #[test]
    fn emojis_become_pictures_with_or_without_variation_selector() {
        assert_eq!(
            split_pieces("a😎\u{2764}\u{FE0F}\u{2764}⭐👻b"),
            vec![
                TextPiece::Words("a".to_owned()),
                TextPiece::Picture(Sprite::CoolFace),
                TextPiece::Picture(Sprite::Heart),
                TextPiece::Picture(Sprite::Heart),
                TextPiece::Picture(Sprite::Star),
                TextPiece::Picture(Sprite::Ghost),
                TextPiece::Words("b".to_owned()),
            ]
        );
        assert_eq!(replace_shortcodes(":cool: :nope:"), "😎 :nope:");
    }
}
