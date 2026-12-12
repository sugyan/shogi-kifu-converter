use super::kakinoki::{
    color_prefix, comment_line, fork_error, merge_forks, move_comment_line, move_to,
    parse_without_moves, piece_kind, special_word,
};
use crate::jkf::*;
use crate::normalizer::{initial_side_to_move, invert_colors, side_to_move_at};
use nom::branch::alt;
use nom::bytes::complete::{tag, take_while};
use nom::character::complete::{digit1, line_ending, not_line_ending, one_of};
use nom::combinator::{all_consuming, consumed, map, map_opt, map_res, opt, value};
use nom::error::VerboseError;
use nom::multi::{many0, many1};
use nom::sequence::{delimited, pair, preceded, terminated, tuple};
use nom::IResult;

fn single_move(input: &str) -> IResult<&str, MoveFormat, VerboseError<&str>> {
    map(
        tuple((
            alt((value(Color::Black, tag("▲")), value(Color::White, tag("△")))),
            move_to,
            piece_kind,
            // The disambiguation comes before `成` / `不成`, as in the official notation
            // and in this crate's writer: `△５七桂左成`.
            opt(alt((
                value(Relative::LU, tag("左上")),
                value(Relative::LM, tag("左寄")),
                value(Relative::LD, tag("左引")),
                value(Relative::RU, tag("右上")),
                value(Relative::RM, tag("右寄")),
                value(Relative::RD, tag("右引")),
                value(Relative::L, tag("左")),
                value(Relative::C, tag("直")),
                value(Relative::R, tag("右")),
                value(Relative::U, tag("上")),
                value(Relative::M, tag("寄")),
                value(Relative::D, tag("引")),
                value(Relative::H, tag("打")),
            ))),
            opt(alt((value(true, tag("成")), value(false, tag("不成"))))),
            // A comment may come after a blank line, or indented, as in KIF.
            opt(many1(preceded(separators, move_comment_line))),
        )),
        |(c, to, kind, relative, promote, comments)| {
            // To disambiguate `Normal` move or `Drop` move, "打" will be parsed as `Some(PlaceFormat { x: 0, y: 0 })`
            let from = if relative == Some(Relative::H) {
                Some(PlaceFormat { x: 0, y: 0 })
            } else {
                None
            };
            MoveFormat {
                move_: Some(MoveMoveFormat {
                    color: c,
                    from,
                    to: to.unwrap_or_default(), // Might be (0, 0) if it's the same place as previous
                    piece: kind,
                    same: if to.is_none() { Some(true) } else { None },
                    promote,
                    capture: None,
                    relative,
                }),
                comments,
                ..Default::default()
            }
        },
    )(input)
}

// Shogi DB2 writes how the game ended as one more move, in KIF's words (`… ▲７八玉 △投了`),
// before the `まで…` line. Its mark need not be the side to move's (`△５五歩 △投了`), so
// only the word is read.
fn result_token(input: &str) -> IResult<&str, MoveSpecial, VerboseError<&str>> {
    preceded(alt((tag("▲"), tag("△"))), special_word)(input)
}

