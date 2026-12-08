use crate::jkf::*;
use crate::normalizer::MAX_HAND_COUNT;
use std::collections::HashMap;
use std::fmt::{Result, Write};

const SANYOU_SUJI: [char; 9] = ['１', '２', '３', '４', '５', '６', '７', '８', '９'];
const KANSUJI: [char; 9] = ['一', '二', '三', '四', '五', '六', '七', '八', '九'];

/// Files are 1..=9. Writes nothing for anything else. `normalize` rejects such a square
/// in every move it replays, so only a hand-built value or a move after a special has
/// one, and like [`write_kansuji`] this returns `fmt::Result` and has no way to say what
/// it could not write, so it must not panic.
pub(super) fn write_sanyou_suji<W: Write>(num: u8, sink: &mut W) -> Result {
    if let Some(&c) = num
        .checked_sub(1)
        .and_then(|i| SANYOU_SUJI.get(usize::from(i)))
    {
        sink.write_char(c)?;
    }
    Ok(())
}

/// A rank is 1..=9, but a hand count runs up to [`MAX_HAND_COUNT`], so spell the tens
/// place too. Writes nothing for 0.
///
/// `normalize` rejects a larger count, and replays every move up to the first special,
/// so the clamp below and 0 come only from a hand-built value or a move after a special:
/// this returns `fmt::Result` and has no way to say which piece it could not write, so
/// it must not panic either.
pub(super) fn write_kansuji<W: Write>(num: u8, sink: &mut W) -> Result {
    let num = num.min(MAX_HAND_COUNT);
    let (tens, ones) = (num / 10, num % 10);
    if tens > 0 {
        if tens > 1 {
            sink.write_char(KANSUJI[tens as usize - 1])?;
        }
        sink.write_char('十')?;
    }
    if ones > 0 {
        sink.write_char(KANSUJI[ones as usize - 1])?;
    }
    Ok(())
}

fn write_board_kind<W: Write>(kind: Kind, sink: &mut W) -> Result {
    match kind {
        Kind::FU => sink.write_char('歩')?,
        Kind::KY => sink.write_char('香')?,
        Kind::KE => sink.write_char('桂')?,
        Kind::GI => sink.write_char('銀')?,
        Kind::KI => sink.write_char('金')?,
        Kind::KA => sink.write_char('角')?,
        Kind::HI => sink.write_char('飛')?,
        Kind::OU => sink.write_char('玉')?,
        Kind::TO => sink.write_char('と')?,
        Kind::NY => sink.write_char('杏')?,
        Kind::NK => sink.write_char('圭')?,
        Kind::NG => sink.write_char('全')?,
        Kind::UM => sink.write_char('馬')?,
        Kind::RY => sink.write_char('龍')?,
    }
    Ok(())
}

fn write_hand<W: Write>(hand: &Hand, sink: &mut W) -> Result {
    for (c, num) in [
        ('飛', hand.HI),
        ('角', hand.KA),
        ('金', hand.KI),
        ('銀', hand.GI),
        ('桂', hand.KE),
        ('香', hand.KY),
        ('歩', hand.FU),
    ] {
        if num > 0 {
            sink.write_char(c)?;
            if num > 1 {
                write_kansuji(num, sink)?;
            }
            sink.write_char('　')?;
        }
    }
    Ok(())
}

