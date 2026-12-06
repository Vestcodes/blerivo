use super::{Error, Frame, KeyFlag, request_frame};
use crate::time::{LocalDateTime, UtcOffset};

const SETTING_COMMAND: u8 = 0x02;
const CONNECT_COMMAND: u8 = 0x03;
const TIME_KEY: u8 = 0x01;
const TIME_ZONE_KEY: u8 = 0x02;
const BATTERY_KEY: u8 = 0x03;
const REAL_TIME_HEART_RATE_KEY: u8 = 0x24;
const REALTIME_MEASUREMENT_KEY: u8 = 0x36;
const IDENTITY_KEY: u8 = 0x01;
const SESSION_KEY: u8 = 0x02;
const DEVICE_YEAR_EPOCH: u16 = 2000;
const MINUTES_PER_QUARTER_HOUR: i16 = 15;
const ACCEPTED: u8 = 0x00;
const STATUS_LENGTH: usize = 1;
const DEVICE_ID_LENGTH: usize = 4;
const DATA_KEY_LIST_END: u8 = 0x00;
const STRING_END: u8 = 0x00;
/// BLE name, BLE address, platform, prototype and firmware flag.
const STRINGS_AFTER_DATA_KEYS: usize = 5;
/// AGPS type (u8), IO buffer size (u16) and watch face type (u8), before the classic address.
const FIXED_FIELDS_LENGTH: usize = 4;
/// The third feature byte after the classic address, behind hide_digital_power and show_anti_lost_switch.
const SLEEP_ALGORITHM_FEATURE: usize = 2;
const ACKNOWLEDGED_PUSHES: [(u8, u8); 5] = [
    (CONNECT_COMMAND, IDENTITY_KEY),
    (SETTING_COMMAND, TIME_KEY),
    (SETTING_COMMAND, BATTERY_KEY),
    (SETTING_COMMAND, REAL_TIME_HEART_RATE_KEY),
    (SETTING_COMMAND, REALTIME_MEASUREMENT_KEY),
];
/// The measurement byte holds the state in bits 7 and 6, then one bit per measurement.
const MEASUREMENT_STATE_SHIFT: u32 = 6;
const HEART_RATE_MEASUREMENT_BIT: u8 = 0b0000_0001;
const DONE_STATE: u8 = 0;
const PAUSE_STATE: u8 = 1;
const START_STATE: u8 = 2;

/// A state the watch sends about a running measurement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeasurementState {
    Done,
    /// PAUSE, which from the watch means the measurement failed.
    Failed,
    Started,
    /// STOP_TIP, the last state the two bits can hold.
    NotWorn,
}

/// The id a bind registers and every later login repeats; the watch takes it as a signed 32-bit value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceId(pub u32);

/// The device info's sleep_algorithm_type; with 0 the phone re-scores the sleep stages from movement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SleepAlgorithm(pub u8);

/// What a completed bind returns: the id to log in with, the 05xx data keys of the histories the watch keeps and
/// how its sleep is scored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundWatch {
    pub device_id: DeviceId,
    pub data_keys: Vec<u16>,
    pub sleep_algorithm: SleepAlgorithm,
}

/// Binds a watch the first time: the watch remembers `device_id` and answers with its device info.
pub fn identity_create_request(device_id: DeviceId) -> Result<Vec<u8>, Error> {
    connect_request(IDENTITY_KEY, device_id)
}

/// Logs in on every later connect with the id the watch was bound with.
pub fn session_create_request(device_id: DeviceId) -> Result<Vec<u8>, Error> {
    connect_request(SESSION_KEY, device_id)
}

fn connect_request(key: u8, DeviceId(device_id): DeviceId) -> Result<Vec<u8>, Error> {
    let id = i32::try_from(device_id).map_err(|_| Error::DeviceIdOutOfRange { device_id })?;
    request_frame(CONNECT_COMMAND, key, KeyFlag::Create, &id.to_be_bytes())
}

/// The IDENTITY UPDATE the watch pushes to complete a bind.
pub fn is_device_info(frame: &Frame) -> bool {
    !frame.is_reply
        && frame.command == CONNECT_COMMAND
        && frame.key == IDENTITY_KEY
        && frame.key_flag == KeyFlag::Update as u8
}

/// Reads the status, the device id, the data keys up to their 00 end and the sleep algorithm feature byte.
pub fn decode_bound_watch(payload: &[u8]) -> Result<BoundWatch, Error> {
    decode_status(payload)?;
    let truncated = Error::TruncatedDeviceInfo {
        length: payload.len(),
    };
    let (device_id, rest) = payload[STATUS_LENGTH..]
        .split_first_chunk::<DEVICE_ID_LENGTH>()
        .ok_or(truncated.clone())?;
    let (data_keys, rest) = decode_data_keys(rest).ok_or(truncated.clone())?;
    Ok(BoundWatch {
        device_id: DeviceId(u32::from_be_bytes(*device_id)),
        data_keys,
        sleep_algorithm: decode_sleep_algorithm(rest).ok_or(truncated)?,
    })
}

