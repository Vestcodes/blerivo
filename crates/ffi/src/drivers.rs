//! One constructor per watch protocol; each takes the bytes the last session's `saved_state` returned.

use blerivo_core::jstyle::j1860;
use blerivo_core::session::SavedState;
use blerivo_core::time::UtcOffset;
use blerivo_core::{
    appscomm, creek, eastapex, fitcloud, ido, kaha, moyoung, noise_wear, qc_ring, rt_thread, ryeex,
    sma, touchgui, wiiteer, yc_ute, zh_apricot, zh_berry, zh_navplus,
};

use crate::randomness;
use crate::session::{SessionError, SyncSettings, WatchSession};

const BLUETOOTH_ADDRESS_LENGTH: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum HourFormat {
    TwelveHour,
    TwentyFourHour,
}

impl From<HourFormat> for eastapex::HourSystem {
    fn from(format: HourFormat) -> Self {
        match format {
            HourFormat::TwelveHour => eastapex::HourSystem::TwelveHour,
            HourFormat::TwentyFourHour => eastapex::HourSystem::TwentyFourHour,
        }
    }
}

impl From<HourFormat> for wiiteer::HourFormat {
    fn from(format: HourFormat) -> Self {
        match format {
            HourFormat::TwelveHour => wiiteer::HourFormat::TwelveHour,
            HourFormat::TwentyFourHour => wiiteer::HourFormat::TwentyFourHour,
        }
    }
}

impl From<HourFormat> for noise_wear::HourFormat {
    fn from(format: HourFormat) -> Self {
        match format {
            HourFormat::TwelveHour => noise_wear::HourFormat::Hour12,
            HourFormat::TwentyFourHour => noise_wear::HourFormat::Hour24,
        }
    }
}

/// The ECG chip of a Moyoung watch, as the vendor catalog's `is_ecg` names it: 1 TYHX, 2 TI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum MoyoungEcgFrontEnd {
    Tyhx,
    Ti,
}

impl From<MoyoungEcgFrontEnd> for moyoung::EcgFrontEnd {
    fn from(front_end: MoyoungEcgFrontEnd) -> Self {
        match front_end {
            MoyoungEcgFrontEnd::Tyhx => moyoung::EcgFrontEnd::Tyhx,
            MoyoungEcgFrontEnd::Ti => moyoung::EcgFrontEnd::Ti,
        }
    }
}

/// Whether the KaHa watch type takes the phone-type command after the clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum KahaPhoneTypeCommand {
    Supported,
    Unsupported,
}

impl From<KahaPhoneTypeCommand> for kaha::PhoneTypeCommand {
    fn from(command: KahaPhoneTypeCommand) -> Self {
        match command {
            KahaPhoneTypeCommand::Supported => kaha::PhoneTypeCommand::Supported,
            KahaPhoneTypeCommand::Unsupported => kaha::PhoneTypeCommand::Unsupported,
        }
    }
}

/// A history a KaHa watch keeps by day; which ones it keeps follows from its watch type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum KahaHistory {
    Steps,
    Sleep,
    HeartRate,
    SkinTemperature,
    Spo2,
    Stress,
    Distance,
    Calories,
}

impl From<KahaHistory> for kaha::History {
    fn from(history: KahaHistory) -> Self {
        match history {
            KahaHistory::Steps => kaha::History::Steps,
            KahaHistory::Sleep => kaha::History::Sleep,
            KahaHistory::HeartRate => kaha::History::HeartRate,
            KahaHistory::SkinTemperature => kaha::History::SkinTemperature,
            KahaHistory::Spo2 => kaha::History::Spo2,
            KahaHistory::Stress => kaha::History::Stress,
            KahaHistory::Distance => kaha::History::Distance,
            KahaHistory::Calories => kaha::History::Calories,
        }
    }
}

/// NoiseFit binds a FitCloud watch on a new pairing and logs in on every later connect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FitCloudAuth {
    Bind,
    Login,
}

impl From<FitCloudAuth> for fitcloud::AuthMode {
    fn from(auth: FitCloudAuth) -> Self {
        match auth {
            FitCloudAuth::Bind => fitcloud::AuthMode::Bind,
            FitCloudAuth::Login => fitcloud::AuthMode::Login,
        }
    }
}

/// The device type the Wiiteer watch's QR code names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum WiiteerDeviceType {
    C16,
    N02,
    /// Keeps local standard time, so it takes the zone's offset without daylight saving.
    C16T {
        standard_offset_minutes: i16,
    },
}

impl From<WiiteerDeviceType> for wiiteer::DeviceType {
    fn from(device_type: WiiteerDeviceType) -> Self {
        match device_type {
            WiiteerDeviceType::C16 => wiiteer::DeviceType::C16,
            WiiteerDeviceType::N02 => wiiteer::DeviceType::N02,
            WiiteerDeviceType::C16T {
                standard_offset_minutes,
            } => wiiteer::DeviceType::C16T {
                standard_offset: UtcOffset {
                    minutes: standard_offset_minutes,
                },
            },
        }
    }
}

/// The phone's time zone as a Ryeex clock push names it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RyeexTimeZone {
    /// The IANA id, such as `Asia/Kolkata`.
    pub id: String,
    /// Whether daylight saving is in force now.
    pub daylight_saving: bool,
}

impl From<RyeexTimeZone> for ryeex::PhoneZone {
    fn from(zone: RyeexTimeZone) -> Self {
        ryeex::PhoneZone {
            id: zone.id,
            daylight_saving: zone.daylight_saving,
        }
    }
}