fn write_initial_data<W: Write>(data: &StateFormat, sink: &mut W) -> Result {
    sink.write_str("手合割：その他\n")?;
    sink.write_str("後手の持駒：")?;
    if data.hands[1] != Hand::default() {
        write_hand(&data.hands[1], sink)?;
    } else {
        sink.write_str("なし")?;
    }
    sink.write_char('\n')?;
    sink.write_str("  ９ ８ ７ ６ ５ ４ ３ ２ １\n")?;
    sink.write_str("+---------------------------+\n")?;
    for i in 0..9 {
        sink.write_char('|')?;
        for j in 0..9 {
            let p = data.board[8 - j][i];
            if let (Some(c), Some(kind)) = (p.color, p.kind) {
                match c {
                    Color::Black => sink.write_char(' ')?,
                    Color::White => sink.write_char('v')?,
                };
                write_board_kind(kind, sink)?;
            } else {
                sink.write_str(" ・")?;
            }
        }
        sink.write_char('|')?;
        write_kansuji(i as u8 + 1, sink)?;
        sink.write_char('\n')?;
    }
    sink.write_str("+---------------------------+\n")?;
    sink.write_str("先手の持駒：")?;
    if data.hands[0] != Hand::default() {
        write_hand(&data.hands[0], sink)?;
    } else {
        sink.write_str("なし")?;
    }
    sink.write_char('\n')?;
    // Readers take the absence of this line as Black to move, so it is only written
    // when it says something.
    if data.color == Color::White {
        sink.write_str("後手番\n")?;
    }
    Ok(())
}

fn write_initial_preset<W: Write>(preset: Preset, sink: &mut W) -> Result {
    sink.write_str("手合割：")?;
    match preset {
        Preset::PresetHirate => sink.write_str("平手")?,
        Preset::PresetKY => sink.write_str("香落ち")?,
        Preset::PresetKYR => sink.write_str("右香落ち")?,
        Preset::PresetKA => sink.write_str("角落ち")?,
        Preset::PresetHI => sink.write_str("飛車落ち")?,
        Preset::PresetHIKY => sink.write_str("飛香落ち")?,
        Preset::Preset2 => sink.write_str("二枚落ち")?,
        Preset::Preset3 => sink.write_str("三枚落ち")?,
        Preset::Preset4 => sink.write_str("四枚落ち")?,
        Preset::Preset5 => sink.write_str("五枚落ち")?,
        Preset::Preset5L => sink.write_str("左五枚落ち")?,
        Preset::Preset6 => sink.write_str("六枚落ち")?,
        Preset::Preset7L => sink.write_str("左七枚落ち")?,
        Preset::Preset7R => sink.write_str("右七枚落ち")?,
        Preset::Preset8 => sink.write_str("八枚落ち")?,
        Preset::Preset10 => sink.write_str("十枚落ち")?,
        Preset::PresetOther => sink.write_str("その他")?,
    }
    sink.write_char('\n')?;
    Ok(())
}

/// The order KIF files conventionally lead with. `JsonKifuFormat::header` is a
/// `HashMap`, so iterating it directly renders the same record differently between
/// runs; anything not listed here follows in key order.
#[rustfmt::skip]
const HEADER_ORDER: [&str; 12] = [
    "開始日時", "終了日時", "表題", "棋戦", "戦型", "持ち時間",
    "秒読み", "場所", "先手", "下手", "後手", "上手",
];

pub(super) fn write_header<W: Write>(header: &HashMap<String, String>, sink: &mut W) -> Result {
    let mut rest = header
        .keys()
        .map(String::as_str)
        .filter(|k| !HEADER_ORDER.contains(k))
        .collect::<Vec<_>>();
    rest.sort_unstable();
    for k in HEADER_ORDER.into_iter().chain(rest) {
        if let Some(v) = header.get(k) {
            sink.write_str(k)?;
            sink.write_char('：')?;
            sink.write_str(v)?;
            sink.write_char('\n')?;
        }
    }
    Ok(())
}

pub(super) fn write_initial<W: Write>(
    initial: &Option<Initial>,
    omit_hirate: bool,
    sink: &mut W,
) -> Result {
    if let Some(initial) = initial {
        // JKF reads `data` only with the OTHER preset, and so do the replay, `to_usi` and
        // the side the KIF writer counts the plies from. A board next to another preset
        // is not the position.
        match (initial.preset, &initial.data) {
            (Preset::PresetOther, Some(data)) => write_initial_data(data, sink)?,
            (Preset::PresetHirate, _) if omit_hirate => {}
            (preset, _) => write_initial_preset(preset, sink)?,
        }
    }
    Ok(())
}

