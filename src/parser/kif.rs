use super::kakinoki::{
    comment_line, fork_error, merge_forks, move_comment_line, move_to, not_move_line,
    parse_without_moves, piece_kind, special_word,
};
use crate::jkf::*;
use crate::normalizer::{initial_side_to_move, invert_colors, invert_entry};
use nom::branch::alt;
use nom::bytes::complete::tag;
use nom::character::complete::{digit1, line_ending, multispace0, not_line_ending, space0};
use nom::combinator::{all_consuming, consumed, map, map_opt, map_res, not, opt, value};
use nom::error::VerboseError;
use nom::multi::{many0, many1};
use nom::sequence::{delimited, pair, preceded, separated_pair, terminated, tuple};
use nom::IResult;

// A blank line has to be read before `not_move_line` wherever that rule may meet one: it
// reads a blank line together with the line after it, a move included, when the line
// ending is LF.
fn blank_line(input: &str) -> IResult<&str, (), VerboseError<&str>> {
    value((), pair(space0, line_ending))(input)
}

// The header of the moves: `手数----指手---------消費時間--`.
fn tesu_line(input: &str) -> IResult<&str, (), VerboseError<&str>> {
    value((), tuple((tag("手数"), not_line_ending, line_ending)))(input)
}

fn move_from(input: &str) -> IResult<&str, Option<PlaceFormat>, VerboseError<&str>> {
    alt((
        // To disambiguate `Normal` move or `Drop` move, "打" will be parsed as `Some(PlaceFormat { x: 0, y: 0 })`
        value(Some(PlaceFormat { x: 0, y: 0 }), tag("打")),
        // `(00)` would come out as that same marker and be read as a drop. `normalize`
        // rejects any other square off the board in the moves it replays.
        map_opt(
            delimited(tag("("), map_res(digit1, str::parse), tag(")")),
            |d: u8| {
                (d != 0).then_some(Some(PlaceFormat {
                    x: d / 10,
                    y: d % 10,
                }))
            },
        ),
    ))(input)
}

fn move_special(input: &str) -> IResult<&str, MoveFormat, VerboseError<&str>> {
    // 反則勝ち's side depends on the side to move, so `move_line` settles it, as it does a
    // move's colour.
    map(special_word, |special| MoveFormat {
        special: Some(special),
        ..Default::default()
    })(input)
}

fn move_move(input: &str) -> IResult<&str, MoveFormat, VerboseError<&str>> {
    map(
        // `不成` is written by some producers even though the KIF spec says to leave a
        // declined promotion unmarked. Without an arm for it the move line fails to
        // parse and `many1` silently drops the rest of the game.
        tuple((
            move_to,
            piece_kind,
            opt(alt((value(true, tag("成")), value(false, tag("不成"))))),
            move_from,
        )),
        |(to, kind, promote, from)| {
            MoveFormat {
                move_: Some(MoveMoveFormat {
                    color: Color::Black, // To be replaced
                    from,
                    to: to.unwrap_or_default(), // Might be (0, 0) if it's the same place as previous
                    piece: kind,
                    same: if to.is_none() { Some(true) } else { None },
                    promote,
                    capture: None,
                    relative: None,
                }),
                ..Default::default()
            }
        },
    )(input)
}

fn move_time_format(input: &str) -> IResult<&str, TimeFormat, VerboseError<&str>> {
    alt((
        map(
            tuple((
                terminated(map_res(digit1, str::parse), tag(":")),
                terminated(map_res(digit1, str::parse), tag(":")),
                map_res(digit1, str::parse),
            )),
            |(h, m, s)| TimeFormat { h: Some(h), m, s },
        ),
        map(
            tuple((
                terminated(map_res(digit1, str::parse), tag(":")),
                map_res(digit1, str::parse),
            )),
            |(m, s)| TimeFormat { h: None, m, s },
        ),
    ))(input)
}

fn move_time(input: &str) -> IResult<&str, Time, VerboseError<&str>> {
    delimited(
        tag("("),
        map(
            separated_pair(
                delimited(space0, move_time_format, space0),
                tag("/"),
                delimited(space0, move_time_format, space0),
            ),
            |(now, total)| Time { now, total },
        ),
        tag(")"),
    )(input)
}