/// The phone's Java time zone, which a Noise_Wear watch takes with the clock.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct NoiseWearTimeZone {
    pub id: String,
    /// The standard offset, without daylight saving.
    pub offset_seconds: i32,
    /// The zone's daylight-saving shift, whether or not it is in force now.
    pub dst_savings_seconds: u32,
}

impl From<NoiseWearTimeZone> for noise_wear::TimeZone {
    fn from(zone: NoiseWearTimeZone) -> Self {
        noise_wear::TimeZone {
            id: zone.id,
            offset_seconds: zone.offset_seconds,
            dst_savings_seconds: zone.dst_savings_seconds,
        }
    }
}

/// The watch's Bluetooth address in printed order: `C8:0F:10:12:34:56` is `[0xC8, 0x0F, 0x10, 0x12, 0x34, 0x56]`.
struct BluetoothAddress([u8; BLUETOOTH_ADDRESS_LENGTH]);

impl TryFrom<Option<Vec<u8>>> for BluetoothAddress {
    type Error = SessionError;

    fn try_from(bytes: Option<Vec<u8>>) -> Result<Self, SessionError> {
        bytes
            .and_then(|bytes| bytes.try_into().ok())
            .map(BluetoothAddress)
            .ok_or(SessionError::InvalidBluetoothAddress)
    }
}

impl From<BluetoothAddress> for [u8; BLUETOOTH_ADDRESS_LENGTH] {
    fn from(address: BluetoothAddress) -> Self {
        address.0
    }
}

impl From<BluetoothAddress> for fitcloud::MacAddress {
    fn from(address: BluetoothAddress) -> Self {
        fitcloud::MacAddress(address.0)
    }
}

impl From<BluetoothAddress> for ryeex::MacAddress {
    fn from(address: BluetoothAddress) -> Self {
        ryeex::MacAddress(address.0)
    }
}

#[uniffi::export]
impl WatchSession {
    /// `function_bits` come from the watch's FEEA advertisement; with `ecg_front_end` from the vendor catalog, a
    /// watch with FEE8 hands over its stored ECG.
    #[uniffi::constructor]
    pub fn moyoung(
        settings: SyncSettings,
        saved_state: Option<Vec<u8>>,
        function_bits: Option<u16>,
        ecg_front_end: Option<MoyoungEcgFrontEnd>,
    ) -> Result<Self, SessionError> {
        let config = moyoung::SessionConfig {
            now: settings.local_now(),
            offset: settings.offset(),
            bind_id: read_saved_state(saved_state, moyoung::BindId::from_saved_state)?,
            function_bits,
            history_days: moyoung::HistoryDays::new(settings.history_days),
            ecg_front_end: ecg_front_end.map(moyoung::EcgFrontEnd::from),
        };
        Ok(Self::driving(match settings.live() {
            None => moyoung::MoyoungSession::new(config),
            Some(live) => moyoung::MoyoungSession::live(config, live)?,
        }))
    }

    #[uniffi::constructor]
    pub fn zh_navplus(
        settings: SyncSettings,
        saved_state: Option<Vec<u8>>,
    ) -> Result<Self, SessionError> {
        let pairing = read_saved_state(saved_state, zh_navplus::Pairing::from_saved_state)?
            .unwrap_or(zh_navplus::Pairing::First);
        let config = zh_navplus::SessionConfig {
            now: settings.local_now(),
            offset: settings.offset(),
            pairing,
        };
        Ok(Self::driving(match settings.live() {
            None => zh_navplus::ZhNavPlusSession::new(config),
            Some(live) => zh_navplus::ZhNavPlusSession::live(config, live)?,
        }))
    }

    /// `histories` are the ones the watch type keeps.
    #[uniffi::constructor]
    pub fn kaha(
        settings: SyncSettings,
        saved_state: Option<Vec<u8>>,
        phone_type_command: KahaPhoneTypeCommand,
        histories: Vec<KahaHistory>,
    ) -> Result<Self, SessionError> {
        refuse_saved_state(saved_state)?;
        let config = kaha::SessionConfig {
            now: settings.local_now(),
            offset: settings.offset(),
            phone_type_command: phone_type_command.into(),
            histories: histories.into_iter().map(kaha::History::from).collect(),
            history_days: kaha::HistoryDays::new(settings.history_days),
        };
        Ok(Self::driving(match settings.live() {
            None => kaha::KahaSession::new(config),
            Some(live) => kaha::KahaSession::live(config, live)?,
        }))
    }

    #[uniffi::constructor]
    pub fn ido(settings: SyncSettings, saved_state: Option<Vec<u8>>) -> Result<Self, SessionError> {
        let (pairing, resume_offsets) =
            match read_saved_state(saved_state, ido::SyncState::from_saved_state)? {
                Some(state) => (state.pairing, state.resume_offsets),
                None => (ido::Pairing::Unbound, None),
            };
        let config = ido::SessionConfig {
            now: settings.local_now(),
            offset: settings.offset(),
            pairing,
            resume_offsets,
            earlier_days: ido::EarlierDays::new(settings.history_days),
        };
        Ok(Self::driving(match settings.live() {
            None => ido::IdoSession::new(config),
            Some(live) => ido::IdoSession::live(config, live)?,
        }))
    }

