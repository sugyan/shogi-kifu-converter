use super::kakinoki::{
    write_comments, write_header, write_initial, write_kansuji, write_sanyou_suji,
};
use crate::jkf::*;
use crate::normalizer::{initial_side_to_move, side_to_move_at};
use std::fmt::{Error, Result, Write};

/// A type that is convertible to KI2 format.
pub trait ToKi2 {
    /// Write `self` in KI2 format.
    ///
    /// This function returns Err(core::fmt::Error)
    /// if and only if it fails to write to `sink`.
    ///
    /// A line of moves stops at its first special, which is written as the `まで…` line
    /// that says how the game ended: a KI2 record ends at its result, and the moves after
    /// one are not played. The line is in tsshogi's words, which read back as the same
    /// special but for these, written as the KIF writer writes them:
    ///
    /// - A foul by the side to move, `+ILLEGAL_ACTION` with Black to move or
    ///   `-ILLEGAL_ACTION` with White to move, is its 反則負け, which reads back as
    ///   ILLEGAL_MOVE.
    /// - HIKIWAKE, a draw declared, is 持将棋, as tsshogi writes it, which reads back as
    ///   JISHOGI.
    /// - MATTA and ERROR have no words in KI2, and are 中断, which reads back as CHUDAN.
    ///
    /// The forks of the moves written follow the main line as `変化：N手` blocks, each
    /// block's own forks right after it.
    ///
    /// A value [`normalize`](JsonKifuFormat::normalize) would reject is written as far as
    /// KI2 can express it: a move entry with neither `move` nor `special` is left out.
    ///
    /// An entry with both a `move` and a `special` is written as its move, and the line
    /// goes on: `normalize` replays it as a move, and the KIF and CSA writers write it so.
    /// The special is left out.
    ///
    /// A special's comments go after its `まで…` line, as tsshogi writes them, and read
    /// back onto it. json-kifu-format reads nothing after that line but 変化 blocks, so it
    /// cannot read such a record, nor `…の入玉勝ち`, which it has no rule for; tsshogi and
    /// this crate's parser read both. Before the `まで…` line they would read back as the
    /// last move's.
    fn to_ki2<W: Write>(&self, sink: &mut W) -> Result;

    /// Returns `self`'s string representation.
    fn to_ki2_owned(&self) -> String {
        let mut s = String::new();
        // guaranteed to be Ok(())
        let result = self.to_ki2(&mut s);
        debug_assert_eq!(result, Ok(()));
        s
    }
}

fn write_move_kind<W: Write>(kind: Kind, sink: &mut W) -> Result {
    match kind {
        Kind::FU => sink.write_str("歩"),
        Kind::KY => sink.write_str("香"),
        Kind::KE => sink.write_str("桂"),
        Kind::GI => sink.write_str("銀"),
        Kind::KI => sink.write_str("金"),
        Kind::KA => sink.write_str("角"),
        Kind::HI => sink.write_str("飛"),
        Kind::OU => sink.write_str("玉"),
        Kind::TO => sink.write_str("と"),
        Kind::NY => sink.write_str("成香"),
        Kind::NK => sink.write_str("成桂"),
        Kind::NG => sink.write_str("成銀"),
        Kind::UM => sink.write_str("馬"),
        Kind::RY => sink.write_str("竜"),
    }
}

// What a `まで…` line calls the sides: 下手 and 上手 in a handicap game, as Kifu for
// Windows writes them, and 先手 and 後手 otherwise. The parser reads either.
#[derive(Clone, Copy)]
struct Sides {
    // The side to move at ply 1.
    first: Color,
    names: [&'static str; 2],
}

impl Sides {
    fn new(initial: &Option<Initial>) -> Self {
        let handicap = initial.as_ref().is_some_and(|initial| {
            !matches!(initial.preset, Preset::PresetHirate | Preset::PresetOther)
        });
        Sides {
            first: initial_side_to_move(initial.as_ref()),
            names: if handicap {
                ["下手", "上手"]
            } else {
                ["先手", "後手"]
            },
        }
    }

    fn name(&self, color: Color) -> &'static str {
        match color {
            Color::Black => self.names[0],
            Color::White => self.names[1],
        }
    }
}

