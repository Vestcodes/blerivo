//! Creek, the protocol behind NoiseFit's "creek" watches: protobuf-lite messages behind an 11-byte packet header.

mod commands;
mod error;
mod fields;
mod frame;
mod health;
mod link;
mod live;
mod records;
mod samples;
mod session;
mod sync;

pub use commands::{
    BINDING, Battery, BatteryStatus, BindOutcome, BindReply, CONNECT_STATUS, DEVICE, DeviceInfo,
    DeviceType, FirmwareVersion, TIME, WatchTime, bind_request, decode_bind_reply,
    decode_device_info, decode_time_reply, decode_transfer_size, device_info_request,
    set_time_request, time_request, transfer_size_request, unbind_request,
};
pub use error::Error;
pub use frame::{
    CommandId, Message, MessageAssembler, Sequence, encode_bodiless_request, encode_request,
    packet_size, split_packets,
};
pub use health::{
    HEALTH, HEALTH_SYNC, PendingSize, Record, RecordKey, SyncChunk, SyncOffset, SyncType,
    decode_health_support, decode_pending_size, decode_sync_chunk, health_support_request,
    pending_size_request, sync_end_request, sync_start_request,
};
pub use live::{
    BLOOD_PRESSURE, BloodPressurePage, BloodPressureRecord, HEALTH_MEASURE, HEALTH_REALTIME,
    MeasureResult, MeasureStatus, MeasuredHealth, RealtimeTotals, blood_pressure_page_request,
    decode_blood_pressure_page, decode_measure_result, decode_realtime_totals,
    heart_rate_inquiry_request, heart_rate_start_request, heart_rate_stop_request,
    realtime_request,
};
pub use records::{
    ActivityHead, ActivityItem, BodyTemperatureItem, DayHead, HeartRateHead, HeartRateZone,
    HrvHead, LowHeartRate, OffsetValue, SeriesHead, SleepHead, SleepItem, Spo2Head, Spo2ItemForm,
    Spo2PulseItem, decode_activity_head, decode_activity_items, decode_body_temperature_head,
    decode_body_temperature_items, decode_heart_rate_head, decode_hrv_head, decode_low_heart_rates,
    decode_offset_values, decode_series_head, decode_sleep_head, decode_sleep_items,
    decode_spo2_head, decode_spo2_pulse_items,
};
pub use session::{CreekSession, SessionConfig, UserId};