    #[uniffi::constructor]
    pub fn sma(settings: SyncSettings, saved_state: Option<Vec<u8>>) -> Result<Self, SessionError> {
        let (pairing, last_activity) =
            match read_saved_state(saved_state, sma::SyncState::from_saved_state)? {
                Some(state) => (sma::Pairing::LogIn(state.watch), state.last_activity),
                None => (sma::Pairing::Bind(randomness::sma_device_id()?), None),
            };
        let config = sma::SessionConfig {
            now: settings.local_now(),
            offset: settings.offset(),
            pairing,
            last_activity,
        };
        Ok(Self::driving(match settings.live() {
            None => sma::SmaSession::new(config),
            Some(live) => sma::SmaSession::live(config, live)?,
        }))
    }

    /// An unbound watch is bound with its `bluetooth_address`.
    #[uniffi::constructor]
    pub fn eastapex(
        settings: SyncSettings,
        saved_state: Option<Vec<u8>>,
        bluetooth_address: Option<Vec<u8>>,
        hour_format: HourFormat,
    ) -> Result<Self, SessionError> {
        refuse_saved_state(saved_state)?;
        let config = eastapex::SessionConfig {
            now: settings.local_now(),
            offset: settings.offset(),
            hour_system: hour_format.into(),
            bluetooth_address: BluetoothAddress::try_from(bluetooth_address)?.into(),
        };
        Ok(Self::driving(match settings.live() {
            None => eastapex::EastApexSession::new(config),
            Some(live) => eastapex::EastApexSession::live(config, live)?,
        }))
    }

    /// `user_id` is the app's account id; with `bluetooth_address` it keys the encryption the watch may switch on.
    #[uniffi::constructor]
    pub fn fitcloud(
        settings: SyncSettings,
        saved_state: Option<Vec<u8>>,
        bluetooth_address: Option<Vec<u8>>,
        user_id: String,
        auth: FitCloudAuth,
    ) -> Result<Self, SessionError> {
        refuse_saved_state(saved_state)?;
        let config = fitcloud::SessionConfig {
            now: settings.local_now(),
            offset: settings.offset(),
            user_id: fitcloud::UserId::new(&user_id),
            address: BluetoothAddress::try_from(bluetooth_address)?.into(),
            auth: auth.into(),
        };
        Ok(Self::driving(match settings.live() {
            None => fitcloud::FitCloudSession::new(config),
            Some(live) => fitcloud::FitCloudSession::live(config, live)?,
        }))
    }

    #[uniffi::constructor]
    pub fn touchgui(
        settings: SyncSettings,
        saved_state: Option<Vec<u8>>,
    ) -> Result<Self, SessionError> {
        refuse_saved_state(saved_state)?;
        let config = touchgui::SessionConfig {
            now: settings.local_now(),
            offset: settings.offset(),
            history_days: touchgui::HistoryDays::new(settings.history_days),
        };
        Ok(Self::driving(match settings.live() {
            None => touchgui::TouchGuiSession::new(config),
            Some(live) => touchgui::TouchGuiSession::live(config, live)?,
        }))
    }

    /// `time_zone_id` is the phone's IANA id, such as `Asia/Kolkata`.
    #[uniffi::constructor]
    pub fn wiiteer(
        settings: SyncSettings,
        saved_state: Option<Vec<u8>>,
        time_zone_id: String,
        hour_format: HourFormat,
        device_type: WiiteerDeviceType,
    ) -> Result<Self, SessionError> {
        refuse_saved_state(saved_state)?;
        let config = wiiteer::SessionConfig {
            now: settings.local_now(),
            offset: settings.offset(),
            time_zone_id,
            hour_format: hour_format.into(),
            device_type: device_type.into(),
        };
        Ok(Self::driving(match settings.live() {
            None => wiiteer::WiiteerSession::new(config),
            Some(live) => wiiteer::WiiteerSession::live(config, live)?,
        }))
    }

    /// A first bind needs the watch's `bluetooth_address`; later logins use the saved state instead.
    #[uniffi::constructor]
    pub fn ryeex(
        settings: SyncSettings,
        saved_state: Option<Vec<u8>>,
        bluetooth_address: Option<Vec<u8>>,
        time_zone: RyeexTimeZone,
    ) -> Result<Self, SessionError> {
        let pairing = match read_saved_state(saved_state, ryeex::from_saved_state)? {
            Some(token) => ryeex::Pairing::Bound(token),
            None => ryeex::Pairing::Unbound(new_ryeex_bind(bluetooth_address)?),
        };
        let config = ryeex::SessionConfig {
            now: settings.local_now(),
            offset: settings.offset(),
            zone: time_zone.into(),
            pairing,
        };
        Ok(Self::driving(match settings.live() {
            None => ryeex::RyeexSession::new(config),
            Some(live) => ryeex::RyeexSession::live(config, live)?,
        }))
    }

    #[uniffi::constructor]
    pub fn noise_wear(
        settings: SyncSettings,
        saved_state: Option<Vec<u8>>,
        time_zone: NoiseWearTimeZone,
        hour_format: HourFormat,
    ) -> Result<Self, SessionError> {
        let pairing = match read_saved_state(saved_state, noise_wear::PairingKey::from_saved_state)?
        {
            Some(key) => noise_wear::Pairing::Reconnect(key),
            None => noise_wear::Pairing::First(randomness::noise_wear_key_pair()?),
        };
        let config = noise_wear::SessionConfig {
            now: settings.local_now(),
            offset: settings.offset(),
            zone: time_zone.into(),
            hour_format: hour_format.into(),
            pairing,
            session_numbers: randomness::noise_wear_session_numbers()?,
        };
        Ok(Self::driving(match settings.live() {
            None => noise_wear::NoiseWearSession::new(config),
            Some(live) => noise_wear::NoiseWearSession::live(config, live)?,
        }))
    }