fn decode_data_keys(mut bytes: &[u8]) -> Option<(Vec<u16>, &[u8])> {
    let mut keys = Vec::new();
    loop {
        match bytes {
            [DATA_KEY_LIST_END, rest @ ..] => return Some((keys, rest)),
            [high, low, rest @ ..] => {
                keys.push(u16::from_be_bytes([*high, *low]));
                bytes = rest;
            }
            _ => return None,
        }
    }
}

/// Skips the strings and fixed fields that follow the data keys, then the classic address, to the feature bytes.
fn decode_sleep_algorithm(after_data_keys: &[u8]) -> Option<SleepAlgorithm> {
    let mut rest = after_data_keys;
    for _ in 0..STRINGS_AFTER_DATA_KEYS {
        rest = after_string(rest)?;
    }
    let features = after_string(rest.get(FIXED_FIELDS_LENGTH..)?)?;
    features
        .get(SLEEP_ALGORITHM_FEATURE)
        .copied()
        .map(SleepAlgorithm)
}

fn after_string(bytes: &[u8]) -> Option<&[u8]> {
    let end = bytes.iter().position(|&byte| byte == STRING_END)?;
    Some(&bytes[end + 1..])
}

/// The watch pushes these without the reply bit and the vendor answers each with an empty frame.
pub fn is_acknowledged_push(frame: &Frame) -> bool {
    !frame.is_reply && ACKNOWLEDGED_PUSHES.contains(&(frame.command, frame.key))
}

/// Bind and login replies: status 00 means accepted.
pub fn decode_status(payload: &[u8]) -> Result<(), Error> {
    match payload.first() {
        Some(&ACCEPTED) => Ok(()),
        Some(&status) => Err(Error::Rejected { status }),
        None => Err(Error::EmptyPayload),
    }
}

pub fn set_time_zone_request(offset: UtcOffset) -> Result<Vec<u8>, Error> {
    let quarter_hours = i8::try_from(offset.minutes / MINUTES_PER_QUARTER_HOUR).map_err(|_| {
        Error::UtcOffsetOutOfRange {
            minutes: offset.minutes,
        }
    })?;
    request_frame(
        SETTING_COMMAND,
        TIME_ZONE_KEY,
        KeyFlag::Update,
        &quarter_hours.to_be_bytes(),
    )
}

/// Local date and time, with the year counted from 2000.
pub fn set_time_request(time: LocalDateTime) -> Result<Vec<u8>, Error> {
    let year = time
        .year
        .checked_sub(DEVICE_YEAR_EPOCH)
        .and_then(|year| u8::try_from(year).ok())
        .ok_or(Error::YearOutOfRange { year: time.year })?;
    request_frame(
        SETTING_COMMAND,
        TIME_KEY,
        KeyFlag::Update,
        &[
            year,
            time.month,
            time.day,
            time.hour,
            time.minute,
            time.second,
        ],
    )
}

/// Starts the heart-rate measurement, whose readings the watch pushes on REAL_TIME_HEART_RATE.
pub fn heart_rate_measurement_start_request() -> Vec<u8> {
    heart_rate_measurement_request(START_STATE)
}

/// Pauses the heart-rate measurement, which is how the vendor app stops it.
pub fn heart_rate_measurement_stop_request() -> Vec<u8> {
    heart_rate_measurement_request(PAUSE_STATE)
}

fn heart_rate_measurement_request(state: u8) -> Vec<u8> {
    let measurement = state << MEASUREMENT_STATE_SHIFT | HEART_RATE_MEASUREMENT_BIT;
    request_frame(
        SETTING_COMMAND,
        REALTIME_MEASUREMENT_KEY,
        KeyFlag::Update,
        &[measurement],
    )
    .expect("a one-byte payload always fits a frame")
}

/// A measurement state the watch sends; the vendor reads none flagged UPDATE, as those answer the phone.
pub fn decode_measurement_state(frame: &Frame) -> Option<MeasurementState> {
    let is_watch_state = !frame.is_reply
        && frame.command == SETTING_COMMAND
        && frame.key == REALTIME_MEASUREMENT_KEY
        && frame.key_flag != KeyFlag::Update as u8;
    let measurement = frame.payload.first().filter(|_| is_watch_state)?;
    Some(match measurement >> MEASUREMENT_STATE_SHIFT {
        DONE_STATE => MeasurementState::Done,
        PAUSE_STATE => MeasurementState::Failed,
        START_STATE => MeasurementState::Started,
        _ => MeasurementState::NotWorn,
    })
}