fn move_line(input: &str) -> IResult<&str, (usize, MoveFormat), VerboseError<&str>> {
    map(
        delimited(
            space0,
            tuple((
                preceded(space0, map_res(digit1, str::parse)),
                preceded(space0, alt((move_special, move_move))),
                preceded(space0, opt(move_time)),
            )),
            preceded(not_line_ending, line_ending),
        ),
        |(i, mut mf, time)| {
            if let Some(mmf) = &mut mf.move_ {
                mmf.color = [Color::White, Color::Black][i % 2];
            }
            // 反則勝ち: the side to move by the same parity wins, so the foul is the other
            // side's.
            if matches!(
                mf.special,
                Some(
                    MoveSpecial::SpecialIllegalActionBlack | MoveSpecial::SpecialIllegalActionWhite
                )
            ) {
                mf.special = Some(
                    [
                        MoveSpecial::SpecialIllegalActionBlack,
                        MoveSpecial::SpecialIllegalActionWhite,
                    ][i % 2],
                );
            }
            mf.time = time;
            (i, mf)
        },
    )(input)
}

fn move_with_comments(input: &str) -> IResult<&str, (usize, MoveFormat), VerboseError<&str>> {
    map(
        pair(move_line, many0(preceded(multispace0, move_comment_line))),
        |((i, mf), comments)| {
            (
                i,
                MoveFormat {
                    comments: Some(comments).filter(|v| !v.is_empty()),
                    ..mf
                },
            )
        },
    )(input)
}

fn moves_with_index(input: &str) -> IResult<&str, (usize, Vec<MoveFormat>), VerboseError<&str>> {
    map(
        // Blank lines mean nothing between the moves, their comments and the line after
        // them (`まで…`, a 変化 header). They used to: with LF, `not_move_line` read a blank
        // line and the next one as one line, and the move or comment on it was lost; with
        // CRLF it read a blank line on its own, in the place of `まで…`.
        terminated(
            many1(preceded(multispace0, move_with_comments)),
            opt(preceded(multispace0, not_move_line)),
        ),
        |v| (v[0].0, v.into_iter().map(|(_, mf)| mf).collect()),
    )(input)
}

// Also returns the number of the first move line, if there is one.
fn main_moves(input: &str) -> IResult<&str, (Option<usize>, Vec<MoveFormat>), VerboseError<&str>> {
    map(
        // Like a move's comments, these may come after a blank line or an indent.
        pair(
            opt(many1(preceded(multispace0, move_comment_line))),
            opt(moves_with_index),
        ),
        |(comments, o)| {
            let (first, moves) = match o {
                Some((i, v)) => (Some(i), v),
                None => (None, Vec::new()),
            };
            let initial = MoveFormat {
                comments,
                ..Default::default()
            };
            (first, [vec![initial], moves].concat())
        },
    )(input)
}

// Also returns the number of the first move line of the main line, if there is one.
fn entire_moves(
    input: &str,
) -> IResult<&str, (Option<usize>, Vec<MoveFormat>), VerboseError<&str>> {
    let (input, ((first, moves), blocks)) = pair(
        // The 手数 header, which may follow blank lines. With no header, one line no
        // other rule takes is skipped in its place, as before, but only right after
        // the header lines. Past a blank line it may be a bookmark, a move indented
        // with a tab or a header line, and is left to the rules below, which read it
        // or reject the record. One line at most, since `not_move_line` does not
        // exclude `&`, and a greedy `many0` would eat a bookmark comment that belongs
        // to `main_moves` and so to `moves[0]`.
        preceded(
            alt((
                preceded(many0(blank_line), tesu_line),
                value((), opt(preceded(not(blank_line), not_move_line))),
            )),
            main_moves,
        ),
        // The 変化 blocks. The lines before a block are its header, and whatever else
        // no rule takes, but for a bookmark. A block has no `moves[0]` to put a comment
        // or a bookmark before its first move on, so either is rejected rather than
        // lost: a `*` comment always was, as `not_move_line` does not read one, and a
        // bookmark is now, where it was dropped without a word. Each block comes with
        // where its first move line starts, past any blank lines and the indent, to
        // point at in an error: the header may have been read as the last line of the
        // block before it, but the first move line is always the block's own.
        many0(preceded(
            many0(preceded(
                many0(blank_line),
                preceded(not(tag("&")), not_move_line),
            )),
            preceded(multispace0, consumed(moves_with_index)),
        )),
    )(input)?;
    // The ply a block branches at is the number on its first move line, so it can name ply
    // 0 or a ply the line it attaches to does not reach, and blocks can nest too deep. The
    // first such block is reported at that line, and why. It used to be reported at the
    // start of the moves, as nom's `MapOpt`.
    let (ats, forks): (Vec<_>, Vec<_>) = blocks.into_iter().unzip();
    let moves = merge_forks(moves, forks).map_err(|(i, reason)| fork_error(ats[i], reason))?;
    Ok((input, (first, moves)))
}