    #[uniffi::constructor]
    pub fn yc_ute(
        settings: SyncSettings,
        saved_state: Option<Vec<u8>>,
    ) -> Result<Self, SessionError> {
        refuse_saved_state(saved_state)?;
        let config = yc_ute::SessionConfig {
            now: settings.local_now(),
            offset: settings.offset(),
            since: settings.oldest_day(),
        };
        Ok(Self::driving(match settings.live() {
            None => yc_ute::YcUteSession::new(config),
            Some(live) => yc_ute::YcUteSession::live(config, live)?,
        }))
    }

    #[uniffi::constructor]
    pub fn appscomm(
        settings: SyncSettings,
        saved_state: Option<Vec<u8>>,
    ) -> Result<Self, SessionError> {
        let pairing = read_saved_state(saved_state, appscomm::Pairing::from_saved_state)?
            .unwrap_or(appscomm::Pairing::Unbound);
        let config = appscomm::SessionConfig {
            now: settings.local_now(),
            offset: settings.offset(),
            pairing,
        };
        Ok(Self::driving(match settings.live() {
            None => appscomm::AppscommSession::new(config),
            Some(live) => appscomm::AppscommSession::live(config, live)?,
        }))
    }

    /// `user_id` is the app's user id, which the watch keeps once bound.
    #[uniffi::constructor]
    pub fn creek(
        settings: SyncSettings,
        saved_state: Option<Vec<u8>>,
        user_id: Vec<u8>,
    ) -> Result<Self, SessionError> {
        refuse_saved_state(saved_state)?;
        let config = creek::SessionConfig {
            now: settings.local_now(),
            offset: settings.offset(),
            user_id: creek::UserId(user_id),
        };
        Ok(Self::driving(match settings.live() {
            None => creek::CreekSession::new(config),
            Some(live) => creek::CreekSession::live(config, live)?,
        }))
    }

    #[uniffi::constructor]
    pub fn qc_ring(
        settings: SyncSettings,
        saved_state: Option<Vec<u8>>,
    ) -> Result<Self, SessionError> {
        refuse_saved_state(saved_state)?;
        let config = qc_ring::SessionConfig {
            now: settings.local_now(),
            offset: settings.offset(),
            history_days: qc_ring::HistoryDays::new(settings.history_days),
        };
        Ok(Self::driving(match settings.live() {
            None => qc_ring::QcRingSession::new(config),
            Some(live) => qc_ring::QcRingSession::live(config, live)?,
        }))
    }

    #[uniffi::constructor]
    pub fn jstyle_j1860(
        settings: SyncSettings,
        saved_state: Option<Vec<u8>>,
    ) -> Result<Self, SessionError> {
        refuse_saved_state(saved_state)?;
        let config = j1860::SessionConfig {
            now: settings.local_now(),
            offset: settings.offset(),
        };
        Ok(Self::driving(match settings.live() {
            None => j1860::J1860Session::new(config),
            Some(live) => j1860::J1860Session::live(config, live)?,
        }))
    }

    /// `account_id` is the app's user id, which the watch gets in clear on every connect.
    #[uniffi::constructor]
    pub fn rt_thread(
        settings: SyncSettings,
        saved_state: Option<Vec<u8>>,
        account_id: String,
    ) -> Result<Self, SessionError> {
        let history_start =
            match read_saved_state(saved_state, rt_thread::SyncCheckpoint::from_saved_state)? {
                Some(checkpoint) => rt_thread::HistoryStart::AfterCheckpoint(checkpoint),
                None => rt_thread::HistoryStart::DaysAgo(u16::from(settings.history_days)),
            };
        let config = rt_thread::SessionConfig {
            now: settings.local_now(),
            offset: settings.offset(),
            account_id,
            history_start,
        };
        Ok(Self::driving(match settings.live() {
            None => rt_thread::RtThreadSession::new(config),
            Some(live) => rt_thread::RtThreadSession::live(config, live)?,
        }))
    }

    /// Android only: the SPP socket goes in as characteristic 1101 of service 1101, its bytes as writes and notifications.
    #[uniffi::constructor]
    pub fn zh_berry(
        settings: SyncSettings,
        saved_state: Option<Vec<u8>>,
        phone_name: String,
        system_version: String,
    ) -> Result<Self, SessionError> {
        let config = zh_berry::SessionConfig {
            now: settings.local_now(),
            offset: settings.offset(),
            token: zh_berry_token(saved_state)?,
            transport: zh_berry::Transport::SerialPort {
                phone_name,
                system_version,
            },
        };
        Ok(Self::driving(match settings.live() {
            None => zh_berry::ZhBerrySession::new(config),
            Some(live) => zh_berry::ZhBerrySession::live(config, live)?,
        }))
    }

    /// Berry-Ring: the ZH Berry frames over GATT service 6666, with the token alone in place of the phone's name.
    #[uniffi::constructor]
    pub fn zh_berry_ring(
        settings: SyncSettings,
        saved_state: Option<Vec<u8>>,
    ) -> Result<Self, SessionError> {
        let config = zh_berry::SessionConfig {
            now: settings.local_now(),
            offset: settings.offset(),
            token: zh_berry_token(saved_state)?,
            transport: zh_berry::Transport::Ring,
        };
        Ok(Self::driving(match settings.live() {
            None => zh_berry::ZhBerrySession::new(config),
            Some(live) => zh_berry::ZhBerrySession::live(config, live)?,
        }))
    }

