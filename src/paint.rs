//! The colours cars can be sprayed in.

use crate::data::Texture;

/// Their names, and red, green and blue
pub const COLOURS: [(&str, u32); 64] = [
    ("red", 0xd01818),
    ("dark red", 0x7a0c0c),
    ("crimson", 0xb4143c),
    ("scarlet", 0xff2a10),
    ("maroon", 0x5c0a1c),
    ("burgundy", 0x6a1030),
    ("ruby", 0xc01050),
    ("cherry", 0xa80826),
    ("salmon", 0xfa8072),
    ("coral", 0xff6f50),
    ("pink", 0xff8ac0),
    ("hot pink", 0xff3fa0),
    ("rose", 0xe85a8a),
    ("magenta", 0xe818d8),
    ("fuchsia", 0xd81890),
    ("purple", 0x7a1ec8),
    ("dark purple", 0x3c1068),
    ("violet", 0x9a4cf0),
    ("lavender", 0xb8a0f0),
    ("lilac", 0xc8a2c8),
    ("plum", 0x70285c),
    ("indigo", 0x3c1ea0),
    ("blue", 0x1440d8),
    ("dark blue", 0x0c1c70),
    ("light blue", 0x70b8ff),
    ("navy", 0x0a1248),
    ("royal blue", 0x2850e8),
    ("sky blue", 0x58b0f0),
    ("baby blue", 0xa0d0f8),
    ("electric blue", 0x1488ff),
    ("steel blue", 0x4878a8),
    ("cyan", 0x10d8e8),
    ("aqua", 0x30e8d0),
    ("turquoise", 0x28c0b0),
    ("teal", 0x107878),
    ("mint", 0x90f0c0),
    ("green", 0x18a028),
    ("dark green", 0x0c4818),
    ("light green", 0x80e070),
    ("lime", 0x90f010),
    ("neon green", 0x30ff20),
    ("forest green", 0x1c5c28),
    ("emerald", 0x10b068),
    ("olive", 0x6c7018),
    ("army green", 0x48542c),
    ("yellow", 0xf0d010),
    ("lemon", 0xfff048),
    ("gold", 0xd8a018),
    ("amber", 0xffb010),
    ("mustard", 0xb89018),
    ("orange", 0xf07010),
    ("dark orange", 0xc04c08),
    ("peach", 0xffc098),
    ("brown", 0x6c3c18),
    ("dark brown", 0x381c0c),
    ("bronze", 0x9c6428),
    ("copper", 0xb85c30),
    ("tan", 0xc8a070),
    ("beige", 0xd8c8a0),
    ("white", 0xf0f0f0),
    ("silver", 0xb0b4b8),
    ("gray", 0x707070),
    ("dark gray", 0x383838),
    ("black", 0x141414),
];

/// The colour called "name", however its words are put together, or as in "#ff8000"
pub fn colour(name: &str) -> Option<u32> {
    if let Some(number) = name.strip_prefix('#') {
        return u32::from_str_radix(number, 16)
            .ok()
            .filter(|_| number.len() == 6 && !number.starts_with('+'));
    }
    let plain = |name: &str| {
        let letters = name.chars().filter(|c| c.is_ascii_alphanumeric());
        letters.collect::<String>().to_ascii_lowercase().replace("grey", "gray")
    };
    COLOURS.iter().find(|c| plain(c.0) == plain(name)).map(|c| c.1)
}

/// A texture with its paint, where "shades" is not below 0, in another colour. They
/// say how light each texel is, 1 being the colour itself
pub fn repaint(texture: &Texture, shades: &[f32], colour: u32) -> Texture {
    let [_, r, g, b] = colour.to_be_bytes();
    let mut rgba = texture.rgba.clone();
    for (texel, &shade) in rgba.chunks_exact_mut(4).zip(shades).filter(|t| *t.1 >= 0.0) {
        for (out, c) in texel.iter_mut().zip([r, g, b]) {
            let c = c as f32;
            let c = c * shade.min(1.0) + (255.0 - c) * (shade - 1.0).clamp(0.0, 1.0) * 0.6;
            // (the PS1's colours, and nothing quite black)
            *out = (((c as u32).min(255) >> 3) * 255 / 31).max(8) as u8;
        }
    }
    Texture { size: texture.size, rgba }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_have_names() {
        assert_eq!(colour("purple"), Some(0x7a1ec8));
        for name in ["light blue", "LightBlue", "light-blue", "light_blue"] {
            assert_eq!(colour(name), Some(0x70b8ff), "{name}");
        }
        assert_eq!(colour("Dark Grey"), colour("darkgray"));
        assert_eq!(colour("#ff8000"), Some(0xff8000));
        for name in ["", "#", "#12", "#gggggg", "purpl", "car"] {
            assert_eq!(colour(name), None, "{name}");
        }
        for (i, (name, _)) in COLOURS.iter().enumerate() {
            assert_eq!(colour(name), Some(COLOURS[i].1), "{name} is there twice");
        }
    }

    #[test]
    fn only_paint_changes_colour() {
        let texture = Texture { size: 2, rgba: [[90, 90, 99, 255]; 4].concat() };
        let out = repaint(&texture, &[-1.0, 0.0, 1.0, 2.0], 0x0000ff);
        assert_eq!(out.rgba[..4], [90, 90, 99, 255]);
        assert_eq!(out.rgba[4..8], [8, 8, 8, 255]);
        assert_eq!(out.rgba[8..12], [8, 8, 255, 255]);
        assert!(out.rgba[12] > 100 && out.rgba[14] == 255);
    }
}