// A special takes a ply number of its own but no turn, so after an odd number of them the
// moves are the other side's from what the parity of their numbers says, and each such
// entry is turned around: its move's colour, or the side of its 反則勝ち. They used to be
// read by the parity alone, so a move after `中断` read back as the other side's.
// `flipped` says whether the specials before `moves` are odd. A fork replaces the entry
// it is attached to, so it counts the specials before that entry, as json-kifu-format
// does, which replays the moves and leaves the side to move as it is at a special.
fn turn_after_specials(moves: &mut [MoveFormat], mut flipped: bool) {
    for mf in moves {
        for fork in mf.forks.iter_mut().flatten() {
            turn_after_specials(fork, flipped);
        }
        if flipped {
            invert_entry(mf);
        }
        if mf.move_.is_none() {
            flipped = !flipped;
        }
    }
}

pub(crate) fn parse(input: &str) -> IResult<&str, JsonKifuFormat, VerboseError<&str>> {
    // All of the input has to be read. A line no rule takes used to end the moves there,
    // and everything after it was dropped without a word. Only trailing whitespace and
    // `#` comment lines may be left over: IS-SHOGI ends a record with one.
    all_consuming(terminated(
        map(
            pair(parse_without_moves, entire_moves),
            |(mut jkf, (first, moves))| {
                jkf.moves.extend(moves);
                // The plies are coloured by the parity of their numbers, Black at the odd
                // ones, and then by the specials before them, which take a number but no
                // turn.
                turn_after_specials(jkf.moves.get_mut(1..).unwrap_or_default(), false);
                // `normalize` inverts them when White is to move and the move at ply 1 is
                // coloured Black, which it is when the record numbers that ply odd. A
                // record that opens with a special has no move there to go by, so it is
                // done here from the number: the side of a 反則勝ち, and the forks at that
                // ply.
                if initial_side_to_move(jkf.initial.as_ref()) == Color::White
                    && first.is_some_and(|i| i % 2 == 1)
                    && jkf.moves.get(1).is_some_and(|mf| mf.move_.is_none())
                {
                    invert_colors(jkf.moves.get_mut(1..).unwrap_or_default());
                }
                jkf
            },
        ),
        pair(many0(preceded(multispace0, comment_line)), multispace0),
    ))(input)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_move_time_format() {
        assert!(move_time_format("").is_err());
        assert_eq!(
            Ok((
                "",
                TimeFormat {
                    h: None,
                    m: 0,
                    s: 16
                }
            )),
            move_time_format("0:16")
        );
        assert_eq!(
            Ok((
                "",
                TimeFormat {
                    h: Some(0),
                    m: 0,
                    s: 16
                }
            )),
            move_time_format("00:00:16")
        );
    }

    #[test]
    fn parse_move_move() {
        assert!(move_move("").is_err());
        assert_eq!(
            Ok((
                "",
                MoveFormat {
                    move_: Some(MoveMoveFormat {
                        color: Color::Black,
                        from: Some(PlaceFormat { x: 7, y: 7 }),
                        to: PlaceFormat { x: 7, y: 6 },
                        piece: Kind::FU,
                        same: None,
                        promote: None,
                        capture: None,
                        relative: None,
                    }),
                    ..Default::default()
                }
            )),
            move_move("７六歩(77)")
        );
        assert_eq!(
            Ok((
                "",
                MoveFormat {
                    move_: Some(MoveMoveFormat {
                        color: Color::Black,
                        from: Some(PlaceFormat { x: 3, y: 1 }),
                        to: PlaceFormat { x: 4, y: 2 },
                        piece: Kind::KA,
                        same: None,
                        promote: Some(true),
                        capture: None,
                        relative: None,
                    }),
                    ..Default::default()
                }
            )),
            move_move("４二角成(31)")
        );
    }

    #[test]
    fn parse_move_line() {
        assert!(move_line("").is_err());
        assert_eq!(
            Ok((
                "",
                (
                    1,
                    MoveFormat {
                        move_: Some(MoveMoveFormat {
                            color: Color::Black,
                            from: Some(PlaceFormat { x: 7, y: 7 }),
                            to: PlaceFormat { x: 7, y: 6 },
                            piece: Kind::FU,
                            same: None,
                            promote: None,
                            capture: None,
                            relative: None,
                        }),
                        comments: None,
                        time: Some(Time {
                            now: TimeFormat {
                                h: None,
                                m: 0,
                                s: 16
                            },
                            total: TimeFormat {
                                h: Some(0),
                                m: 0,
                                s: 16
                            }
                        }),
                        special: None,
                        forks: None,
                    }
                )
            )),
            move_line("1 ７六歩(77) ( 0:16/00:00:16)\n")
        );
        assert_eq!(
            Ok((
                "",
                (
                    3,
                    MoveFormat {
                        move_: None,
                        comments: None,
                        time: Some(Time {
                            now: TimeFormat {
                                h: None,
                                m: 0,
                                s: 3
                            },
                            total: TimeFormat {
                                h: Some(0),
                                m: 0,
                                s: 19
                            }
                        }),
                        special: Some(MoveSpecial::SpecialChudan),
                        forks: None,
                    }
                )
            )),
            move_line("3 中断 ( 0:03/ 0:00:19)\n")
        );
        assert_eq!(
            Ok((
                "",
                (
                    1,
                    MoveFormat {
                        move_: Some(MoveMoveFormat {
                            color: Color::Black,
                            from: Some(PlaceFormat { x: 6, y: 9 }),
                            to: PlaceFormat { x: 7, y: 8 },
                            piece: Kind::KI,
                            same: None,
                            promote: None,
                            capture: None,
                            relative: None,
                        }),
                        time: Some(Time {
                            now: TimeFormat {
                                h: None,
                                m: 0,
                                s: 1
                            },
                            total: TimeFormat {
                                h: Some(0),
                                m: 0,
                                s: 1
                            }
                        }),
                        ..Default::default()
                    }
                )
            )),
            move_line("   1 ７八金(69)    (00:01 / 00:00:01)\n")
        )
    }

    #[test]
    fn parse_main_moves() {
        assert_eq!(
            Ok((
                "",
                vec![
                    MoveFormat::default(),
                    MoveFormat {
                        move_: Some(MoveMoveFormat {
                            color: Color::Black,
                            from: Some(PlaceFormat { x: 7, y: 7 }),
                            to: PlaceFormat { x: 7, y: 6 },
                            piece: Kind::FU,
                            same: None,
                            promote: None,
                            capture: None,
                            relative: None,
                        }),
                        comments: None,
                        time: Some(Time {
                            now: TimeFormat {
                                h: None,
                                m: 0,
                                s: 16
                            },
                            total: TimeFormat {
                                h: Some(0),
                                m: 0,
                                s: 16
                            }
                        }),
                        special: None,
                        forks: None,
                    },
                    MoveFormat {
                        move_: Some(MoveMoveFormat {
                            color: Color::White,
                            from: Some(PlaceFormat { x: 3, y: 3 }),
                            to: PlaceFormat { x: 3, y: 4 },
                            piece: Kind::FU,
                            same: None,
                            promote: None,
                            capture: None,
                            relative: None,
                        }),
                        comments: None,
                        time: Some(Time {
                            now: TimeFormat {
                                h: None,
                                m: 0,
                                s: 0
                            },
                            total: TimeFormat {
                                h: Some(0),
                                m: 0,
                                s: 0
                            }
                        }),
                        special: None,
                        forks: None,
                    },
                    MoveFormat {
                        move_: None,
                        comments: None,
                        time: Some(Time {
                            now: TimeFormat {
                                h: None,
                                m: 0,
                                s: 3
                            },
                            total: TimeFormat {
                                h: Some(0),
                                m: 0,
                                s: 19
                            }
                        }),
                        special: Some(MoveSpecial::SpecialChudan),
                        forks: None,
                    },
                ]
            )),
            main_moves(
                &r#"
1 ７六歩(77) ( 0:16/00:00:16)
2 ３四歩(33) ( 0:00/00:00:00)
3 中断 ( 0:03/ 0:00:19)
"#[1..],
            )
            .map(|(rest, (first, moves))| {
                assert_eq!(first, Some(1));
                (rest, moves)
            })
        );
        assert_eq!(
            Ok((
                "",
                vec![
                    MoveFormat {
                        comments: Some(vec![String::from("開始局面のコメント")]),
                        ..Default::default()
                    },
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
                        time: Some(Time {
                            now: TimeFormat {
                                s: 1,
                                ..Default::default()
                            },
                            total: TimeFormat {
                                h: Some(0),
                                m: 0,
                                s: 1
                            }
                        }),
                        ..Default::default()
                    },
                ]
            )),
            main_moves(
                &r#"
*開始局面のコメント
  1 ２六歩(27) ( 0:01/00:00:01)
"#[1..]
            )
            .map(|(rest, (first, moves))| {
                assert_eq!(first, Some(1));
                (rest, moves)
            })
        )
    }

    #[test]
    fn parse_entire_moves() {
        let input = &r#"
手数----指手---------消費時間--
   1 ７六歩(77)    (00:00 / 00:00:00)
   2 ８四歩(83)    (00:00 / 00:00:00)
   3 ６八銀(79)    (00:00 / 00:00:00)
   4 ３二金(41)    (00:00 / 00:00:00)
   5 ２六歩(27)    (00:00 / 00:00:00)
   6 ８五歩(84)    (00:00 / 00:00:00)
   7 ７七角(88)    (00:00 / 00:00:00)
   8 ３四歩(33)    (00:00 / 00:00:00)
   9 ７八金(69)    (00:00 / 00:00:00)
  10 ７七角成(22)  (00:00 / 00:00:00)
  11 同　銀(68)    (00:00 / 00:00:00)
  12 ２二銀(31)    (00:00 / 00:00:00)

変化：10手
  10 ３三角(22)    (00:00 / 00:00:00)
  11 ６九玉(59)    (00:00 / 00:00:00)
  12 ４二銀(31)    (00:00 / 00:00:00)
  13 ３六歩(37)    (00:00 / 00:00:00)
  14 ７七角成(33)  (00:00 / 00:00:00)

変化：5手
   5 ７七角(88)    (00:00 / 00:00:00)
   6 ３四歩(33)    (00:00 / 00:00:00)
   7 ４八銀(39)    (00:00 / 00:00:00)
   8 ６二銀(71)    (00:00 / 00:00:00)
   9 ３六歩(37)    (00:00 / 00:00:00)
  10 ８五歩(84)    (00:00 / 00:00:00)
  11 ７八金(69)    (00:00 / 00:00:00)
  12 ７四歩(73)    (00:00 / 00:00:00)

変化：9手
   9 １六歩(17)    (00:00 / 00:00:00)
  10 １四歩(13)    (00:00 / 00:00:00)
  11 ２六歩(27)    (00:00 / 00:00:00)
  12 ４二銀(31)    (00:00 / 00:00:00)
  13 ２二角成(77)  (00:00 / 00:00:00)
  14 同　金(32)    (00:00 / 00:00:00)
  15 ７七銀(68)    (00:00 / 00:00:00)
"#[1..];
        let ret = entire_moves(input);
        let (rest, (first, moves)) = ret.expect("failed to parse");
        assert!(rest.is_empty());
        assert_eq!(first, Some(1));
        assert_eq!(13, moves.len());
        for (i, m) in moves.iter().enumerate() {
            match i {
                5 => {
                    let forks = m.forks.as_ref().expect("no forks");
                    assert_eq!(1, forks.len());
                    assert_eq!(8, forks[0].len());
                    assert!(forks[0].iter().any(|m| m.forks.is_none()))
                }
                10 => {
                    let forks = m.forks.as_ref().expect("no forks");
                    assert_eq!(1, forks.len());
                    assert_eq!(5, forks[0].len());
                    assert!(forks[0].iter().all(|m| m.forks.is_none()))
                }
                _ => assert!(m.forks.is_none()),
            }
        }
    }
}