/// The heart rate the watch pushes while a heart-rate measurement runs, in the layout of a heart rate record.
pub fn is_real_time_heart_rate(frame: &Frame) -> bool {
    !frame.is_reply && frame.command == SETTING_COMMAND && frame.key == REAL_TIME_HEART_RATE_KEY
}

pub fn battery_request() -> Vec<u8> {
    request_frame(SETTING_COMMAND, BATTERY_KEY, KeyFlag::Read, &[])
        .expect("an empty payload always fits a frame")
}

/// The level is a signed byte; the vendor app reports a negative level as zero.
pub fn decode_battery(payload: &[u8]) -> Result<u8, Error> {
    let &level = payload.first().ok_or(Error::EmptyPayload)?;
    Ok(u8::try_from(i8::from_be_bytes([level])).unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sma::decode_frame;

    /// Keys 0502, 0503, 0509; strings R9, AB, JL, R9 and F; fixed fields 01 0200 03; classic address CD; features
    /// 00 01 then sleep algorithm 07.
    const BOUND_DEVICE_INFO: [u8; 37] = [
        0x00, 0x00, 0x00, 0x00, 0x01, 0x05, 0x02, 0x05, 0x03, 0x05, 0x09, 0x00, 0x52, 0x39, 0x00,
        0x41, 0x42, 0x00, 0x4A, 0x4C, 0x00, 0x52, 0x39, 0x00, 0x46, 0x00, 0x01, 0x02, 0x00, 0x03,
        0x43, 0x44, 0x00, 0x00, 0x01, 0x07, 0x00,
    ];

    fn frame(flags: u8, command: u8, key: u8, key_flag: KeyFlag) -> Frame {
        let mut bytes = request_frame(command, key, key_flag, &[]).unwrap();
        bytes[1] = flags;
        decode_frame(&bytes).unwrap()
    }

    #[test]
    fn builds_the_documented_bind_request_for_id_1() {
        assert_eq!(
            identity_create_request(DeviceId(1)),
            Ok(vec![
                0xAB, 0x01, 0x00, 0x07, 0xD6, 0x72, 0x03, 0x01, 0x20, 0x00, 0x00, 0x00, 0x01
            ])
        );
    }

    #[test]
    fn builds_the_documented_login_request_for_id_1() {
        assert_eq!(
            session_create_request(DeviceId(1)),
            Ok(vec![
                0xAB, 0x01, 0x00, 0x07, 0xE5, 0x72, 0x03, 0x02, 0x20, 0x00, 0x00, 0x00, 0x01
            ])
        );
    }

    #[test]
    fn rejects_a_device_id_beyond_a_signed_32_bit_value() {
        assert_eq!(
            identity_create_request(DeviceId(u32::MAX)),
            Err(Error::DeviceIdOutOfRange {
                device_id: u32::MAX
            })
        );
    }

    #[test]
    fn reads_an_accepted_status() {
        assert_eq!(decode_status(&[0x00]), Ok(()));
    }

    #[test]
    fn surfaces_a_rejected_status() {
        assert_eq!(decode_status(&[0x02]), Err(Error::Rejected { status: 2 }));
    }

    #[test]
    fn rejects_an_empty_status() {
        assert_eq!(decode_status(&[]), Err(Error::EmptyPayload));
    }

    #[test]
    fn builds_the_documented_india_time_zone_request() {
        assert_eq!(
            set_time_zone_request(UtcOffset { minutes: 330 }),
            Ok(vec![
                0xAB, 0x01, 0x00, 0x04, 0xB6, 0x21, 0x02, 0x02, 0x00, 0x16
            ])
        );
    }

    #[test]
    fn rejects_an_offset_beyond_a_signed_byte_of_quarter_hours() {
        assert_eq!(
            set_time_zone_request(UtcOffset { minutes: 2_000 }),
            Err(Error::UtcOffsetOutOfRange { minutes: 2_000 })
        );
    }

    #[test]
    fn builds_the_documented_set_time_request() {
        let evening = LocalDateTime {
            year: 2026,
            month: 11,
            day: 28,
            hour: 19,
            minute: 0,
            second: 0,
        };

        assert_eq!(
            set_time_request(evening),
            Ok(vec![
                0xAB, 0x01, 0x00, 0x09, 0x02, 0x89, 0x02, 0x01, 0x00, 0x1A, 0x0B, 0x1C, 0x13, 0x00,
                0x00
            ])
        );
    }

    #[test]
    fn rejects_a_year_before_2000() {
        let past = LocalDateTime {
            year: 1999,
            month: 1,
            day: 1,
            hour: 0,
            minute: 0,
            second: 0,
        };

        assert_eq!(
            set_time_request(past),
            Err(Error::YearOutOfRange { year: 1999 })
        );
    }

    #[test]
    fn builds_the_documented_battery_read() {
        assert_eq!(
            battery_request(),
            vec![0xAB, 0x01, 0x00, 0x03, 0xFC, 0xA0, 0x02, 0x03, 0x10]
        );
    }

    #[test]
    fn reads_a_negative_battery_level_as_zero() {
        assert_eq!(decode_battery(&[0xFF]), Ok(0));
    }

    #[test]
    fn reads_the_battery_percentage() {
        assert_eq!(decode_battery(&[0x55]), Ok(85));
    }

    #[test]
    fn reads_the_device_id_data_keys_and_sleep_algorithm_of_a_completed_bind() {
        assert_eq!(
            decode_bound_watch(&BOUND_DEVICE_INFO),
            Ok(BoundWatch {
                device_id: DeviceId(1),
                data_keys: vec![0x0502, 0x0503, 0x0509],
                sleep_algorithm: SleepAlgorithm(7),
            })
        );
    }

    #[test]
    fn rejects_device_info_that_ends_before_the_sleep_algorithm() {
        assert_eq!(
            decode_bound_watch(&BOUND_DEVICE_INFO[..35]),
            Err(Error::TruncatedDeviceInfo { length: 35 })
        );
    }

    #[test]
    fn fails_a_bind_whose_device_info_carries_a_refusal() {
        assert_eq!(
            decode_bound_watch(&[0x01]),
            Err(Error::Rejected { status: 1 })
        );
    }

    #[test]
    fn rejects_device_info_too_short_for_the_device_id() {
        assert_eq!(
            decode_bound_watch(&BOUND_DEVICE_INFO[..3]),
            Err(Error::TruncatedDeviceInfo { length: 3 })
        );
    }

    #[test]
    fn rejects_data_keys_without_their_00_end() {
        assert_eq!(
            decode_bound_watch(&BOUND_DEVICE_INFO[..7]),
            Err(Error::TruncatedDeviceInfo { length: 7 })
        );
    }

    #[test]
    fn recognises_the_device_info_push() {
        assert!(is_device_info(&frame(0x01, 0x03, 0x01, KeyFlag::Update)));
    }

    #[test]
    fn does_not_take_a_watch_reset_for_device_info() {
        assert!(!is_device_info(&frame(0x01, 0x03, 0x01, KeyFlag::Delete)));
    }

    #[test]
    fn acknowledges_a_battery_push() {
        assert!(is_acknowledged_push(&frame(
            0x01,
            0x02,
            0x03,
            KeyFlag::Update
        )));
    }

    #[test]
    fn does_not_acknowledge_a_reply() {
        assert!(!is_acknowledged_push(&frame(
            0x11,
            0x02,
            0x03,
            KeyFlag::Read
        )));
    }

    fn measurement_frame(key_flag: KeyFlag, measurement: u8) -> Frame {
        let bytes = request_frame(0x02, 0x36, key_flag, &[measurement]).unwrap();
        decode_frame(&bytes).unwrap()
    }

    #[test]
    fn builds_the_documented_heart_rate_measurement_start() {
        assert_eq!(
            heart_rate_measurement_start_request(),
            [0xAB, 0x01, 0x00, 0x04, 0xD6, 0x21, 0x02, 0x36, 0x00, 0x81]
        );
    }

    #[test]
    fn builds_the_documented_heart_rate_measurement_stop() {
        assert_eq!(
            heart_rate_measurement_stop_request(),
            [0xAB, 0x01, 0x00, 0x04, 0x86, 0x21, 0x02, 0x36, 0x00, 0x41]
        );
    }

    #[test]
    fn reads_the_state_from_the_top_two_bits() {
        assert_eq!(
            [0x01, 0x41, 0x81, 0xC1].map(|measurement| {
                decode_measurement_state(&measurement_frame(KeyFlag::Read, measurement))
            }),
            [
                Some(MeasurementState::Done),
                Some(MeasurementState::Failed),
                Some(MeasurementState::Started),
                Some(MeasurementState::NotWorn)
            ]
        );
    }

    #[test]
    fn reads_no_state_from_a_frame_flagged_update() {
        assert_eq!(
            decode_measurement_state(&measurement_frame(KeyFlag::Update, 0xC1)),
            None
        );
    }

    #[test]
    fn acknowledges_a_measurement_state() {
        assert!(is_acknowledged_push(&frame(
            0x01,
            0x02,
            0x36,
            KeyFlag::Read
        )));
    }
}
