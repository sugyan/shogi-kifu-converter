//! Parsers for [`jkf::JsonKifuFormat`](crate::jkf::JsonKifuFormat)

mod kakinoki;
mod ki2;
mod kif;

use crate::error::ParseError;
use crate::jkf::JsonKifuFormat;
use encoding_rs::{SHIFT_JIS, UTF_8};
use nom::error::convert_error;
use nom::Finish;
use std::borrow::Cow;
use std::fs::File;
use std::io::Read;
use std::path::Path;

/// Parses a CSA file to [`jkf::JsonKifuFormat`](crate::jkf::JsonKifuFormat)
///
/// # Errors
///
/// This function returns [`ParseError`] if it fails to parse the file.
pub fn parse_csa_file<P: AsRef<Path>>(path: P) -> Result<JsonKifuFormat, ParseError> {
    let mut file = File::open(&path)?;
    let mut buf = String::new();
    file.read_to_string(&mut buf)?;
    parse_csa_str(&buf)
}

/// Parses a CSA formatted string to [`jkf::JsonKifuFormat`](crate::jkf::JsonKifuFormat)
///
/// One byte order mark (U+FEFF) at the start of the string is skipped.
///
/// # Errors
///
/// This function returns [`ParseError`] if it fails to parse the string.
pub fn parse_csa_str(s: &str) -> Result<JsonKifuFormat, ParseError> {
    let mut jkf = JsonKifuFormat::try_from(csa::parse_csa(without_bom(s))?)?;
    if let Err(err) = jkf.normalize() {
        Err(ParseError::Normalize(err.to_string()))
    } else {
        Ok(jkf)
    }
}

// One byte order mark at the start of the input, which some editors save UTF-8 text with.
// It is not part of the record, and the `parse_*_str` functions used to read it as the
// start of the first line, so that a header there was misread or lost: a handicap on a
// `手合割` line, for one. The `parse_*_file` functions that decode the file with
// encoding_rs already took it off.
fn without_bom(s: &str) -> &str {
    s.strip_prefix('\u{feff}').unwrap_or(s)
}

// The KIF and KI2 grammars read whole lines, each ending in a line ending, and reject
// input they cannot read to the end. A last line without one would be left over:
// `data/tests/kif/piyo-shogi_KY.kif` ends that way.
fn with_final_line_ending(s: &str) -> Cow<'_, str> {
    if s.is_empty() || s.ends_with('\n') {
        Cow::Borrowed(s)
    } else {
        Cow::Owned(format!("{s}\n"))
    }
}

/// Parses a KIF file to [`jkf::JsonKifuFormat`](crate::jkf::JsonKifuFormat)
///
/// If the file extension is `.kif`, it is decoded as Shift-JIS, and if it is `.kifu`, it is decoded as UTF-8 and parsed.
///
/// See: [http://kakinoki.o.oo7.jp/kif_format.html](http://kakinoki.o.oo7.jp/kif_format.html)
///
/// # Errors
///
/// This function returns [`ParseError`] if it fails to parse the file.
pub fn parse_kif_file<P: AsRef<Path>>(path: P) -> Result<JsonKifuFormat, ParseError> {
    let mut file = File::open(&path)?;
    let ext = path.as_ref().extension().ok_or(ParseError::FileExtension)?;
    let encoding = match ext.to_str() {
        Some("kif") => SHIFT_JIS,
        Some("kifu") => UTF_8,
        _ => return Err(ParseError::FileExtension),
    };
    let mut buf = Vec::new();
    file.read_to_end(&mut buf)?;
    let (cow, _, had_errors) = encoding.decode(&buf);
    if had_errors {
        return Err(ParseError::Decode);
    }
    parse_kif_str(&cow)
}

/// Parses a KIF formatted string to [`jkf::JsonKifuFormat`](crate::jkf::JsonKifuFormat)
///
/// The `変化：N手` blocks after the main line are read into the `forks` of the moves they
/// replace. Blocks may nest 256 deep, a block within a block within another, and so on.
/// Written as JKF, a tree more than about 40 deep does not read back with
/// [`parse_jkf_str`], which takes forks no deeper.
///
/// A special such as `中断` takes a ply number but not a turn: a move after it is played
/// by the side whose turn it was before it. Moves after a special are kept but not
/// played, as [`JsonKifuFormat::normalize`] tells.
///
/// One byte order mark (U+FEFF) at the start of the string is skipped.
///
/// # Errors
///
/// This function returns [`ParseError`] if it fails to parse the string, or if a 変化
/// block attaches to nothing: one at ply 0, the initial position, which no move replaces;
/// one at a ply the line it branches from does not reach; and one nested more than 256
/// deep, as the tree is walked by recursion, and much deeper it would overflow the stack,
/// which aborts the process. The [`ParseError::Kif`] for such a block names the reason,
/// and points at the block's first move line, whose number is the ply.
pub fn parse_kif_str(s: &str) -> Result<JsonKifuFormat, ParseError> {
    // `convert_error` finds the line from where the error is in the string the grammar
    // read, so it gets that one, with no byte order mark and a final line ending.
    let s = with_final_line_ending(without_bom(s));
    match kif::parse(&s).finish() {
        Ok((_, mut jkf)) => {
            if let Err(err) = jkf.normalize() {
                Err(ParseError::Normalize(err.to_string()))
            } else {
                Ok(jkf)
            }
        }
        Err(err) => Err(ParseError::Kif(convert_error(&*s, err))),
    }
}

/// Parses a KI2 file to [`jkf::JsonKifuFormat`](crate::jkf::JsonKifuFormat)
///
/// If the file extension is `.ki2`, it is decoded as Shift-JIS, and if it is `.ki2u`, it is decoded as UTF-8 and parsed.
///
/// See: [http://kakinoki.o.oo7.jp/KifuwInt.htm](http://kakinoki.o.oo7.jp/KifuwInt.htm)
///
/// # Errors
///
/// This function returns [`ParseError`] if it fails to parse the file.
pub fn parse_ki2_file<P: AsRef<Path>>(path: P) -> Result<JsonKifuFormat, ParseError> {
    let mut file = File::open(&path)?;
    let ext = path.as_ref().extension().ok_or(ParseError::FileExtension)?;
    let encoding = match ext.to_str() {
        Some("ki2") => SHIFT_JIS,
        Some("ki2u") => UTF_8,
        _ => return Err(ParseError::FileExtension),
    };
    let mut buf = Vec::new();
    file.read_to_end(&mut buf)?;
    let (cow, _, had_errors) = encoding.decode(&buf);
    if had_errors {
        return Err(ParseError::Decode);
    }
    parse_ki2_str(&cow)
}

/// Parses a KI2 formatted string to [`jkf::JsonKifuFormat`](crate::jkf::JsonKifuFormat)
///
/// The `変化：N手` blocks after the main line are read into the `forks` of the moves they
/// replace, as for KIF, and may nest as deep: see [`parse_kif_str`].
///
/// The spaces between the moves, and on the lines between them, may be full-width
/// (U+3000) as well as ASCII, as tsshogi reads them.
///
/// One byte order mark (U+FEFF) at the start of the string is skipped.
///
/// # Errors
///
/// This function returns [`ParseError`] if it fails to parse the string, or if a 変化
/// block attaches to nothing, as for KIF. The [`ParseError::Ki2`] for such a block names
/// the reason, and points at the block's `変化：N手` line.
pub fn parse_ki2_str(s: &str) -> Result<JsonKifuFormat, ParseError> {
    let s = with_final_line_ending(without_bom(s));
    match ki2::parse(&s).finish() {
        Ok((_, mut jkf)) => {
            if let Err(err) = jkf.normalize() {
                Err(ParseError::Normalize(err.to_string()))
            } else {
                Ok(jkf)
            }
        }
        Err(err) => Err(ParseError::Ki2(convert_error(&*s, err))),
    }
}

/// Parses a JSON file to [`jkf::JsonKifuFormat`](crate::jkf::JsonKifuFormat)
///
/// A move with no `from` is a drop, as JKF specifies, whether or not it is marked 打.
/// One UTF-8 byte order mark at the start of the file is skipped.
///
/// # Errors
///
/// This function returns [`ParseError`] if it fails to read or parse the file, or if its
/// forks nest more than about 40 deep: serde_json, which reads it, stops at JSON nested
/// 128 deep, and each fork nests it three deeper.
pub fn parse_jkf_file<P: AsRef<Path>>(path: P) -> Result<JsonKifuFormat, ParseError> {
    let mut file = File::open(&path)?;
    let mut buf = Vec::new();
    file.read_to_end(&mut buf)?;
    // serde_json takes no byte order mark, and reads the bytes, so that it still reports
    // text that is not UTF-8. A file that starts with one used to be an error.
    let bytes = buf.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&buf);
    let mut jkf = serde_json::from_slice::<JsonKifuFormat>(bytes)?;
    if let Err(err) = jkf.normalize_jkf() {
        Err(ParseError::Normalize(err.to_string()))
    } else {
        Ok(jkf)
    }
}