    #[uniffi::constructor]
    pub fn zh_apricot(
        settings: SyncSettings,
        saved_state: Option<Vec<u8>>,
    ) -> Result<Self, SessionError> {
        let pairing = match read_saved_state(saved_state, zh_apricot::WatchToken::from_saved_state)?
        {
            Some(token) => zh_apricot::Pairing::Bound(token),
            None => {
                zh_apricot::Pairing::Unbound(zh_apricot::WatchToken::new(randomness::token_text()?))
            }
        };
        let config = zh_apricot::SessionConfig {
            now: settings.local_now(),
            offset: settings.offset(),
            pairing,
        };
        Ok(Self::driving(match settings.live() {
            None => zh_apricot::ZhApricotSession::new(config),
            Some(live) => zh_apricot::ZhApricotSession::live(config, live)?,
        }))
    }
}

/// The token of the last bind, or a new one for a first bind.
fn zh_berry_token(saved_state: Option<Vec<u8>>) -> Result<zh_berry::WatchToken, SessionError> {
    match read_saved_state(saved_state, zh_berry::WatchToken::from_saved_state)? {
        Some(token) => Ok(token),
        None => Ok(zh_berry::WatchToken::new(randomness::token_text()?)),
    }
}

/// No saved state means a first bind or login.
fn read_saved_state<T, E>(
    saved_state: Option<Vec<u8>>,
    read: impl FnOnce(&SavedState) -> Result<T, E>,
) -> Result<Option<T>, SessionError> {
    saved_state
        .map(|bytes| read(&SavedState(bytes)).map_err(|_| SessionError::InvalidSavedState))
        .transpose()
}

/// A driver that keeps nothing between syncs never handed out bytes to take back.
fn refuse_saved_state(saved_state: Option<Vec<u8>>) -> Result<(), SessionError> {
    match saved_state {
        Some(_) => Err(SessionError::InvalidSavedState),
        None => Ok(()),
    }
}