// Shogi DB2's token aside, KI2 has no move line for how a game ended: the `まで…` line
// that closes the record says it. A wording not listed here still closes the record,
// since the moves are all there, but it gives no special. So a 変化 block that holds
// nothing else is rejected, as an empty one is, and so is a block at the ply such a line
// ends a line at, which that line then does not reach. JKF has no special for tsshogi's
// 不戦勝, 不戦敗 or トライ, and json-kifu-format rejects any wording not listed here.
//
// Each wording names the side Kifu for Windows and tsshogi name for it. The name is read
// only for 反則勝ち, where JKF needs to know whose foul it was, and the side it names is
// taken for the winner. json-kifu-format and tsshogi read none of the names: to them
// 反則勝ち is a win for the side to move, whichever side the line names.
//
// With the special comes whether the line named the side by its role in a handicap game,
// 上手 or 下手, rather than as 先手 or 後手: see `moves`.
fn result_line(input: &str) -> IResult<&str, Option<(MoveSpecial, bool)>, VerboseError<&str>> {
    delimited(
        tuple((tag("まで"), digit1, tag("手"))),
        opt(alt((
            // The winner is named, so the foul was the other side's.
            map(
                delimited(tag("で"), consumed(color_prefix), tag("の反則勝ち")),
                |(name, winner)| {
                    let special = match winner {
                        Color::Black => MoveSpecial::SpecialIllegalActionWhite,
                        Color::White => MoveSpecial::SpecialIllegalActionBlack,
                    };
                    (special, matches!(name, "上手" | "下手"))
                },
            ),
            map(
                alt((
                    value(
                        MoveSpecial::SpecialTimeUp,
                        tuple((tag("で時間切れにより"), color_prefix, tag("の勝ち"))),
                    ),
                    value(
                        MoveSpecial::SpecialIllegalMove,
                        tuple((tag("で"), color_prefix, tag("の反則負け"))),
                    ),
                    value(
                        MoveSpecial::SpecialKachi,
                        tuple((tag("で"), color_prefix, tag("の入玉勝ち"))),
                    ),
                    value(
                        MoveSpecial::SpecialToryo,
                        tuple((tag("で"), color_prefix, tag("の勝ち"))),
                    ),
                    value(MoveSpecial::SpecialChudan, tag("で中断")),
                    value(MoveSpecial::SpecialChudan, tag("で封じ手")),
                    value(MoveSpecial::SpecialJishogi, tag("で持将棋")),
                    value(MoveSpecial::SpecialSennichite, tag("で千日手")),
                    value(MoveSpecial::SpecialFuzumi, tag("で不詰")),
                    value(MoveSpecial::SpecialTsumi, pair(opt(tag("で")), tag("詰"))),
                )),
                |special| (special, false),
            ),
        ))),
        pair(not_line_ending, line_ending),
    )(input)
}

// `side` is the side really to move at the line's first ply. `first` is the side the
// marks have moving there, for a line with no move to show it: for the main line `side`
// itself, as `normalize` turns nothing around then, and for a 変化 block the main line's
// parity (see `lines`). The marks have the other side where a record marks its moves the
// other way round: ▲ for 上手, who moves first in a handicap game, or for the first mover
// of a board with White to move.
fn moves<'a>(
    first: Color,
    side: Color,
) -> impl FnMut(&'a str) -> IResult<&'a str, Vec<MoveFormat>, VerboseError<&'a str>> {
    map(
        tuple((
            opt(many1(preceded(separators, move_comment_line))),
            // A blank line between moves does not end the game.
            many0(preceded(separators, single_move)),
            // Comments after the token are the special's.
            opt(preceded(
                separators,
                pair(result_token, many0(preceded(separators, move_comment_line))),
            )),
            opt(preceded(separators, result_line)),
            // tsshogi writes a special's comments after the `まで…` line.
            opt(many1(preceded(separators, move_comment_line))),
        )),
        move |(comments, mut v, token, made, trailing)| {
            let (token, mut after) = match token {
                Some((token, comments)) => (Some(token), comments),
                None => (None, Vec::new()),
            };
            after.extend(trailing.into_iter().flatten());
            // `normalize` turns every colour of a record marked the other way round
            // around, a foul's included. That is right for a foul whose side comes from
            // the marks: the token's, or one a `まで…` line names as 先手 or 後手, which go
            // by ▲ and △. 上手 and 下手 name the side outright, so the foul of a line
            // naming one is turned around here first, to come out as named.
            let inverted = v
                .first()
                .and_then(|mf| mf.move_)
                .map_or(first, |mmf| mmf.color)
                != side;
            let made = made.flatten().map(|(special, role)| match special {
                MoveSpecial::SpecialIllegalActionBlack if role && inverted => {
                    MoveSpecial::SpecialIllegalActionWhite
                }
                MoveSpecial::SpecialIllegalActionWhite if role && inverted => {
                    MoveSpecial::SpecialIllegalActionBlack
                }
                special => special,
            });
            // The `まで…` line names the winner, so it is read over the token. The token's
            // 反則勝ち is a win for the side to move, on the foul of whoever moved last, or
            // with no move before it, of the side other than `first`.
            let special = made.or_else(|| match token? {
                MoveSpecial::SpecialIllegalActionBlack | MoveSpecial::SpecialIllegalActionWhite => {
                    let offender = match v.last().and_then(|mf| mf.move_) {
                        Some(mmf) => mmf.color,
                        None if first == Color::Black => Color::White,
                        None => Color::Black,
                    };
                    Some(match offender {
                        Color::Black => MoveSpecial::SpecialIllegalActionBlack,
                        Color::White => MoveSpecial::SpecialIllegalActionWhite,
                    })
                }
                special => Some(special),
            });
            if let Some(special) = special {
                v.push(MoveFormat {
                    special: Some(special),
                    ..Default::default()
                });
            }
            let mut moves = [
                vec![MoveFormat {
                    comments,
                    ..Default::default()
                }],
                v,
            ]
            .concat();
            // They belong to the last entry: the special, else the last move, else
            // `moves[0]`.
            if let Some(last) = moves.last_mut().filter(|_| !after.is_empty()) {
                last.comments.get_or_insert_with(Vec::new).extend(after);
            }
            moves
        },
    )
}

