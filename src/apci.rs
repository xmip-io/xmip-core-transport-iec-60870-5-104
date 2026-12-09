//! IEC 60870-5-104 section 5: the application protocol control information
//! — a start byte, a length, four control-field bytes — and the three frame
//! formats the control field encodes: I for data with both sequence
//! numbers, S for an acknowledgement, U for the start, stop and test
//! commands.

use std::borrow::Cow;
use std::io::{Read, Write};

use transport::error::{Result, classify, protocol_error};

/// The start byte every APDU opens with.
pub const START: u8 = 0x68;
/// The most an APDU may be after the start and length bytes.
const MAX_APDU: usize = 253;
/// The most ASDU one I frame carries: the APDU less the control field.
pub const MAX_ASDU: usize = MAX_APDU - 4;

/// The U-format commands, as the first control byte writes them.
pub const STARTDT_ACT: u8 = 0x07;
pub const STARTDT_CON: u8 = 0x0b;
pub const STOPDT_ACT: u8 = 0x13;
pub const STOPDT_CON: u8 = 0x23;
pub const TESTFR_ACT: u8 = 0x43;
pub const TESTFR_CON: u8 = 0x83;

/// One APDU, by format: an ASDU to send is lent, one read is owned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Apdu<'a> {
    /// Information: the send and receive sequence numbers and an ASDU.
    I {
        send: u16,
        receive: u16,
        asdu: Cow<'a, [u8]>,
    },
    /// Supervisory: a receive sequence number, acknowledging up to it.
    S { receive: u16 },
    /// Unnumbered: one of the six commands.
    U { command: u8 },
}

/// Encode `apdu`.
///
/// # Errors
/// An ASDU over [`MAX_ASDU`].
pub fn encode(apdu: &Apdu<'_>) -> Result<Vec<u8>> {
    match apdu {
        Apdu::I {
            send,
            receive,
            asdu,
        } => {
            let length = asdu
                .len()
                .checked_add(4)
                .filter(|&length| length <= MAX_APDU)
                .and_then(|length| u8::try_from(length).ok())
                .ok_or_else(|| protocol_error("an ASDU over what one APDU carries"))?;
            let [s0, s1] = (send << 1).to_le_bytes();
            let [r0, r1] = (receive << 1).to_le_bytes();
            Ok([[START, length, s0, s1, r0, r1].as_slice(), asdu.as_ref()].concat())
        }
        Apdu::S { receive } => {
            let [r0, r1] = (receive << 1).to_le_bytes();
            Ok(vec![START, 4, 0x01, 0x00, r0, r1])
        }
        Apdu::U { command } => Ok(vec![START, 4, *command, 0x00, 0x00, 0x00]),
    }
}

/// Read one APDU, or `None` when the peer closed between APDUs.
///
/// # Errors
/// A connection that closes mid-APDU, no start byte, a length under four
/// or over [`MAX_APDU`], or a U command that does not exist.
pub fn read(reader: &mut impl Read) -> Result<Option<Apdu<'static>>> {
    let mut head = [0u8; 2];
    let first = reader
        .read(&mut head[..1])
        .map_err(|e| classify("reading the start byte", &e))?;
    if first == 0 {
        return Ok(None);
    }
    if head[0] != START {
        return Err(protocol_error("a byte that is not the APDU start"));
    }
    reader
        .read_exact(&mut head[1..])
        .map_err(|e| classify("reading the APDU length", &e))?;
    let length = usize::from(head[1]);
    if !(4..=MAX_APDU).contains(&length) {
        return Err(protocol_error("an APDU length outside four to 253"));
    }
    let mut body = vec![0u8; length];
    reader
        .read_exact(&mut body)
        .map_err(|e| classify("reading the APDU", &e))?;
    let Some(&[c0, c1, c2, c3]) = body.first_chunk::<4>() else {
        return Err(protocol_error("an APDU length outside four to 253"));
    };
    let receive = u16::from_le_bytes([c2, c3]) >> 1;
    let apdu = match c0 & 0x03 {
        0x01 => Apdu::S { receive },
        0x03 => {
            if ![
                STARTDT_ACT,
                STARTDT_CON,
                STOPDT_ACT,
                STOPDT_CON,
                TESTFR_ACT,
                TESTFR_CON,
            ]
            .contains(&c0)
            {
                return Err(protocol_error("a U command that does not exist"));
            }
            Apdu::U { command: c0 }
        }
        _ => {
            // The control field read, what follows it is the ASDU.
            body.drain(..4);
            Apdu::I {
                send: u16::from_le_bytes([c0, c1]) >> 1,
                receive,
                asdu: Cow::Owned(body),
            }
        }
    };
    Ok(Some(apdu))
}

/// Write `apdu` whole and flush it.
///
/// # Errors
/// An ASDU over [`MAX_ASDU`], or a peer that went away.
pub fn write(writer: &mut impl Write, apdu: &Apdu<'_>) -> Result<()> {
    writer
        .write_all(&encode(apdu)?)
        .map_err(|e| classify("writing an APDU", &e))?;
    writer.flush().map_err(|e| classify("flushing an APDU", &e))
}

#[cfg(test)]
mod tests {
    use std::assert_matches;

    use super::*;

    #[test]
    fn every_format_round_trips() {
        for apdu in [
            Apdu::I {
                send: 5,
                receive: 3,
                asdu: vec![0x0d, 0x01, 0x03, 0x00, 0x01, 0x00, 0x0a, 0x00, 0x00].into(),
            },
            Apdu::I {
                send: 32767,
                receive: 0,
                asdu: Cow::Borrowed(&[]),
            },
            Apdu::S { receive: 7 },
            Apdu::U {
                command: STARTDT_ACT,
            },
            Apdu::U {
                command: TESTFR_CON,
            },
        ] {
            let bytes = encode(&apdu).expect("encode");
            assert_eq!(bytes[0], START);
            assert_eq!(usize::from(bytes[1]), bytes.len() - 2);
            let back = read(&mut bytes.as_slice()).expect("read").expect("one");
            assert_eq!(back, apdu);
        }
        assert_eq!(
            encode(&Apdu::S { receive: 1 }).expect("s"),
            [0x68, 4, 1, 0, 2, 0]
        );
    }

    #[test]
    fn what_is_not_an_apdu_is_refused() {
        assert_matches!(read(&mut &[][..]).expect("closed"), None);
        assert_matches!(read(&mut &[0x69, 4, 0, 0, 0, 0][..]), Err(_), "start");
        assert_matches!(read(&mut &[0x68, 3, 0, 0, 0][..]), Err(_), "short");
        assert_matches!(
            read(&mut &[0x68, 4, 0x33, 0, 0, 0][..]),
            Err(_),
            "U command"
        );
        assert_matches!(read(&mut &[0x68, 6, 0, 0, 0][..]), Err(_), "cut off");
        assert_matches!(
            encode(&Apdu::I {
                send: 0,
                receive: 0,
                asdu: vec![0; MAX_ASDU + 1].into()
            }),
            Err(_)
        );
    }
}