// The `まで…` line for `special` at `ply`, in the words tsshogi writes, and naming the
// side tsshogi names, though in a handicap game by Kifu for Windows' name for it.
fn write_result_line<W: Write>(
    special: MoveSpecial,
    ply: usize,
    sides: Sides,
    sink: &mut W,
) -> Result {
    let to_move = side_to_move_at(sides.first, ply);
    let moved = side_to_move_at(sides.first, ply + 1);
    sink.write_fmt(format_args!("まで{}手で", ply.saturating_sub(1)))?;
    match special {
        MoveSpecial::SpecialToryo => {
            sink.write_fmt(format_args!("{}の勝ち", sides.name(moved)))?;
        }
        MoveSpecial::SpecialTimeUp => {
            sink.write_fmt(format_args!("時間切れにより{}の勝ち", sides.name(moved)))?;
        }
        // 反則勝ち is a win for the side to move, on the foul of the side that moved last:
        // tsshogi and json-kifu-format read it so whichever side the line names. A foul
        // by the side to move is its loss, which can only be written as its 反則負け, as
        // tsshogi and the KIF writer write it, and reads back as ILLEGAL_MOVE.
        MoveSpecial::SpecialIllegalActionBlack | MoveSpecial::SpecialIllegalActionWhite => {
            let offender = if special == MoveSpecial::SpecialIllegalActionBlack {
                Color::Black
            } else {
                Color::White
            };
            let word = if offender == to_move {
                "反則負け"
            } else {
                "反則勝ち"
            };
            sink.write_fmt(format_args!("{}の{}", sides.name(to_move), word))?;
        }
        MoveSpecial::SpecialIllegalMove => {
            sink.write_fmt(format_args!("{}の反則負け", sides.name(to_move)))?;
        }
        MoveSpecial::SpecialKachi => {
            sink.write_fmt(format_args!("{}の入玉勝ち", sides.name(to_move)))?;
        }
        MoveSpecial::SpecialSennichite => sink.write_str("千日手")?,
        // HIKIWAKE declares a draw with the kings entered, that is a 持将棋, and tsshogi
        // writes it as one.
        MoveSpecial::SpecialJishogi | MoveSpecial::SpecialHikiwake => sink.write_str("持将棋")?,
        MoveSpecial::SpecialTsumi => sink.write_str("詰み")?,
        MoveSpecial::SpecialFuzumi => sink.write_str("不詰")?,
        // KI2 has no words for the last two.
        MoveSpecial::SpecialChudan | MoveSpecial::SpecialMatta | MoveSpecial::SpecialError => {
            sink.write_str("中断")?
        }
    }
    sink.write_char('\n')
}

fn write_moves<W: Write>(moves: &[MoveFormat], sides: Sides, sink: &mut W) -> Result {
    if let Some(comments) = moves.first().and_then(|mf| mf.comments.as_ref()) {
        write_comments(comments, sink)?;
    }
    write_line(moves.get(1..).unwrap_or_default(), 1, sides, sink)?;
    Ok(())
}

