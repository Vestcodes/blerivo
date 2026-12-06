use std::fmt;

use super::BindOutcome;
use crate::protobuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    MessageTooLong { length: usize },
    PacketTooShort { length: usize },
    UnsupportedFrameType { frame_type: u8 },
    ContinuationWithoutStart,
    SequenceMismatch { expected: u8, actual: u8 },
    LengthBelowHeader { total_length: usize },
    Protobuf(protobuf::Error),
    MissingField { number: u32 },
    FieldOutOfRange { number: u32, value: u64 },
    UnknownSyncType { code: u64 },
    ChunkTooShort { length: usize },
    RecordTooShort { length: usize, minimum: usize },
    InvalidItemLength { length: usize, item_length: usize },
    MissingCharacteristic { contains: &'static str },
    BindRefused { outcome: BindOutcome },
    TransferSizeTooSmall { transfer_size: u32 },
    ClockRejected { code: u8 },
    NotWorn,
    MeasurementFailed,
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::MessageTooLong { length } => {
                write!(formatter, "message of {length} bytes does not fit a frame")
            }
            Error::PacketTooShort { length } => {
                write!(
                    formatter,
                    "{length} bytes are too short for a packet header"
                )
            }
            Error::UnsupportedFrameType { frame_type } => {
                write!(
                    formatter,
                    "frame type {frame_type:#04x} is not a command packet"
                )
            }
            Error::ContinuationWithoutStart => {
                write!(
                    formatter,
                    "continuation packet arrived before a start packet"
                )
            }
            Error::SequenceMismatch { expected, actual } => write!(
                formatter,
                "continuation of message {actual} arrived while joining message {expected}"
            ),
            Error::LengthBelowHeader { total_length } => {
                write!(
                    formatter,
                    "total length {total_length} is shorter than the header"
                )
            }
            Error::Protobuf(error) => write!(formatter, "malformed message body: {error}"),
            Error::MissingField { number } => write!(formatter, "field {number} is missing"),
            Error::FieldOutOfRange { number, value } => {
                write!(formatter, "field {number} value {value} is out of range")
            }
            Error::UnknownSyncType { code } => write!(formatter, "sync type {code} is unknown"),
            Error::ChunkTooShort { length } => {
                write!(
                    formatter,
                    "sync chunk of {length} bytes is shorter than its head"
                )
            }
            Error::RecordTooShort { length, minimum } => {
                write!(
                    formatter,
                    "record of {length} bytes is shorter than {minimum}"
                )
            }
            Error::InvalidItemLength {
                length,
                item_length,
            } => {
                write!(
                    formatter,
                    "{length} bytes are not whole {item_length}-byte items"
                )
            }
            Error::MissingCharacteristic { contains } => write!(
                formatter,
                "no characteristic of service 0x0FF0 has {contains} in its UUID"
            ),
            Error::BindRefused { outcome } => {
                write!(formatter, "the watch refused the bind: {outcome:?}")
            }
            Error::TransferSizeTooSmall { transfer_size } => write!(
                formatter,
                "transfer size {transfer_size} leaves no room for the packet header"
            ),
            Error::ClockRejected { code } => {
                write!(
                    formatter,
                    "the watch rejected the clock with result code {code}"
                )
            }
            Error::NotWorn => write!(formatter, "the watch is not worn"),
            Error::MeasurementFailed => write!(formatter, "the watch could not measure"),
        }
    }
}

impl std::error::Error for Error {}

impl From<protobuf::Error> for Error {
    fn from(error: protobuf::Error) -> Self {
        Error::Protobuf(error)
    }
}
