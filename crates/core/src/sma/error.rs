use std::fmt;

use crate::session::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    PayloadTooLong { length: usize },
    MissingHeader,
    FrameTooShort { length: usize },
    LengthMismatch { declared: usize, actual: usize },
    ChecksumMismatch { declared: u16, computed: u16 },
    ContinuationWithoutStart,
    DeviceIdOutOfRange { device_id: u32 },
    Rejected { status: u8 },
    EmptyPayload,
    UtcOffsetOutOfRange { minutes: i16 },
    YearOutOfRange { year: u16 },
    InvalidRecordLength { length: usize, record_length: usize },
    TruncatedDeviceInfo { length: usize },
    MissingCharacteristic { uuid: Uuid },
    InvalidSavedState,
    NotWorn,
    MeasurementFailed,
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::PayloadTooLong { length } => {
                write!(formatter, "payload of {length} bytes does not fit a frame")
            }
            Error::MissingHeader => write!(formatter, "frame does not start with AB"),
            Error::FrameTooShort { length } => {
                write!(formatter, "{length} bytes are too short for a frame header")
            }
            Error::LengthMismatch { declared, actual } => {
                write!(
                    formatter,
                    "frame declares {declared} bytes but has {actual}"
                )
            }
            Error::ChecksumMismatch { declared, computed } => write!(
                formatter,
                "frame checksum {declared:#06x} does not match {computed:#06x}"
            ),
            Error::ContinuationWithoutStart => {
                write!(formatter, "continuation chunk arrived before a frame start")
            }
            Error::DeviceIdOutOfRange { device_id } => {
                write!(
                    formatter,
                    "device id {device_id} exceeds a signed 32-bit value"
                )
            }
            Error::Rejected { status } => {
                write!(formatter, "watch rejected the request with status {status}")
            }
            Error::EmptyPayload => write!(formatter, "reply payload is empty"),
            Error::InvalidSavedState => write!(formatter, "saved state is not an sma login"),
            Error::NotWorn => write!(formatter, "the watch is not worn"),
            Error::MeasurementFailed => write!(formatter, "the watch could not measure"),
            Error::UtcOffsetOutOfRange { minutes } => {
                write!(
                    formatter,
                    "UTC offset of {minutes} minutes does not fit a signed byte"
                )
            }
            Error::YearOutOfRange { year } => {
                write!(formatter, "year {year} is outside 2000 to 2255")
            }
            Error::InvalidRecordLength {
                length,
                record_length,
            } => {
                write!(
                    formatter,
                    "{length} bytes are not whole {record_length}-byte records"
                )
            }
            Error::TruncatedDeviceInfo { length } => {
                write!(
                    formatter,
                    "device info of {length} bytes ends before its sleep algorithm byte"
                )
            }
            Error::MissingCharacteristic { uuid } => {
                write!(formatter, "watch lacks characteristic {:032x}", uuid.0)
            }
        }
    }
}

impl std::error::Error for Error {}