fn new_ryeex_bind(bluetooth_address: Option<Vec<u8>>) -> Result<ryeex::NewBind, SessionError> {
    Ok(ryeex::NewBind {
        address: BluetoothAddress::try_from(bluetooth_address)?.into(),
        token: randomness::ryeex_token()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::{Characteristic, Event, LiveMeasurement, LocalDateTime, Request};

    const SETTINGS: SyncSettings = SyncSettings {
        now: LocalDateTime {
            year: 2026,
            month: 11,
            day: 29,
            hour: 8,
            minute: 0,
            second: 0,
        },
        utc_offset_minutes: 330,
        history_days: 1,
        live_measurement: None,
    };
    const WATCH_ADDRESS: [u8; 6] = [0xC8, 0x0F, 0x10, 0x12, 0x34, 0x56];
    const NORDIC_UART_SERVICE: &str = "6e400001-b5a3-f393-e0a9-e50e24dcca9e";
    const NORDIC_UART_WRITE: &str = "6e400002-b5a3-f393-e0a9-e50e24dcca9e";
    const NORDIC_UART_NOTIFY: &str = "6e400003-b5a3-f393-e0a9-e50e24dcca9e";

    fn characteristic(service: &str, uuid: &str) -> Characteristic {
        Characteristic {
            service: service.to_owned(),
            uuid: uuid.to_owned(),
        }
    }

    fn on(service: &str, uuids: &[&str]) -> Vec<Characteristic> {
        uuids
            .iter()
            .map(|uuid| characteristic(service, uuid))
            .collect()
    }

    fn subscribe(service: &str, uuid: &str) -> Request {
        Request::Subscribe {
            characteristic: characteristic(service, uuid),
        }
    }

    /// The first request a new session answers service discovery with.
    fn first_request(
        session: Result<WatchSession, SessionError>,
        characteristics: Vec<Characteristic>,
    ) -> Result<Option<Request>, SessionError> {
        let progress = session?.handle(Event::Connected { characteristics })?;
        Ok(progress.requests.into_iter().next())
    }

    #[test]
    fn starts_a_moyoung_sync_by_subscribing_to_its_replies() {
        assert_eq!(
            first_request(
                WatchSession::moyoung(SETTINGS, None, None, None),
                on("FEEA", &["FEE1", "FEE2", "FEE3"])
            ),
            Ok(Some(subscribe(
                "0000feea-0000-1000-8000-00805f9b34fb",
                "0000fee3-0000-1000-8000-00805f9b34fb"
            )))
        );
    }

    #[test]
    fn refuses_a_zh_navplus_live_measurement_it_cannot_stream() {
        let settings = SyncSettings {
            live_measurement: Some(LiveMeasurement::Ecg),
            ..SETTINGS
        };

        assert_eq!(
            WatchSession::zh_navplus(settings, None).err(),
            Some(SessionError::UnsupportedMeasurement {
                measurement: LiveMeasurement::Ecg
            })
        );
    }

    #[test]
    fn starts_a_zh_navplus_sync_by_subscribing_to_its_legacy_replies() {
        assert_eq!(
            first_request(
                WatchSession::zh_navplus(SETTINGS, None),
                on("0001", &["0002", "0003"])
            ),
            Ok(Some(subscribe(
                "00000001-0000-1000-8000-00805f9b34fb",
                "00000003-0000-1000-8000-00805f9b34fb"
            )))
        );
    }

    #[test]
    fn refuses_a_kaha_live_measurement_it_cannot_stream() {
        let settings = SyncSettings {
            live_measurement: Some(LiveMeasurement::Ecg),
            ..SETTINGS
        };
        let session =
            WatchSession::kaha(settings, None, KahaPhoneTypeCommand::Supported, Vec::new());

        assert_eq!(
            session.err(),
            Some(SessionError::UnsupportedMeasurement {
                measurement: LiveMeasurement::Ecg
            })
        );
    }

    #[test]
    fn starts_a_kaha_sync_by_asking_for_the_mtu() {
        let session = WatchSession::kaha(
            SETTINGS,
            None,
            KahaPhoneTypeCommand::Supported,
            vec![KahaHistory::Steps],
        );

        assert_eq!(
            first_request(
                session,
                on(
                    NORDIC_UART_SERVICE,
                    &[NORDIC_UART_WRITE, NORDIC_UART_NOTIFY]
                )
            ),
            Ok(Some(Request::RequestMtu { mtu: 185 }))
        );
    }

    #[test]
    fn starts_an_ido_sync_by_subscribing_to_its_notifications() {
        assert_eq!(
            first_request(
                WatchSession::ido(SETTINGS, None),
                on("0AF0", &["0AF6", "0AF7", "0AF2"])
            ),
            Ok(Some(subscribe(
                "00000af0-0000-1000-8000-00805f9b34fb",
                "00000af7-0000-1000-8000-00805f9b34fb"
            )))
        );
    }

    #[test]
    fn starts_an_sma_sync_by_subscribing_to_its_replies() {
        assert_eq!(
            first_request(
                WatchSession::sma(SETTINGS, None),
                on(
                    NORDIC_UART_SERVICE,
                    &[NORDIC_UART_WRITE, NORDIC_UART_NOTIFY]
                )
            ),
            Ok(Some(subscribe(NORDIC_UART_SERVICE, NORDIC_UART_NOTIFY)))
        );
    }

    #[test]
    fn starts_an_sma_live_heart_rate_by_subscribing_to_its_replies() {
        let settings = SyncSettings {
            live_measurement: Some(LiveMeasurement::HeartRate),
            ..SETTINGS
        };

        assert_eq!(
            first_request(
                WatchSession::sma(settings, None),
                on(
                    NORDIC_UART_SERVICE,
                    &[NORDIC_UART_WRITE, NORDIC_UART_NOTIFY]
                )
            ),
            Ok(Some(subscribe(NORDIC_UART_SERVICE, NORDIC_UART_NOTIFY)))
        );
    }

    #[test]
    fn refuses_an_eastapex_live_measurement_it_cannot_stream() {
        let settings = SyncSettings {
            live_measurement: Some(LiveMeasurement::Activity),
            ..SETTINGS
        };
        let session = WatchSession::eastapex(
            settings,
            None,
            Some(WATCH_ADDRESS.to_vec()),
            HourFormat::TwentyFourHour,
        );

        assert_eq!(
            session.err(),
            Some(SessionError::UnsupportedMeasurement {
                measurement: LiveMeasurement::Activity
            })
        );
    }

    #[test]
    fn starts_an_eastapex_sync_by_subscribing_to_its_commands() {
        let session = WatchSession::eastapex(
            SETTINGS,
            None,
            Some(WATCH_ADDRESS.to_vec()),
            HourFormat::TwentyFourHour,
        );

        assert_eq!(
            first_request(session, on("8800", &["8801", "8802", "8803"])),
            Ok(Some(subscribe(
                "00008800-0000-1000-8000-00805f9b34fb",
                "00008801-0000-1000-8000-00805f9b34fb"
            )))
        );
    }

    #[test]
    fn starts_a_fitcloud_sync_by_asking_for_the_mtu() {
        let session = WatchSession::fitcloud(
            SETTINGS,
            None,
            Some(WATCH_ADDRESS.to_vec()),
            "user-1".to_owned(),
            FitCloudAuth::Bind,
        );

        assert_eq!(
            first_request(
                session,
                on("000001ff-3c17-d293-8e48-14fe2e4da212", &["FF02", "FF03"])
            ),
            Ok(Some(Request::RequestMtu { mtu: 515 }))
        );
    }

    #[test]
    fn refuses_a_fitcloud_live_measurement_it_cannot_stream() {
        let settings = SyncSettings {
            live_measurement: Some(LiveMeasurement::Activity),
            ..SETTINGS
        };
        let session = WatchSession::fitcloud(
            settings,
            None,
            Some(WATCH_ADDRESS.to_vec()),
            "user-1".to_owned(),
            FitCloudAuth::Login,
        );

        assert_eq!(
            session.err(),
            Some(SessionError::UnsupportedMeasurement {
                measurement: LiveMeasurement::Activity
            })
        );
    }

    #[test]
    fn starts_a_touchgui_sync_by_subscribing_to_its_notifications() {
        assert_eq!(
            first_request(
                WatchSession::touchgui(SETTINGS, None),
                on("27F0", &["27F1", "27F6", "27F2"])
            ),
            Ok(Some(subscribe(
                "000027f0-0000-1000-8000-00805f9b34fb",
                "000027f2-0000-1000-8000-00805f9b34fb"
            )))
        );
    }

    #[test]
    fn starts_a_wiiteer_sync_by_spacing_its_subscriptions() {
        let session = WatchSession::wiiteer(
            SETTINGS,
            None,
            "Asia/Kolkata".to_owned(),
            HourFormat::TwentyFourHour,
            WiiteerDeviceType::N02,
        );
        let characteristics = on(
            "00001214-bda5-4672-84ff-ab1f98e349b6",
            &[
                "00001214-bda5-4672-84ff-ab1f98e349b6",
                "00001215-bda5-4672-84ff-ab1f98e349b6",
                "00001216-bda5-4672-84ff-ab1f98e349b6",
            ],
        );

        assert_eq!(
            first_request(session, characteristics),
            Ok(Some(Request::Pause { milliseconds: 500 }))
        );
    }

    #[test]
    fn starts_a_ryeex_bind_by_asking_for_the_mtu() {
        let session = WatchSession::ryeex(
            SETTINGS,
            None,
            Some(WATCH_ADDRESS.to_vec()),
            RyeexTimeZone {
                id: "Asia/Kolkata".to_owned(),
                daylight_saving: false,
            },
        );
        let characteristics = [on("B167", &["AA00", "AA01"]), on("FE95", &["0001", "0010"])];

        assert_eq!(
            first_request(session, characteristics.concat()),
            Ok(Some(Request::RequestMtu { mtu: 247 }))
        );
    }

    #[test]
    fn starts_a_noise_wear_bind_by_settling_before_it_subscribes() {
        let session = WatchSession::noise_wear(
            SETTINGS,
            None,
            NoiseWearTimeZone {
                id: "Asia/Kolkata".to_owned(),
                offset_seconds: 19_800,
                dst_savings_seconds: 0,
            },
            HourFormat::TwentyFourHour,
        );

        assert_eq!(
            first_request(session, on("B167", &["B901"])),
            Ok(Some(Request::Pause { milliseconds: 100 }))
        );
    }

    #[test]
    fn starts_a_yc_ute_sync_by_subscribing_to_its_main_replies() {
        let characteristics = [on("55FF", &["33F1", "33F2"]), on("56FF", &["34F1", "34F2"])];

        assert_eq!(
            first_request(
                WatchSession::yc_ute(SETTINGS, None),
                characteristics.concat()
            ),
            Ok(Some(subscribe(
                "000055ff-0000-1000-8000-00805f9b34fb",
                "000033f2-0000-1000-8000-00805f9b34fb"
            )))
        );
    }

    #[test]
    fn starts_an_appscomm_bind_by_subscribing_to_its_replies() {
        assert_eq!(
            first_request(
                WatchSession::appscomm(SETTINGS, None),
                on("6006", &["8001", "8002"])
            ),
            Ok(Some(subscribe(
                "00006006-0000-1000-8000-00805f9b34fb",
                "00008002-0000-1000-8000-00805f9b34fb"
            )))
        );
    }

    #[test]
    fn starts_a_creek_live_heart_rate_by_subscribing_to_its_replies() {
        let settings = SyncSettings {
            live_measurement: Some(LiveMeasurement::HeartRate),
            ..SETTINGS
        };

        assert_eq!(
            first_request(
                WatchSession::creek(settings, None, b"user-1".to_vec()),
                on("0FF0", &["0001", "0002"])
            ),
            Ok(Some(subscribe(
                "00000ff0-0000-1000-8000-00805f9b34fb",
                "00000002-0000-1000-8000-00805f9b34fb"
            )))
        );
    }

    #[test]
    fn starts_a_creek_bind_by_subscribing_to_its_replies() {
        assert_eq!(
            first_request(
                WatchSession::creek(SETTINGS, None, b"user-1".to_vec()),
                on("0FF0", &["0001", "0002"])
            ),
            Ok(Some(subscribe(
                "00000ff0-0000-1000-8000-00805f9b34fb",
                "00000002-0000-1000-8000-00805f9b34fb"
            )))
        );
    }

    #[test]
    fn refuses_a_qc_ring_live_measurement_it_cannot_stream() {
        let settings = SyncSettings {
            live_measurement: Some(LiveMeasurement::Ecg),
            ..SETTINGS
        };

        assert_eq!(
            WatchSession::qc_ring(settings, None).err(),
            Some(SessionError::UnsupportedMeasurement {
                measurement: LiveMeasurement::Ecg
            })
        );
    }

    #[test]
    fn starts_a_qc_ring_sync_by_subscribing_to_its_command_replies() {
        let characteristics = [
            on(
                "6e40fff0-b5a3-f393-e0a9-e50e24dcca9e",
                &[NORDIC_UART_WRITE, NORDIC_UART_NOTIFY],
            ),
            on(
                "de5bf728-d711-4e47-af26-65e3012a5dc7",
                &[
                    "de5bf72a-d711-4e47-af26-65e3012a5dc7",
                    "de5bf729-d711-4e47-af26-65e3012a5dc7",
                ],
            ),
        ];

        assert_eq!(
            first_request(
                WatchSession::qc_ring(SETTINGS, None),
                characteristics.concat()
            ),
            Ok(Some(subscribe(
                "6e40fff0-b5a3-f393-e0a9-e50e24dcca9e",
                NORDIC_UART_NOTIFY
            )))
        );
    }

    #[test]
    fn starts_a_jstyle_j1860_sync_by_subscribing_to_its_replies() {
        assert_eq!(
            first_request(
                WatchSession::jstyle_j1860(SETTINGS, None),
                on("FFF0", &["FFF6", "FFF7"])
            ),
            Ok(Some(subscribe(
                "0000fff0-0000-1000-8000-00805f9b34fb",
                "0000fff7-0000-1000-8000-00805f9b34fb"
            )))
        );
    }

    #[test]
    fn starts_an_rt_thread_sync_by_subscribing_to_its_replies() {
        assert_eq!(
            first_request(
                WatchSession::rt_thread(SETTINGS, None, "user-1".to_owned()),
                on("1101", &["FF02", "FF03"])
            ),
            Ok(Some(subscribe(
                "00001101-0000-1000-8000-00805f9b34fb",
                "0000ff02-0000-1000-8000-00805f9b34fb"
            )))
        );
    }

    #[test]
    fn starts_a_zh_berry_sync_by_asking_for_the_protocol_version() {
        let session = WatchSession::zh_berry(SETTINGS, None, "Pixel9".to_owned(), "15".to_owned());
        let get_protocol = vec![
            0x66, 0x66, 0x48, 0x5A, 0x00, 0x03, 0x02, 0x04, 0x00, 0x01, 0x00, 0x00, 0x00,
        ];

        assert_eq!(
            first_request(session, on("1101", &["1101"])),
            Ok(Some(Request::Write {
                characteristic: characteristic(
                    "00001101-0000-1000-8000-00805f9b34fb",
                    "00001101-0000-1000-8000-00805f9b34fb"
                ),
                value: get_protocol,
                with_response: false,
            }))
        );
    }

    #[test]
    fn starts_a_zh_berry_ring_sync_by_reading_its_protocol_version() {
        let characteristics = on(
            "00006666-0000-1000-8000-00805f9b34fb",
            &[
                "00000050-0000-1000-8000-00805f9b34fb",
                "0000005e-0000-1000-8000-00805f9b34fb",
                "0000005f-0000-1000-8000-00805f9b34fb",
            ],
        );

        assert_eq!(
            first_request(WatchSession::zh_berry_ring(SETTINGS, None), characteristics),
            Ok(Some(Request::Read {
                characteristic: characteristic(
                    "00006666-0000-1000-8000-00805f9b34fb",
                    "00000050-0000-1000-8000-00805f9b34fb"
                )
            }))
        );
    }

    #[test]
    fn refuses_a_zh_apricot_live_measurement_it_cannot_stream() {
        let settings = SyncSettings {
            live_measurement: Some(LiveMeasurement::Stress),
            ..SETTINGS
        };

        assert_eq!(
            WatchSession::zh_apricot(settings, None).err(),
            Some(SessionError::UnsupportedMeasurement {
                measurement: LiveMeasurement::Stress
            })
        );
    }

    #[test]
    fn refuses_a_zh_berry_live_measurement_it_cannot_stream() {
        let settings = SyncSettings {
            live_measurement: Some(LiveMeasurement::HeartRate),
            ..SETTINGS
        };

        assert_eq!(
            WatchSession::zh_berry_ring(settings, None).err(),
            Some(SessionError::UnsupportedMeasurement {
                measurement: LiveMeasurement::HeartRate
            })
        );
    }

    #[test]
    fn starts_a_zh_apricot_bind_by_subscribing_to_its_replies() {
        let characteristics = on(
            "16186f00-0000-1000-8000-00807f9b34fb",
            &[
                "16186f01-0000-1000-8000-00807f9b34fb",
                "16186f02-0000-1000-8000-00807f9b34fb",
            ],
        );

        assert_eq!(
            first_request(WatchSession::zh_apricot(SETTINGS, None), characteristics),
            Ok(Some(subscribe(
                "16186f00-0000-1000-8000-00807f9b34fb",
                "16186f01-0000-1000-8000-00807f9b34fb"
            )))
        );
    }

    #[test]
    fn hands_back_the_sma_login_it_was_given() {
        // Version 3, device id 0x12345678, one data key 0x0501, sleep algorithm 0, no activity record;
        // integers little-endian.
        let saved_state = vec![
            0x03, 0x78, 0x56, 0x34, 0x12, 0x01, 0x00, 0x01, 0x05, 0x00, 0x00,
        ];

        assert_eq!(
            WatchSession::sma(SETTINGS, Some(saved_state.clone()))
                .map(|session| session.saved_state()),
            Ok(Some(saved_state))
        );
    }

    #[test]
    fn hands_back_the_ido_offsets_saved_today() {
        // Version 2, bound, offsets of 2026-11-29: SpO2 (type 1) from item 3; integers little-endian.
        let saved_state = vec![
            0x02, 0x01, 0x01, 0xEA, 0x07, 0x0B, 0x1D, 0x01, 0x03, 0x00, 0x00, 0x00,
        ];

        assert_eq!(
            WatchSession::ido(SETTINGS, Some(saved_state.clone()))
                .map(|session| session.saved_state()),
            Ok(Some(saved_state))
        );
    }

    #[test]
    fn refuses_an_ido_state_of_another_version() {
        assert_eq!(
            WatchSession::ido(SETTINGS, Some(vec![0x03, 0x01])).err(),
            Some(SessionError::InvalidSavedState)
        );
    }

    #[test]
    fn needs_the_bluetooth_address_to_bind_an_eastapex_watch() {
        assert_eq!(
            WatchSession::eastapex(SETTINGS, None, None, HourFormat::TwentyFourHour).err(),
            Some(SessionError::InvalidBluetoothAddress)
        );
    }
}