// Writes `moves`, a line whose first entry is at `ply`, and then the 変化 blocks of the
// moves it writes. Returns whether the output ends in a blank line, which the next block
// then needs no other in front of.
fn write_line<W: Write>(
    moves: &[MoveFormat],
    ply: usize,
    sides: Sides,
    sink: &mut W,
) -> std::result::Result<bool, Error> {
    // A KI2 record ends at its result, so the moves after a special cannot be written:
    // they are not played, and written out they read back as played. An entry with a
    // move as well is that move: see `ToKi2::to_ki2`.
    let end = moves
        .iter()
        .position(|mf| mf.move_.is_none() && mf.special.is_some())
        .map_or(moves.len(), |i| i + 1);
    // An entry with neither a move nor a special has nothing to write. `normalize`
    // rejects one, so only a value built by hand gets here: it is left out, and the plies
    // after it are numbered as if it were not there.
    let mut it = (ply..)
        .zip(
            moves[..end]
                .iter()
                .filter(|mf| mf.move_.is_some() || mf.special.is_some()),
        )
        .peekable();
    let mut forks_stack = Vec::new();
    // Whether the last move written is on a line not yet ended, and whether the line
    // ends in a `まで…` line, which needs no line ending after it.
    let (mut open, mut closed) = (false, false);
    while let Some((i, mf)) = it.next() {
        if let Some(mv) = &mf.move_ {
            match mv.color {
                Color::Black => sink.write_char('▲')?,
                Color::White => sink.write_char('△')?,
            }
            if mv.same == Some(true) {
                sink.write_str("同")?;
            } else {
                write_sanyou_suji(mv.to.x, sink)?;
                write_kansuji(mv.to.y, sink)?;
            }
            write_move_kind(mv.piece, sink)?;
            if let Some(relative) = mv.relative {
                match relative {
                    Relative::L => sink.write_str("左")?,
                    Relative::C => sink.write_str("直")?,
                    Relative::R => sink.write_str("右")?,
                    Relative::U => sink.write_str("上")?,
                    Relative::M => sink.write_str("寄")?,
                    Relative::D => sink.write_str("引")?,
                    Relative::LU => sink.write_str("左上")?,
                    Relative::LM => sink.write_str("左寄")?,
                    Relative::LD => sink.write_str("左引")?,
                    Relative::RU => sink.write_str("右上")?,
                    Relative::RM => sink.write_str("右寄")?,
                    Relative::RD => sink.write_str("右引")?,
                    Relative::H => sink.write_str("打")?,
                }
            }
            if let Some(promote) = mv.promote {
                if promote {
                    sink.write_str("成")?;
                } else {
                    sink.write_str("不成")?;
                }
            }
            // The moves share a line until one has comments, which go on the lines after
            // it. The `まで…` line goes on a line of its own.
            open = false;
            if let Some(comments) = &mf.comments {
                sink.write_char('\n')?;
                write_comments(comments, sink)?;
            } else if let Some((_, next)) = it.peek() {
                if next.move_.is_some() {
                    sink.write_char(' ')?;
                    open = true;
                } else {
                    sink.write_char('\n')?;
                }
            } else {
                open = true;
            }
        } else if let Some(special) = mf.special {
            write_result_line(special, i, sides, sink)?;
            // tsshogi writes a special's comments after the `まで…` line, and the parser
            // reads them back onto the special.
            if let Some(comments) = &mf.comments {
                write_comments(comments, sink)?;
            }
            closed = true;
        }
        // A fork with nothing to write would leave a bare 変化 header, which does not
        // read back.
        //
        // The blocks are written from the stack, so the later plies come first, as Kifu
        // for Windows and tsshogi write them, and the forks of one move go on in reverse
        // to come off in their order: the parser reads blocks at the same ply back as
        // siblings, in the order they are written.
        for fork in mf.forks.iter().flatten().rev() {
            if fork
                .iter()
                .any(|mf| mf.move_.is_some() || mf.special.is_some())
            {
                forks_stack.push((i, fork));
            }
        }
    }
    // A line that does not end in a `まで…` line ends with a line ending, which is a blank
    // line after comments, as it always has been.
    let mut blank = if closed {
        false
    } else {
        sink.write_char('\n')?;
        !open
    };
    while let Some((i, fork)) = forks_stack.pop() {
        if !blank {
            sink.write_char('\n')?;
        }
        sink.write_fmt(format_args!("変化：{}手\n", i))?;
        blank = write_line(fork, i, sides, sink)?;
    }
    Ok(blank)
}

impl ToKi2 for JsonKifuFormat {
    fn to_ki2<W: Write>(&self, sink: &mut W) -> Result {
        write_header(&self.header, sink)?;
        write_initial(&self.initial, true, sink)?;
        write_moves(&self.moves, Sides::new(&self.initial), sink)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_ki2_default() {
        assert_eq!("\n", JsonKifuFormat::default().to_ki2_owned());
    }

    #[test]
    fn to_ki2_moves() {
        assert_eq!(
            "▲２六歩 △８四歩 ▲２五歩\n",
            JsonKifuFormat {
                moves: vec![
                    MoveFormat::default(),
                    MoveFormat {
                        move_: Some(MoveMoveFormat {
                            color: Color::Black,
                            from: Some(PlaceFormat { x: 2, y: 7 }),
                            to: PlaceFormat { x: 2, y: 6 },
                            piece: Kind::FU,
                            same: None,
                            promote: None,
                            capture: None,
                            relative: None,
                        }),
                        ..Default::default()
                    },
                    MoveFormat {
                        move_: Some(MoveMoveFormat {
                            color: Color::White,
                            from: Some(PlaceFormat { x: 8, y: 3 }),
                            to: PlaceFormat { x: 8, y: 4 },
                            piece: Kind::FU,
                            same: None,
                            promote: None,
                            capture: None,
                            relative: None,
                        }),
                        ..Default::default()
                    },
                    MoveFormat {
                        move_: Some(MoveMoveFormat {
                            color: Color::Black,
                            from: Some(PlaceFormat { x: 2, y: 6 }),
                            to: PlaceFormat { x: 2, y: 5 },
                            piece: Kind::FU,
                            same: None,
                            promote: None,
                            capture: None,
                            relative: None,
                        }),
                        ..Default::default()
                    }
                ],
                ..Default::default()
            }
            .to_ki2_owned()
        );
    }
}
