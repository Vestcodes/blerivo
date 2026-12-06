use super::commands::{inquiry, request};
use super::fields::{INQUIRE, OPERATE_FIELD, optional_number, required_number};
use super::{CommandId, Error, Sequence};
use crate::protobuf::{decode_fields, encode_varint_field, find_all_bytes};
use crate::time::LocalDateTime;

pub const HEALTH_MEASURE: CommandId = CommandId { cmd: 54, key: 0 };
pub const BLOOD_PRESSURE: CommandId = CommandId { cmd: 61, key: 0 };
pub const HEALTH_REALTIME: CommandId = CommandId { cmd: 68, key: 2 };

const STEPS_FIELD: u32 = 2;
const EXERCISE_MINUTES_FIELD: u32 = 3;
const ACTIVITY_CALORIES_FIELD: u32 = 4;
const DISTANCE_FIELD: u32 = 5;
const SPO2_FIELD: u32 = 6;
const HRV_FIELD: u32 = 7;
const STRESS_FIELD: u32 = 8;
const TRANSFER_DIRECTION_FIELD: u32 = 1;
const MEASURE_KIND_FIELD: u32 = 2;
/// Protobuf leaves out a field holding its default, so a missing kind is code 0, heart rate.
const PROTOBUF_DEFAULT: u64 = 0;
const MEASURE_OPERATION_FIELD: u32 = 3;
const MEASURE_VALUE_FIELD: u32 = 4;
const MEASURE_TIME_FIELD: u32 = 5;
const MEASURE_STATUS_FIELD: u32 = 6;
const PULSE_RATE_FIELD: u32 = 8;
const REQUEST_PAGE_INDEX_FIELD: u32 = 2;
const REQUEST_PAGE_COUNT_FIELD: u32 = 3;
const REPLY_PAGE_INDEX_FIELD: u32 = 4;
const REPLY_PAGE_COUNT_FIELD: u32 = 5;
const RECORDS_FIELD: u32 = 6;
const YEAR_FIELD: u32 = 1;
const MONTH_FIELD: u32 = 2;
const DAY_FIELD: u32 = 3;
const HOUR_FIELD: u32 = 4;
const MINUTE_FIELD: u32 = 5;
const SECOND_FIELD: u32 = 6;
const PULSE_FIELD: u32 = 7;
const SYSTOLIC_FIELD: u32 = 8;
const DIASTOLIC_FIELD: u32 = 9;
const APP_DIRECTION: u64 = 1;
const HEART_RATE_HEALTH: u64 = 0;
const START_MEASURE: u64 = 0;
const STOP_MEASURE: u64 = 2;
const INQUIRE_MEASURE: u64 = 3;
const NO_READING: u32 = 0;

/// Today's live totals; the app shows no units for any of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RealtimeTotals {
    pub steps: Option<u32>,
    pub exercise_minutes: Option<u32>,
    pub activity_calories: Option<u32>,
    pub distance: Option<u32>,
    pub spo2: Option<u32>,
    pub hrv: Option<u32>,
    pub stress: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeasuredHealth {
    HeartRate,
    Stress,
    Spo2,
    Hrv,
    RespiratoryRate,
    AtrialFibrillation,
    Other(u64),
}

