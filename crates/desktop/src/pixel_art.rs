//! Small hand-drawn pictures that ride along with text: `:cool:`, `:heart:`, `:star:`,
//! `:ghost:` in a scroller text become these sprites.

use image::{Rgb, Rgba, RgbaImage};

use crate::emoji::{
    EMOJI_PRESENTATION, ZERO_WIDTH_JOINER, emoji_picture, extends_emoji, starts_emoji,
};

/// Sprites are square, this many pixels a side.
pub const SPRITE_SIZE: u32 = 11;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sprite {
    CoolFace,
    Heart,
    Star,
    Ghost,
    Doe,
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

/// A doe seen from the side, facing left.
const DOE: SpriteRows = [
    "..N.N......",
    "..NNN......",
    ".NDNN......",
    "DNNNN......",
    "...NN......",
    "...NNNNNNN.",
    "...NNNNNNNW",
    "...TTTTTTN.",
    "...N.N..N.N",
    "...N.N..N.N",
    "...D.D..D.D",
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
    pub const ALL: [Sprite; 5] = [
        Sprite::CoolFace,
        Sprite::Heart,
        Sprite::Star,
        Sprite::Ghost,
        Sprite::Doe,
    ];

    /// The name written between colons in a text, as in `:cool:`.
    pub fn shortcode(self) -> &'static str {
        match self {
            Sprite::CoolFace => "cool",
            Sprite::Heart => "heart",
            Sprite::Star => "star",
            Sprite::Ghost => "ghost",
            Sprite::Doe => "doe",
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
            Sprite::Doe => &DOE,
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
        b'N' => Some(Rgb([170, 90, 25])),
        b'T' => Some(Rgb([235, 170, 100])),
        b'D' => Some(Rgb([70, 30, 5])),
        _ => None,
    }
}

/// A picture inside a text: one of our hand-drawn sprites, or any other emoji.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Picture {
    Sprite(Sprite),
    /// The emoji's characters, variation selectors and joiners included.
    Emoji(String),
}

impl Picture {
    /// The picture in a `size` × `size` square, transparent where nothing is drawn. Our
    /// sprites are scaled by whole steps; `None` when the emoji cannot be drawn.
    pub fn image(&self, size: u32) -> Option<RgbaImage> {
        match self {
            Picture::Sprite(sprite) => Some(sprite.image(size)),
            Picture::Emoji(emoji) => emoji_picture(emoji, size),
        }
    }
}

impl Sprite {
    fn image(self, size: u32) -> RgbaImage {
        let scale = (size / SPRITE_SIZE).max(1);
        let margin = size.saturating_sub(SPRITE_SIZE * scale) / 2;
        let mut image = RgbaImage::new(size, size);
        for (column, row, pixel) in image.enumerate_pixels_mut() {
            let (Some(sprite_column), Some(sprite_row)) =
                (column.checked_sub(margin), row.checked_sub(margin))
            else {
                continue;
            };
            if let Some(color) = self.pixel(sprite_column / scale, sprite_row / scale) {
                *pixel = Rgba([color.0[0], color.0[1], color.0[2], 255]);
            }
        }
        image
    }
}

/// A piece of text: plain words, or a picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextPiece {
    Words(String),
    Picture(Picture),
}

impl Sprite {
    /// The emoji the sprite stands for, as typed or shown in the app.
    pub fn emoji(self) -> &'static str {
        match self {
            Sprite::CoolFace => "😎",
            Sprite::Heart => "\u{2764}\u{FE0F}",
            Sprite::Star => "⭐",
            Sprite::Ghost => "👻",
            Sprite::Doe => "🦌",
        }
    }

    /// The sprite drawn for this emoji, variation selector or not.
    fn for_emoji(emoji: &str) -> Option<Sprite> {
        let base: String = emoji
            .chars()
            .filter(|character| *character != EMOJI_PRESENTATION)
            .collect();
        Self::ALL.into_iter().find(|sprite| {
            let sprite_base: String = sprite
                .emoji()
                .chars()
                .filter(|character| *character != EMOJI_PRESENTATION)
                .collect();
            sprite_base == base
        })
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

/// Splits `text` into words and emojis (`:shortcode:` markers count as their emoji).
pub fn split_pieces(text: &str) -> Vec<TextPiece> {
    let mut pieces = Vec::new();
    let mut words = String::new();
    let replaced = replace_shortcodes(text);
    let mut characters = replaced.chars().peekable();
    while let Some(character) = characters.next() {
        if !starts_emoji(character, characters.peek().copied()) {
            words.push(character);
            continue;
        }
        let mut emoji = String::from(character);
        // A flag is two regional indicators.
        if is_regional_indicator(character)
            && let Some(second) = characters.next_if(|next| is_regional_indicator(*next))
        {
            emoji.push(second);
        }
        while let Some(extension) = characters.next_if(|next| extends_emoji(*next)) {
            emoji.push(extension);
            if extension == ZERO_WIDTH_JOINER
                && let Some(joined) = characters.next()
            {
                emoji.push(joined);
            }
        }
        if !words.is_empty() {
            pieces.push(TextPiece::Words(std::mem::take(&mut words)));
        }
        let picture = match Sprite::for_emoji(&emoji) {
            Some(sprite) => Picture::Sprite(sprite),
            None => Picture::Emoji(emoji),
        };
        pieces.push(TextPiece::Picture(picture));
    }
    if !words.is_empty() {
        pieces.push(TextPiece::Words(words));
    }
    pieces
}

fn is_regional_indicator(character: char) -> bool {
    matches!(u32::from(character), 0x1F1E6..=0x1F1FF)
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
                TextPiece::Picture(Picture::Sprite(Sprite::CoolFace)),
                TextPiece::Words(" 12:30 :nope: ".to_owned()),
                TextPiece::Picture(Picture::Sprite(Sprite::Heart)),
            ]
        );
    }

    #[test]
    fn emojis_become_pictures_with_or_without_variation_selector() {
        assert_eq!(
            split_pieces("a😎\u{2764}\u{FE0F}\u{2764}⭐👻b"),
            vec![
                TextPiece::Words("a".to_owned()),
                TextPiece::Picture(Picture::Sprite(Sprite::CoolFace)),
                TextPiece::Picture(Picture::Sprite(Sprite::Heart)),
                TextPiece::Picture(Picture::Sprite(Sprite::Heart)),
                TextPiece::Picture(Picture::Sprite(Sprite::Star)),
                TextPiece::Picture(Picture::Sprite(Sprite::Ghost)),
                TextPiece::Words("b".to_owned()),
            ]
        );
        assert_eq!(replace_shortcodes(":cool: :nope:"), "😎 :nope:");
    }

    #[test]
    fn other_emojis_keep_their_joiners_and_flags() {
        assert_eq!(
            split_pieces("Nala🐱 👩‍👧 🇧🇪!"),
            vec![
                TextPiece::Words("Nala".to_owned()),
                TextPiece::Picture(Picture::Emoji("🐱".to_owned())),
                TextPiece::Words(" ".to_owned()),
                TextPiece::Picture(Picture::Emoji("👩\u{200D}👧".to_owned())),
                TextPiece::Words(" ".to_owned()),
                TextPiece::Picture(Picture::Emoji("🇧🇪".to_owned())),
                TextPiece::Words("!".to_owned()),
            ]
        );
    }
}
