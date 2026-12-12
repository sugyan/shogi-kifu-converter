//! Converters for [`jkf::JsonKifuFormat`](crate::jkf::JsonKifuFormat)
//!
//! Also provides implementation [`shogi_core::ToUsi`] for [`jkf::JsonKifuFormat`](crate::jkf::JsonKifuFormat)

mod csa;
mod kakinoki;
mod ki2;
mod kif;

pub use self::csa::ToCsa;
pub use self::ki2::ToKi2;
pub use self::kif::ToKif;
use crate::jkf::JsonKifuFormat;
use shogi_core::{PartialPosition, Position, ToUsi};

// The lines every writer writes a comment as, each after its format's comment mark. Text
// after a line break used to go out bare, and read back as whatever it looked like: a
// move, a special, or a line the parser stops at.
//
// A `\r` breaks a line too, but for one just before `\n` or at the very end, which only
// ends the line it is on. The KIF and KI2 parsers end a line at `\n` or `\r\n` only, and
// stop at a `\r` before anything else, so a comment line with one did not read back, nor
// the record with it.
//
// A comment that ends in a line break, `\n` or `\r\n`, ends there, as tsshogi writes one:
// the break does not start an empty line, which would read back as one more comment.
fn comment_lines(comment: &str) -> impl Iterator<Item = &str> {
    let comment = comment.strip_suffix('\n').unwrap_or(comment);
    comment
        .split('\n')
        .flat_map(|line| line.strip_suffix('\r').unwrap_or(line).split('\r'))
}

/// Writes `startpos` or `sfen …`, then ` moves …` up to the first special: the arguments
/// of a USI `position` command.
///
/// A record [`normalize`](JsonKifuFormat::normalize) accepted always converts to a
/// [`Position`]. One built by hand might not, and `fmt::Result` cannot say why, so
/// nothing is written for it.
impl ToUsi for JsonKifuFormat {
    fn to_usi<W: std::fmt::Write>(&self, sink: &mut W) -> std::fmt::Result {
        let pos = match Position::try_from(self) {
            Ok(pos) => pos,
            Err(_) => return Ok(()),
        };
        if pos.initial_position() == &PartialPosition::startpos() {
            sink.write_str("startpos")?;
        } else {
            sink.write_str("sfen ")?;
            pos.initial_position().to_sfen(sink)?;
        }
        if !pos.moves().is_empty() {
            sink.write_str(" moves")?;
            for mv in pos.moves() {
                sink.write_str(" ")?;
                mv.to_usi(sink)?;
            }
        }
        Ok(())
    }
}