// Spaces within a line, the full-width one included.
fn spaces(input: &str) -> IResult<&str, (), VerboseError<&str>> {
    value((), many0(one_of(" \t\u{3000}")))(input)
}

// What may come between the moves and the lines of a record: whitespace and line endings,
// the full-width space included. It used to be nom's `multispace0`, which takes ASCII
// whitespace only, so a full-width space between two moves, after the last move of a line
// or on a line of its own was unread input, and the record was rejected. tsshogi reads
// all three. The header lines, which KIF shares, are not read with it: a line of spaces
// between two of them, of either kind, is still unread input, as a blank line is.
fn separators(input: &str) -> IResult<&str, &str, VerboseError<&str>> {
    take_while(|c| matches!(c, ' ' | '\t' | '\r' | '\n' | '\u{3000}'))(input)
}

// `変化：N手`, the header of a 変化 block, and N, the ply the block branches at. tsshogi
// also takes an ASCII colon, and spaces before 変化 and after the colon.
fn fork_header(input: &str) -> IResult<&str, usize, VerboseError<&str>> {
    delimited(
        tuple((spaces, tag("変化"), alt((tag("："), tag(":"))), spaces)),
        map_res(digit1, str::parse),
        tuple((tag("手"), spaces, line_ending)),
    )(input)
}

// A 変化 block as `fork` reads it: where its header starts, the ply it branches at, and its
// moves.
type Block<'a> = (&'a str, (usize, Vec<MoveFormat>));

// A 変化 block: its header, then the line that replaces the moves from that ply on, read
// as the main line is, its `まで…` line included. KIF takes the ply from the number on a
// block's first move line; KI2 moves carry no number, so it comes from the header.
//
// `#` comment lines may come before the header, as they may at the end of the record:
// json-kifu-format and tsshogi skip them there too.
//
// `first` is the side the record's marks have moving at ply 1, and `initial` the side
// really to move there: see `lines`. The block comes with where its header starts, to
// point at in an error.
fn fork<'a>(
    first: Color,
    initial: Color,
) -> impl FnMut(&'a str) -> IResult<&'a str, Block<'a>, VerboseError<&'a str>> {
    move |input| {
        let (input, (at, ply)) = preceded(
            many0(preceded(separators, comment_line)),
            preceded(separators, consumed(fork_header)),
        )(input)?;
        // `moves` reads the comments before the first move into an entry for the initial
        // position. A block has no such entry: JKF has no place for comments there, so
        // a block with them is rejected rather than losing them, as is a block with no
        // move or special to replace the move at its ply. A 反則勝ち token with no move
        // before it in the block goes by the side the marks have to move at that ply.
        let (input, v) = map_opt(
            moves(side_to_move_at(first, ply), side_to_move_at(initial, ply)),
            |v| {
                let mut v = v.into_iter();
                let lead = v.next()?;
                let v = v.collect::<Vec<_>>();
                (lead.comments.is_none() && !v.is_empty()).then_some(v)
            },
        )(input)?;
        Ok((input, (at, (ply, v))))
    }
}

// The main line and the 変化 blocks after it, and whether every colour in them is to be
// turned around once the blocks are attached.
type Lines<'a> = (Vec<MoveFormat>, Vec<Block<'a>>, bool);