/// Writes `comments` a line each, after `*`, or as they are for a `&` bookmark.
///
/// A comment with a line break in it is written as that many lines, each after its own
/// `*`, as tsshogi writes one. The text after a break used to go out bare, and read back
/// as whatever it looked like: a move, a `まで…` line, or a 変化 block, which became a
/// fork.
///
/// A `\r` breaks a line too, but for one just before `\n` or at the very end, which only
/// ends the line it is on. The parsers end a line at `\n` or `\r\n` only, and stop at a
/// `\r` before anything else, so a comment line with one did not read back, nor the
/// record with it.
///
/// A comment that ends in a line break, `\n` or `\r\n`, ends there, as tsshogi writes
/// one: the break does not start an empty `*` line, which would read back as one more
/// comment.
pub(super) fn write_comments<W: Write>(comments: &[String], sink: &mut W) -> Result {
    for comment in comments {
        let comment = comment.strip_suffix('\n').unwrap_or(comment.as_str());
        let lines = comment
            .split('\n')
            .flat_map(|line| line.strip_suffix('\r').unwrap_or(line).split('\r'));
        for (i, line) in lines.enumerate() {
            if i > 0 || !line.starts_with('&') {
                sink.write_char('*')?;
            }
            sink.write_str(line)?;
            sink.write_char('\n')?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_order_is_stable() {
        // `header` is a `HashMap`, so iterating it directly gave a different line order
        // per run: the same record did not render byte-identically twice.
        let expected = "\
開始日時：2022/07/29
棋戦：テスト
先手：Sente
後手：Gote
備考：ノート
";
        // Fresh maps, since the iteration order is seeded per instance.
        for _ in 0..16 {
            let header = HashMap::from([
                (String::from("後手"), String::from("Gote")),
                (String::from("備考"), String::from("ノート")),
                (String::from("先手"), String::from("Sente")),
                (String::from("棋戦"), String::from("テスト")),
                (String::from("開始日時"), String::from("2022/07/29")),
            ]);
            let mut s = String::new();
            write_header(&header, &mut s).expect("writing to a String cannot fail");
            assert_eq!(s, expected);
        }
    }

    #[test]
    fn kansuji() {
        // 1..=19 are unchanged; 20 used to come out as 十十 and 21 and above panicked.
        #[rustfmt::skip]
        let cases = [
            (1, "一"), (9, "九"), (10, "十"), (11, "十一"), (18, "十八"), (19, "十九"),
            (20, "二十"), (21, "二十一"), (30, "三十"), (90, "九十"), (99, "九十九"),
        ];
        for (num, expected) in cases {
            let mut s = String::new();
            write_kansuji(num, &mut s).expect("writing to a String cannot fail");
            assert_eq!(s, expected, "{num}");
        }
    }

    #[test]
    fn sanyou_suji_out_of_range() {
        // A file is 1..=9; anything else used to index out of bounds, or underflow in
        // debug. `normalize` rejects such a square up to the first special, so only a
        // hand-built value or a move after a special gets here.
        for num in [0, 10, u8::MAX] {
            let mut s = String::new();
            write_sanyou_suji(num, &mut s).expect("writing to a String cannot fail");
            assert_eq!(s, "", "{num}");
        }
        let mut s = String::new();
        write_sanyou_suji(9, &mut s).expect("writing to a String cannot fail");
        assert_eq!(s, "９");
    }

    #[test]
    fn kansuji_out_of_range() {
        // The clamp is what a hand-built count or rank gets, and so does a rank after a
        // special, in debug builds too: a debug assertion in front of it made the
        // writers panic there.
        let mut s = String::new();
        write_kansuji(u8::MAX, &mut s).expect("writing to a String cannot fail");
        assert_eq!(s, "九十九");
    }

    #[test]
    fn hand_with_a_large_count() {
        // `Hand` counts are `u8`, and a `Position` built from SFEN can hold more of a
        // piece than a legal game ever does, up to the bound `normalize` enforces.
        let hand = Hand {
            FU: MAX_HAND_COUNT,
            HI: 20,
            ..Hand::default()
        };
        let mut s = String::new();
        write_hand(&hand, &mut s).expect("writing to a String cannot fail");
        assert_eq!(s, "飛二十　歩九十九　");
    }
}