impl From<u64> for MeasuredHealth {
    fn from(code: u64) -> Self {
        match code {
            0 => MeasuredHealth::HeartRate,
            1 => MeasuredHealth::Stress,
            2 => MeasuredHealth::Spo2,
            3 => MeasuredHealth::Hrv,
            4 => MeasuredHealth::RespiratoryRate,
            5 => MeasuredHealth::AtrialFibrillation,
            other => MeasuredHealth::Other(other),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeasureStatus {
    Measuring,
    NotWorn,
    Result,
    Failed,
    Other(u64),
}

impl From<u64> for MeasureStatus {
    fn from(code: u64) -> Self {
        match code {
            0 => MeasureStatus::Measuring,
            1 => MeasureStatus::NotWorn,
            2 => MeasureStatus::Result,
            3 => MeasureStatus::Failed,
            other => MeasureStatus::Other(other),
        }
    }
}

/// A one-key measurement the watch pushes; the value's unit depends on `health` and the time encoding is undocumented.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MeasureResult {
    pub health: MeasuredHealth,
    pub value: Option<u32>,
    pub measured_at: Option<u32>,
    pub status: Option<MeasureStatus>,
    pub pulse_bpm: Option<u32>,
}

impl MeasureResult {
    /// `value` as beats per minute, the reading Creek's own app shows; 0 or above 255 is none.
    pub fn heart_rate_bpm(&self) -> Option<u8> {
        let value = self.value.filter(|value| *value != NO_READING)?;
        u8::try_from(value).ok()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BloodPressureRecord {
    pub at: LocalDateTime,
    pub pulse_bpm: u32,
    pub systolic_mmhg: u32,
    pub diastolic_mmhg: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BloodPressurePage {
    pub page_index: Option<u32>,
    pub page_count: Option<u32>,
    pub records: Vec<BloodPressureRecord>,
}

pub fn realtime_request(sequence: Sequence) -> Vec<u8> {
    inquiry(sequence, HEALTH_REALTIME)
}

/// Starts a one-key heart-rate measurement; the watch answers every measure request with a measure result.
pub fn heart_rate_start_request(sequence: Sequence) -> Vec<u8> {
    heart_rate_measure_request(sequence, START_MEASURE)
}

/// Polls the running heart-rate measurement.
pub fn heart_rate_inquiry_request(sequence: Sequence) -> Vec<u8> {
    heart_rate_measure_request(sequence, INQUIRE_MEASURE)
}

pub fn heart_rate_stop_request(sequence: Sequence) -> Vec<u8> {
    heart_rate_measure_request(sequence, STOP_MEASURE)
}

/// The app direction, the heart-rate health type and the operation, each written even when 0.
fn heart_rate_measure_request(sequence: Sequence, operation: u64) -> Vec<u8> {
    let mut body = Vec::new();
    encode_varint_field(TRANSFER_DIRECTION_FIELD, APP_DIRECTION, &mut body);
    encode_varint_field(MEASURE_KIND_FIELD, HEART_RATE_HEALTH, &mut body);
    encode_varint_field(MEASURE_OPERATION_FIELD, operation, &mut body);
    request(sequence, HEALTH_MEASURE, &body)
}

pub fn blood_pressure_page_request(
    sequence: Sequence,
    page_index: u32,
    page_count: u32,
) -> Vec<u8> {
    let mut body = Vec::new();
    encode_varint_field(OPERATE_FIELD, INQUIRE, &mut body);
    encode_varint_field(REQUEST_PAGE_INDEX_FIELD, u64::from(page_index), &mut body);
    encode_varint_field(REQUEST_PAGE_COUNT_FIELD, u64::from(page_count), &mut body);
    request(sequence, BLOOD_PRESSURE, &body)
}

pub fn decode_realtime_totals(payload: &[u8]) -> Result<RealtimeTotals, Error> {
    let fields = decode_fields(payload)?;
    Ok(RealtimeTotals {
        steps: optional_number(&fields, STEPS_FIELD)?,
        exercise_minutes: optional_number(&fields, EXERCISE_MINUTES_FIELD)?,
        activity_calories: optional_number(&fields, ACTIVITY_CALORIES_FIELD)?,
        distance: optional_number(&fields, DISTANCE_FIELD)?,
        spo2: optional_number(&fields, SPO2_FIELD)?,
        hrv: optional_number(&fields, HRV_FIELD)?,
        stress: optional_number(&fields, STRESS_FIELD)?,
    })
}

pub fn decode_measure_result(payload: &[u8]) -> Result<MeasureResult, Error> {
    let fields = decode_fields(payload)?;
    Ok(MeasureResult {
        health: MeasuredHealth::from(
            optional_number::<u64>(&fields, MEASURE_KIND_FIELD)?.unwrap_or(PROTOBUF_DEFAULT),
        ),
        value: optional_number(&fields, MEASURE_VALUE_FIELD)?,
        measured_at: optional_number(&fields, MEASURE_TIME_FIELD)?,
        status: optional_number::<u64>(&fields, MEASURE_STATUS_FIELD)?.map(MeasureStatus::from),
        pulse_bpm: optional_number(&fields, PULSE_RATE_FIELD)?,
    })
}

pub fn decode_blood_pressure_page(payload: &[u8]) -> Result<BloodPressurePage, Error> {
    let fields = decode_fields(payload)?;
    let records = find_all_bytes(&fields, RECORDS_FIELD)
        .into_iter()
        .map(decode_blood_pressure_record)
        .collect::<Result<_, _>>()?;
    Ok(BloodPressurePage {
        page_index: optional_number(&fields, REPLY_PAGE_INDEX_FIELD)?,
        page_count: optional_number(&fields, REPLY_PAGE_COUNT_FIELD)?,
        records,
    })
}

fn decode_blood_pressure_record(bytes: &[u8]) -> Result<BloodPressureRecord, Error> {
    let fields = decode_fields(bytes)?;
    Ok(BloodPressureRecord {
        at: LocalDateTime {
            year: required_number(&fields, YEAR_FIELD)?,
            month: required_number(&fields, MONTH_FIELD)?,
            day: required_number(&fields, DAY_FIELD)?,
            hour: required_number(&fields, HOUR_FIELD)?,
            minute: required_number(&fields, MINUTE_FIELD)?,
            second: optional_number(&fields, SECOND_FIELD)?.unwrap_or(0),
        },
        pulse_bpm: required_number(&fields, PULSE_FIELD)?,
        systolic_mmhg: required_number(&fields, SYSTOLIC_FIELD)?,
        diastolic_mmhg: required_number(&fields, DIASTOLIC_FIELD)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const BODY_START: usize = 11;

    #[test]
    fn asks_for_live_totals_on_the_realtime_command() {
        assert_eq!(
            realtime_request(Sequence::default())[4..],
            [0x02, 0x44, 0x0D, 0x00, 0x00, 0x00, 0x00, 0x08, 0x01]
        );
    }

    #[test]
    fn starts_a_heart_rate_measurement_from_the_app() {
        assert_eq!(
            heart_rate_start_request(Sequence::default())[4..],
            [
                0x00, 0x36, 0x11, 0x00, 0x00, 0x00, 0x00, 0x08, 0x01, 0x10, 0x00, 0x18, 0x00
            ]
        );
    }

    #[test]
    fn polls_the_heart_rate_measurement_with_inquire() {
        assert_eq!(
            heart_rate_inquiry_request(Sequence::default())[BODY_START..],
            [0x08, 0x01, 0x10, 0x00, 0x18, 0x03]
        );
    }

    #[test]
    fn stops_the_heart_rate_measurement() {
        assert_eq!(
            heart_rate_stop_request(Sequence::default())[BODY_START..],
            [0x08, 0x01, 0x10, 0x00, 0x18, 0x02]
        );
    }

    #[test]
    fn reads_the_heart_rate_from_the_result_value() {
        let result = decode_measure_result(&[0x10, 0x00, 0x20, 0x48, 0x30, 0x02, 0x40, 0x50]);

        assert_eq!(result.map(|result| result.heart_rate_bpm()), Ok(Some(72)));
    }

    #[test]
    fn gives_no_heart_rate_for_a_zero_value() {
        let result = decode_measure_result(&[0x10, 0x00, 0x20, 0x00, 0x30, 0x02]);

        assert_eq!(result.map(|result| result.heart_rate_bpm()), Ok(None));
    }

    #[test]
    fn gives_no_heart_rate_above_255() {
        let result = decode_measure_result(&[0x10, 0x00, 0x20, 0x80, 0x02, 0x30, 0x02]);

        assert_eq!(result.map(|result| result.heart_rate_bpm()), Ok(None));
    }

    #[test]
    fn pages_blood_pressure_records() {
        assert_eq!(
            blood_pressure_page_request(Sequence::default(), 0, 10)[BODY_START..],
            [0x08, 0x01, 0x10, 0x00, 0x18, 0x0A]
        );
    }

    #[test]
    fn decodes_live_totals() {
        let payload = [
            0x08, 0x01, 0x10, 0xC0, 0x3E, 0x18, 0x23, 0x20, 0xC0, 0x02, 0x28, 0xF0, 0x2E, 0x30,
            0x61, 0x38, 0x2A, 0x40, 0x1E,
        ];

        assert_eq!(
            decode_realtime_totals(&payload),
            Ok(RealtimeTotals {
                steps: Some(8_000),
                exercise_minutes: Some(35),
                activity_calories: Some(320),
                distance: Some(6_000),
                spo2: Some(97),
                hrv: Some(42),
                stress: Some(30)
            })
        );
    }

    #[test]
    fn decodes_a_measurement_result() {
        let payload = [
            0x08, 0x01, 0x10, 0x02, 0x18, 0x02, 0x20, 0x60, 0x28, 0x80, 0xB7, 0xAF, 0xD8, 0x06,
            0x30, 0x02, 0x40, 0x48,
        ];

        assert_eq!(
            decode_measure_result(&payload),
            Ok(MeasureResult {
                health: MeasuredHealth::Spo2,
                value: Some(96),
                measured_at: Some(1_795_939_200),
                status: Some(MeasureStatus::Result),
                pulse_bpm: Some(72)
            })
        );
    }

    #[test]
    fn reads_a_measurement_without_its_kind_as_heart_rate() {
        assert_eq!(
            decode_measure_result(&[0x20, 0x60]).map(|result| result.health),
            Ok(MeasuredHealth::HeartRate)
        );
    }

    #[test]
    fn maps_every_documented_measurement_code() {
        let codes = (
            [0, 1, 3, 4, 5, 6].map(MeasuredHealth::from),
            [0, 1, 3, 4].map(MeasureStatus::from),
        );

        assert_eq!(
            codes,
            (
                [
                    MeasuredHealth::HeartRate,
                    MeasuredHealth::Stress,
                    MeasuredHealth::Hrv,
                    MeasuredHealth::RespiratoryRate,
                    MeasuredHealth::AtrialFibrillation,
                    MeasuredHealth::Other(6)
                ],
                [
                    MeasureStatus::Measuring,
                    MeasureStatus::NotWorn,
                    MeasureStatus::Failed,
                    MeasureStatus::Other(4)
                ]
            )
        );
    }

    #[test]
    fn decodes_a_blood_pressure_page() {
        let payload = [
            0x08, 0x01, 0x20, 0x00, 0x28, 0x0A, 0x32, 0x13, 0x08, 0xEA, 0x0F, 0x10, 0x0B, 0x18,
            0x1D, 0x20, 0x08, 0x28, 0x1E, 0x30, 0x00, 0x38, 0x46, 0x40, 0x79, 0x48, 0x4F,
        ];

        assert_eq!(
            decode_blood_pressure_page(&payload),
            Ok(BloodPressurePage {
                page_index: Some(0),
                page_count: Some(10),
                records: vec![BloodPressureRecord {
                    at: LocalDateTime {
                        year: 2026,
                        month: 11,
                        day: 29,
                        hour: 8,
                        minute: 30,
                        second: 0
                    },
                    pulse_bpm: 70,
                    systolic_mmhg: 121,
                    diastolic_mmhg: 79
                }]
            })
        );
    }

    #[test]
    fn rejects_a_blood_pressure_record_without_its_systolic_value() {
        let payload = [
            0x32, 0x0F, 0x08, 0xEA, 0x0F, 0x10, 0x0B, 0x18, 0x1D, 0x20, 0x08, 0x28, 0x1E, 0x38,
            0x46, 0x48, 0x4F,
        ];

        assert_eq!(
            decode_blood_pressure_page(&payload),
            Err(Error::MissingField { number: 8 })
        );
    }
}