/// Parses a JSON string to [`jkf::JsonKifuFormat`](crate::jkf::JsonKifuFormat)
///
/// A move with no `from` is a drop, as JKF specifies, whether or not it is marked 打.
/// One byte order mark (U+FEFF) at the start of the string is skipped.
///
/// # Errors
///
/// This function returns [`ParseError`] if it fails to parse the string, or if its forks
/// nest more than about 40 deep, as for [`parse_jkf_file`].
pub fn parse_jkf_str(s: &str) -> Result<JsonKifuFormat, ParseError> {
    let mut jkf = serde_json::from_str::<JsonKifuFormat>(without_bom(s))?;
    if let Err(err) = jkf.normalize_jkf() {
        Err(ParseError::Normalize(err.to_string()))
    } else {
        Ok(jkf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::ffi::OsStr;
    use std::io::{BufReader, Result};

    // A line and its forks in brief, to compare the shape of what was read: a move as its
    // mark and square, a special by name, and each fork in brackets after the entry it
    // replaces.
    fn tree(moves: &[crate::jkf::MoveFormat]) -> String {
        use crate::jkf::Color;

        moves
            .iter()
            .map(|mf| {
                let mut s = match (mf.move_, mf.special) {
                    (Some(m), _) => {
                        let mark = if m.color == Color::Black {
                            '▲'
                        } else {
                            '△'
                        };
                        format!("{mark}{}{}", m.to.x, m.to.y)
                    }
                    (None, Some(special)) => format!("{special:?}").replace("Special", ""),
                    (None, None) => String::from("?"),
                };
                for fork in mf.forks.iter().flatten() {
                    s += &format!("({})", tree(fork));
                }
                s
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn normalize_error_message() {
        // It read `Faield to normalize: …` (#44).
        let kif = "手合割：平手\n手数----指手---------消費時間--\n   1 ３四歩(33)\n";
        let err = parse_kif_str(kif).expect_err("Black cannot move White's pawn");
        assert!(matches!(err, ParseError::Normalize(_)), "{err:?}");
        assert!(
            err.to_string().starts_with("Failed to normalize: "),
            "{err}"
        );
    }

    #[test]
    fn jkf_with_empty_moves() {
        // The JKF schema puts no lower bound on `moves`, so `[]` is valid input
        // and must not panic. It is left as-is, not padded with a lead-in entry.
        let jkf = parse_jkf_str(r#"{"header":{},"moves":[]}"#).expect("should parse");
        assert!(jkf.moves.is_empty());

        // The converters make the same `moves[0]` / `moves[1..]` assumption.
        use crate::converter::{ToCsa, ToKi2, ToKif};
        assert_eq!(jkf.to_csa_owned(), "V2.2\nPI\n+\n");
        assert_eq!(jkf.to_kif_owned(), "手数----指手---------消費時間--\n");
        assert_eq!(jkf.to_ki2_owned(), "\n");
    }

    #[test]
    fn kif_fork_beyond_main_line() {
        // The ply in a `変化` header is taken from the file, so it can name a ply the
        // line it attaches to does not have. That must be a parse error, not a panic.
        let kif = "手合割：平手\n手数----指手---------消費時間--\n   1 ７六歩(77)\n\n変化：5手\n   5 ８四歩(83)\n";
        assert!(parse_kif_str(kif).is_err());

        // A fork that does name an existing ply still works.
        let kif = "手合割：平手\n手数----指手---------消費時間--\n   1 ７六歩(77)\n\n変化：1手\n   1 ２六歩(27)\n";
        let jkf = parse_kif_str(kif).expect("should parse");
        assert_eq!(jkf.moves.len(), 2);
        assert_eq!(jkf.moves[1].forks.as_ref().map(Vec::len), Some(1));

        // Ply 0 is the initial position, which no move replaces. A fork numbered 0 went
        // into `moves[0]`, where `normalize` does not look, so a move no position allows
        // was read, and then left out by the writers without a word.
        let kif = "手合割：平手\n手数----指手---------消費時間--\n   1 ７六歩(77)\n\n変化：0手\n   0 ９九飛(28)\n";
        let err = parse_kif_str(kif).expect_err("a fork at ply 0");
        assert!(matches!(err, ParseError::Kif(_)), "{err:?}");
    }

    #[test]
    fn kif_fork_comments_before_the_first_move() {
        // A fork has no `moves[0]`, so a comment or a bookmark between a 変化 header and
        // the block's first move has nowhere to go in JKF. The comment was rejected, as
        // KI2 rejects it; the bookmark was dropped without a word, and is rejected too.
        let head = "手合割：平手\n手数----指手---------消費時間--\n   1 ７六歩(77)\n   2 ３四歩(33)\n\n変化：2手\n";
        for line in ["*コメント", "&しおり"] {
            let kif = format!("{head}{line}\n   2 ８四歩(83)\n");
            let err = parse_kif_str(&kif).expect_err(line);
            assert!(matches!(err, ParseError::Kif(_)), "{line}: {err:?}");
        }
        // After a move, a comment and a bookmark are that move's, in a block as in the
        // main line, past a blank line too.
        let kif = format!("{head}   2 ８四歩(83)\n*コメント\n&しおり\n\n&しおり2\n");
        let jkf = parse_kif_str(&kif).unwrap_or_else(|e| panic!("{e}"));
        let fork = &jkf.moves[2].forks.as_ref().expect("a fork at ply 2")[0];
        let comments = ["コメント", "&しおり", "&しおり2"]
            .map(String::from)
            .to_vec();
        assert_eq!(fork[0].comments, Some(comments));
    }

    #[test]
    fn kif_handicap_presets_round_trip() {
        use crate::converter::{ToCsa, ToKif};

        // Every 手合割 the parser accepts must survive parse -> convert -> parse.
        // 三枚落ち, 五枚落ち, 左五枚落ち, 左七枚落ち and 右七枚落ち used to panic.
        #[rustfmt::skip]
        let cases = [
            ("平手", "PI"),
            ("香落ち", "PI11KY"),
            ("右香落ち", "PI91KY"),
            ("角落ち", "PI22KA"),
            ("飛車落ち", "PI82HI"),
            ("飛香落ち", "PI82HI11KY"),
            ("二枚落ち", "PI82HI22KA"),
            ("三枚落ち", "PI82HI22KA11KY"),
            ("四枚落ち", "PI82HI22KA91KY11KY"),
            ("五枚落ち", "PI82HI22KA91KY11KY81KE"),
            ("左五枚落ち", "PI82HI22KA91KY11KY21KE"),
            ("六枚落ち", "PI82HI22KA91KY11KY81KE21KE"),
            ("左七枚落ち", "PI82HI22KA91KY11KY81KE21KE31GI"),
            ("右七枚落ち", "PI82HI22KA91KY11KY81KE21KE71GI"),
            ("八枚落ち", "PI82HI22KA91KY11KY81KE21KE71GI31GI"),
            ("十枚落ち", "PI82HI22KA91KY11KY81KE21KE71GI31GI61KI41KI"),
        ];
        for (name, pi) in cases {
            let kif = format!("手合割：{name}\n手数----指手---------消費時間--\n");
            let jkf = parse_kif_str(&kif).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(jkf.to_kif_owned(), kif, "{name}");
            assert!(jkf.to_csa_owned().contains(&format!("\n{pi}\n")), "{name}");
            // The same layout arriving as board data has to come back as the same preset.
            // KY_R and the five presets above that used to panic stayed `PresetOther`, so
            // `csa2kif` wrote a diagram where `kif2kif` wrote the name.
            let turn = if name == "平手" { '+' } else { '-' };
            let csa = parse_csa_str(&format!("V2.2\n{pi}\n{turn}\n"))
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(csa.initial, jkf.initial, "{name}");
            assert_eq!(parse_kif_str(&jkf.to_kif_owned()).ok(), Some(jkf), "{name}");
        }
    }

    #[test]
    fn csa_square_off_the_board() {
        // `csa::Square` is two bare digits with no range check. File 0 with a non-zero
        // rank is not the "in hand" encoding, and used to underflow a board index.
        assert!(parse_csa_str("V2.2\nP+01FU\nP-51OU\n+\n").is_err());
        assert!(parse_csa_str("V2.2\nP+90FU\nP-51OU\n+\n").is_err());
        // `PI` with an off-board drop square.
        assert!(parse_csa_str("V2.2\nPI09KY\n+\n").is_err());
        // `(0, 0)` is the legal "in hand" encoding and must still be accepted.
        let jkf = parse_csa_str("V2.2\nP+55FU\nP-51OU\nP+59OU\nP+00FU\n+\n").expect("in hand");
        let data = jkf.initial.and_then(|i| i.data).expect("initial data");
        assert_eq!(data.hands[0].FU, 1);
    }

    #[test]
    fn csa_hand_holds_only_hand_pieces() {
        use crate::jkf::{Hand, Initial};

        // A king or a promoted piece cannot be in hand, and `P+00OU` or `P+00TO` reached
        // `Hand::increment`'s `unreachable!()` from `parse_csa_str`.
        for piece in ["OU", "TO", "RY"] {
            let csa = format!("V2.2\nP-51OU\nP+59OU\nP+00{piece}\n+\n");
            let err = parse_csa_str(&csa).expect_err(&csa);
            assert!(matches!(err, ParseError::CsaConvert(_)), "{csa}: {err:?}");
        }
        // `AL` still gives the rest of the pieces.
        let jkf = parse_csa_str("V2.2\nP-51OU\nP+59OU\nP+00AL\n+\n").expect("should parse");
        let data = jkf.initial.and_then(|i| i.data).expect("initial data");
        assert_eq!(data.hands[0].FU, 18);
        // The conversion from the csa crate's position cannot fail, so it leaves such a
        // piece out instead.
        for piece in ["OU", "TO", "RY"] {
            let csa = format!("V2.2\nP-51OU\nP+59OU\nP+00{piece}\nP+00FU\n+\n");
            let record = csa::parse_csa(&csa).expect("reads");
            let hands = Initial::from(record.start_pos).data.map(|data| data.hands);
            let fu = Hand {
                FU: 1,
                ..Default::default()
            };
            assert_eq!(hands, Some([fu, Hand::default()]), "{csa}");
        }
    }

    #[test]
    fn csa_position_from_every_description() {
        use crate::jkf::Hand;

        // CSA puts pieces with `P+`/`P-` lines on top of a `PI` or `P1`..`P9` board, but
        // only one of the three was read: with a grid the placements were dropped, and
        // with `PI` the whole layout was replaced by them. Here 平手 with White's rook
        // moved to 5五, with `PI` and with a grid.
        let initial = |csa: &str| {
            let jkf = parse_csa_str(csa).unwrap_or_else(|e| panic!("{csa}: {e}"));
            jkf.initial.expect("initial")
        };
        let grid = [
            "P1-KY-KE-GI-KI-OU-KI-GI-KE-KY",
            "P2 *  *  *  *  *  *  * -KA * ",
            "P3-FU-FU-FU-FU-FU-FU-FU-FU-FU",
            "P4 *  *  *  *  *  *  *  *  * ",
            "P5 *  *  *  * -HI *  *  *  * ",
            "P6 *  *  *  *  *  *  *  *  * ",
            "P7+FU+FU+FU+FU+FU+FU+FU+FU+FU",
            "P8 * +KA *  *  *  *  * +HI * ",
            "P9+KY+KE+GI+KI+OU+KI+GI+KE+KY",
        ];
        let moved = initial(&format!("V2.2\n{}\n-\n", grid.join("\n")));
        assert_eq!(initial("V2.2\nPI82HI\nP-55HI\n-\n"), moved);
        let without = grid.map(|row| row.replacen("-HI", " * ", 1)).join("\n");
        assert_eq!(initial(&format!("V2.2\n{without}\nP-55HI\n-\n")), moved);
        // And `AL` gives out what is left after them.
        let kings = "P1 *  *  *  * -OU *  *  *  * \nP2 *  *  *  *  *  *  *  *  * \nP3 *  *  *  *  *  *  *  *  * \nP4 *  *  *  *  *  *  *  *  * \nP5 *  *  *  *  *  *  *  *  * \nP6 *  *  *  *  *  *  *  *  * \nP7 *  *  *  *  *  *  *  *  * \nP8 *  *  *  *  *  *  *  *  * \nP9 *  *  *  * +OU *  *  *  * ";
        let data = initial(&format!("V2.2\n{kings}\nP+55KA\nP-00AL\n+\n"))
            .data
            .expect("data");
        assert_eq!(data.board[4][4].kind, Some(crate::jkf::Kind::KA));
        assert_eq!(
            data.hands[1],
            Hand {
                FU: 18,
                KY: 4,
                KE: 4,
                GI: 4,
                KI: 4,
                KA: 1,
                HI: 2
            }
        );
    }

    #[test]
    fn csa_al_gives_the_rest() {
        use crate::jkf::Hand;

        // `AL` gives one side every piece that is neither on the board nor in the other
        // hand. The other hand was not taken off, so the usual tsume-shogi layout, one
        // side's hand listed and `AL` for the other, read with too many pieces.
        let hands = |csa: &str| {
            let jkf = parse_csa_str(csa).unwrap_or_else(|e| panic!("{csa}: {e}"));
            jkf.initial.and_then(|i| i.data).expect("data").hands
        };
        let [black, white] = hands("V2.2\nP-51OU\nP+59OU\nP+00KI\nP-00AL\n+\n");
        assert_eq!(
            (black.KI, white),
            (
                1,
                Hand {
                    FU: 18,
                    KY: 4,
                    KE: 4,
                    GI: 4,
                    KI: 3,
                    KA: 2,
                    HI: 2
                }
            )
        );
        // json-kifu-format's own example of it.
        let [_, white] = hands("V2.2\nP+23TO\nP-11OU21KE\nP+00KI\nP-00AL\n+\n");
        assert_eq!(
            white,
            Hand {
                FU: 17,
                KY: 4,
                KE: 3,
                GI: 4,
                KI: 3,
                KA: 2,
                HI: 2
            }
        );
        // A piece listed after `AL` is not counted twice either.
        let [black, _] = hands("V2.2\nP-51OU\nP+59OU\nP+00AL\nP+00FU\n+\n");
        assert_eq!(black.FU, 18);
    }

    #[test]
    fn csa_impossible_positions_are_errors() {
        // `AL` stands for pieces in hand, and only once: on a board square it left a
        // square with a colour and no piece, and a second one gave out a second set. A
        // `PI` square names the piece it takes away, which was not checked: `PI82KA`
        // read as 飛車落ち, and `PI59KI` took Black's king.
        let kings_al = "P1 *  *  *  * -OU *  *  *  * \nP2 *  *  *  *  *  *  *  *  * \nP3 *  *  *  *  *  *  *  *  * \nP4 *  *  *  *  *  *  *  *  * \nP5 *  *  *  * +AL *  *  *  * \nP6 *  *  *  *  *  *  *  *  * \nP7 *  *  *  *  *  *  *  *  * \nP8 *  *  *  *  *  *  *  *  * \nP9 *  *  *  * +OU *  *  *  * ";
        for csa in [
            String::from("V2.2\nP-51OU\nP+59OU\nP+55AL\n+\n"),
            format!("V2.2\n{kings_al}\n+\n"),
            String::from("V2.2\nP-51OU\nP+59OU\nP+00AL\nP-00AL\n+\n"),
            String::from("V2.2\nPI82KA\n-\n"),
            String::from("V2.2\nPI59KI\n+\n"),
        ] {
            let err = parse_csa_str(&csa).expect_err(&csa);
            assert!(matches!(err, ParseError::CsaConvert(_)), "{csa}: {err:?}");
        }
        assert!(parse_csa_str("V2.2\nPI82HI22KA\n-\n").is_ok());
    }

    #[test]
    fn long_thinks_do_not_overflow_the_totals() {
        use crate::jkf::TimeFormat;

        // The totals were added up field by field in `u8`, so the minutes of a total and
        // of a think overflowed once they came to more than 255 together: a panic in a
        // debug build and a wrong total in a release one. A think of 197 minutes on a
        // total of 59 minutes does it, and two-day title matches have such thinks. The
        // seconds did the same.
        let head = "手合割：平手\n手数----指手---------消費時間--\n";
        for (thinks, total) in [
            (["(59:00/00:59:00)", "(197:00/04:16:00)"], (4, 16, 0)),
            (["( 0:59/00:00:59)", "( 0:197/00:04:16)"], (0, 4, 16)),
        ] {
            let kif = format!(
                "{head}   1 ７六歩(77)   {}\n   2 ３四歩(33)   ( 0:01/00:00:01)\n   3 ２六歩(27)   {}\n",
                thinks[0], thinks[1]
            );
            let jkf = parse_kif_str(&kif).unwrap_or_else(|e| panic!("{e}"));
            let (h, m, s) = total;
            let total = jkf.moves[3].time.map(|t| t.total);
            assert_eq!(total, Some(TimeFormat { h: Some(h), m, s }), "{kif}");
        }

        // The hours did the same past 255, in a total or in a single CSA `T`. A normalized
        // `TimeFormat`, with minutes and seconds under 60, holds at most 255:59:59, and
        // that is what they now come to.
        let max = TimeFormat {
            h: Some(255),
            m: 59,
            s: 59,
        };
        let csa = "V2.2\nPI\n+\n+7776FU\nT918000\n-3334FU\nT1\n+2726FU\nT7200\n";
        let jkf = parse_csa_str(csa).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(jkf.moves[3].time.map(|t| t.total), Some(max));
        let jkf =
            parse_csa_str("V2.2\nPI\n+\n+7776FU\nT921600\n").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(jkf.moves[1].time.map(|t| t.now), Some(max));
    }

    #[test]
    fn off_board_move_square_is_not_a_drop() {
        // `normalize_move` used to fall back to `from: None` for any from-square it could
        // not convert, so an off-board origin was read as a drop of the named piece.
        for csa in ["V2.2\nPI\n+\n+0576FU\n", "V2.2\nPI\n+\n+7770FU\n"] {
            let err = parse_csa_str(csa).expect_err(csa);
            assert!(matches!(err, ParseError::CsaConvert(_)), "{err:?}");
        }
        // With that piece in hand the made-up drop was a legal move, and the record was
        // accepted with a move it does not contain.
        let csa = "V2.2\nP+59OU\nP-51OU\nP+00FU\n+\n+0576FU\n";
        let err = parse_csa_str(csa).expect_err("off-board origin");
        assert!(matches!(err, ParseError::CsaConvert(_)), "{err:?}");
        // `00` is the from-square of a real drop, and still reads as one.
        let csa = "V2.2\nP+59OU\nP-51OU\nP+00FU\n+\n+0076FU\n";
        let jkf = parse_csa_str(csa).expect("should parse");
        assert_eq!(jkf.moves[1].move_.map(|m| m.from), Some(None));

        // KIF's `(90)` took the same path.
        let kif = "手合割：その他\n後手の持駒：なし\n  ９ ８ ７ ６ ５ ４ ３ ２ １\n+---------------------------+\n| ・ ・ ・ ・v玉 ・ ・ ・ ・|一\n| ・ ・ ・ ・ ・ ・ ・ ・ ・|二\n| ・ ・ ・ ・ ・ ・ ・ ・ ・|三\n| ・ ・ ・ ・ ・ ・ ・ ・ ・|四\n| ・ ・ ・ ・ ・ ・ ・ ・ ・|五\n| ・ ・ ・ ・ ・ ・ ・ ・ ・|六\n| ・ ・ ・ ・ ・ ・ ・ ・ ・|七\n| ・ ・ ・ ・ ・ ・ ・ ・ ・|八\n| ・ ・ ・ ・ 玉 ・ ・ ・ ・|九\n+---------------------------+\n先手の持駒：歩\n手数----指手---------消費時間--\n   1 ７六歩(90)\n";
        let err = parse_kif_str(kif).expect_err("off-board origin");
        assert!(matches!(err, ParseError::Normalize(_)), "{err:?}");
        // `(00)` is not a square either, but it read as the marker `打` is read as.
        for from in ["(00)", "(0)"] {
            let kif = kif.replace("(90)", from);
            let err = parse_kif_str(&kif).expect_err(from);
            assert!(matches!(err, ParseError::Kif(_)), "{from}: {err:?}");
        }
        let kif = kif.replace("７六歩(90)", "７六歩打");
        assert!(parse_kif_str(&kif).is_ok());
    }

    #[test]
    fn move_entry_with_neither_move_nor_special() {
        use crate::converter::{ToCsa, ToKi2, ToKif};
        use crate::jkf::{Initial, Preset};
        use shogi_core::ToUsi;

        // Every field of `MoveFormat` is optional, so `{}` deserializes, and
        // `normalize_moves` stopped at one without a word. The KIF and CSA writers then
        // hit `unreachable!()` on it, while KI2 quietly wrote nothing for it.
        let p76 = r#"{"color":0,"from":{"x":7,"y":7},"to":{"x":7,"y":6},"piece":"FU"}"#;
        let p34 = r#"{"color":1,"from":{"x":3,"y":3},"to":{"x":3,"y":4},"piece":"FU"}"#;
        let record = |moves: &str| format!(r#"{{"header":{{}},"moves":[{{}},{moves}]}}"#);
        for json in [
            record("{}"),
            // after a special, which `normalize_moves` does not replay
            record(&format!(r#"{{"move":{p76}}},{{"special":"TORYO"}},{{}}"#)),
            // inside a fork
            record(&format!(r#"{{"move":{p76},"forks":[[{{}}]]}}"#)),
        ] {
            let err = parse_jkf_str(&json).expect_err(&json);
            assert!(matches!(err, ParseError::Normalize(_)), "{json}: {err:?}");
        }

        // A value that never went through `normalize` must not panic a writer either: the
        // entry is left out, as if it were not there.
        let json = record(&format!(r#"{{"move":{p76}}},{{}},{{"move":{p34}}}"#));
        let with = serde_json::from_str::<JsonKifuFormat>(&json).expect("deserializes");
        let mut without = with.clone();
        without.moves.remove(2);
        assert_eq!(with.to_kif_owned(), without.to_kif_owned());
        assert_eq!(with.to_csa_owned(), without.to_csa_owned());
        assert_eq!(with.to_ki2_owned(), without.to_ki2_owned());
        assert_eq!(with.to_usi_owned(), "startpos moves 7g7f 3c3d");

        // An entry with both a move and a special is a move to `normalize`, which replays
        // it and goes on, and to the KIF and CSA writers, which leave the special out. The
        // KI2 writer ended the line there, with no `まで…` line, and dropped what came
        // after it; it writes the move and goes on now, as they do.
        let json = record(&format!(
            r#"{{"move":{p76},"special":"TORYO"}},{{"move":{p34},"forks":[[{{"special":"CHUDAN"}}]]}}"#
        ));
        let jkf = parse_jkf_str(&json).expect("should parse");
        assert_eq!(
            jkf.to_ki2_owned(),
            "▲７六歩 △３四歩\n\n変化：2手\nまで1手で中断\n"
        );
        let read = parse_ki2_str(&jkf.to_ki2_owned()).expect("should parse");
        assert_eq!(tree(&read.moves[1..]), "▲76 △34(Chudan)");

        // `PresetOther` with no board has no position to write, in CSA or in USI.
        let jkf = JsonKifuFormat {
            initial: Some(Initial {
                preset: Preset::PresetOther,
                data: None,
            }),
            ..Default::default()
        };
        assert_eq!(jkf.to_csa_owned(), "V2.2\n");
        assert_eq!(jkf.to_usi_owned(), "");
    }

    #[test]
    fn moves_after_a_special_are_not_played() {
        use shogi_core::ToUsi;

        // `normalize` stops at the first special and does not check what follows it, but
        // `Position::try_from` went on playing those moves, so a record the parser had
        // accepted made `to_usi` panic.
        let kif = "手合割：平手\n手数----指手---------消費時間--\n   1 ７六歩(77)\n   2 投了\n   3 ７六歩(77)\n";
        let jkf = parse_kif_str(kif).expect("should parse");
        assert_eq!(jkf.to_usi_owned(), "startpos moves 7g7f");

        // `moves[0]` is the initial position's comment slot, which `normalize` and the
        // writers skip, but `Position::try_from` played a move there. It now skips the
        // slot, and stopping at the first special must not stop at one there either.
        let p76 = r#"{"color":0,"from":{"x":7,"y":7},"to":{"x":7,"y":6},"piece":"FU"}"#;
        let p26 = r#"{"color":0,"from":{"x":2,"y":7},"to":{"x":2,"y":6},"piece":"FU"}"#;
        for first in [
            String::from(r#"{"special":"TORYO"}"#),
            format!(r#"{{"move":{p76}}}"#),
        ] {
            let json = format!(r#"{{"header":{{}},"moves":[{first},{{"move":{p26}}}]}}"#);
            let jkf = parse_jkf_str(&json).expect("should parse");
            assert_eq!(jkf.to_usi_owned(), "startpos moves 2g2f", "{first}");
        }

        // A drop after a special kept the `(0, 0)` mark the parsers give one, since
        // `normalize` does not replay it, and the KIF writer wrote the mark as `(00)`,
        // which is no square. `normalize` takes the mark off such a drop now too, and the
        // writer still writes one left on a value built by hand as `打`.
        use crate::converter::ToKif;
        let kif = "手合割：平手\n手数----指手---------消費時間--\n   1 ７六歩(77)\n   2 ３四歩(33)\n   3 中断\n   4 ５五角打\n";
        let mut jkf = parse_kif_str(kif).expect("should parse");
        assert_eq!(jkf.to_kif_owned(), kif);
        let mmf = jkf.moves[4].move_.as_mut().expect("a move");
        assert_eq!(mmf.from, None);
        mmf.from = Some(crate::jkf::PlaceFormat { x: 0, y: 0 });
        assert_eq!(jkf.to_kif_owned(), kif);
        let csa = "V2.2\nPI\n+\n+7776FU\n-3334FU\n%CHUDAN\n+0055KA\n";
        let written = parse_csa_str(csa).expect("should parse").to_kif_owned();
        assert!(written.ends_with("   3 中断\n   4 ５五角打\n"), "{written}");
        assert!(parse_kif_str(&written).is_ok(), "{written}");

        // KI2 cannot write what follows a special, and wrote such a move as played: the
        // drop read back as a bishop move from 8八, or as a second move in a row by White,
        // which is an error.
        use crate::converter::ToKi2;
        for jkf in [parse_kif_str(kif), parse_csa_str(csa)] {
            let jkf = jkf.expect("should parse");
            let ki2 = jkf.to_ki2_owned();
            let back = parse_ki2_str(&ki2).unwrap_or_else(|e| panic!("{ki2}: {e}"));
            assert_eq!(back.to_usi_owned(), jkf.to_usi_owned(), "{ki2}");
        }
    }

    #[test]
    fn kif_moves_after_a_special() {
        use crate::converter::{ToCsa, ToKif};
        use crate::jkf::{Color, MoveFormat, MoveSpecial, PlaceFormat};

        // A special takes a ply number of its own but no turn, and the KIF reader coloured
        // each move by the parity of its number, so a move after one read back as the
        // other side's (#42). Two specials in a row cancelled out. A fork counts the
        // specials of the line it leaves, up to its ply, as json-kifu-format does.
        let head = "手合割：平手\n手数----指手---------消費時間--\n";
        for (moves, expected) in [
            ("   1 投了\n   2 ７六歩(77)\n", "Toryo ▲76"),
            ("   1 投了\n   2 中断\n   3 ７六歩(77)\n", "Toryo Chudan ▲76"),
            (
                "   1 ７六歩(77)\n   2 投了\n   3 中断\n   4 ３四歩(33)\n",
                "▲76 Toryo Chudan △34",
            ),
            // A fork of an entry after a special.
            (
                "   1 ７六歩(77)\n   2 ３四歩(33)\n   3 中断\n   4 ２六歩(27)\n   5 ８四歩(83)\n\n変化：4手\n   4 ５六歩(57)\n   5 ５四歩(53)\n",
                "▲76 △34 Chudan ▲26(▲56 △54) △84",
            ),
            // A fork of a special after a special counts the one before it only.
            (
                "   1 ７六歩(77)\n   2 中断\n   3 投了\n\n変化：3手\n   3 ３四歩(33)\n",
                "▲76 Chudan Toryo(△34)",
            ),
        ] {
            let kif = format!("{head}{moves}");
            let jkf = parse_kif_str(&kif).unwrap_or_else(|e| panic!("{kif}: {e}"));
            assert_eq!(tree(&jkf.moves[1..]), expected, "{kif}");
            assert_eq!(jkf.to_kif_owned(), kif);
        }

        // 上手 moves first in a handicap game, and a special at ply 1 takes no turn either.
        for (kif, expected) in [
            (
                "手合割：香落ち\n手数----指手---------消費時間--\n   1 ５四歩(53)\n   2 中断\n   3 ７六歩(77)\n",
                "△54 Chudan ▲76",
            ),
            (
                "手合割：香落ち\n手数----指手---------消費時間--\n   1 中断\n   2 ５四歩(53)\n",
                "Chudan △54",
            ),
        ] {
            let jkf = parse_kif_str(kif).unwrap_or_else(|e| panic!("{kif}: {e}"));
            assert_eq!(tree(&jkf.moves[1..]), expected, "{kif}");
            assert_eq!(jkf.to_kif_owned(), kif);
        }

        // The issue's records. A CSA move after `%CHUDAN` came back from KIF as the other
        // side's, and a JKF move after a special as well.
        let csa = "V2.2\nPI\n+\n+7776FU\n-3334FU\n%CHUDAN\n+0055KA\n";
        let kif = parse_csa_str(csa).expect("should parse").to_kif_owned();
        assert!(kif.ends_with("   3 中断\n   4 ５五角打\n"), "{kif}");
        let jkf = parse_kif_str(&kif).unwrap_or_else(|e| panic!("{kif}: {e}"));
        assert_eq!(tree(&jkf.moves[1..]), "▲76 △34 Chudan ▲55");
        assert!(jkf.to_csa_owned().ends_with("%CHUDAN\n+0055KA\n"));
        let p76 = r#"{"color":0,"from":{"x":7,"y":7},"to":{"x":7,"y":6},"piece":"FU"}"#;
        let json =
            format!(r#"{{"header":{{}},"moves":[{{}},{{"special":"TORYO"}},{{"move":{p76}}}]}}"#);
        let kif = parse_jkf_str(&json).expect("should parse").to_kif_owned();
        assert!(kif.ends_with("   1 投了\n   2 ７六歩(77)\n"), "{kif}");
        let jkf = parse_kif_str(&kif).unwrap_or_else(|e| panic!("{kif}: {e}"));
        assert_eq!(tree(&jkf.moves[1..]), "Toryo ▲76");

        // 反則勝ち is a win for the side to move, which a special does not change: here
        // White, on Black's foul. The KIF writer went by the parity too, and wrote it as
        // 反則負け.
        let kif = format!("{head}   1 ７六歩(77)\n   2 中断\n   3 反則勝ち\n");
        let jkf = parse_kif_str(&kif).unwrap_or_else(|e| panic!("{kif}: {e}"));
        assert_eq!(
            jkf.moves[3].special,
            Some(MoveSpecial::SpecialIllegalActionBlack)
        );
        assert_eq!(jkf.to_kif_owned(), kif);

        // A drop after a special kept the `(0, 0)` mark the parsers give one, which
        // `normalize` takes off only the moves it replays, and JKF written from it had the
        // mark for a from-square. It comes off the moves after a special now, in forks
        // within forks too.
        let kif = format!(
            "{head}   1 ７六歩(77)\n   2 ３四歩(33)\n   3 ２二角成(88)\n   4 同　銀(31)\n   5 中断\n   6 ５五角打\n\n変化：6手\n   6 ４五角打\n   7 ８四歩(83)\n\n変化：7手\n   7 ５五角打\n"
        );
        let jkf = parse_kif_str(&kif).unwrap_or_else(|e| panic!("{kif}: {e}"));
        assert_eq!(
            tree(&jkf.moves[1..]),
            "▲76 △34 ▲22 △22 Chudan ▲55(▲45 △84(△55))"
        );
        assert_eq!(jkf.to_kif_owned(), kif);
        fn marks(moves: &[MoveFormat]) -> usize {
            moves
                .iter()
                .map(|mf| {
                    let mark = mf
                        .move_
                        .is_some_and(|mmf| mmf.from == Some(PlaceFormat { x: 0, y: 0 }));
                    usize::from(mark) + mf.forks.iter().flatten().map(|f| marks(f)).sum::<usize>()
                })
                .sum()
        }
        assert_eq!(marks(&jkf.moves), 0);
        let jkf = parse_csa_str(csa).expect("should parse");
        assert_eq!(marks(&jkf.moves), 0);
        assert_eq!(jkf.moves[4].move_.map(|mmf| mmf.color), Some(Color::Black));
        let json = serde_json::to_string(&jkf).expect("serializes");
        assert!(!json.contains(r#""from":{"x":0"#), "{json}");
    }

    #[test]
    fn writers_leave_out_empty_forks() {
        use crate::converter::{ToKi2, ToKif};

        // An empty fork has no ply to write, and the KIF writer wrote a bare `変化` header
        // for it. A second one could not be read back. The KI2 writer, which writes forks
        // too now, leaves them out as well: a bare header does not read back as KI2
        // either.
        let p76 = r#"{"color":0,"from":{"x":7,"y":7},"to":{"x":7,"y":6},"piece":"FU"}"#;
        let p34 = r#"{"color":1,"from":{"x":3,"y":3},"to":{"x":3,"y":4},"piece":"FU"}"#;
        let json = format!(
            r#"{{"header":{{}},"moves":[{{}},{{"move":{p76},"forks":[[],[]]}},{{"move":{p34}}}]}}"#
        );
        let jkf = parse_jkf_str(&json).expect("should parse");
        let kif = jkf.to_kif_owned();
        assert!(!kif.contains("変化"), "{kif}");
        let reparsed = parse_kif_str(&kif).unwrap_or_else(|e| panic!("{kif}: {e}"));
        assert_eq!(reparsed.moves.len(), 3);
        let ki2 = jkf.to_ki2_owned();
        assert_eq!(ki2, "▲７六歩 △３四歩\n");
        let reparsed = parse_ki2_str(&ki2).unwrap_or_else(|e| panic!("{ki2}: {e}"));
        assert_eq!(reparsed.moves.len(), 3);
    }

    #[test]
    fn ki2_disambiguated_promotion() {
        use crate::converter::ToKi2;
        use crate::jkf::{PlaceFormat, Relative};

        // Black silvers on 2四 and 4四 both reach 3三, inside the promotion zone, so the
        // move needs a disambiguator and 成/不成 at once. The parser wanted 成/不成 first,
        // the reverse of the official order its own writer uses: `▲３三銀左` was read,
        // its promotion came back as 不成, and the rest of the game was dropped.
        let board = "手合割：その他\n後手の持駒：なし\n  ９ ８ ７ ６ ５ ４ ３ ２ １\n+---------------------------+\n| ・ ・ ・ ・v玉 ・ ・ ・ ・|一\n| ・ ・ ・ ・ ・ ・ ・ ・ ・|二\n| ・ ・ ・ ・ ・ ・ ・ ・ ・|三\n| ・ ・ ・ ・ ・ 銀 ・ 銀 ・|四\n| ・ ・ ・ ・ ・ ・ ・ ・ ・|五\n| ・ ・ ・ ・ ・ ・ ・ ・ ・|六\n| ・ ・ ・ ・ ・ ・ ・ ・ ・|七\n| ・ ・ ・ ・ ・ ・ ・ ・ ・|八\n| ・ ・ ・ ・ 玉 ・ ・ ・ ・|九\n+---------------------------+\n先手の持駒：なし\n";
        for (mv, from, promote, relative) in [
            ("▲３三銀左成", (4, 4), true, Relative::L),
            ("▲３三銀右成", (2, 4), true, Relative::R),
            ("▲３三銀左不成", (4, 4), false, Relative::L),
        ] {
            let ki2 = format!("{board}{mv} △５二玉\n");
            let jkf = parse_ki2_str(&ki2).unwrap_or_else(|e| panic!("{mv}: {e}"));
            assert_eq!(jkf.moves.len(), 3, "{mv}");
            let m = jkf.moves[1].move_.expect("move");
            assert_eq!(
                (m.from, m.promote, m.relative),
                (
                    Some(PlaceFormat {
                        x: from.0,
                        y: from.1
                    }),
                    Some(promote),
                    Some(relative)
                ),
                "{mv}"
            );
            // The writer spells it the same way, and that reads back.
            let written = jkf.to_ki2_owned();
            assert!(written.contains(mv), "{mv}: {written}");
            assert_eq!(parse_ki2_str(&written).ok(), Some(jkf), "{mv}");
        }

        // From KIF the disambiguator is worked out from the position, and that stopped at
        // the trailing 成: the KI2 writer got no disambiguator and wrote `▲３三銀成`,
        // which cannot be read back.
        let kif =
            format!("{board}手数----指手---------消費時間--\n   1 ３三銀成(44)\n   2 ５二玉(51)\n");
        let jkf = parse_kif_str(&kif).expect("should parse");
        let written = jkf.to_ki2_owned();
        assert!(written.contains("▲３三銀左成"), "{written}");
        assert_eq!(parse_ki2_str(&written).ok(), Some(jkf));
    }

    #[test]
    fn kif_unread_input_is_an_error() {
        // `parse_kif_str` threw away whatever nom left unread, so a line no rule takes
        // ended the game there and the call still returned `Ok`. KIF has no word for
        // JKF's HIKIWAKE or MATTA, so these are not moves.
        let head =
            "手合割：平手\n手数----指手---------消費時間--\n   1 ７六歩(77)\n   2 ３四歩(33)\n";
        for line in ["   3 引き分け\n", "   3 待った\n", "   3 ２六歩(27\n"] {
            let kif = format!("{head}{line}   4 ８四歩(83)\n");
            let err = parse_kif_str(&kif).expect_err(line);
            assert!(matches!(err, ParseError::Kif(_)), "{line}: {err:?}");
        }
        // Trailing blank lines are not unread input, and neither is a last line with no
        // line ending, which used to be dropped.
        for tail in ["\n\n", "  \n", "まで2手で中断", "   3 ２六歩(27)"] {
            let kif = format!("{head}{tail}");
            let jkf = parse_kif_str(&kif).unwrap_or_else(|e| panic!("{tail:?}: {e}"));
            let moves = if tail.ends_with("(27)") { 4 } else { 3 };
            assert_eq!(jkf.moves.len(), moves, "{tail:?}");
        }
        // A `まで…` line closes the record: a line after it, a comment or a bookmark
        // included, is unread input.
        for line in ["終局", "*コメント", "&しおり"] {
            let kif = format!("{head}まで2手で中断\n{line}\n");
            let err = parse_kif_str(&kif).expect_err(line);
            assert!(matches!(err, ParseError::Kif(_)), "{line}: {err:?}");
        }
    }

    #[test]
    fn kif_blank_lines_and_comment_lines() {
        // A blank line was read as a line of its own with CRLF, and together with the next
        // line with LF. So with CRLF it took the one place for a line after the moves, and
        // a `まで…` after it was unread input; with LF, a move or comment after it was
        // lost. Blank lines now mean nothing in between the moves.
        let moves = [
            "手合割：平手",
            "手数----指手---------消費時間--",
            "   1 ７六歩(77)",
            "",
            "   2 ３四歩(33)",
            "",
            "*二手目",
            "   3 投了",
        ];
        // `#` lines are comments, and IS-SHOGI ends a record with one.
        for eol in ["\n", "\r\n"] {
            for tail in [
                &["", "まで2手で後手の勝ち"][..],
                &["まで2手で後手の勝ち", "#コメント"],
                &["", "", "まで2手で後手の勝ち", "", "#コメント", ""],
            ] {
                let kif = [&moves[..], tail, &[""]].concat().join(eol);
                let jkf = parse_kif_str(&kif).unwrap_or_else(|e| panic!("{kif:?}: {e}"));
                assert_eq!(jkf.moves.len(), 4, "{kif:?}");
                assert_eq!(
                    jkf.moves[2].comments,
                    Some(vec![String::from("二手目")]),
                    "{kif:?}"
                );
            }
        }
        // Even a record with no moves.
        let kif = "手合割：平手\n手数----指手---------消費時間--\n#--separator--\n";
        let jkf = parse_kif_str(kif).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(jkf.moves.len(), 1);

        // The same went for the lines before a 変化 block. With LF, a blank line after
        // the header took the fork's first move with it, and the rest of the fork moved
        // to the next ply; a comment past a blank line after `まで…` was dropped, where
        // CRLF rejected it.
        let head = "手合割：平手\n手数----指手---------消費時間--\n   1 ７六歩(77)\n   2 ３四歩(33)\n   3 ２六歩(27)\n";
        for eol in ["\n", "\r\n"] {
            let kif = format!("{head}\n変化：2手\n\n   2 ８四歩(83)\n   3 ２六歩(27)\n")
                .replace('\n', eol);
            let jkf = parse_kif_str(&kif).unwrap_or_else(|e| panic!("{kif:?}: {e}"));
            let forks = |i: usize| {
                jkf.moves[i]
                    .forks
                    .as_ref()
                    .map(|v| v.iter().map(Vec::len).collect::<Vec<_>>())
            };
            assert_eq!((forks(2), forks(3)), (Some(vec![2]), None), "{kif:?}");
            let kif = format!("{head}まで3手で中断\n\n*コメント\n変化：2手\n   2 ８四歩(83)\n")
                .replace('\n', eol);
            let err = parse_kif_str(&kif).expect_err(&kif);
            assert!(matches!(err, ParseError::Kif(_)), "{kif:?}: {err:?}");
        }

        // And where the 手数 header goes. With LF, a blank line there was read together
        // with the next line as the header, so a first move or an opening comment was
        // lost; with CRLF, a header after it was not read.
        for eol in ["\n", "\r\n"] {
            for (kif, comments) in [
                ("手合割：平手\n\n   1 ７六歩(77)\n", None),
                (
                    "手合割：平手\n\n*開始局面\n   1 ７六歩(77)\n",
                    Some(vec![String::from("開始局面")]),
                ),
                (
                    "手合割：平手\n\n手数----指手---------消費時間--\n   1 ７六歩(77)\n",
                    None,
                ),
                // The initial position's comments may follow a blank line or an indent too,
                // like any move's and as in KI2. They made the record an error.
                (
                    "手合割：平手\n手数----指手---------消費時間--\n\n*c1\n\n  *c2\n   1 ７六歩(77)\n",
                    Some(vec![String::from("c1"), String::from("c2")]),
                ),
            ] {
                let kif = kif.replace('\n', eol);
                let jkf = parse_kif_str(&kif).unwrap_or_else(|e| panic!("{kif:?}: {e}"));
                assert_eq!(jkf.moves.len(), 2, "{kif:?}");
                assert_eq!(jkf.moves[0].comments, comments, "{kif:?}");
            }
            // Past a blank line, only a 手数 header is taken there. With no header, the
            // line after the blank one was taken in its place and lost: the initial
            // position's bookmark, a first move indented with a tab, or a header line,
            // which a blank line among the header lines makes an error.
            for (kif, comments) in [
                (
                    "手合割：平手\n\n&しおり\n   1 ７六歩(77)\n",
                    Some(vec![String::from("&しおり")]),
                ),
                ("手合割：平手\n\n\t1 ７六歩(77)\n", None),
            ] {
                let kif = kif.replace('\n', eol);
                let jkf = parse_kif_str(&kif).unwrap_or_else(|e| panic!("{kif:?}: {e}"));
                assert_eq!(jkf.moves.len(), 2, "{kif:?}");
                assert_eq!(jkf.moves[0].comments, comments, "{kif:?}");
            }
            let kif = "先手：A\n\n手合割：香落ち\n   1 投了\n".replace('\n', eol);
            let err = parse_kif_str(&kif).expect_err(&kif);
            assert!(matches!(err, ParseError::Kif(_)), "{kif:?}: {err:?}");
        }
    }

    #[test]
    fn sealed_move() {
        use crate::converter::ToKif;
        use crate::jkf::MoveSpecial::SpecialChudan;

        // A record saved while the game is adjourned ends at the sealed move, and had no
        // rule. json-kifu-format reads 封じ手 as CHUDAN, and so does this, so the KIF
        // writer puts it back as 中断.
        let head =
            "手合割：平手\n手数----指手---------消費時間--\n   1 ７六歩(77)\n   2 ３四歩(33)\n";
        let jkf = parse_kif_str(&format!("{head}   3 封じ手\n")).expect("should parse");
        assert_eq!(jkf.moves[3].special, Some(SpecialChudan));
        assert_eq!(jkf.to_kif_owned(), format!("{head}   3 中断\n"));
    }

    #[test]
    fn kif_fouls_and_unsolved_mates() {
        use crate::converter::ToKif;
        use crate::jkf::MoveSpecial::*;

        // 不詰 and 反則勝ち had no rule, so a game ending in one lost that line, and would
        // now fail to parse. 反則勝ち is a win for the side to move on the other side's
        // foul; which side is to move follows from the ply, and 上手 (White) moves first
        // in a handicap game.
        let hirate = "手合割：平手\n手数----指手---------消費時間--\n   1 ７六歩(77)\n";
        let kyo = "手合割：香落ち\n手数----指手---------消費時間--\n   1 ５四歩(53)\n";
        for (kif, ply, special) in [
            (
                format!("{hirate}   2 ３四歩(33)\n   3 不詰\n"),
                3,
                SpecialFuzumi,
            ),
            (
                format!("{hirate}   2 反則勝ち\n"),
                2,
                SpecialIllegalActionBlack,
            ),
            (
                format!("{hirate}   2 ３四歩(33)\n   3 反則勝ち\n"),
                3,
                SpecialIllegalActionWhite,
            ),
            (
                format!("{kyo}   2 反則勝ち\n"),
                2,
                SpecialIllegalActionWhite,
            ),
            (
                format!("{kyo}   2 ７六歩(77)\n   3 反則勝ち\n"),
                3,
                SpecialIllegalActionBlack,
            ),
            // A record that opens with one. `normalize` tells KIF's colours apart by the
            // move at ply 1, and there is none, so the handicap's sign was left as if
            // Black moved first.
            (
                String::from("手合割：平手\n手数----指手---------消費時間--\n   1 反則勝ち\n"),
                1,
                SpecialIllegalActionWhite,
            ),
            (
                String::from("手合割：香落ち\n手数----指手---------消費時間--\n   1 反則勝ち\n"),
                1,
                SpecialIllegalActionBlack,
            ),
        ] {
            let jkf = parse_kif_str(&kif).unwrap_or_else(|e| panic!("{kif}: {e}"));
            assert_eq!(jkf.moves.len(), ply + 1, "{kif}");
            assert_eq!(jkf.moves[ply].special, Some(special), "{kif}");
            // The writer puts the same word back.
            assert_eq!(jkf.to_kif_owned(), kif);
        }
        // The forks at that ply were left with those colours too, and their first move
        // was rejected as the wrong side's.
        let kif = "手合割：香落ち\n手数----指手---------消費時間--\n   1 中断\n\n変化：1手\n   1 ５四歩(53)\n   2 反則勝ち\n";
        let jkf = parse_kif_str(kif).unwrap_or_else(|e| panic!("{e}"));
        let fork = &jkf.moves[1].forks.as_ref().expect("a fork")[0];
        assert_eq!(
            fork[0].move_.map(|mmf| mmf.color),
            Some(crate::jkf::Color::White)
        );
        assert_eq!(fork[1].special, Some(SpecialIllegalActionWhite));
        assert_eq!(jkf.to_kif_owned(), kif);

        // A JKF (or CSA) foul names its side, which can be the side to move: an illegal 入玉
        // declaration, say. KIF writes that as the side to move's loss. Both used to come
        // out as 中断, and so did FUZUMI. So did HIKIWAKE, a draw declared, which read back
        // as no result at all: it is a 持将棋, as tsshogi writes it.
        for (special, word) in [
            ("+ILLEGAL_ACTION", "反則勝ち"),
            ("-ILLEGAL_ACTION", "反則負け"),
            ("FUZUMI", "不詰"),
            ("HIKIWAKE", "持将棋"),
        ] {
            let json = format!(
                r#"{{"header":{{}},"moves":[{{}},{{"move":{{"color":0,"from":{{"x":7,"y":7}},"to":{{"x":7,"y":6}},"piece":"FU"}}}},{{"special":"{special}"}}]}}"#
            );
            let kif = parse_jkf_str(&json).expect("should parse").to_kif_owned();
            assert!(kif.contains(&format!("   2 {word}\n")), "{special}: {kif}");
        }

        // The 中断 arm forgot to count its own width, so the time column ran four columns
        // wide of the other lines.
        let jkf = parse_kif_file("data/tests/kif/example.kif").expect("should parse");
        assert!(jkf
            .to_kif_owned()
            .contains("   3 中断         ( 0:03/00:00:19)\n"));
    }

    #[test]
    fn ki2_unread_input_is_an_error() {
        // `many0(single_move)` stopped at anything it could not take, and the rest of the
        // input was thrown away: a stray line, a 変化 header with no ply, or a file that
        // is not a record at all. A 変化 block was among them until KI2 read them: see
        // `ki2_forks`.
        for ki2 in [
            "▲２六歩 △８四歩\n投了\n",
            "▲２六歩 △８四歩\n変化\n△３四歩\n",
            "これは棋譜ではありません\n",
        ] {
            let err = parse_ki2_str(ki2).expect_err(ki2);
            assert!(matches!(err, ParseError::Ki2(_)), "{ki2}: {err:?}");
        }
        // A blank line between moves does not end the game.
        let jkf = parse_ki2_str("▲２六歩\n\n△８四歩\n").expect("should parse");
        assert_eq!(jkf.moves.len(), 3);
    }

    #[test]
    fn ki2_full_width_spaces() {
        use crate::jkf::{MoveSpecial::SpecialToryo, Preset};

        // A full-width space, U+3000, between two moves, after the last move of a line or
        // on a line of its own was unread input, and the record was rejected (#46), where
        // tsshogi reads it. The escapes are on purpose: the issue's table shows ASCII
        // spaces, which were always read.
        let plain = parse_ki2_str("▲７六歩 △３四歩\n").expect("should parse");
        for ki2 in [
            "▲７六歩\u{3000}△３四歩\n",
            "▲７六歩 △３四歩\u{3000}\n",
            "▲７六歩\u{3000}△３四歩\u{3000}\n",
            "▲７六歩\u{3000}△３四歩\r\n",
            "▲７六歩\n\u{3000}\n△３四歩\n",
            "▲７六歩 △３四歩\n\u{3000}",
            // tsshogi's move lines may start with them.
            "\u{3000}▲７六歩\n\u{3000}\u{3000}△３四歩\n",
        ] {
            let jkf = parse_ki2_str(ki2).unwrap_or_else(|e| panic!("{ki2:?}: {e}"));
            assert_eq!(jkf, plain, "{ki2:?}");
        }
        for ki2 in [
            "▲７六歩 △３四歩\n\n\u{3000}\n変化：2手\n△８四歩\n",
            "▲７六歩 △３四歩\n\u{3000}#c\n変化：2手\n△８四歩\n",
        ] {
            let jkf = parse_ki2_str(ki2).unwrap_or_else(|e| panic!("{ki2:?}: {e}"));
            assert_eq!(tree(&jkf.moves[1..]), "▲76 △34(△84)", "{ki2:?}");
        }
        let comments = |v: &[&str]| Some(v.iter().map(|&s| String::from(s)).collect());
        let jkf = parse_ki2_str("▲７六歩\u{3000}*c\n△３四歩\n").expect("should parse");
        assert_eq!(tree(&jkf.moves[1..]), "▲76 △34");
        assert_eq!(jkf.moves[1].comments, comments(&["c"]));
        let jkf =
            parse_ki2_str("▲７六歩 △３四歩\n\u{3000}まで2手で後手の勝ち\n").expect("should parse");
        assert_eq!(jkf.moves[3].special, Some(SpecialToryo));
        let jkf = parse_ki2_str("手合割：香落ち\n\u{3000}\n△５四歩\n").expect("should parse");
        assert_eq!(jkf.initial.map(|i| i.preset), Some(Preset::PresetKY));
        assert_eq!(tree(&jkf.moves[1..]), "△54");
        // One at the end of a comment line is the comment's.
        let jkf = parse_ki2_str("▲７六歩\n*c\u{3000}\n").expect("should parse");
        assert_eq!(jkf.moves[1].comments, comments(&["c\u{3000}"]));

        // Within a move, or among the header lines, it is still unread input, as a blank
        // line among the header lines is.
        for ki2 in [
            "▲\u{3000}７六歩\n",
            "▲７六\u{3000}歩\n",
            "先手：A\n\u{3000}\n後手：B\n▲７六歩\n",
            "先手：A\n\n後手：B\n▲７六歩\n",
        ] {
            let err = parse_ki2_str(ki2).expect_err(ki2);
            assert!(matches!(err, ParseError::Ki2(_)), "{ki2:?}: {err:?}");
        }
    }

    #[test]
    fn ki2_result_line() {
        use crate::jkf::MoveSpecial::*;

        // The `まで…` line is where KI2 says how the game ended (Shogi DB2 writes a token
        // too, below). It used to be left unread, so the special was lost.
        let moves = "▲２六歩 △８四歩\n";
        for (line, special) in [
            ("まで2手で後手の勝ち", Some(SpecialToryo)),
            ("まで2手で時間切れにより後手の勝ち", Some(SpecialTimeUp)),
            // The winner is named, so the foul is the other side's.
            ("まで2手で後手の反則勝ち", Some(SpecialIllegalActionBlack)),
            ("まで2手で先手の反則勝ち", Some(SpecialIllegalActionWhite)),
            ("まで2手で先手の反則負け", Some(SpecialIllegalMove)),
            ("まで2手で先手の入玉勝ち", Some(SpecialKachi)),
            ("まで2手で中断", Some(SpecialChudan)),
            ("まで2手で封じ手", Some(SpecialChudan)),
            ("まで2手で持将棋", Some(SpecialJishogi)),
            ("まで2手で千日手", Some(SpecialSennichite)),
            ("まで2手で詰み", Some(SpecialTsumi)),
            ("まで2手詰", Some(SpecialTsumi)),
            ("まで2手で不詰", Some(SpecialFuzumi)),
            // A wording this does not know still closes the record: the moves are all there.
            ("まで2手で終局", None),
        ] {
            // With and without a line ending after it.
            for ki2 in [format!("{moves}{line}\n"), format!("{moves}{line}")] {
                let jkf = parse_ki2_str(&ki2).unwrap_or_else(|e| panic!("{line}: {e}"));
                assert_eq!(
                    jkf.moves.len(),
                    3 + usize::from(special.is_some()),
                    "{line}"
                );
                assert_eq!(
                    jkf.moves.last().and_then(|mf| mf.special),
                    special,
                    "{line}"
                );
            }
        }
    }

    #[test]
    fn ki2_comments_after_the_last_move() {
        use crate::converter::ToKi2;
        use crate::jkf::MoveSpecial::*;

        let comments = |v: &[&str]| Some(v.iter().map(|&s| String::from(s)).collect());
        // tsshogi writes a special's comments and bookmark after the `まで…` line, and
        // reads them back onto the special. No rule read them, so the record was rejected.
        for eol in ["\n", "\r\n"] {
            let ki2 = [
                "手合割：平手",
                "▲７六歩    △３四歩",
                "*最終手",
                "まで2手で後手の勝ち",
                "*投了図",
                "&終局",
                "",
            ]
            .join(eol);
            let jkf = parse_ki2_str(&ki2).unwrap_or_else(|e| panic!("{eol:?}: {e}"));
            assert_eq!(jkf.moves.len(), 4, "{eol:?}");
            assert_eq!(jkf.moves[2].comments, comments(&["最終手"]), "{eol:?}");
            assert_eq!(jkf.moves[3].special, Some(SpecialToryo), "{eol:?}");
            assert_eq!(
                jkf.moves[3].comments,
                comments(&["投了図", "&終局"]),
                "{eol:?}"
            );
            // `#` lines are comments, as in KIF.
            let jkf = parse_ki2_str(&format!("{ki2}#コメント{eol}"))
                .unwrap_or_else(|e| panic!("{eol:?}: {e}"));
            assert_eq!(jkf.moves.len(), 4, "{eol:?}");
        }
        // With no `まで…` line, comments past a blank line go to the last move.
        let jkf = parse_ki2_str("▲７六歩 △３四歩\n*最終手\n\n*投了図\n\n")
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(jkf.moves.len(), 3);
        assert_eq!(jkf.moves[2].comments, comments(&["最終手", "投了図"]));
        // This crate's writer wrote no `まで…` line, and left a blank line before a
        // special's comments when the last move had comments too, so its own output was
        // rejected, and then read back without the special. It writes the `まで…` line
        // now, and the comments on either side of it go back where they were.
        let kif = "手合割：平手\n手数----指手---------消費時間--\n   1 ７六歩(77)\n   2 ３四歩(33)\n*最終手\n   3 投了\n*投了図\n";
        let written = parse_kif_str(kif).expect("should parse").to_ki2_owned();
        assert!(
            written.ends_with("*最終手\nまで2手で後手の勝ち\n*投了図\n"),
            "{written}"
        );
        let jkf = parse_ki2_str(&written).unwrap_or_else(|e| panic!("{written}: {e}"));
        assert_eq!(jkf.moves.len(), 4, "{written}");
        assert_eq!(jkf.moves[2].comments, comments(&["最終手"]));
        assert_eq!(jkf.moves[3].special, Some(SpecialToryo));
        assert_eq!(jkf.moves[3].comments, comments(&["投了図"]));
        // `floodgate.json` has that shape: an evaluation on its last move, and the game
        // summary on its TORYO. KI2 has no times, but the TORYO reads back, and every
        // comment onto the entry it was on, the summary onto the TORYO.
        let jkf = parse_jkf_file("data/tests/csa/floodgate.json").expect("should parse");
        let written = jkf.to_ki2_owned();
        let reparsed = parse_ki2_str(&written).unwrap_or_else(|e| panic!("{e}"));
        let entries = |jkf: &JsonKifuFormat| {
            jkf.moves
                .iter()
                .map(|mf| (mf.special, mf.comments.clone()))
                .collect::<Vec<_>>()
        };
        assert_eq!(entries(&reparsed), entries(&jkf));
        assert_eq!(
            reparsed.moves.last().and_then(|mf| mf.special),
            Some(SpecialToryo)
        );
    }

    #[test]
    fn ki2_comments_after_blank_lines() {
        use crate::converter::ToKi2;
        use crate::jkf::MoveSpecial::*;

        // A comment past a blank line, or indented, belongs to the move before it, as in
        // KIF. It was read only as a comment after the last move, so the moves after it
        // were unread input and the record was rejected.
        let comments = |v: &[&str]| Some(v.iter().map(|&s| String::from(s)).collect());
        for ki2 in ["▲２六歩\n\n*c\n△３四歩\n", "▲２六歩\n  *c\n△３四歩\n"] {
            let jkf = parse_ki2_str(ki2).unwrap_or_else(|e| panic!("{ki2:?}: {e}"));
            assert_eq!(jkf.moves.len(), 3, "{ki2:?}");
            assert_eq!(jkf.moves[1].comments, comments(&["c"]), "{ki2:?}");
        }
        // The same goes for the initial position's comments.
        let jkf = parse_ki2_str("*c1\n\n*c2\n▲２六歩\n").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(jkf.moves.len(), 2);
        assert_eq!(jkf.moves[0].comments, comments(&["c1", "c2"]));
        let opening = "▲２六歩 △３四歩 ▲７六歩 △５四歩 ▲４八銀 △５二飛 ▲６八玉 △５五歩";
        let ki2 = format!("{opening}\n*c1\n\n*c2\nまで8手で後手の勝ち\n");
        let jkf = parse_ki2_str(&ki2).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(jkf.moves.len(), 10);
        assert_eq!(jkf.moves[8].comments, comments(&["c1", "c2"]));
        assert_eq!(jkf.moves[9].special, Some(SpecialToryo));
        // A Shogi DB2 token's comments are the special's.
        let ki2 = format!("{opening} ▲７八玉 △投了\n*投了コメント\nまで9手で先手の勝ち\n");
        let jkf = parse_ki2_str(&ki2).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(jkf.moves.len(), 11);
        assert_eq!(jkf.moves[10].special, Some(SpecialToryo));
        assert_eq!(jkf.moves[10].comments, comments(&["投了コメント"]));
        // They may follow a blank line too, and come before the comments after `まで…`.
        for (ki2, expected) in [
            (
                "▲７六歩 △投了\n\n*t\n\n  *t2\nまで1手で先手の勝ち\n\n*c\n",
                &["t", "t2", "c"][..],
            ),
            ("▲７六歩 △投了\n*t\nまで1手で先手の勝ち\n*c\n", &["t", "c"]),
        ] {
            let jkf = parse_ki2_str(ki2).unwrap_or_else(|e| panic!("{ki2:?}: {e}"));
            assert_eq!(jkf.moves.len(), 3, "{ki2:?}");
            assert_eq!(jkf.moves[2].special, Some(SpecialToryo), "{ki2:?}");
            assert_eq!(jkf.moves[2].comments, comments(expected), "{ki2:?}");
        }

        // This crate's writer writes a special as its `まで…` line, the special's comments
        // after it, and stops there: what follows a special is not played, and the writer
        // used to write it as played. It used to write no special, and the special's
        // comments read back onto the move before it.
        let p76 = r#"{"color":0,"from":{"x":7,"y":7},"to":{"x":7,"y":6},"piece":"FU"}"#;
        let p34 = r#"{"color":1,"from":{"x":3,"y":3},"to":{"x":3,"y":4},"piece":"FU"}"#;
        let json = format!(
            r#"{{"header":{{}},"moves":[{{}},{{"move":{p76},"comments":["a"]}},{{"special":"CHUDAN","comments":["s"]}},{{"move":{p34}}}]}}"#
        );
        let written = parse_jkf_str(&json).expect("should parse").to_ki2_owned();
        assert_eq!(written, "▲７六歩\n*a\nまで1手で中断\n*s\n");
        let jkf = parse_ki2_str(&written).unwrap_or_else(|e| panic!("{written}: {e}"));
        assert_eq!(jkf.moves.len(), 3);
        assert_eq!(jkf.moves[1].comments, comments(&["a"]));
        assert_eq!(jkf.moves[2].special, Some(SpecialChudan));
        assert_eq!(jkf.moves[2].comments, comments(&["s"]));
    }

    #[test]
    fn ki2_result_token() {
        use crate::jkf::MoveSpecial::*;

        // Shogi DB2 writes how the game ended as one more "move" before the `まで…` line,
        // with a mark that need not be the side to move's. These are tsshogi's samples of
        // it: the token was left unread, so each was rejected.
        let opening = "▲２六歩 △３四歩 ▲７六歩 △５四歩 ▲４八銀 △５二飛 ▲６八玉 △５五歩";
        for (ki2, len, special) in [
            (
                format!("{opening} ▲７八玉 △投了\nまで9手で先手の勝ち"),
                11,
                SpecialToryo,
            ),
            (
                format!("{opening} △投了\nまで8手で後手の勝ち"),
                10,
                SpecialToryo,
            ),
            (
                format!("{opening} ▲７八玉 △千日手\nまで9手で千日手"),
                11,
                SpecialSennichite,
            ),
            (
                format!("{opening} △千日手\nまで8手で千日手"),
                10,
                SpecialSennichite,
            ),
            // With no `まで…` line, the token says how the game ended. 反則勝ち is a win
            // for the side to move, on the foul of whoever moved last.
            (format!("{opening} ▲投了\n"), 10, SpecialToryo),
            (
                format!("{opening}\n▲反則勝ち\n"),
                10,
                SpecialIllegalActionWhite,
            ),
            // With no move before it, the side to move is the initial position's. It used
            // to be read and dropped.
            (String::from("▲反則勝ち\n"), 2, SpecialIllegalActionWhite),
            (
                String::from("手合割：香落ち\n△反則勝ち\n"),
                2,
                SpecialIllegalActionBlack,
            ),
            // Any KIF word is taken, 封じ手 included.
            (format!("{opening} ▲封じ手\n"), 10, SpecialChudan),
            // When the two disagree, the `まで…` line is read if it names a result, and
            // the token if it uses a wording this does not know.
            (
                format!("{opening} ▲千日手\nまで8手で後手の勝ち"),
                10,
                SpecialToryo,
            ),
            (
                format!("{opening} ▲千日手\nまで8手で終局"),
                10,
                SpecialSennichite,
            ),
            (
                format!("{opening} ▲７八玉 △反則勝ち\nまで9手で先手の反則勝ち"),
                11,
                SpecialIllegalActionWhite,
            ),
        ] {
            let jkf = parse_ki2_str(&ki2).unwrap_or_else(|e| panic!("{ki2}: {e}"));
            assert_eq!(jkf.moves.len(), len, "{ki2}");
            assert_eq!(
                jkf.moves.last().and_then(|mf| mf.special),
                Some(special),
                "{ki2}"
            );
        }
        // It ends the moves.
        let err = parse_ki2_str("▲２六歩 △投了 ▲７六歩\n").expect_err("a token mid-game");
        assert!(matches!(err, ParseError::Ki2(_)), "{err:?}");
    }

    #[test]
    fn ki2_forks() {
        use crate::converter::{ToKi2, ToKif};

        // A 変化 block was unread input, so a record with one was rejected. It is read
        // into the `forks` of the entry it replaces, as KIF's are. The first two are the
        // inputs of json-kifu-format's KI2 `fork` tests, read into the shape they expect.
        for (ki2, expected) in [
            (
                "手合割：平手\n▲７六歩 △３四歩 ▲２二角成 △同　銀 ▲４五角\nまで5手で中断\n\n変化：3手\n▲６六歩 △８四歩\n",
                "▲76 △34 ▲22(▲66 △84) △22 ▲45 Chudan",
            ),
            // Blocks at the same ply are alternatives to the same move.
            (
                "▲７六歩 △３四歩\n\n変化：2手\n△８四歩\n\n変化：2手\n△４四歩\n\n変化：1手\n▲２六歩\n\n変化：1手\n▲８六歩\n\n変化：1手\n▲７八金",
                "▲76(▲26)(▲86)(▲78) △34(△84)(△44)",
            ),
            // A block branches from the nearest of the block before it and the lines that
            // one branched from to start at an earlier ply: the ply-3 block from the
            // ply-2 one before it, as in `forks.ki2`, and the second ply-2 block from the
            // main line.
            (
                "▲７六歩 △３四歩 ▲２六歩\n\n変化：2手\n△８四歩 ▲６八銀\n\n変化：3手\n▲７八金\n\n変化：2手\n△５四歩\n\n変化：1手\n▲５六歩\n",
                "▲76(▲56) △34(△84 ▲68(▲78))(△54) ▲26",
            ),
            // A block reads as the main line does: comments, even past a blank line, a
            // `まで…` line and the comments after it, a Shogi DB2 token, or only how the
            // game ended. A token's 反則勝ち goes by the side to move at the block's ply.
            (
                "▲７六歩 △３四歩\nまで2手で中断\n\n変化：2手\n△８四歩\n*c1\n\n  *c2\nまで2手で後手の勝ち\n*c3\n\n変化：2手\n△反則勝ち\n\n変化：2手\nまで1手で先手の勝ち\n",
                "▲76 △34(△84 Toryo)(IllegalActionBlack)(Toryo) Chudan",
            ),
            // A block may replace the special that ends the line it branches from.
            (
                "▲７六歩 △３四歩\nまで2手で後手の勝ち\n\n変化：3手\n▲２六歩\n",
                "▲76 △34 Toryo(▲26)",
            ),
            // tsshogi also reads an ASCII colon, and spaces before 変化 and after the
            // colon.
            ("▲７六歩 △３四歩\n\n　変化: 2手 \n△８四歩\n", "▲76 △34(△84)"),
            // `#` lines are comments, before a block as at the end of the record:
            // json-kifu-format and tsshogi skip them there too.
            (
                "▲７六歩 △３四歩\n\n#c1\n変化：2手\n△８四歩\n#c2\n\n#c3\n変化：1手\n▲２六歩\n#c4\n",
                "▲76(▲26) △34(△84)",
            ),
            // A header need not follow a blank line: the first is issue #40's input.
            ("▲２六歩 △８四歩\n変化：2手\n△３四歩\n", "▲26 △84(△34)"),
            (
                "▲２六歩 △８四歩\nまで2手で中断\n変化：2手\n△３四歩\n",
                "▲26 △84(△34) Chudan",
            ),
            // In a handicap game 上手 moves first, in a block as in the main line.
            (
                "手合割：香落ち\n△５四歩 ▲７六歩 △５二飛\n\n変化：3手\n△３四歩\n",
                "△54 ▲76 △52(△34)",
            ),
            // A 反則勝ち token that opens a block at ply 2 is a win for 下手, to move
            // there. It is so too where the record marks the moves the other way round,
            // ▲ for 上手, as `normalize` turns every colour of such a record around.
            (
                "手合割：香落ち\n△５四歩 ▲７六歩 △５二飛\n\n変化：2手\n▲反則勝ち\n",
                "△54 ▲76(IllegalActionWhite) △52",
            ),
            (
                "手合割：香落ち\n▲５四歩 △７六歩 ▲５二飛\n\n変化：2手\n△反則勝ち\n",
                "△54 ▲76(IllegalActionWhite) △52",
            ),
            // With no move on the main line, the first block at ply 1 to open with a move
            // shows which way the marks go, ▲ for 上手 here, as the main line's first move
            // does otherwise. `normalize` has no move at ply 1 to turn the tree around by,
            // so the record was rejected. A token in a later block goes by the same marks.
            (
                "手合割：香落ち\nまで0手で中断\n\n変化：1手\n▲５四歩 △７六歩\n\n変化：2手\n▲反則勝ち\n\n変化：1手\n▲３四歩\n",
                "Chudan(△54 ▲76(IllegalActionWhite))(△34)",
            ),
            (
                "手合割：香落ち\nまで0手で中断\n\n変化：1手\n△５四歩 ▲７六歩\n",
                "Chudan(△54 ▲76)",
            ),
        ] {
            let jkf = parse_ki2_str(ki2).unwrap_or_else(|e| panic!("{ki2}: {e}"));
            assert_eq!(jkf.moves[0].forks, None, "{ki2}");
            assert_eq!(tree(&jkf.moves[1..]), expected, "{ki2}");
            // Written as KI2 or as KIF, it all reads back as it was.
            let written = jkf.to_ki2_owned();
            assert_eq!(parse_ki2_str(&written).ok(), Some(jkf.clone()), "{written}");
            let written = jkf.to_kif_owned();
            assert_eq!(parse_kif_str(&written).ok(), Some(jkf.clone()), "{written}");
        }
        let jkf = parse_ki2_str("▲７六歩 △３四歩\nまで2手で中断\n\n変化：2手\n△８四歩\n*c1\n\n  *c2\nまで2手で後手の勝ち\n*c3\n")
            .unwrap_or_else(|e| panic!("{e}"));
        let fork = &jkf.moves[2].forks.as_ref().expect("a fork at ply 2")[0];
        let comments = |v: &[&str]| Some(v.iter().map(|&s| String::from(s)).collect());
        assert_eq!(fork[0].comments, comments(&["c1", "c2"]));
        assert_eq!(fork[1].comments, comments(&["c3"]));

        // A block is an error where it attaches to nothing, or would lose what it holds.
        for ki2 in [
            // A ply the line it branches from does not reach: the main line here, and in
            // the second the block before it, however far the main line goes.
            "▲２六歩 △８四歩\n\n変化：3手\n▲７六歩\n",
            "▲２六歩 △８四歩 ▲２五歩 △８五歩\n\n変化：2手\n△３四歩\n\n変化：4手\n△４四歩\n",
            // Ply 0, the initial position, which no move replaces.
            "▲２六歩\n\n変化：0手\n▲７六歩\n",
            // No move or special.
            "▲２六歩 △８四歩\n\n変化：2手\n",
            "▲２六歩 △８四歩\n\n変化：2手\n\n変化：1手\n▲７六歩\n",
            // A comment before its first move, which has no place in JKF.
            "▲２六歩 △８四歩\n\n変化：2手\n*c\n△３四歩\n",
            // No ply.
            "▲２六歩 △８四歩\n\n変化：手\n△３四歩\n",
        ] {
            let err = parse_ki2_str(ki2).expect_err(ki2);
            assert!(matches!(err, ParseError::Ki2(_)), "{ki2}: {err:?}");
        }
        // A block is replayed from the position at its ply, so a move by the side not to
        // move there is rejected, as in the main line.
        let err = parse_ki2_str("▲２六歩 △８四歩\n\n変化：2手\n▲７六歩\n").expect_err("side");
        assert!(matches!(err, ParseError::Normalize(_)), "{err:?}");
    }

    #[test]
    fn forks_at_the_same_ply() {
        use crate::converter::{ToKi2, ToKif};

        // Two 変化 blocks at the same ply are alternatives to the same move: json-kifu-format
        // reads them so, and Kifu for Windows and tsshogi write them so, in their order.
        // The KIF parser put the second into the `forks` of the first block's first move
        // instead, and the KIF writer wrote alternatives in reverse, so neither JKF nor
        // KIF read back as it was given.
        let kif = "手合割：平手\n手数----指手---------消費時間--\n   1 ７六歩(77)\n   2 ３四歩(33)\n\n変化：2手\n   2 ８四歩(83)\n\n変化：2手\n   2 ４四歩(43)\n\n変化：1手\n   1 ２六歩(27)\n\n変化：1手\n   1 ８六歩(87)\n\n変化：1手\n   1 ７八金(69)\n";
        let jkf = parse_kif_str(kif).expect("should parse");
        assert_eq!(tree(&jkf.moves[1..]), "▲76(▲26)(▲86)(▲78) △34(△84)(△44)");
        assert_eq!(jkf.to_kif_owned(), kif);
        // The same record in KI2 reads into the same forks, and writes back the same.
        let ki2 = "▲７六歩 △３四歩\n\n変化：2手\n△８四歩\n\n変化：2手\n△４四歩\n\n変化：1手\n▲２六歩\n\n変化：1手\n▲８六歩\n\n変化：1手\n▲７八金\n";
        let from_ki2 = parse_ki2_str(ki2).expect("should parse");
        assert_eq!(from_ki2, jkf);
        assert_eq!(from_ki2.to_ki2_owned(), ki2);
    }

    #[test]
    fn ki2_fouls_named_by_role() {
        use crate::converter::ToKi2;

        // Some records mark a handicap game the other way round, ▲ for 上手, who moves
        // first, and `normalize` turns every colour of one around, a foul's included.
        // 上手 and 下手 name a side outright, though, so a `まで…` line naming one read
        // back as the other side's win. It reads as the same record marked △ for 上手
        // does, on the main line and in a 変化 block.
        let check = |marked: &str, other_way_round: &str, expected: &str| {
            let jkf = parse_ki2_str(marked).unwrap_or_else(|e| panic!("{marked}: {e}"));
            assert_eq!(tree(&jkf.moves[1..]), expected, "{marked}");
            let read =
                parse_ki2_str(other_way_round).unwrap_or_else(|e| panic!("{other_way_round}: {e}"));
            assert_eq!(read, jkf, "{other_way_round}");
            let written = jkf.to_ki2_owned();
            assert_eq!(parse_ki2_str(&written).ok(), Some(jkf), "{written}");
        };
        for (marked, other_way_round, expected) in [
            (
                "手合割：香落ち\n△５四歩 ▲７六歩\nまで2手で上手の反則勝ち\n",
                "手合割：香落ち\n▲５四歩 △７六歩\nまで2手で上手の反則勝ち\n",
                "△54 ▲76 IllegalActionBlack",
            ),
            (
                "手合割：香落ち\n△５四歩\nまで1手で下手の反則勝ち\n",
                "手合割：香落ち\n▲５四歩\nまで1手で下手の反則勝ち\n",
                "△54 IllegalActionWhite",
            ),
            (
                "手合割：香落ち\n△５四歩 ▲７六歩 △５二飛\n\n変化：3手\n△６二飛\nまで3手で下手の反則勝ち\n",
                "手合割：香落ち\n▲５四歩 △７六歩 ▲５二飛\n\n変化：3手\n▲６二飛\nまで3手で下手の反則勝ち\n",
                "△54 ▲76 △52(△62 IllegalActionWhite)",
            ),
            // A block with no move of its own goes by the main line's marks.
            (
                "手合割：香落ち\n△５四歩 ▲７六歩 △５二飛\n\n変化：2手\nまで1手で下手の反則勝ち\n",
                "手合割：香落ち\n▲５四歩 △７六歩 ▲５二飛\n\n変化：2手\nまで1手で下手の反則勝ち\n",
                "△54 ▲76(IllegalActionWhite) △52",
            ),
            (
                "手合割：香落ち\n△５四歩 ▲７六歩 △５二飛 ▲６六歩\n\n変化：3手\n△６二飛 ▲２六歩\n\n変化：4手\n▲６六歩\nまで4手で上手の反則勝ち\n",
                "手合割：香落ち\n▲５四歩 △７六歩 ▲５二飛 △６六歩\n\n変化：3手\n▲６二飛 △２六歩\n\n変化：4手\n△６六歩\nまで4手で上手の反則勝ち\n",
                "△54 ▲76 △52(△62 ▲26(▲66 IllegalActionBlack)) ▲66",
            ),
            // 先手 and 後手 go by the marks, as the moves do: here 先手 is ▲, that is 上手.
            (
                "手合割：香落ち\n△５四歩 ▲７六歩\nまで2手で後手の反則勝ち\n",
                "手合割：香落ち\n▲５四歩 △７六歩\nまで2手で先手の反則勝ち\n",
                "△54 ▲76 IllegalActionBlack",
            ),
        ] {
            check(marked, other_way_round, expected);
        }
        // So does a board with 上手 to move, as a handicap game given by its position.
        let board = "上手の持駒：なし\n  ９ ８ ７ ６ ５ ４ ３ ２ １\n+---------------------------+\n| ・ ・ ・ ・v玉 ・ ・ ・ ・|一\n| ・ ・ ・ ・ ・ ・ ・ ・ ・|二\n| ・ ・ ・ ・ ・ ・ ・ ・ ・|三\n| ・ ・ ・ ・ ・ ・ ・ ・ ・|四\n| ・ ・ ・ ・ ・ ・ ・ ・ ・|五\n| ・ ・ ・ ・ ・ ・ ・ ・ ・|六\n| ・ ・ ・ ・ ・ ・ ・ ・ ・|七\n| ・ ・ ・ ・ ・ ・ ・ ・ ・|八\n| ・ ・ ・ ・ 玉 ・ ・ ・ ・|九\n+---------------------------+\n下手の持駒：なし\n上手番\n";
        check(
            &format!("{board}△５二玉 ▲５八玉\nまで2手で上手の反則勝ち\n"),
            &format!("{board}▲５二玉 △５八玉\nまで2手で上手の反則勝ち\n"),
            "△52 ▲58 IllegalActionBlack",
        );
    }

    #[test]
    fn ki2_writer_result_lines() {
        use crate::converter::ToKi2;
        use crate::jkf::MoveSpecial::*;
        use crate::jkf::*;

        // The KI2 writer wrote no special, so how a game ended was lost; and a fork that
        // replaces a special needs it written, or its 変化 header names a ply the line
        // does not reach. It writes the `まで…` line now, in tsshogi's words, which read
        // back as the same special but for a few, which the KIF writer writes the same
        // way: a foul by the side to move is its 反則負け, read back as ILLEGAL_MOVE;
        // HIKIWAKE, a draw declared, is 持将棋, read back as JISHOGI; and MATTA and ERROR,
        // which KI2 has no words for, are 中断, read back as CHUDAN.
        let record = |preset, mv, special| JsonKifuFormat {
            header: Default::default(),
            initial: Some(Initial { preset, data: None }),
            moves: vec![
                MoveFormat::default(),
                MoveFormat {
                    move_: Some(mv),
                    ..Default::default()
                },
                MoveFormat {
                    special: Some(special),
                    ..Default::default()
                },
            ],
        };
        let p76 = MoveMoveFormat {
            color: Color::Black,
            from: Some(PlaceFormat { x: 7, y: 7 }),
            to: PlaceFormat { x: 7, y: 6 },
            piece: Kind::FU,
            same: None,
            promote: None,
            capture: None,
            relative: None,
        };
        for (special, line, back) in [
            (SpecialToryo, "まで1手で先手の勝ち", SpecialToryo),
            (
                SpecialTimeUp,
                "まで1手で時間切れにより先手の勝ち",
                SpecialTimeUp,
            ),
            // 反則勝ち is the win of the side to move, here 後手, on the foul of the side
            // that moved last. tsshogi and json-kifu-format read it so whichever side it
            // names, and named the other way it read back with the winner turned round.
            (
                SpecialIllegalActionBlack,
                "まで1手で後手の反則勝ち",
                SpecialIllegalActionBlack,
            ),
            (
                SpecialIllegalActionWhite,
                "まで1手で後手の反則負け",
                SpecialIllegalMove,
            ),
            (
                SpecialIllegalMove,
                "まで1手で後手の反則負け",
                SpecialIllegalMove,
            ),
            (SpecialKachi, "まで1手で後手の入玉勝ち", SpecialKachi),
            (SpecialChudan, "まで1手で中断", SpecialChudan),
            (SpecialSennichite, "まで1手で千日手", SpecialSennichite),
            (SpecialJishogi, "まで1手で持将棋", SpecialJishogi),
            (SpecialTsumi, "まで1手で詰み", SpecialTsumi),
            (SpecialFuzumi, "まで1手で不詰", SpecialFuzumi),
            (SpecialHikiwake, "まで1手で持将棋", SpecialJishogi),
            (SpecialMatta, "まで1手で中断", SpecialChudan),
            (SpecialError, "まで1手で中断", SpecialChudan),
        ] {
            let written = record(Preset::PresetHirate, p76, special).to_ki2_owned();
            assert_eq!(written, format!("▲７六歩\n{line}\n"), "{special:?}");
            let jkf = parse_ki2_str(&written).unwrap_or_else(|e| panic!("{written}: {e}"));
            assert_eq!(jkf.moves.len(), 3, "{written}");
            assert_eq!(jkf.moves[2].special, Some(back), "{written}");
        }
        // In a handicap game the sides are 下手 and 上手, as Kifu for Windows calls them
        // there, and 上手 moves first.
        let p54 = MoveMoveFormat {
            color: Color::White,
            from: Some(PlaceFormat { x: 5, y: 3 }),
            to: PlaceFormat { x: 5, y: 4 },
            ..p76
        };
        for (special, line, back) in [
            (SpecialToryo, "まで1手で上手の勝ち", SpecialToryo),
            (
                SpecialIllegalActionWhite,
                "まで1手で下手の反則勝ち",
                SpecialIllegalActionWhite,
            ),
            (
                SpecialIllegalActionBlack,
                "まで1手で下手の反則負け",
                SpecialIllegalMove,
            ),
            (SpecialKachi, "まで1手で下手の入玉勝ち", SpecialKachi),
        ] {
            let written = record(Preset::PresetKY, p54, special).to_ki2_owned();
            assert_eq!(
                written,
                format!("手合割：香落ち\n△５四歩\n{line}\n"),
                "{special:?}"
            );
            let jkf = parse_ki2_str(&written).unwrap_or_else(|e| panic!("{written}: {e}"));
            assert_eq!(jkf.moves[2].special, Some(back), "{written}");
        }
        // With no move before it, the line has none to count.
        let mut jkf = record(Preset::PresetHirate, p76, SpecialToryo);
        jkf.moves.remove(1);
        let written = jkf.to_ki2_owned();
        assert_eq!(written, "まで0手で後手の勝ち\n");
        let jkf = parse_ki2_str(&written).unwrap_or_else(|e| panic!("{written}: {e}"));
        assert_eq!(jkf.moves[1].special, Some(SpecialToryo));
    }

    #[test]
    fn forks_nest_only_so_deep() {
        use super::kakinoki::{ForkError, MAX_FORK_DEPTH};

        // Each block branches from the block before it, a ply later, so the blocks nest
        // as deep as there are blocks. The kings walk up and back, so every move is legal.
        // `normalize`, the writers and the drop of the tree recurse a level at a time,
        // and a few thousand levels overflowed the stack, which aborts the process: KIF
        // could do that already, and KI2 could once it read blocks. A record that deep is
        // an error now, in either.
        let ki2 = |depth: usize| {
            let kings = ["▲５八玉", "△５二玉", "▲５九玉", "△５一玉"];
            let mut s = String::from("▲５八玉 △５二玉\n");
            for k in 1..=depth {
                let (a, b) = (kings[k % 4], kings[(k + 1) % 4]);
                s += &format!("\n変化：{}手\n{a} {b}\n", k + 1);
            }
            s
        };
        let kif = |depth: usize| {
            let kings = ["５八玉(59)", "５二玉(51)", "５九玉(58)", "５一玉(52)"];
            let mut s = String::from("手合割：平手\n手数----指手---------消費時間--\n");
            s += "   1 ５八玉(59)\n   2 ５二玉(51)\n";
            for k in 1..=depth {
                let (a, b) = (kings[k % 4], kings[(k + 1) % 4]);
                s += &format!("\n変化：{}手\n{:4} {a}\n{:4} {b}\n", k + 1, k + 1, k + 2);
            }
            s
        };
        let depth = |jkf: &JsonKifuFormat| {
            let mut depth = 0;
            let mut line = jkf.moves.get(1..).unwrap_or_default();
            while let Some(fork) = line.iter().find_map(|mf| mf.forks.as_ref()?.first()) {
                depth += 1;
                line = fork;
            }
            depth
        };
        let jkf = parse_ki2_str(&ki2(MAX_FORK_DEPTH)).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(depth(&jkf), MAX_FORK_DEPTH);
        let jkf = parse_kif_str(&kif(MAX_FORK_DEPTH)).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(depth(&jkf), MAX_FORK_DEPTH);
        // The error is at the block one too deep, the last: its header in KI2, three lines
        // a block, and its first move line in KIF, four lines a block.
        let deep = MAX_FORK_DEPTH + 1;
        let err = parse_ki2_str(&ki2(deep)).expect_err("too deep");
        let at = format!(
            "0: at line {}, in {}:\n変化：{}手\n^\n\n",
            1 + 3 * deep - 1,
            ForkError::TooDeep.context(),
            deep + 1
        );
        assert!(matches!(&err, ParseError::Ki2(m) if *m == at), "{err:?}");
        let err = parse_kif_str(&kif(deep)).expect_err("too deep");
        // The caret is under the number, which is right-aligned in four columns.
        let number = format!("{:4}", deep + 1);
        let at = format!(
            "0: at line {}, in {}:\n{number} {}\n{:>column$}\n\n",
            4 + 4 * deep - 1,
            ForkError::TooDeep.context(),
            ["５八玉(59)", "５二玉(51)", "５九玉(58)", "５一玉(52)"][deep % 4],
            '^',
            column = number.len() - number.trim_start().len() + 1
        );
        assert!(matches!(&err, ParseError::Kif(m) if *m == at), "{err:?}");
        assert!(ForkError::TooDeep
            .context()
            .contains(&format!(" {MAX_FORK_DEPTH} ")));

        // Blocks side by side do not nest, however many there are.
        let blocks = "\n変化：2手\n△５二玉\n".repeat(MAX_FORK_DEPTH + 1);
        let jkf =
            parse_ki2_str(&format!("▲５八玉 △５二玉\n{blocks}")).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            jkf.moves[2].forks.as_ref().map(Vec::len),
            Some(MAX_FORK_DEPTH + 1)
        );
        assert_eq!(depth(&jkf), 1);
    }

    #[test]
    fn fork_errors_name_the_block_and_the_reason() {
        use super::kakinoki::ForkError::{AtPlyZero, PastTheLine};

        // A 変化 block that attaches to nothing was reported at the start of the moves, as
        // nom's `MapOpt`, with nothing about the block or what is wrong with it. It is
        // reported at the block now, and why: at a KI2 block's header, and at a KIF
        // block's first move line, whose number is the ply.
        let ki2 = |s: &str| match parse_ki2_str(s) {
            Err(ParseError::Ki2(message)) => message,
            other => panic!("{s}: {other:?}"),
        };
        let kif = |s: &str| match parse_kif_str(s) {
            Err(ParseError::Kif(message)) => message,
            other => panic!("{s}: {other:?}"),
        };
        let at = |line: usize, reason: super::kakinoki::ForkError, text: &str, column: usize| {
            format!(
                "0: at line {line}, in {}:\n{text}\n{:>column$}\n\n",
                reason.context(),
                '^'
            )
        };
        let head = "手合割：平手\n手数----指手---------消費時間--\n   1 ７六歩(77)\n";

        // The issue's three.
        assert_eq!(
            ki2("▲７六歩\n\n変化：3手\n△３四歩\n"),
            at(3, PastTheLine, "変化：3手", 1)
        );
        assert_eq!(
            kif(&format!("{head}\n変化：3手\n   3 ２六歩(27)\n")),
            at(6, PastTheLine, "   3 ２六歩(27)", 4)
        );
        assert_eq!(
            kif(&format!("{head}\n変化：0手\n   0 ３四歩(33)\n")),
            at(6, AtPlyZero, "   0 ３四歩(33)", 4)
        );
        assert_eq!(
            ki2("▲２六歩\n\n変化：0手\n▲７六歩\n"),
            at(3, AtPlyZero, "変化：0手", 1)
        );

        // Past blank lines, before a KI2 header and after a KIF one, past a `#` line, and
        // with CRLF, which the line shown leaves out.
        assert_eq!(
            ki2("▲７六歩\n\n\n変化：3手\n△３四歩\n"),
            at(4, PastTheLine, "変化：3手", 1)
        );
        assert_eq!(
            ki2("▲７六歩\n\n#c\n  変化：3手\n△３四歩\n"),
            at(4, PastTheLine, "  変化：3手", 3)
        );
        assert_eq!(
            kif(&format!("{head}\n変化：3手\n\n   3 ２六歩(27)\n")),
            at(7, PastTheLine, "   3 ２六歩(27)", 4)
        );
        assert_eq!(
            kif(&format!("{head}\n変化：3手\n   3 ２六歩(27)\n").replace('\n', "\r\n")),
            at(6, PastTheLine, "   3 ２六歩(27)", 4)
        );
        assert_eq!(
            ki2("▲７六歩\r\n\r\n変化：3手\r\n△３四歩\r\n"),
            at(3, PastTheLine, "変化：3手", 1)
        );

        // A block that branches from a block, and does not reach past it.
        assert_eq!(
            ki2("▲２六歩 △８四歩 ▲２五歩 △８五歩\n\n変化：2手\n△３四歩\n\n変化：4手\n△４四歩\n"),
            at(6, PastTheLine, "変化：4手", 1)
        );
        // Of two such blocks, the first is reported, though the second is in it.
        assert_eq!(
            ki2("▲２六歩\n\n変化：3手\n▲７六歩\n\n変化：4手\n△８四歩\n"),
            at(3, PastTheLine, "変化：3手", 1)
        );
        // A `まで…` line in words JKF has no special for ends the main line with no
        // special to branch from.
        assert_eq!(
            ki2("▲７六歩 △３四歩\nまで2手で不戦勝\n\n変化：3手\n▲２六歩\n"),
            at(4, PastTheLine, "変化：3手", 1)
        );
        // KIF takes a move line after lines no rule takes for a block, with a header or
        // not. Here a header line past a blank line, which ends the header lines, is such
        // a line, and the move line after it is a block at a ply the main line, which has
        // no move, does not reach.
        assert_eq!(
            kif("先手：A\n\n手合割：香落ち\n   1 投了\n"),
            at(4, PastTheLine, "   1 投了", 4)
        );
    }

    #[test]
    fn writers_keep_each_comment_line_a_comment() {
        use crate::converter::{ToKi2, ToKif};

        // The writers wrote a comment with a line break as it was, so the text after the
        // break read back as whatever it looked like: here a 変化 block, which KI2 now
        // reads into a fork, and a move. Each line goes after its own `*` now, as tsshogi
        // writes them, and reads back as a comment of its own.
        let p76 = r#"{"color":0,"from":{"x":7,"y":7},"to":{"x":7,"y":6},"piece":"FU"}"#;
        let json = format!(
            r#"{{"header":{{}},"moves":[{{"comments":["a\nb"]}},{{"move":{p76},"comments":["c\n変化：1手\n▲２六歩","&d\n△３四歩"]}}]}}"#
        );
        let jkf = parse_jkf_str(&json).expect("should parse");
        let ki2 = jkf.to_ki2_owned();
        assert_eq!(
            ki2,
            "*a\n*b\n▲７六歩\n*c\n*変化：1手\n*▲２六歩\n&d\n*△３四歩\n\n"
        );
        let kif = jkf.to_kif_owned();
        let expected = format!(
            r#"{{"header":{{}},"moves":[{{"comments":["a","b"]}},{{"move":{p76},"comments":["c","変化：1手","▲２六歩","&d","△３四歩"]}}]}}"#
        );
        let expected = parse_jkf_str(&expected).expect("should parse");
        for (format, read) in [("KI2", parse_ki2_str(&ki2)), ("KIF", parse_kif_str(&kif))] {
            let read = read.unwrap_or_else(|e| panic!("{format}: {e}"));
            assert_eq!(read.moves, expected.moves, "{format}");
        }

        // A `\r` breaks a line too, but for one just before `\n` or at the very end, which
        // only ends the line it is on. The parsers stop at one before anything else, so a
        // comment line with one did not read back, nor the record with it.
        for (comment, lines) in [
            ("a\rb", &["a", "b"][..]),
            ("a\r\nb", &["a", "b"]),
            ("a\r\r\nb", &["a", "", "b"]),
            ("a\r", &["a"]),
            ("x\n\ry", &["x", "", "y"]),
            ("&a\rb", &["&a", "b"]),
            // A break at the very end only ends the comment, as tsshogi takes it. The
            // empty line after it read back as one more comment, empty.
            ("a\n", &["a"]),
            ("a\r\n", &["a"]),
            ("a\n\n", &["a", ""]),
        ] {
            let mut jkf = jkf.clone();
            jkf.moves[1].comments = Some(vec![String::from(comment)]);
            let lines = Some(lines.iter().map(|&s| String::from(s)).collect::<Vec<_>>());
            for (format, read) in [
                ("KI2", parse_ki2_str(&jkf.to_ki2_owned())),
                ("KIF", parse_kif_str(&jkf.to_kif_owned())),
            ] {
                let read = read.unwrap_or_else(|e| panic!("{format} {comment:?}: {e}"));
                assert_eq!(read.moves[1].comments, lines, "{format} {comment:?}");
            }
        }
        // Only a comment's first line can be a bookmark: a line after a break, `\r` or
        // `\n`, gets its `*` however it starts.
        let mut jkf = jkf.clone();
        jkf.moves[1].comments = Some(vec![String::from("&a\r&b\n&c")]);
        assert_eq!(jkf.to_ki2_owned(), "*a\n*b\n▲７六歩\n&a\n*&b\n*&c\n\n");
    }

    #[test]
    fn csa_writer_keeps_each_comment_line_a_comment() {
        use crate::converter::ToCsa;
        use crate::jkf::{Initial, MoveFormat, Preset};

        let essence_of =
            |jkf: &JsonKifuFormat| (jkf.initial, tree(jkf.moves.get(1..).unwrap_or_default()));

        // The CSA writer wrote a comment as `'` and the string as it was, so the text after
        // a line break went out bare and read back as whatever it looked like (#43): a
        // special, a move, or a line the csa crate stops at, which drops the rest of the
        // record without an error. Each line goes after its own `'` now, split as the KIF
        // and KI2 writers split them. A line with no text is left out: the csa crate stops
        // at a `'` with nothing after it, and the writer wrote one for every empty comment
        // (#37). The csa crate drops the comments it reads, so only the moves come back.
        let p76 = r#"{"color":0,"from":{"x":7,"y":7},"to":{"x":7,"y":6},"piece":"FU"}"#;
        let p34 = r#"{"color":1,"from":{"x":3,"y":3},"to":{"x":3,"y":4},"piece":"FU"}"#;
        let json = format!(r#"{{"header":{{}},"moves":[{{}},{{"move":{p76}}},{{"move":{p34}}}]}}"#);
        let jkf = parse_jkf_str(&json).expect("should parse");
        for comment in [
            "a",
            "a\n%TORYO",
            "a\n-3334FU",
            "a\nb",
            "a\r\nb",
            "a\rb",
            "a\n\nb",
            "",
            "\r",
            "\r\n",
            "\n\n",
            "a\r\r\nb",
        ] {
            let mut jkf = jkf.clone();
            jkf.moves[1].comments = Some(vec![String::from(comment)]);
            let csa = jkf.to_csa_owned();
            let read = parse_csa_str(&csa).unwrap_or_else(|e| panic!("{comment:?}: {e}\n{csa}"));
            assert_eq!(tree(&read.moves[1..]), "▲76 △34", "{comment:?}\n{csa}");
        }
        let mut written = jkf.clone();
        written.moves[1].comments = Some(vec![String::from("a\n%TORYO"), String::from("x\n\ny")]);
        assert_eq!(
            written.to_csa_owned(),
            "V2.2\nPI\n+\n+7776FU\n'a\n'%TORYO\n'x\n'y\n-3334FU\n"
        );
        // A line of spaces only has text to read.
        written.moves[1].comments = Some(vec![String::from("   ")]);
        assert_eq!(
            written.to_csa_owned(),
            "V2.2\nPI\n+\n+7776FU\n'   \n-3334FU\n"
        );
        // The time stays right after the move, the only place the csa crate reads it, and
        // a special's comments come after it.
        let json = format!(
            r#"{{"header":{{}},"moves":[{{}},{{"move":{p76},"time":{{"now":{{"m":0,"s":5}},"total":{{"m":0,"s":0}}}},"comments":["a\nb"]}},{{"move":{p34}}},{{"special":"TORYO","comments":["x\n\ny"]}}]}}"#
        );
        let jkf = parse_jkf_str(&json).expect("should parse");
        let csa = jkf.to_csa_owned();
        assert_eq!(
            csa,
            "V2.2\nPI\n+\n+7776FU\nT5\n'a\n'b\n-3334FU\n%TORYO\n'x\n'y\n"
        );
        let read = parse_csa_str(&csa).unwrap_or_else(|e| panic!("{e}\n{csa}"));
        assert_eq!(tree(&read.moves[1..]), "▲76 △34 Toryo");
        assert_eq!(read.moves[1].time.map(|t| (t.now.m, t.now.s)), Some((0, 5)));

        // The initial position's comments were not written (#37). They go after the
        // position, before the first move, whatever the position is written as. The csa
        // crate skips a comment line between most of the lines before the moves too (not
        // between the rows of a `P1`..`P9` board, nor between two `P+`/`P-` lines), so
        // reading the record back does not show where they went: the text is checked.
        let opening = |initial: &str, comment: &str, first: &str| {
            let json = format!(
                r#"{{"header":{{}},{initial}"moves":[{{"comments":["{comment}"]}},{{"move":{first}}}]}}"#
            );
            parse_jkf_str(&json).unwrap_or_else(|e| panic!("{json}: {e}"))
        };
        for (jkf, csa) in [
            (
                opening("", "a\\n\\nb", p76),
                "V2.2\nPI\n+\n'a\n'b\n+7776FU\n",
            ),
            (
                opening(r#""initial":{"preset":"KY"},"#, "c", p34),
                "V2.2\nPI11KY\n-\n'c\n-3334FU\n",
            ),
        ] {
            assert_eq!(jkf.to_csa_owned(), csa);
            let read = parse_csa_str(csa).unwrap_or_else(|e| panic!("{e}\n{csa}"));
            assert_eq!(tree(&read.moves[1..]), tree(&jkf.moves[1..]), "{csa}");
        }
        let mut jkf = parse_jkf_file("data/tests/csa/tsumeshogi.json").expect("should parse");
        jkf.moves[0].comments = Some(vec![String::from("c")]);
        let csa = jkf.to_csa_owned();
        assert!(csa.contains("\n+\n'c\n+"), "{csa}");
        let read = parse_csa_str(&csa).unwrap_or_else(|e| panic!("{e}\n{csa}"));
        assert_eq!(essence_of(&read), essence_of(&jkf), "{csa}");
        // With no position to write, they still come after the header.
        let jkf = JsonKifuFormat {
            initial: Some(Initial {
                preset: Preset::PresetOther,
                data: None,
            }),
            moves: vec![MoveFormat {
                comments: Some(vec![String::from("c")]),
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(jkf.to_csa_owned(), "V2.2\n'c\n");
    }

    #[test]
    fn kif_declined_promotion() {
        // A `不成` move line used to fail to parse, which stopped `many1` and left the
        // rest of the file unconsumed — the call still returned `Ok`, with the game
        // silently truncated at that move.
        let kif = "手合割：平手\n手数----指手---------消費時間--\n   1 ７六歩(77)\n   2 ３四歩(33)\n   3 ２二角不成(88)\n   4 ３二金(41)\n";
        let jkf = parse_kif_str(kif).expect("should parse");
        assert_eq!(jkf.moves.len(), 5);
        assert_eq!(jkf.moves[3].move_.map(|m| m.promote), Some(Some(false)));

        // A `変化` block after a `不成` line was dropped along with the moves.
        let kif = format!("{kif}\n変化：4手\n   4 ８四歩(83)\n");
        let jkf = parse_kif_str(&kif).expect("should parse");
        assert_eq!(jkf.moves.len(), 5);
        assert_eq!(jkf.moves[4].forks.as_ref().map(Vec::len), Some(1));

        // The KIF spec leaves a declined promotion unmarked, so the writer does not
        // put `不成` back. The position is unchanged either way.
        use crate::converter::ToKif;
        assert!(jkf.to_kif_owned().contains("   3 ２二角(88)"));
    }

    #[test]
    fn kif_initial_side_to_move() {
        use crate::converter::ToKif;
        use crate::jkf::Color;

        // Two kings: White's on 5一, Black's on 5九.
        let board = "手合割：その他\n後手の持駒：なし\n  ９ ８ ７ ６ ５ ４ ３ ２ １\n+---------------------------+\n| ・ ・ ・ ・v玉 ・ ・ ・ ・|一\n| ・ ・ ・ ・ ・ ・ ・ ・ ・|二\n| ・ ・ ・ ・ ・ ・ ・ ・ ・|三\n| ・ ・ ・ ・ ・ ・ ・ ・ ・|四\n| ・ ・ ・ ・ ・ ・ ・ ・ ・|五\n| ・ ・ ・ ・ ・ ・ ・ ・ ・|六\n| ・ ・ ・ ・ ・ ・ ・ ・ ・|七\n| ・ ・ ・ ・ ・ ・ ・ ・ ・|八\n| ・ ・ ・ ・ 玉 ・ ・ ・ ・|九\n+---------------------------+\n先手の持駒：なし\n";

        // White to move. The `後手番` line used to be swallowed as a non-move line, the
        // initial state was hard-coded to Black, and move colours came from the ply
        // parity, so the whole game came back inverted — here the White king's move
        // would have been attributed to Black.
        let kif = format!("{board}後手番\n手数----指手---------消費時間--\n   1 ５二玉(51)\n");
        let jkf = parse_kif_str(&kif).expect("should parse");
        let data = jkf.initial.and_then(|i| i.data).expect("initial data");
        assert_eq!(data.color, Color::White);
        assert_eq!(jkf.moves[1].move_.map(|m| m.color), Some(Color::White));
        // The writer puts the line back, so the record round-trips.
        assert_eq!(jkf.to_kif_owned(), kif);

        // Black to move writes no line, which is what readers take as the default, so
        // output for an existing record is unchanged.
        let kif = format!("{board}手数----指手---------消費時間--\n   1 ５八玉(59)\n");
        let jkf = parse_kif_str(&kif).expect("should parse");
        let data = jkf.initial.and_then(|i| i.data).expect("initial data");
        assert_eq!(data.color, Color::Black);
        assert_eq!(jkf.moves[1].move_.map(|m| m.color), Some(Color::Black));
        assert_eq!(jkf.to_kif_owned(), kif);

        // A `後手番` record can number its first line 2, and the parity then already gives
        // White its move. A 反則勝ち there was inverted all the same, so the win went to
        // the side not to move, and the writer put it back as 反則負け.
        let head = format!("{board}後手番\n手数----指手---------消費時間--\n");
        for first in ["   1 反則勝ち\n", "   2 反則勝ち\n"] {
            let jkf =
                parse_kif_str(&format!("{head}{first}")).unwrap_or_else(|e| panic!("{first}: {e}"));
            assert_eq!(
                jkf.moves[1].special,
                Some(crate::jkf::MoveSpecial::SpecialIllegalActionBlack),
                "{first}"
            );
            // The writer numbers from 1, and that reads back the same.
            let written = jkf.to_kif_owned();
            assert_eq!(written, format!("{head}   1 反則勝ち\n"), "{first}");
            assert_eq!(parse_kif_str(&written).ok(), Some(jkf), "{first}");
        }
    }

    #[test]
    fn a_board_next_to_a_preset_is_not_written() {
        use crate::converter::{ToCsa, ToKi2, ToKif};
        use shogi_core::ToUsi;

        // JKF reads `data` only with the OTHER preset. The replay, `to_usi` and the side
        // the KIF writer counts the plies from followed the preset, but the writers wrote
        // the board: here two kings and nothing else, before a pawn move from 7七.
        let file = |x| {
            let cells = (1..=9).map(|y| match (x, y) {
                (5, 1) => r#"{"color":1,"kind":"OU"}"#,
                (5, 9) => r#"{"color":0,"kind":"OU"}"#,
                _ => "{}",
            });
            format!("[{}]", cells.collect::<Vec<_>>().join(","))
        };
        let board = format!("[{}]", (1..=9).map(file).collect::<Vec<_>>().join(","));
        let hand = r#"{"FU":0,"KY":0,"KE":0,"GI":0,"KI":0,"KA":0,"HI":0}"#;
        let record = |moves: &str| {
            format!(
                r#"{{"header":{{}},"initial":{{"preset":"HIRATE","data":{{"color":1,"board":{board},"hands":[{hand},{hand}]}}}},"moves":[{{}},{moves}]}}"#
            )
        };
        let p76 = r#"{"color":0,"from":{"x":7,"y":7},"to":{"x":7,"y":6},"piece":"FU"}"#;
        let jkf = parse_jkf_str(&record(&format!(r#"{{"move":{p76}}}"#))).expect("should parse");
        assert_eq!(jkf.to_usi_owned(), "startpos moves 7g7f");
        let kif = jkf.to_kif_owned();
        assert!(kif.starts_with("手合割：平手\n"), "{kif}");
        let (ki2, csa) = (jkf.to_ki2_owned(), jkf.to_csa_owned());
        for back in [
            parse_kif_str(&kif),
            parse_ki2_str(&ki2),
            parse_csa_str(&csa),
        ] {
            let back = back.unwrap_or_else(|e| panic!("{kif}{ki2}{csa}: {e}"));
            assert_eq!(back.to_usi_owned(), "startpos moves 7g7f");
        }

        // The board says White is to move, so a foul was written for the wrong side and
        // read back as the other side's.
        let jkf = parse_jkf_str(&record(r#"{"special":"-ILLEGAL_ACTION"}"#)).expect("should parse");
        let kif = jkf.to_kif_owned();
        assert_eq!(
            kif,
            "手合割：平手\n手数----指手---------消費時間--\n   1 反則勝ち\n"
        );
        let back = parse_kif_str(&kif).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(back.moves[1].special, jkf.moves[1].special);

        // `normalize` read the board all the same: one that is a handicap's layout was
        // folded into that preset, and its hands were checked. So 角落ち next to the
        // board of 香落ち was played and written as 香落ち, and 100 pawns in a hand
        // nothing reads made the record an error.
        use crate::jkf::{Initial, Preset};
        use shogi_core::PartialPosition;
        let pos = PartialPosition::try_from(&Initial {
            preset: Preset::PresetKY,
            data: None,
        })
        .expect("a preset converts");
        let ky = serde_json::to_string(&Initial::from(&pos).data).expect("serializes");
        let p34 = r#"{"color":1,"from":{"x":3,"y":3},"to":{"x":3,"y":4},"piece":"FU"}"#;
        let ka = |data: &str| {
            let json = format!(
                r#"{{"header":{{}},"initial":{{"preset":"KA"{data}}},"moves":[{{}},{{"move":{p34}}}]}}"#
            );
            parse_jkf_str(&json).unwrap_or_else(|e| panic!("{json}: {e}"))
        };
        let (jkf, without) = (ka(&format!(r#","data":{ky}"#)), ka(""));
        assert_eq!(jkf.to_usi_owned(), without.to_usi_owned());
        let kif = jkf.to_kif_owned();
        assert!(kif.starts_with("手合割：角落ち\n"), "{kif}");
        let hand100 = r#"{"FU":100,"KY":0,"KE":0,"GI":0,"KI":0,"KA":0,"HI":0}"#;
        let json = record(&format!(r#"{{"move":{p76}}}"#)).replacen(hand, hand100, 1);
        let jkf = parse_jkf_str(&json).unwrap_or_else(|e| panic!("{json}: {e}"));
        assert_eq!(jkf.to_usi_owned(), "startpos moves 7g7f");
    }

    #[test]
    fn kif_hand_counts_round_trip() {
        use crate::converter::ToKif;
        use crate::error::NormalizeError;
        use crate::jkf::*;
        use crate::normalizer::MAX_HAND_COUNT;

        let mut board = [[Piece::default(); 9]; 9];
        board[4][0] = Piece {
            color: Some(Color::White),
            kind: Some(Kind::OU),
        };
        board[4][8] = Piece {
            color: Some(Color::Black),
            kind: Some(Kind::OU),
        };
        let with_pawns = |n: u8| JsonKifuFormat {
            header: Default::default(),
            initial: Some(Initial {
                preset: Preset::PresetOther,
                data: Some(StateFormat {
                    color: Color::Black,
                    board,
                    hands: [
                        Hand {
                            FU: n,
                            ..Hand::default()
                        },
                        Hand::default(),
                    ],
                }),
            }),
            moves: vec![MoveFormat::default()],
        };

        // The counts from the issue, plus the bound. 19 and above used to render as
        // something the parser could not read: the hands line fell through to
        // `information_line_keyvalue` and the hand was lost without an error.
        for n in [18, 19, 20, 21, MAX_HAND_COUNT] {
            let kif = with_pawns(n).to_kif_owned();
            let back = parse_kif_str(&kif).unwrap_or_else(|e| panic!("{n}: {e}"));
            let data = back.initial.and_then(|i| i.data).expect("initial data");
            assert_eq!(data.hands[0].FU, n, "{n}");
        }

        // Past that a kifu has no notation for the count, so it is an error naming the
        // piece rather than output this crate cannot read back.
        let mut jkf = with_pawns(MAX_HAND_COUNT + 1);
        assert_eq!(
            jkf.normalize(),
            Err(NormalizeError::HandCountOutOfRange(Kind::FU, 100))
        );
    }

    #[test]
    fn kif_unreadable_hands_line_is_an_error() {
        // A hands line the parser cannot read used to be picked up by the key-value rule
        // and stored as `header["先手の持駒"]`: the call returned `Ok`, the position came
        // back with no hand, and writing it out produced two 先手の持駒 lines.
        let board = "  ９ ８ ７ ６ ５ ４ ３ ２ １\n+---------------------------+\n| ・ ・ ・ ・v玉 ・ ・ ・ ・|一\n| ・ ・ ・ ・ ・ ・ ・ ・ ・|二\n| ・ ・ ・ ・ ・ ・ ・ ・ ・|三\n| ・ ・ ・ ・ ・ ・ ・ ・ ・|四\n| ・ ・ ・ ・ ・ ・ ・ ・ ・|五\n| ・ ・ ・ ・ ・ ・ ・ ・ ・|六\n| ・ ・ ・ ・ ・ ・ ・ ・ ・|七\n| ・ ・ ・ ・ ・ ・ ・ ・ ・|八\n| ・ ・ ・ ・ 玉 ・ ・ ・ ・|九\n+---------------------------+\n";
        let kif = format!("手合割：その他\n後手の持駒：なし\n{board}先手の持駒：歩百　\n手数----指手---------消費時間--\n");
        let err = parse_kif_str(&kif).expect_err("should not be accepted");
        assert!(matches!(err, ParseError::Kif(_)), "{err:?}");

        // The same file with a count the format can express is read as a hand, not as a
        // header entry.
        let kif = kif.replace("歩百", "歩九十九");
        let jkf = parse_kif_str(&kif).expect("should parse");
        assert!(!jkf.header.contains_key("先手の持駒"));
        let data = jkf.initial.and_then(|i| i.data).expect("initial data");
        assert_eq!(data.hands[0].FU, 99);
    }

    #[test]
    fn kif_initial_bookmark_comment() {
        use crate::jkf::MoveFormat;

        // `&` marks the position a reader should open on. `not_move_line` excludes `*`
        // but not `&`, so skipping more than the 手数 header before the move block ate
        // the bookmark and `moves[0].comments` lost it.
        let kif = "手合割：平手\n手数----指手---------消費時間--\n&読み込み時表示\n*ふつうのコメント\n   1 ７六歩(77)\n";
        let jkf = parse_kif_str(kif).expect("should parse");
        assert_eq!(
            jkf.moves
                .first()
                .and_then(|mf: &MoveFormat| mf.comments.clone()),
            Some(vec![
                String::from("&読み込み時表示"),
                String::from("ふつうのコメント"),
            ])
        );
    }

    #[test]
    fn kif_handicap_with_a_fork() {
        use crate::jkf::Color;

        // 上手 moves first in a handicap game, but the parser colours every move from
        // the ply's parity and `normalize` inverts them afterwards. That inversion has
        // to reach the moves inside a `変化` block as well: it did not, so the fork kept
        // the parity colours, disagreed with the position, and the whole record was
        // rejected with `Invalid color`.
        let kif = "手合割：香落ち\n手数----指手---------消費時間--\n   1 ５四歩(53)\n   2 ７六歩(77)\n   3 ５二飛(82)\n\n変化：3手\n   3 ３四歩(33)\n";
        let jkf = parse_kif_str(kif).expect("should parse");

        let colors = |moves: &[crate::jkf::MoveFormat]| -> Vec<Color> {
            moves
                .iter()
                .filter_map(|mf| mf.move_.map(|m| m.color))
                .collect()
        };
        assert_eq!(
            colors(&jkf.moves),
            [Color::White, Color::Black, Color::White]
        );
        // The fork replaces ply 3, so it starts on the same side.
        let forks = jkf.moves[3].forks.as_ref().expect("fork at ply 3");
        assert_eq!(colors(&forks[0]), [Color::White]);
    }

    #[test]
    fn write_then_parse_round_trips_the_corpus() -> Result<()> {
        use crate::converter::{ToCsa, ToKi2, ToKif};
        use crate::jkf::{Color, Initial, Kind, MoveFormat, MoveSpecial};
        use shogi_core::ToUsi;

        // Every other fixture test stops at input -> JKF; nothing checked that the
        // writers emit something these parsers can read. That is the property #20 and
        // #21 touch, and 0.2.2 did not have it: its own `csa2kif` output for a
        // White-to-move board diagram was rejected by its own parser.
        //
        // KI2 carries no from-square and no times, so compare the initial position and
        // the part of each move every format does carry, and the special that ends each
        // line, which every format writes. KIF and KI2 carry forks too, which CSA has no
        // way to write, so a record written as CSA is compared without them.
        #[derive(Debug, PartialEq)]
        enum Entry {
            // (color, piece, to.x, to.y, promote)
            Move(Color, Kind, u8, u8, Option<bool>),
            Special(MoveSpecial),
        }
        #[derive(Debug, PartialEq)]
        struct Node {
            entry: Option<Entry>,
            forks: Vec<Vec<Node>>,
        }
        // A line is played up to its first special, and written up to there in KI2. An
        // entry with a move as well is that move.
        fn line(moves: &[MoveFormat]) -> Vec<Node> {
            let end = moves
                .iter()
                .position(|mf| mf.move_.is_none() && mf.special.is_some())
                .map_or(moves.len(), |i| i + 1);
            moves[..end]
                .iter()
                .map(|mf| Node {
                    entry: match (mf.move_, mf.special) {
                        (Some(m), _) => {
                            Some(Entry::Move(m.color, m.piece, m.to.x, m.to.y, m.promote))
                        }
                        (None, special) => special.map(Entry::Special),
                    },
                    forks: mf.forks.iter().flatten().map(|fork| line(fork)).collect(),
                })
                .collect()
        }
        fn essence(jkf: &JsonKifuFormat) -> (Option<Initial>, Vec<Node>) {
            (jkf.initial, line(jkf.moves.get(1..).unwrap_or_default()))
        }

        for (dir, ext) in [
            ("data/tests/csa", "csa"),
            ("data/tests/kif", "kif"),
            ("data/tests/ki2", "ki2"),
            ("data/tests/csa", "json"),
            ("data/tests/kif", "json"),
            ("data/tests/ki2", "json"),
        ] {
            for entry in Path::new(dir).read_dir()? {
                let path = entry?.path();
                if path.extension() != Some(OsStr::new(ext)) {
                    continue;
                }
                let original = match ext {
                    "csa" => parse_csa_file(&path),
                    "kif" => parse_kif_file(&path),
                    "json" => parse_jkf_file(&path),
                    _ => parse_ki2_file(&path),
                }
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
                // Into every format from every format, not only back into its own. Into
                // CSA it used to be only from CSA: the writer wrote a `'` with no text for
                // an empty comment, where the csa crate stops and drops the rest of the
                // record without an error, so `oui202106290101.kif`, which has empty
                // ones, read back with 1 of its 104 moves. A comment holding an ASCII
                // comma still cuts the record short; no fixture has one.
                let written = [
                    ("KIF", parse_kif_str(&original.to_kif_owned())),
                    ("KI2", parse_ki2_str(&original.to_ki2_owned())),
                    ("CSA", parse_csa_str(&original.to_csa_owned())),
                ];
                for (format, reparsed) in written {
                    let reparsed = reparsed.unwrap_or_else(|e| {
                        panic!(
                            "{} as {format}: reading our own output back: {e}",
                            path.display()
                        )
                    });
                    let (initial, mut line) = essence(&original);
                    if format == "CSA" {
                        line.iter_mut().for_each(|node| node.forks.clear());
                    }
                    assert_eq!(
                        (initial, line),
                        essence(&reparsed),
                        "{} as {format}",
                        path.display()
                    );
                    // `essence` has no from-square, so compare the moves as played too: a
                    // drop written as a move of the same piece reads back as another game.
                    assert_eq!(
                        original.to_usi_owned(),
                        reparsed.to_usi_owned(),
                        "{} as {format}: USI",
                        path.display()
                    );
                }
            }
        }
        Ok(())
    }

    #[test]
    fn utf8_fixtures_match_their_shift_jis_twins() -> Result<()> {
        // `.kifu` / `.ki2u` are the same records as their `.kif` / `.ki2` twins, so any
        // difference between the two parses is a bug in decoding. Walking from the UTF-8
        // side skips `oui202106290101.kif`, which has no twin.
        for (dir, utf8, shift_jis) in [
            ("data/tests/kif", "kifu", "kif"),
            ("data/tests/ki2", "ki2u", "ki2"),
        ] {
            let parse = |path: &Path| match utf8 {
                "kifu" => parse_kif_file(path),
                _ => parse_ki2_file(path),
            };
            let mut pairs = 0;
            for entry in Path::new(dir).read_dir()? {
                let path = entry?.path();
                if path.extension() != Some(OsStr::new(utf8)) {
                    continue;
                }
                let twin = path.with_extension(shift_jis);
                let from_utf8 = parse(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
                let from_shift_jis =
                    parse(&twin).unwrap_or_else(|e| panic!("{}: {e}", twin.display()));
                assert_eq!(from_utf8, from_shift_jis, "{}", path.display());
                pairs += 1;
            }
            assert!(pairs > 0, "no .{utf8} fixtures in {dir}");
        }
        Ok(())
    }

    #[test]
    fn jkf_drop_marked_uchi() {
        use crate::converter::ToKif;
        use crate::jkf::*;

        // A drop that a piece on the board could also make is written 打. JKF spells it
        // as no from-square plus `relative: "H"`, which is what json-kifu-format and
        // `normalize` itself write. `normalize` still looked for a from-square for it on
        // the board: with one gold that could step to 5八 the drop became that gold's
        // move, and with two it was rejected as ambiguous.
        for golds in ["P+69KI\n", "P+69KI\nP+49KI\n"] {
            let csa = format!("V2.2\nP-51OU\nP+59OU\n{golds}P+00KI\n+\n");
            let mut jkf = parse_csa_str(&csa).expect("should parse");
            jkf.moves.push(MoveFormat {
                move_: Some(MoveMoveFormat {
                    color: Color::Black,
                    from: None,
                    to: PlaceFormat { x: 5, y: 8 },
                    piece: Kind::KI,
                    same: None,
                    promote: None,
                    capture: None,
                    relative: Some(Relative::H),
                }),
                ..Default::default()
            });
            jkf.normalize().unwrap_or_else(|e| panic!("{golds}: {e}"));
            assert_eq!(jkf.moves[1].move_.map(|m| m.from), Some(None), "{golds}");
            let kif = jkf.to_kif_owned();
            assert!(kif.ends_with("   1 ５八金打\n"), "{kif}");
        }
    }

    #[test]
    fn jkf_same_false_is_not_dou() {
        use crate::converter::{ToKi2, ToKif};

        // JKF's `same` says 同 only when it is `true`. Any value did, so a move marked
        // `false` was played to the square of the move before it: on the first move there
        // is none, and the record was rejected with "No previous move"; on a later move or
        // a drop the move was another, which the position rejected, or a different game.
        let line = |moves: &[&str]| {
            format!(
                r#"{{"header":{{}},"moves":[{{}},{}]}}"#,
                moves
                    .iter()
                    .map(|mv| format!(r#"{{"move":{mv}}}"#))
                    .collect::<Vec<_>>()
                    .join(",")
            )
        };
        let p76 =
            r#"{"color":0,"from":{"x":7,"y":7},"to":{"x":7,"y":6},"piece":"FU","same":false}"#;
        let p34 =
            r#"{"color":1,"from":{"x":3,"y":3},"to":{"x":3,"y":4},"piece":"FU","same":false}"#;
        let b22 =
            r#"{"color":0,"from":{"x":8,"y":8},"to":{"x":2,"y":2},"piece":"KA","promote":true}"#;
        let s22 = r#"{"color":1,"from":{"x":3,"y":1},"to":{"x":2,"y":2},"piece":"GI","same":true}"#;
        let b45 = r#"{"color":0,"to":{"x":4,"y":5},"piece":"KA","same":false}"#;
        for (moves, expected) in [
            (vec![p76], "▲76"),
            (vec![p76, p34], "▲76 △34"),
            (vec![p76, p34, b22, s22, b45], "▲76 △34 ▲22 △22 ▲45"),
        ] {
            let json = line(&moves);
            let jkf = parse_jkf_str(&json).unwrap_or_else(|e| panic!("{json}: {e}"));
            assert_eq!(tree(&jkf.moves[1..]), expected, "{json}");
            // `normalize` puts `None` for a move that is not 同, as for any other.
            let same = jkf.moves[1..]
                .iter()
                .map(|mf| mf.move_.and_then(|mmf| mmf.same))
                .collect::<Vec<_>>();
            let mut dou = vec![None; moves.len()];
            if moves.len() > 3 {
                dou[3] = Some(true);
            }
            assert_eq!(same, dou, "{json}");
        }

        // The writers write 同 only for `true` too, in a value built by hand that has not
        // been through `normalize`.
        let mut jkf = parse_kif_str(
            "手合割：平手\n手数----指手---------消費時間--\n   1 ７六歩(77)\n   2 ３四歩(33)\n",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        if let Some(mmf) = &mut jkf.moves[2].move_ {
            mmf.same = Some(false);
        }
        let kif = jkf.to_kif_owned();
        assert!(kif.contains("   2 ３四歩(33)"), "{kif}");
        let ki2 = jkf.to_ki2_owned();
        assert!(ki2.contains("△３四歩"), "{ki2}");
    }

    #[test]
    fn a_leading_byte_order_mark_is_skipped() {
        use crate::jkf::{Kind, Preset};
        use std::path::PathBuf;

        // `parse_*_str` read a byte order mark as the start of the first line, so that a
        // header there was misread or lost: `\u{feff}手合割：香落ち` lost the handicap.
        // JKF was rejected, from a file too, as serde_json takes none.
        let bom = |s: &str| format!("\u{feff}{s}");
        let csa = "V2.2\nPI82HI22KA\n+\n+7776FU\n";
        let kif = "手合割：香落ち\n手数----指手---------消費時間--\n   1 ５四歩(53)\n";
        let ki2 = "手合割：香落ち\n△５四歩\n";
        let json = r#"{"header":{},"initial":{"preset":"KY"},"moves":[{},{"move":{"color":1,"from":{"x":5,"y":3},"to":{"x":5,"y":4},"piece":"FU"}}]}"#;
        for (s, parse) in [
            (csa, parse_csa_str as fn(&str) -> _),
            (kif, parse_kif_str),
            (ki2, parse_ki2_str),
            (json, parse_jkf_str),
        ] {
            let expected = parse(s).unwrap_or_else(|e| panic!("{s}: {e}"));
            let read = parse(&bom(s)).unwrap_or_else(|e| panic!("{s}: {e}"));
            assert_eq!(read, expected, "{s}");
        }
        let jkf = parse_kif_str(&bom(kif)).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(jkf.initial.map(|i| i.preset), Some(Preset::PresetKY));
        let jkf = parse_csa_str(&bom(csa)).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(jkf.moves[1].move_.map(|mmf| mmf.piece), Some(Kind::FU));
        // Only one is skipped: a second is the start of the first line, as before.
        assert!(parse_kif_str(&bom(&bom(kif))).is_err());

        // An error points at the same place with the mark as without it, a last line with
        // no line ending included, which the parser adds.
        for (s, parse, at) in [
            (
                "▲２六歩 △８四歩\n投了",
                parse_ki2_str as fn(&str) -> _,
                "at line 2",
            ),
            (
                "手合割：平手\n   1 ７六歩(77)\n   2 ３四歩(3",
                parse_kif_str,
                "at line 3",
            ),
        ] {
            let message = |s: &str| match parse(s) {
                Err(ParseError::Kif(message) | ParseError::Ki2(message)) => message,
                other => panic!("{s}: {other:?}"),
            };
            let expected = message(s);
            assert!(expected.contains(at), "{expected}");
            assert_eq!(message(&bom(s)), expected, "{s}");
        }

        // The files: JKF is read as bytes, and the mark taken off them, and CSA goes
        // through `parse_csa_str`. A KIF or KI2 file is decoded with encoding_rs, which
        // took it off already.
        let dir = std::env::temp_dir();
        let id = std::process::id();
        for (name, content, parse) in [
            (
                format!("shogi-kifu-converter-{id}-bom.jkf"),
                bom(json),
                parse_jkf_file::<PathBuf> as fn(PathBuf) -> _,
            ),
            (
                format!("shogi-kifu-converter-{id}-bom.csa"),
                bom(csa),
                parse_csa_file::<PathBuf>,
            ),
            (
                format!("shogi-kifu-converter-{id}-bom.kifu"),
                bom(kif),
                parse_kif_file::<PathBuf>,
            ),
        ] {
            let path = dir.join(&name);
            std::fs::write(&path, &content).unwrap_or_else(|e| panic!("{name}: {e}"));
            let read = parse(path.clone());
            std::fs::remove_file(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
            let read = read.unwrap_or_else(|e| panic!("{name}: {e}"));
            let expected = [parse_jkf_str, parse_csa_str, parse_kif_str]
                .iter()
                .find_map(|parse| parse(&content).ok())
                .unwrap_or_else(|| panic!("{name}"));
            assert_eq!(read, expected, "{name}");
        }
    }

    #[test]
    fn jkf_move_with_no_from_is_a_drop() {
        use crate::jkf::*;
        use shogi_core::ToUsi;

        // JKF gives every move but a drop its from-square, and `relative` is optional, so
        // a move with no from-square is a drop whether or not it is marked 打. Unmarked,
        // it was given a from-square from the board like a KI2 move: with one gold that
        // could step to 5八 the drop became that gold's move, and with two it was
        // rejected as ambiguous.
        for golds in ["P+69KI\n", "P+69KI\nP+49KI\n"] {
            let csa = format!("V2.2\nP-51OU\nP+59OU\n{golds}P+00KI\n+\n");
            let mut jkf = parse_csa_str(&csa).expect("should parse");
            jkf.moves.push(MoveFormat {
                move_: Some(MoveMoveFormat {
                    color: Color::Black,
                    from: None,
                    to: PlaceFormat { x: 5, y: 8 },
                    piece: Kind::KI,
                    same: None,
                    promote: None,
                    capture: None,
                    relative: None,
                }),
                ..Default::default()
            });
            let json = serde_json::to_string(&jkf).expect("serializes");
            let jkf = parse_jkf_str(&json).unwrap_or_else(|e| panic!("{golds}: {e}"));
            assert_eq!(jkf.moves[1].move_.map(|m| m.from), Some(None), "{golds}");
            let usi = jkf.to_usi_owned();
            assert!(usi.ends_with(" moves G*5h"), "{usi}");
        }

        // A minimal JKF, as a producer may write it: the knight drop on 3三 has neither
        // a from-square nor 打, and the knight on 2一 could also move there. It was read
        // as 2一→3三, a different game.
        let json = r#"{"header":{},"moves":[{},
            {"move":{"from":{"x":7,"y":7},"to":{"x":7,"y":6},"color":0,"piece":"FU"}},
            {"move":{"from":{"x":3,"y":3},"to":{"x":3,"y":4},"color":1,"piece":"FU"}},
            {"move":{"from":{"x":8,"y":9},"to":{"x":7,"y":7},"color":0,"piece":"KE"}},
            {"move":{"from":{"x":2,"y":2},"to":{"x":7,"y":7},"color":1,"piece":"KA","promote":true}},
            {"move":{"from":{"x":8,"y":8},"to":{"x":7,"y":7},"color":0,"piece":"KA"}},
            {"move":{"to":{"x":3,"y":3},"color":1,"piece":"KE"}}]}"#;
        let jkf = parse_jkf_str(json).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            jkf.to_usi_owned(),
            "startpos moves 7g7f 3c3d 8i7g 2b7g+ 8h7g N*3c"
        );
    }

    #[test]
    fn a_drop_cannot_promote_or_capture() {
        use crate::jkf::*;

        // A dropped piece goes down unpromoted on an empty square. A drop marked as
        // promoting was played as a plain drop and kept `promote: true`, which the CSA
        // writer then wrote as a promoted piece dropped, and that does not read back.
        let head = "手合割：平手\n手数----指手---------消費時間--\n   1 ７六歩(77)\n   2 ３四歩(33)\n   3 ２二角成(88)\n   4 同　銀(31)\n";
        let err = parse_kif_str(&format!("{head}   5 ５五角成打\n")).expect_err("KIF 成打");
        assert!(matches!(err, ParseError::Normalize(_)), "{err:?}");
        let ki2 = "▲７六歩 △３四歩 ▲２二角成 △同銀 ▲５五角打成\n";
        let err = parse_ki2_str(ki2).expect_err("KI2 打成");
        assert!(matches!(err, ParseError::Normalize(_)), "{err:?}");
        let drop = |promote, capture| {
            let mut jkf = parse_kif_str(head).expect("should parse");
            jkf.moves.push(MoveFormat {
                move_: Some(MoveMoveFormat {
                    color: Color::Black,
                    from: None,
                    to: PlaceFormat { x: 5, y: 5 },
                    piece: Kind::KA,
                    same: None,
                    promote,
                    capture,
                    relative: None,
                }),
                ..Default::default()
            });
            parse_jkf_str(&serde_json::to_string(&jkf).expect("serializes"))
        };
        let err = drop(Some(true), None).expect_err("JKF promoting drop");
        assert!(matches!(err, ParseError::Normalize(_)), "{err:?}");
        // Nor does it take anything, or decline a promotion.
        let jkf = drop(Some(false), Some(Kind::FU)).expect("should parse");
        let mv = jkf.moves[5].move_.expect("a move");
        assert_eq!((mv.promote, mv.capture), (None, None));
    }

    #[test]
    fn jkf_fixtures_read_back_unchanged() -> Result<()> {
        // Each fixture is a normalized record, so reading it as JKF must give it back as
        // it is. Three of them failed on the drops above.
        let mut files = 0;
        for dir in ["data/tests/csa", "data/tests/kif", "data/tests/ki2"] {
            for entry in Path::new(dir).read_dir()? {
                let path = entry?.path();
                if path.extension() != Some(OsStr::new("json")) {
                    continue;
                }
                let plain: JsonKifuFormat =
                    serde_json::from_reader(BufReader::new(File::open(&path)?))
                        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
                let parsed =
                    parse_jkf_file(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
                assert_eq!(parsed, plain, "{}", path.display());
                files += 1;
            }
        }
        assert!(files > 0, "no JSON fixtures");
        Ok(())
    }

    #[test]
    fn ki2_initial_side_to_move() {
        use crate::converter::ToKi2;
        use crate::jkf::*;

        // `write_initial_data` and `informations` are shared, so #20's 後手番 line and the
        // hands rule it sits next to are on the KI2 path too — which had no coverage.
        let mut board = [[Piece::default(); 9]; 9];
        board[4][0] = Piece {
            color: Some(Color::White),
            kind: Some(Kind::OU),
        };
        board[4][8] = Piece {
            color: Some(Color::Black),
            kind: Some(Kind::OU),
        };
        let jkf = JsonKifuFormat {
            header: Default::default(),
            initial: Some(Initial {
                preset: Preset::PresetOther,
                data: Some(StateFormat {
                    color: Color::White,
                    board,
                    hands: [Hand::default(); 2],
                }),
            }),
            moves: vec![MoveFormat::default()],
        };
        let ki2 = jkf.to_ki2_owned();
        assert!(ki2.contains("後手番\n"), "{ki2}");
        let back = parse_ki2_str(&ki2).expect("should parse");
        let data = back.initial.and_then(|i| i.data).expect("initial data");
        assert_eq!(data.color, Color::White);
    }

    #[test]
    fn csa_to_jkf() -> Result<()> {
        let dir = Path::new("data/tests/csa");
        for entry in dir.read_dir()? {
            // Parse and convert CSA to JKF
            let mut path = entry?.path();
            if path.extension() != Some(OsStr::new("csa")) {
                continue;
            }
            let jkf = match parse_csa_file(&path) {
                Ok(jkf) => jkf,
                Err(err) => panic!("failed to parse csa {}: {err}", path.display()),
            };
            // Load exptected JSON
            assert!(path.set_extension("json"));
            let file = File::open(&path)?;
            let mut expected = serde_json::from_reader::<_, JsonKifuFormat>(BufReader::new(file))
                .expect("failed to parse json");
            // Remove all move comments (they cannot be restored from csa...)
            expected.moves.iter_mut().for_each(|m| m.comments = None);

            assert_eq!(expected, jkf, "different from expected: {}", path.display());
        }
        Ok(())
    }

    #[test]
    fn kif_to_jkf() -> Result<()> {
        let dir = Path::new("data/tests/kif");
        for entry in dir.read_dir()? {
            // Parse and convert KIF to JKF, and serialize to Value
            let mut path = entry?.path();
            if path.extension() != Some(OsStr::new("kif")) {
                continue;
            }
            let jkf = match parse_kif_file(&path) {
                Ok(jkf) => jkf,
                Err(err) => {
                    panic!("failed to parse kif file {}: {err}", path.display());
                }
            };
            let val = serde_json::to_value(&jkf).expect("failed to serialize jkf");
            // Load exptected JSON Value
            assert!(path.set_extension("json"));
            let file = File::open(&path)?;
            let expected = serde_json::from_reader::<_, Value>(BufReader::new(file))
                .expect("failed to parse json");

            assert_eq!(expected, val, "different from expected: {}", path.display());
        }
        Ok(())
    }

    #[test]
    fn ki2_to_jkf() -> Result<()> {
        let dir = Path::new("data/tests/ki2");
        for entry in dir.read_dir()? {
            // Parse and convert KI2 to JKF, and serialize to Value
            let mut path = entry?.path();
            if path.extension() != Some(OsStr::new("ki2")) {
                continue;
            }
            let jkf = match parse_ki2_file(&path) {
                Ok(jkf) => jkf,
                Err(err) => {
                    panic!("failed to parse ki2 file {}: {err}", path.display());
                }
            };
            let val = serde_json::to_value(&jkf).expect("failed to serialize jkf");
            // Load exptected JSON Value
            assert!(path.set_extension("json"));
            let file = File::open(&path)?;
            let expected = serde_json::from_reader::<_, Value>(BufReader::new(file))
                .expect("failed to parse json");

            assert_eq!(expected, val, "different from expected: {}", path.display());
        }
        Ok(())
    }
}