fn lines(start: &str, initial: Color) -> IResult<&str, Lines<'_>, VerboseError<&str>> {
    let (input, main) = moves(initial, initial)(start)?;
    // A block's marks go the way the main line's do. Where White is to move at the start
    // and the main line opens with ▲, as some records mark a handicap game, `normalize`
    // turns every colour in the tree around, the blocks' included; the other way round, it
    // rejects the record. A 反則勝ち token that opens a block, whose mark is not read, goes
    // by the same parity, to be turned around with the rest.
    if let Some(mmf) = main.get(1).and_then(|mf| mf.move_) {
        let (input, forks) = many0(fork(mmf.color, initial))(input)?;
        return Ok((input, (main, forks, false)));
    }
    // A main line with no move has no mark to go by, and `normalize` turns nothing around
    // then. The first block at ply 1 to open with a move shows which way the marks go, as
    // the number on the first move line does in KIF: where it has ▲ with White to move,
    // the record is read again with the marks the other way round, and turned around in
    // `parse`.
    let (rest, forks) = many0(fork(initial, initial))(input)?;
    let marked = forks
        .iter()
        .filter(|(_, (ply, _))| *ply == 1)
        .find_map(|(_, (_, v))| v.first()?.move_)
        .map(|mmf| mmf.color);
    if initial == Color::White && marked == Some(Color::Black) {
        let (input, main) = moves(Color::Black, initial)(start)?;
        let (input, forks) = many0(fork(Color::Black, initial))(input)?;
        return Ok((input, (main, forks, true)));
    }
    Ok((rest, (main, forks, false)))
}

pub(crate) fn parse(input: &str) -> IResult<&str, JsonKifuFormat, VerboseError<&str>> {
    // All of the input has to be read, as for KIF: `many0(single_move)` used to stop at
    // anything it could not take, and the rest of the file was dropped without a word.
    // As for KIF, trailing `#` comment lines may be left over.
    all_consuming(terminated(
        |input| {
            let (input, mut jkf) = parse_without_moves(input)?;
            let initial = initial_side_to_move(jkf.initial.as_ref());
            // The 変化 blocks come after the main line and its `まで…` line. A block that
            // attaches to nothing is an error, as for KIF, reported at its header, and
            // why. It used to be reported at the start of the moves, as nom's `MapOpt`.
            let (input, (moves, blocks, inverted)) = lines(input, initial)?;
            let (ats, forks): (Vec<_>, Vec<_>) = blocks.into_iter().unzip();
            let mut moves =
                merge_forks(moves, forks).map_err(|(i, reason)| fork_error(ats[i], reason))?;
            if inverted {
                invert_colors(moves.get_mut(1..).unwrap_or_default());
            }
            jkf.moves.extend(moves);
            Ok((input, jkf))
        },
        pair(many0(preceded(separators, comment_line)), separators),
    ))(input)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn parse_empty() {
        assert_eq!(
            Ok((
                "",
                JsonKifuFormat {
                    header: HashMap::new(),
                    initial: Some(Initial {
                        preset: Preset::PresetHirate,
                        data: None,
                    }),
                    moves: vec![MoveFormat::default()],
                }
            )),
            parse("")
        );
    }

    #[test]
    fn parse_single_move() {
        assert_eq!(
            Ok((
                "",
                MoveFormat {
                    move_: Some(MoveMoveFormat {
                        color: Color::White,
                        from: None,
                        to: PlaceFormat { x: 0, y: 0 },
                        piece: Kind::FU,
                        same: Some(true),
                        promote: None,
                        capture: None,
                        relative: None,
                    }),
                    ..Default::default()
                }
            )),
            single_move("△同　歩")
        );
        assert_eq!(
            Ok((
                "",
                MoveFormat {
                    move_: Some(MoveMoveFormat {
                        color: Color::White,
                        from: None,
                        to: PlaceFormat { x: 4, y: 7 },
                        piece: Kind::GI,
                        same: None,
                        promote: Some(false),
                        capture: None,
                        relative: None,
                    }),
                    ..Default::default()
                }
            )),
            single_move("△４七銀不成")
        );
        assert_eq!(
            Ok((
                "",
                MoveFormat {
                    move_: Some(MoveMoveFormat {
                        color: Color::White,
                        from: None,
                        to: PlaceFormat { x: 9, y: 9 },
                        piece: Kind::KA,
                        same: None,
                        promote: Some(true),
                        capture: None,
                        relative: None,
                    }),
                    ..Default::default()
                }
            )),
            single_move("△９九角成")
        );
        assert_eq!(
            Ok((
                "",
                MoveFormat {
                    move_: Some(MoveMoveFormat {
                        color: Color::Black,
                        from: None,
                        to: PlaceFormat { x: 8, y: 2 },
                        piece: Kind::KI,
                        same: None,
                        promote: None,
                        capture: None,
                        relative: Some(Relative::U),
                    }),
                    ..Default::default()
                }
            )),
            single_move("▲８二金上")
        );
        assert_eq!(
            Ok((
                "",
                MoveFormat {
                    move_: Some(MoveMoveFormat {
                        color: Color::Black,
                        from: None,
                        to: PlaceFormat { x: 8, y: 2 },
                        piece: Kind::KI,
                        same: None,
                        promote: None,
                        capture: None,
                        relative: Some(Relative::M),
                    }),
                    ..Default::default()
                }
            )),
            single_move("▲８二金寄")
        );
        assert_eq!(
            Ok((
                "",
                MoveFormat {
                    move_: Some(MoveMoveFormat {
                        color: Color::Black,
                        from: Some(PlaceFormat { x: 0, y: 0 }),
                        to: PlaceFormat { x: 8, y: 2 },
                        piece: Kind::KI,
                        same: None,
                        promote: None,
                        capture: None,
                        relative: Some(Relative::H),
                    }),
                    ..Default::default()
                }
            )),
            single_move("▲８二金打")
        );
        assert_eq!(
            Ok((
                "",
                MoveFormat {
                    move_: Some(MoveMoveFormat {
                        color: Color::Black,
                        from: None,
                        to: PlaceFormat { x: 3, y: 3 },
                        piece: Kind::GI,
                        same: None,
                        promote: Some(true),
                        capture: None,
                        relative: Some(Relative::L),
                    }),
                    ..Default::default()
                }
            )),
            single_move("▲３三銀左成")
        );
    }

    #[test]
    fn parse_moves() {
        assert_eq!(
            Ok((
                "",
                vec![MoveFormat {
                    comments: Some(vec![String::from("comment")]),
                    ..Default::default()
                }]
            )),
            moves(Color::Black, Color::Black)("*comment\n")
        );
        assert_eq!(
            Ok((
                "",
                vec![
                    MoveFormat::default(),
                    MoveFormat {
                        move_: Some(MoveMoveFormat {
                            color: Color::Black,
                            from: None,
                            to: PlaceFormat { x: 6, y: 8 },
                            piece: Kind::GI,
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
                            from: None,
                            to: PlaceFormat { x: 3, y: 4 },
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
                            from: None,
                            to: PlaceFormat { x: 5, y: 6 },
                            piece: Kind::FU,
                            same: None,
                            promote: None,
                            capture: None,
                            relative: None,
                        }),
                        ..Default::default()
                    }
                ]
            )),
            moves(Color::Black, Color::Black)("▲６八銀 △３四歩 ▲５六歩")
        )
    }

    #[test]
    fn parse_moves_with_comments() {
        assert_eq!(
            Ok((
                "",
                vec![
                    MoveFormat::default(),
                    MoveFormat {
                        move_: Some(MoveMoveFormat {
                            color: Color::White,
                            from: None,
                            to: PlaceFormat { x: 7, y: 4 },
                            piece: Kind::FU,
                            same: None,
                            promote: None,
                            capture: None,
                            relative: None,
                        }),
                        comments: Some(vec![
                            String::from("-2732"),
                            String::from("△３二銀(31)▲７六歩(77)△８四歩(83)"),
                        ]),
                        ..Default::default()
                    },
                    MoveFormat {
                        move_: Some(MoveMoveFormat {
                            color: Color::Black,
                            from: None,
                            to: PlaceFormat { x: 7, y: 6 },
                            piece: Kind::FU,
                            same: None,
                            promote: None,
                            capture: None,
                            relative: None,
                        }),
                        comments: Some(vec![
                            String::from("2733"),
                            String::from("▲７六歩(77)△６二銀(71)▲２六歩(27)"),
                        ]),
                        ..Default::default()
                    },
                ]
            )),
            moves(Color::Black, Color::Black)(
                &r#"
△７四歩
*-2732
*△３二銀(31)▲７六歩(77)△８四歩(83)
▲７六歩
*2733
*▲７六歩(77)△６二銀(71)▲２六歩(27)
"#[1..]
            )
        );
    }
}
