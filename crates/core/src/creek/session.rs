use std::iter;

use super::link::Link;
use super::samples::blood_pressure_sample;
use super::sync::{HealthSync, Taken};
use super::{
    BINDING, BLOOD_PRESSURE, BindOutcome, BloodPressurePage, CONNECT_STATUS, DEVICE, Error, HEALTH,
    HEALTH_MEASURE, HEALTH_SYNC, MeasureResult, MeasureStatus, Message, MessageAssembler,
    PendingSize, Sequence, SyncChunk, SyncType, TIME, WatchTime, bind_request,
    blood_pressure_page_request, decode_bind_reply, decode_blood_pressure_page,
    decode_health_support, decode_measure_result, decode_pending_size, decode_sync_chunk,
    decode_transfer_size, device_info_request, health_support_request, heart_rate_inquiry_request,
    heart_rate_start_request, heart_rate_stop_request, pending_size_request, set_time_request,
    sync_end_request, sync_start_request, transfer_size_request,
};
use crate::readings::{Measurement, Sample};
use crate::session::{
    Characteristic, Clock, Event, LiveMeasurement, LiveSettings, Progress, Request, Session,
    SessionError, TimerId, UnsupportedMeasurement,
};
use crate::time::{LocalDateTime, UtcOffset};

const SUCCESS: u8 = 0;
const NOTHING_PENDING: u32 = 0;
const FIRST_PAGE: u32 = 0;
/// The facts name the request's page count field but not its meaning, so the session asks for one page at a time.
const PAGES_PER_REQUEST: u32 = 1;
/// The facts give no reply time for command 61, so a silent watch gets the stored-ECG wait of the other drivers.
const BLOOD_PRESSURE_TIMEOUT_MS: u32 = 5_000;
/// Page n runs timer n + 1, so a timer left from an answered page is told apart.
const FIRST_BLOOD_PRESSURE_TIMER: u32 = 1;
/// Blood pressure pages take the timers from 1, so polling takes 0.
const POLL_TIMER: TimerId = TimerId(0);
/// The vendor SDK inquires at most once a second.
const POLL_INTERVAL_MS: u32 = 1_000;

/// The app's user id; the watch keeps the id it was bound with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserId(pub Vec<u8>);

/// What the phone knows before it connects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionConfig {
    /// The phone's local wall-clock time.
    pub now: LocalDateTime,
    /// The offset in force now, which turns `now` into the epoch seconds the clock also carries.
    pub offset: UtcOffset,
    /// NoiseFit binds with it on every connect.
    pub user_id: UserId,
}

/// One Creek sync: bind, read the device info and transfer size, set the clock, then read heart rate, stress, SpO2, sleep and
/// activity history from its start, and last the paged blood pressure history; or measure heart rate until stopped.
pub struct CreekSession {
    config: SessionConfig,
    purpose: Purpose,
    replies: MessageAssembler,
    step: Step,
}

#[derive(Clone, Copy)]
enum Purpose {
    History,
    /// The clock dates each heart rate, as the result's time encoding is unknown.
    LiveHeartRate(Clock),
}

enum Step {
    AwaitingServices,
    Linked(Link, Stage),
    Finished,
}

enum Stage {
    Binding,
    ReadingDeviceInfo,
    ReadingTransferSize,
    SettingClock,
    ReadingHealthSupport,
    ReadingPendingSize(HealthSync),
    Syncing(HealthSync),
    /// The stored blood pressure history is paged separately, after the other histories; the page asked is held.
    ReadingBloodPressure(u32),
    /// A START or INQUIRE waits for its measure result.
    Measuring(Clock),
    /// The poll timer runs; a measure result now is one the watch sent on its own, which the vendor only logs.
    AwaitingPoll(Clock),
    /// STOP waits for its answer; then a measurement the watch could not take fails the session.
    Closing(Option<Error>),
}

type Advance = Result<(Step, Progress), SessionError>;

impl CreekSession {
    pub fn new(config: SessionConfig) -> Self {
        CreekSession {
            config,
            purpose: Purpose::History,
            replies: MessageAssembler::default(),
            step: Step::AwaitingServices,
        }
    }

    /// Measures heart rate after the same handshake, polling once a second until stopped; nothing else streams.
    pub fn live(config: SessionConfig, live: LiveSettings) -> Result<Self, UnsupportedMeasurement> {
        match live.measurement {
            LiveMeasurement::HeartRate => Ok(CreekSession {
                purpose: Purpose::LiveHeartRate(live.clock),
                ..Self::new(config)
            }),
            unsupported => Err(UnsupportedMeasurement(unsupported)),
        }
    }

    fn advance(&mut self, step: Step, event: Event) -> Advance {
        match (step, event) {
            (Step::Finished, _) => Ok((Step::Finished, finished())),
            (Step::AwaitingServices, Event::Connected { characteristics }) => {
                self.connect(&characteristics)
            }
            (Step::Linked(link, stage), event) => self.take_link_event(link, stage, event),
            (step, _) => unchanged(step),
        }
    }

    /// Notifications first, then the bind NoiseFit sends on every connect.
    fn connect(&self, characteristics: &[Characteristic]) -> Advance {
        let mut link = Link::for_watch(characteristics)?;
        let subscription = Request::Subscribe(link.replies());
        let bind = link.send(|sequence| bind_request(sequence, &self.config.user_id.0));
        let requests = iter::once(subscription).chain(bind).collect();
        Ok((Step::Linked(link, Stage::Binding), requesting(requests)))
    }

    fn take_link_event(&mut self, link: Link, stage: Stage, event: Event) -> Advance {
        match event {
            Event::Notified {
                characteristic,
                value,
            } if link.carries_replies(characteristic) => self.join_packet(link, stage, &value),
            Event::TimerFired(timer) => take_timer(link, stage, timer),
            _ => unchanged(Step::Linked(link, stage)),
        }
    }

    /// A packet that does not complete a message, or cannot start one, is nothing a stage waits for.
    fn join_packet(&mut self, link: Link, stage: Stage, packet: &[u8]) -> Advance {
        match self.replies.push(packet) {
            Ok(Some(message)) => self.take_message(link, stage, &message),
            Ok(None) | Err(_) => unchanged(Step::Linked(link, stage)),
        }
    }

    /// Replies match requests by command; NoiseFit reads the device info, though the sync uses none of it.
    fn take_message(&self, link: Link, stage: Stage, message: &Message) -> Advance {
        match stage {
            Stage::Binding if message.command == BINDING => {
                bound(link, decode_bind_reply(&message.payload)?.outcome)
            }
            Stage::ReadingDeviceInfo if message.command == DEVICE => {
                sending(link, Stage::ReadingTransferSize, transfer_size_request)
            }
            Stage::ReadingTransferSize if message.command == CONNECT_STATUS => {
                let transfer_size = decode_transfer_size(&message.payload)?;
                self.set_clock(link.with_transfer_size(transfer_size)?)
            }
            Stage::SettingClock if message.command == TIME => self.clock_set(link, message.code),
            Stage::ReadingHealthSupport if message.command == HEALTH => {
                self.read_pending_size(link, &decode_health_support(&message.payload)?)
            }
            Stage::ReadingPendingSize(history) if message.command == HEALTH => {
                start_history(link, history, decode_pending_size(&message.payload)?)
            }
            Stage::Syncing(history) if message.command == HEALTH_SYNC => {
                take_chunk(link, history, &decode_sync_chunk(&message.payload)?)
            }
            Stage::ReadingBloodPressure(page_index) if message.command == BLOOD_PRESSURE => self
                .take_blood_pressure(
                    link,
                    page_index,
                    &decode_blood_pressure_page(&message.payload)?,
                ),
            Stage::Measuring(clock) if message.command == HEALTH_MEASURE => {
                take_measurement(link, clock, &decode_measure_result(&message.payload)?)
            }
            Stage::Closing(failure) if message.command == HEALTH_MEASURE => closed(failure),
            stage => unchanged(Step::Linked(link, stage)),
        }
    }

    /// The watch answers the clock with the header's result code alone; NoiseFit fails on anything but success.
    fn clock_set(&self, link: Link, code: u8) -> Advance {
        if code == SUCCESS {
            self.start(link)
        } else {
            Err(Error::ClockRejected { code }.into())
        }
    }

    fn start(&self, link: Link) -> Advance {
        match self.purpose {
            Purpose::History => sending(link, Stage::ReadingHealthSupport, health_support_request),
            Purpose::LiveHeartRate(clock) => {
                sending(link, Stage::Measuring(clock), heart_rate_start_request)
            }
        }
    }

    /// A clock outside 1970 to 2106 goes without the epoch seconds.
    fn set_clock(&self, link: Link) -> Advance {
        let time = WatchTime {
            local: self.config.now,
            utc: self.config.now.instant(self.config.offset),
        };
        sending(link, Stage::SettingClock, |sequence| {
            set_time_request(sequence, time, self.config.offset)
        })
    }

    /// Sends the offset of every history the session reads that the watch supports.
    fn take_blood_pressure(
        &self,
        link: Link,
        page_index: u32,
        page: &BloodPressurePage,
    ) -> Advance {
        let samples = page
            .records
            .iter()
            .filter_map(|record| blood_pressure_sample(record, self.config.offset).transpose())
            .collect::<Result<Vec<_>, _>>()?;
        match next_blood_pressure_page(page_index, page) {
            Some(next) => {
                let (step, progress) = read_blood_pressure(link, next)?;
                Ok((
                    step,
                    Progress {
                        samples,
                        ..progress
                    },
                ))
            }
            None => Ok((
                Step::Finished,
                Progress {
                    samples,
                    ..finished()
                },
            )),
        }
    }

    fn read_pending_size(&self, link: Link, supported: &[SyncType]) -> Advance {
        let Some(history) = HealthSync::for_watch(supported, self.config.offset) else {
            return read_blood_pressure(link, FIRST_PAGE);
        };
        let offsets = history.offsets();
        sending(link, Stage::ReadingPendingSize(history), |sequence| {
            pending_size_request(sequence, &offsets)
        })
    }
}

impl Session for CreekSession {
    fn handle(&mut self, event: Event) -> Result<Progress, SessionError> {
        let step = std::mem::replace(&mut self.step, Step::Finished);
        let (step, progress) = self.advance(step, event)?;
        self.step = step;
        Ok(progress)
    }

    /// A heart-rate measurement closes once the watch answers its STOP; anything else ends at once.
    fn stop(&mut self) -> Result<Progress, SessionError> {
        match std::mem::replace(&mut self.step, Step::Finished) {
            Step::Linked(link, Stage::Measuring(_) | Stage::AwaitingPoll(_)) => {
                let (step, progress) = close(link, None)?;
                self.step = step;
                Ok(progress)
            }
            _ => Ok(finished()),
        }
    }
}

/// NoiseFit finishes pairing on SUCCESS or BOUND and fails it on FAILED or NEED_CHARGING; other flags are not final.
fn bound(link: Link, outcome: BindOutcome) -> Advance {
    match outcome {
        BindOutcome::Succeeded | BindOutcome::AlreadyBound => {
            sending(link, Stage::ReadingDeviceInfo, device_info_request)
        }
        BindOutcome::Failed | BindOutcome::NeedsCharging => {
            Err(Error::BindRefused { outcome }.into())
        }
        BindOutcome::Requested
        | BindOutcome::SaveData
        | BindOutcome::Account
        | BindOutcome::Other(_) => unchanged(Step::Linked(link, Stage::Binding)),
    }
}

fn start_history(link: Link, history: HealthSync, pending: PendingSize) -> Advance {
    if pending.total_bytes == NOTHING_PENDING {
        return read_blood_pressure(link, FIRST_PAGE);
    }
    let start = history.current();
    sending(link, Stage::Syncing(history), |sequence| {
        sync_start_request(sequence, start)
    })
}

/// A history ends with END_SYNC, which the next history's START_SYNC follows at once.
fn take_chunk(mut link: Link, mut history: HealthSync, chunk: &SyncChunk) -> Advance {
    match history.take(chunk)? {
        None => unchanged(Step::Linked(link, Stage::Syncing(history))),
        Some(Taken::Waiting(samples)) => Ok((
            Step::Linked(link, Stage::Syncing(history)),
            sampling(Vec::new(), samples),
        )),
        Some(Taken::Ended {
            samples,
            ended,
            next,
        }) => {
            let mut requests = link.send(|sequence| sync_end_request(sequence, ended));
            let stage = match next {
                Some(next) => {
                    requests.extend(link.send(|sequence| sync_start_request(sequence, next)));
                    Stage::Syncing(history)
                }
                None => {
                    requests.extend(ask_blood_pressure(&mut link, FIRST_PAGE));
                    Stage::ReadingBloodPressure(FIRST_PAGE)
                }
            };
            Ok((Step::Linked(link, stage), sampling(requests, samples)))
        }
    }
}

fn read_blood_pressure(mut link: Link, page_index: u32) -> Advance {
    let requests = ask_blood_pressure(&mut link, page_index);
    Ok((
        Step::Linked(link, Stage::ReadingBloodPressure(page_index)),
        requesting(requests),
    ))
}

/// The page request, then the timer that ends the sync if the watch never answers it.
fn ask_blood_pressure(link: &mut Link, page_index: u32) -> Vec<Request> {
    let mut requests =
        link.send(|sequence| blood_pressure_page_request(sequence, page_index, PAGES_PER_REQUEST));
    requests.push(Request::StartTimer {
        id: blood_pressure_timer(page_index),
        milliseconds: BLOOD_PRESSURE_TIMEOUT_MS,
    });
    requests
}

fn blood_pressure_timer(page_index: u32) -> TimerId {
    TimerId(FIRST_BLOOD_PRESSURE_TIMER.saturating_add(page_index))
}

/// The timer of the page still waited for ends the sync, the poll timer inquires again; any other timer is stale.
fn take_timer(link: Link, stage: Stage, timer: TimerId) -> Advance {
    match stage {
        Stage::ReadingBloodPressure(page_index) if timer == blood_pressure_timer(page_index) => {
            Ok((Step::Finished, finished()))
        }
        Stage::AwaitingPoll(clock) if timer == POLL_TIMER => {
            sending(link, Stage::Measuring(clock), heart_rate_inquiry_request)
        }
        stage => unchanged(Step::Linked(link, stage)),
    }
}

/// The vendor SDK polls on after a RESULT, and sends STOP before it fails on NO_WEAR or FAIL.
fn take_measurement(link: Link, clock: Clock, result: &MeasureResult) -> Advance {
    match result.status {
        Some(MeasureStatus::NotWorn) => close(link, Some(Error::NotWorn)),
        Some(MeasureStatus::Failed) => close(link, Some(Error::MeasurementFailed)),
        Some(MeasureStatus::Result) => {
            let samples = result
                .heart_rate_bpm()
                .map(|bpm| heart_rate_sample(bpm, clock))
                .into_iter()
                .collect();
            poll_later(link, clock, samples)
        }
        Some(MeasureStatus::Measuring | MeasureStatus::Other(_)) | None => {
            poll_later(link, clock, Vec::new())
        }
    }
}

fn poll_later(link: Link, clock: Clock, samples: Vec<Sample>) -> Advance {
    let poll = Request::StartTimer {
        id: POLL_TIMER,
        milliseconds: POLL_INTERVAL_MS,
    };
    let step = Step::Linked(link, Stage::AwaitingPoll(clock));
    Ok((step, sampling(vec![poll], samples)))
}

fn heart_rate_sample(bpm: u8, clock: Clock) -> Sample {
    let now = clock();
    Sample {
        start: now,
        end: now,
        measurement: Measurement::HeartRate { bpm },
    }
}

fn close(link: Link, failure: Option<Error>) -> Advance {
    sending(link, Stage::Closing(failure), heart_rate_stop_request)
}

fn closed(failure: Option<Error>) -> Advance {
    match failure {
        Some(error) => Err(error.into()),
        None => Ok((Step::Finished, finished())),
    }
}

/// The next page while the reply names more pages than the one read and this one held records.
fn next_blood_pressure_page(page_index: u32, page: &BloodPressurePage) -> Option<u32> {
    let next = page_index.checked_add(1)?;
    (!page.records.is_empty() && page.page_count.is_some_and(|count| next < count)).then_some(next)
}

fn sending(mut link: Link, stage: Stage, message: impl FnOnce(Sequence) -> Vec<u8>) -> Advance {
    let requests = link.send(message);
    Ok((Step::Linked(link, stage), requesting(requests)))
}

fn unchanged(step: Step) -> Advance {
    Ok((step, Progress::default()))
}

fn requesting(requests: Vec<Request>) -> Progress {
    Progress {
        requests,
        ..Progress::default()
    }
}

fn sampling(requests: Vec<Request>, samples: Vec<Sample>) -> Progress {
    Progress {
        requests,
        samples,
        ..Progress::default()
    }
}

fn finished() -> Progress {
    Progress {
        finished: true,
        ..Progress::default()
    }
}

#[cfg(test)]
mod tests {
    use super::super::BloodPressureRecord;
    use super::*;
    use crate::readings::SleepStage;
    use crate::session::Uuid;
    use crate::time::UnixSeconds;

    const CREEK_SERVICE: Uuid = Uuid::short(0x0FF0);
    const COMMANDS: Characteristic = Characteristic {
        service: CREEK_SERVICE,
        uuid: Uuid::short(0x0001),
    };
    const REPLIES: Characteristic = Characteristic {
        service: CREEK_SERVICE,
        uuid: Uuid::short(0x0002),
    };
    const BATTERY_LEVEL: Characteristic = Characteristic {
        service: Uuid::short(0x180F),
        uuid: Uuid::short(0x2A19),
    };
    const NOVEMBER_29_2026_14_05_30: LocalDateTime = LocalDateTime {
        year: 2026,
        month: 11,
        day: 29,
        hour: 14,
        minute: 5,
        second: 30,
    };
    const BOUND_REPLY: [u8; 17] = [
        0xC1, 0x00, 0x01, 0x01, 0x00, 0x05, 0x0F, 0x00, 0x00, 0x00, 0x00, 0x08, 0x01, 0x10, 0x02,
        0xAB, 0xCD,
    ];
    const BIND_FLAG_INDEX: usize = 14;
    const DEVICE_INFO: [u8; 15] = [
        0xC1, 0x01, 0x01, 0x01, 0x00, 0x01, 0x0D, 0x00, 0x00, 0x00, 0x00, 0x08, 0x4D, 0xAB, 0xCD,
    ];
    const TRANSFER_SIZE: [u8; 17] = [
        0xC1, 0x02, 0x01, 0x01, 0x00, 0x22, 0x0F, 0x00, 0x00, 0x00, 0x00, 0x08, 0x01, 0x10, 0x17,
        0xAB, 0xCD,
    ];
    const SUPPORT_REQUEST: [u8; 13] = [
        0xC1, 0x04, 0x01, 0x01, 0x00, 0x0E, 0x0D, 0x00, 0x00, 0x00, 0x00, 0x08, 0x01,
    ];
    const PENDING_SIZE_REQUEST_START: [u8; 21] = [
        0xC1, 0x05, 0x01, 0x01, 0x00, 0x0E, 0x3D, 0x00, 0x00, 0x00, 0x00, 0x08, 0x02, 0x12, 0x04,
        0x08, 0x00, 0x10, 0x00, 0x12, 0x04,
    ];
    const PENDING_SIZE_REQUEST_MIDDLE: [u8; 23] = [
        0xC2, 0x05, 0x08, 0x01, 0x10, 0x00, 0x12, 0x04, 0x08, 0x02, 0x10, 0x00, 0x12, 0x04, 0x08,
        0x03, 0x10, 0x00, 0x12, 0x04, 0x08, 0x05, 0x10,
    ];
    const PENDING_SIZE_REQUEST_END: [u8; 21] = [
        0xC3, 0x05, 0x00, 0x12, 0x04, 0x08, 0x07, 0x10, 0x00, 0x12, 0x04, 0x08, 0x0A, 0x10, 0x00,
        0x12, 0x04, 0x08, 0x0B, 0x10, 0x00,
    ];
    const START_HEART_RATE: [u8; 17] = [
        0xC1, 0x06, 0x01, 0x01, 0x01, 0x0E, 0x11, 0x00, 0x00, 0x00, 0x00, 0x08, 0x00, 0x10, 0x00,
        0x18, 0x00,
    ];
    const END_HEART_RATE: [u8; 17] = [
        0xC1, 0x07, 0x01, 0x01, 0x01, 0x0E, 0x11, 0x00, 0x00, 0x00, 0x00, 0x08, 0x01, 0x10, 0x00,
        0x18, 0x00,
    ];
    const START_STRESS: [u8; 17] = [
        0xC1, 0x08, 0x01, 0x01, 0x01, 0x0E, 0x11, 0x00, 0x00, 0x00, 0x00, 0x08, 0x00, 0x10, 0x01,
        0x18, 0x00,
    ];
    const END_STRESS: [u8; 17] = [
        0xC1, 0x09, 0x01, 0x01, 0x01, 0x0E, 0x11, 0x00, 0x00, 0x00, 0x00, 0x08, 0x01, 0x10, 0x01,
        0x18, 0x00,
    ];
    const START_SPO2: [u8; 17] = [
        0xC1, 0x0A, 0x01, 0x01, 0x01, 0x0E, 0x11, 0x00, 0x00, 0x00, 0x00, 0x08, 0x00, 0x10, 0x02,
        0x18, 0x00,
    ];
    const END_SPO2: [u8; 17] = [
        0xC1, 0x0B, 0x01, 0x01, 0x01, 0x0E, 0x11, 0x00, 0x00, 0x00, 0x00, 0x08, 0x01, 0x10, 0x02,
        0x18, 0x00,
    ];
    const START_SLEEP: [u8; 17] = [
        0xC1, 0x0C, 0x01, 0x01, 0x01, 0x0E, 0x11, 0x00, 0x00, 0x00, 0x00, 0x08, 0x00, 0x10, 0x03,
        0x18, 0x00,
    ];
    const END_SLEEP: [u8; 17] = [
        0xC1, 0x0D, 0x01, 0x01, 0x01, 0x0E, 0x11, 0x00, 0x00, 0x00, 0x00, 0x08, 0x01, 0x10, 0x03,
        0x18, 0x00,
    ];
    const START_ACTIVITY: [u8; 17] = [
        0xC1, 0x0E, 0x01, 0x01, 0x01, 0x0E, 0x11, 0x00, 0x00, 0x00, 0x00, 0x08, 0x00, 0x10, 0x05,
        0x18, 0x00,
    ];
    const END_ACTIVITY: [u8; 17] = [
        0xC1, 0x0F, 0x01, 0x01, 0x01, 0x0E, 0x11, 0x00, 0x00, 0x00, 0x00, 0x08, 0x01, 0x10, 0x05,
        0x18, 0x00,
    ];
    const START_HRV: [u8; 17] = [
        0xC1, 0x10, 0x01, 0x01, 0x01, 0x0E, 0x11, 0x00, 0x00, 0x00, 0x00, 0x08, 0x00, 0x10, 0x07,
        0x18, 0x00,
    ];
    const END_HRV: [u8; 17] = [
        0xC1, 0x11, 0x01, 0x01, 0x01, 0x0E, 0x11, 0x00, 0x00, 0x00, 0x00, 0x08, 0x01, 0x10, 0x07,
        0x18, 0x00,
    ];
    const START_RESPIRATORY_RATE: [u8; 17] = [
        0xC1, 0x12, 0x01, 0x01, 0x01, 0x0E, 0x11, 0x00, 0x00, 0x00, 0x00, 0x08, 0x00, 0x10, 0x0A,
        0x18, 0x00,
    ];
    const END_RESPIRATORY_RATE: [u8; 17] = [
        0xC1, 0x13, 0x01, 0x01, 0x01, 0x0E, 0x11, 0x00, 0x00, 0x00, 0x00, 0x08, 0x01, 0x10, 0x0A,
        0x18, 0x00,
    ];
    const START_BODY_TEMPERATURE: [u8; 17] = [
        0xC1, 0x14, 0x01, 0x01, 0x01, 0x0E, 0x11, 0x00, 0x00, 0x00, 0x00, 0x08, 0x00, 0x10, 0x0B,
        0x18, 0x00,
    ];
    const END_BODY_TEMPERATURE: [u8; 17] = [
        0xC1, 0x15, 0x01, 0x01, 0x01, 0x0E, 0x11, 0x00, 0x00, 0x00, 0x00, 0x08, 0x01, 0x10, 0x0B,
        0x18, 0x00,
    ];
    const SUPPORTED_HISTORIES: [u8; 31] = [
        0xC1, 0x04, 0x01, 0x01, 0x00, 0x0E, 0x1D, 0x00, 0x00, 0x00, 0x00, 0x08, 0x01, 0x10, 0x01,
        0x18, 0x01, 0x20, 0x01, 0x28, 0x01, 0x38, 0x01, 0x48, 0x01, 0x60, 0x01, 0x68, 0x01, 0xAB,
        0xCD,
    ];
    const PENDING_128_BYTES: [u8; 18] = [
        0xC1, 0x05, 0x01, 0x01, 0x00, 0x0E, 0x10, 0x00, 0x00, 0x00, 0x00, 0x08, 0x02, 0x10, 0x80,
        0x01, 0xAB, 0xCD,
    ];
    const BLOOD_PRESSURE_PAGE_0: [u8; 82] = [
        0xC1, 0x20, 0x01, 0x01, 0x00, 0x3D, 0x50, 0x00, 0x00, 0x00, 0x00, 0x08, 0x01, 0x20, 0x00,
        0x28, 0x02, 0x32, 0x13, 0x08, 0xEA, 0x0F, 0x10, 0x0B, 0x18, 0x1D, 0x20, 0x08, 0x28, 0x1E,
        0x30, 0x00, 0x38, 0x46, 0x40, 0x79, 0x48, 0x4F, 0x32, 0x13, 0x08, 0xEA, 0x0F, 0x10, 0x0B,
        0x18, 0x1D, 0x20, 0x08, 0x28, 0x28, 0x30, 0x00, 0x38, 0x46, 0x40, 0x78, 0x48, 0x00, 0x32,
        0x13, 0x08, 0xEA, 0x0F, 0x10, 0x0B, 0x18, 0x1D, 0x20, 0x08, 0x28, 0x32, 0x30, 0x00, 0x38,
        0x46, 0x40, 0x50, 0x48, 0x50, 0xAB, 0xCD,
    ];
    const BLOOD_PRESSURE_PAGE_1: [u8; 41] = [
        0xC1, 0x21, 0x01, 0x01, 0x00, 0x3D, 0x27, 0x00, 0x00, 0x00, 0x00, 0x08, 0x01, 0x20, 0x01,
        0x28, 0x02, 0x32, 0x14, 0x08, 0xEA, 0x0F, 0x10, 0x0B, 0x18, 0x1D, 0x20, 0x09, 0x28, 0x0F,
        0x30, 0x1E, 0x38, 0x40, 0x40, 0x87, 0x01, 0x48, 0x58, 0xAB, 0xCD,
    ];
    const ASK_BLOOD_PRESSURE_PAGE_0: [u8; 17] = [
        0xC1, 0x16, 0x01, 0x01, 0x00, 0x3D, 0x11, 0x00, 0x00, 0x00, 0x00, 0x08, 0x01, 0x10, 0x00,
        0x18, 0x01,
    ];
    const ASK_BLOOD_PRESSURE_PAGE_1: [u8; 17] = [
        0xC1, 0x17, 0x01, 0x01, 0x00, 0x3D, 0x11, 0x00, 0x00, 0x00, 0x00, 0x08, 0x01, 0x10, 0x01,
        0x18, 0x01,
    ];
    const ASK_BLOOD_PRESSURE_AFTER_NO_HISTORY: [u8; 17] = [
        0xC1, 0x06, 0x01, 0x01, 0x00, 0x3D, 0x11, 0x00, 0x00, 0x00, 0x00, 0x08, 0x01, 0x10, 0x00,
        0x18, 0x01,
    ];
    const ASK_BLOOD_PRESSURE_AFTER_UNSUPPORTED: [u8; 17] = [
        0xC1, 0x05, 0x01, 0x01, 0x00, 0x3D, 0x11, 0x00, 0x00, 0x00, 0x00, 0x08, 0x01, 0x10, 0x00,
        0x18, 0x01,
    ];
    const FIRST_HEART_RATE_CHUNK_START: [u8; 40] = [
        0xC1, 0x06, 0x01, 0x01, 0x01, 0x0E, 0x45, 0x00, 0x00, 0x00, 0x00, 0x0A, 0x00, 0x08, 0x00,
        0x10, 0x00, 0x18, 0x00, 0x20, 0x2E, 0x28, 0x01, 0x01, 0x00, 0x1E, 0x00, 0x00, 0x00, 0xEA,
        0x07, 0x0B, 0x1D, 0x00, 0x00, 0x00, 0x00, 0x3C, 0x64, 0x0A,
    ];
    const FIRST_HEART_RATE_CHUNK_END: [u8; 33] = [
        0xC3, 0x06, 0x00, 0x78, 0x14, 0x00, 0x8C, 0x05, 0x00, 0xA0, 0x01, 0x00, 0xB4, 0x00, 0x00,
        0x08, 0x00, 0x00, 0x00, 0x48, 0x5A, 0x02, 0x00, 0x04, 0x00, 0x00, 0x00, 0x1E, 0x46, 0x3C,
        0x48, 0xAB, 0xCD,
    ];
    const LAST_HEART_RATE_CHUNK: [u8; 45] = [
        0xC1, 0x06, 0x01, 0x01, 0x01, 0x0E, 0x2B, 0x00, 0x00, 0x00, 0x00, 0x0A, 0x00, 0x08, 0x00,
        0x10, 0x00, 0x18, 0x00, 0x20, 0x14, 0x28, 0x00, 0x02, 0x01, 0x04, 0x00, 0x00, 0x00, 0xFF,
        0x00, 0x2D, 0x50, 0x03, 0x00, 0x04, 0x00, 0x00, 0x00, 0x02, 0x1E, 0x01, 0x30, 0xAB, 0xCD,
    ];
    const LATE_HEART_RATE_CHUNK: [u8; 25] = [
        0xC1, 0x07, 0x01, 0x01, 0x01, 0x0E, 0x17, 0x00, 0x00, 0x00, 0x00, 0x0A, 0x00, 0x08, 0x00,
        0x10, 0x00, 0x18, 0x00, 0x20, 0x00, 0x28, 0x00, 0xAB, 0xCD,
    ];
    const STRESS_CHUNK: [u8; 53] = [
        0xC1, 0x08, 0x01, 0x01, 0x01, 0x0E, 0x33, 0x00, 0x00, 0x00, 0x00, 0x0A, 0x00, 0x08, 0x00,
        0x10, 0x01, 0x18, 0x00, 0x20, 0x1C, 0x28, 0x00, 0x01, 0x00, 0x0C, 0x00, 0x00, 0x00, 0xEA,
        0x07, 0x0B, 0x1D, 0x00, 0x00, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x02, 0x00, 0x04, 0x00,
        0x00, 0x00, 0x1E, 0x28, 0x0F, 0x37, 0xAB, 0xCD,
    ];
    const SPO2_CHUNK: [u8; 57] = [
        0xC1, 0x0A, 0x01, 0x01, 0x01, 0x0E, 0x37, 0x00, 0x00, 0x00, 0x00, 0x0A, 0x00, 0x08, 0x00,
        0x10, 0x02, 0x18, 0x00, 0x20, 0x20, 0x28, 0x00, 0x01, 0x00, 0x0E, 0x00, 0x00, 0x00, 0xEA,
        0x07, 0x0B, 0x1D, 0x00, 0x00, 0x00, 0x00, 0x06, 0x00, 0x00, 0x00, 0x60, 0x02, 0x02, 0x00,
        0x06, 0x00, 0x00, 0x00, 0x1E, 0x61, 0x44, 0x3C, 0x5F, 0x46, 0xAB, 0xCD,
    ];
    const SLEEP_CHUNK: [u8; 74] = [
        0xC1, 0x0C, 0x01, 0x01, 0x01, 0x0E, 0x48, 0x00, 0x00, 0x00, 0x00, 0x0A, 0x00, 0x08, 0x00,
        0x10, 0x03, 0x18, 0x00, 0x20, 0x31, 0x28, 0x00, 0x01, 0x00, 0x1D, 0x00, 0x00, 0x00, 0xEA,
        0x07, 0x0B, 0x1C, 0x17, 0x0A, 0x1E, 0xEA, 0x07, 0x0B, 0x1D, 0x06, 0x0F, 0x00, 0xB4, 0x00,
        0x05, 0x00, 0x5A, 0x00, 0x3C, 0x00, 0x1E, 0x00, 0x01, 0x01, 0x01, 0x01, 0x50, 0x02, 0x00,
        0x08, 0x00, 0x00, 0x00, 0x02, 0x5A, 0x03, 0x3C, 0x04, 0x1E, 0x01, 0x05, 0xAB, 0xCD,
    ];
    const ACTIVITY_CHUNK: [u8; 119] = [
        0xC1, 0x0E, 0x01, 0x01, 0x01, 0x0E, 0x75, 0x00, 0x00, 0x00, 0x00, 0x0A, 0x00, 0x08, 0x00,
        0x10, 0x05, 0x18, 0x00, 0x20, 0x58, 0x28, 0x00, 0x01, 0x00, 0x37, 0x00, 0x00, 0x00, 0xEA,
        0x07, 0x0B, 0x1D, 0x00, 0x00, 0x5E, 0x01, 0x00, 0x00, 0x05, 0x00, 0x00, 0x00, 0x14, 0x00,
        0x00, 0x00, 0x1E, 0x00, 0x00, 0x00, 0x04, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x03, 0x00, 0x01, 0x0F, 0x00, 0x02, 0x00, 0x1B, 0x00, 0x00, 0x00,
        0x64, 0x00, 0x00, 0x0F, 0x00, 0x5A, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x01, 0xFA, 0x00, 0x00, 0x0A, 0x00, 0xF4, 0x01, 0x00, 0x01, 0xAB, 0xCD,
    ];
    const HRV_CHUNK: [u8; 57] = [
        0xC1, 0x10, 0x01, 0x01, 0x01, 0x0E, 0x37, 0x00, 0x00, 0x00, 0x00, 0x0A, 0x00, 0x08, 0x00,
        0x10, 0x07, 0x18, 0x00, 0x20, 0x20, 0x28, 0x00, 0x01, 0x00, 0x0E, 0x00, 0x00, 0x00, 0xEA,
        0x07, 0x0B, 0x1D, 0x00, 0x00, 0x00, 0x00, 0x2D, 0x00, 0x00, 0x00, 0x00, 0x00, 0x02, 0x00,
        0x06, 0x00, 0x00, 0x00, 0x1E, 0x2D, 0x0F, 0x00, 0x0A, 0x26, 0xAB, 0xCD,
    ];
    const RESPIRATORY_RATE_CHUNK: [u8; 55] = [
        0xC1, 0x12, 0x01, 0x01, 0x01, 0x0E, 0x35, 0x00, 0x00, 0x00, 0x00, 0x0A, 0x00, 0x08, 0x00,
        0x10, 0x0A, 0x18, 0x00, 0x20, 0x1E, 0x28, 0x00, 0x01, 0x00, 0x0C, 0x00, 0x00, 0x00, 0xEA,
        0x07, 0x0B, 0x1D, 0x00, 0x00, 0x00, 0x00, 0x06, 0x00, 0x00, 0x00, 0x02, 0x00, 0x06, 0x00,
        0x00, 0x00, 0x14, 0x10, 0x28, 0x00, 0x0A, 0x0E, 0xAB, 0xCD,
    ];
    const BODY_TEMPERATURE_CHUNK: [u8; 74] = [
        0xC1, 0x14, 0x01, 0x01, 0x01, 0x0E, 0x48, 0x00, 0x00, 0x00, 0x00, 0x0A, 0x00, 0x08, 0x00,
        0x10, 0x0B, 0x18, 0x00, 0x20, 0x31, 0x28, 0x00, 0x01, 0x00, 0x11, 0x00, 0x00, 0x00, 0xEA,
        0x07, 0x0B, 0x1D, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x02, 0x00, 0x14, 0x00, 0x00, 0x00, 0x1E, 0x10, 0x11, 0x54, 0x0D, 0x1E, 0x10, 0x11,
        0x00, 0x00, 0x3C, 0x10, 0x11, 0x7F, 0x0D, 0x0A, 0x10, 0x11, 0x88, 0xFF, 0xAB, 0xCD,
    ];
    const DEVICE_INFO_REQUEST: [u8; 13] = [
        0xC1, 0x01, 0x01, 0x01, 0x00, 0x01, 0x0B, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    ];

    fn config() -> SessionConfig {
        SessionConfig {
            now: NOVEMBER_29_2026_14_05_30,
            offset: UtcOffset { minutes: 330 },
            user_id: UserId(b"1029384756".to_vec()),
        }
    }

    fn notified(value: &[u8]) -> Event {
        Event::Notified {
            characteristic: REPLIES,
            value: value.to_vec(),
        }
    }

    fn write(value: &[u8]) -> Request {
        Request::Write {
            characteristic: COMMANDS,
            value: value.to_vec(),
            with_response: false,
        }
    }

    fn bind_reply(flag: u8) -> Event {
        let mut reply = BOUND_REPLY;
        reply[BIND_FLAG_INDEX] = flag;
        notified(&reply)
    }

    fn binding_session() -> CreekSession {
        let mut session = CreekSession::new(config());
        let _ = session.handle(Event::Connected {
            characteristics: vec![COMMANDS, REPLIES],
        });
        session
    }

    fn clock_reply(code: u8) -> [u8; 13] {
        [
            0xC1, 0x04, 0x01, 0x01, 0x00, 0x02, 0x0B, 0x00, 0x00, 0x00, code, 0xAB, 0xCD,
        ]
    }

    fn clock_setting_session() -> CreekSession {
        let mut session = binding_session();
        for reply in [
            BOUND_REPLY.to_vec(),
            DEVICE_INFO.to_vec(),
            TRANSFER_SIZE.to_vec(),
        ] {
            let _ = session.handle(notified(&reply));
        }
        session
    }

    fn health_session() -> CreekSession {
        let mut session = clock_setting_session();
        let _ = session.handle(notified(&clock_reply(0)));
        session
    }

    fn creek_error(result: Result<Progress, SessionError>) -> Option<Error> {
        result
            .err()
            .and_then(|error| error.downcast_ref::<Error>().cloned())
    }

    #[test]
    fn rejects_a_watch_without_the_command_characteristic() {
        let result = CreekSession::new(config()).handle(Event::Connected {
            characteristics: vec![REPLIES],
        });

        assert_eq!(
            creek_error(result),
            Some(Error::MissingCharacteristic { contains: "0001" })
        );
    }

    #[test]
    fn reads_the_device_info_of_a_watch_bound_before() {
        let progress = binding_session().handle(bind_reply(3));

        assert_eq!(
            progress.map(|progress| progress.requests).ok(),
            Some(vec![write(&DEVICE_INFO_REQUEST)])
        );
    }

    #[test]
    fn waits_while_the_watch_asks_to_confirm_the_bind() {
        let progress = binding_session().handle(bind_reply(0));

        assert_eq!(progress.ok(), Some(Progress::default()));
    }

    #[test]
    fn fails_when_the_bind_fails() {
        let result = binding_session().handle(bind_reply(1));

        assert_eq!(
            creek_error(result),
            Some(Error::BindRefused {
                outcome: BindOutcome::Failed
            })
        );
    }

    #[test]
    fn fails_when_the_watch_needs_charging_to_bind() {
        let result = binding_session().handle(bind_reply(6));

        assert_eq!(
            creek_error(result),
            Some(Error::BindRefused {
                outcome: BindOutcome::NeedsCharging
            })
        );
    }

    #[test]
    fn rejects_a_bind_reply_without_its_flag() {
        let result = binding_session().handle(notified(&[
            0xC1, 0x00, 0x01, 0x01, 0x00, 0x05, 0x0D, 0x00, 0x00, 0x00, 0x00, 0x08, 0x01, 0xAB,
            0xCD,
        ]));

        assert_eq!(creek_error(result), Some(Error::MissingField { number: 2 }));
    }

    #[test]
    fn fails_when_the_watch_rejects_the_clock() {
        let mut session = clock_setting_session();
        let result = session.handle(notified(&clock_reply(3)));

        assert_eq!(creek_error(result), Some(Error::ClockRejected { code: 3 }));
    }

    #[test]
    fn reads_only_blood_pressure_when_the_watch_supports_none_of_the_histories_read() {
        let mut session = health_session();
        let noise_and_body_energy_only = [
            0xC1, 0x04, 0x01, 0x01, 0x00, 0x0E, 0x11, 0x00, 0x00, 0x00, 0x00, 0x08, 0x01, 0x50,
            0x01, 0x58, 0x01, 0xAB, 0xCD,
        ];

        assert_eq!(
            session
                .handle(notified(&noise_and_body_energy_only))
                .map(|progress| progress.requests)
                .ok(),
            Some(vec![
                write(&ASK_BLOOD_PRESSURE_AFTER_UNSUPPORTED),
                blood_pressure_timer_request(0)
            ])
        );
    }

    #[test]
    fn reads_only_blood_pressure_when_no_history_is_pending() {
        let mut session = health_session();
        let _ = session.handle(notified(&SUPPORTED_HISTORIES));
        let nothing_pending = [
            0xC1, 0x05, 0x01, 0x01, 0x00, 0x0E, 0x0F, 0x00, 0x00, 0x00, 0x00, 0x08, 0x02, 0x10,
            0x00, 0xAB, 0xCD,
        ];

        assert_eq!(
            session
                .handle(notified(&nothing_pending))
                .map(|progress| progress.requests)
                .ok(),
            Some(vec![
                write(&ASK_BLOOD_PRESSURE_AFTER_NO_HISTORY),
                blood_pressure_timer_request(0)
            ])
        );
    }

    fn conversation_events() -> Vec<(&'static str, Event)> {
        vec![
            (
                "connected",
                Event::Connected {
                    characteristics: vec![BATTERY_LEVEL, COMMANDS, REPLIES],
                },
            ),
            ("subscribed", Event::Subscribed(REPLIES)),
            ("bind written", Event::Written(COMMANDS)),
            ("bound", notified(&BOUND_REPLY)),
            ("device info written", Event::Written(COMMANDS)),
            (
                "battery level",
                Event::Notified {
                    characteristic: BATTERY_LEVEL,
                    value: vec![0x57],
                },
            ),
            (
                "live totals",
                notified(&[
                    0xC1, 0x05, 0x01, 0x01, 0x02, 0x44, 0x0E, 0x00, 0x00, 0x00, 0x00, 0x10, 0xC0,
                    0x3E, 0xAB, 0xCD,
                ]),
            ),
            ("file transfer packet", notified(&[0xD1, 0x00])),
            (
                "device info start",
                notified(&[
                    0xC1, 0x01, 0x01, 0x01, 0x00, 0x01, 0x13, 0x00, 0x00, 0x00, 0x00, 0x08, 0x4D,
                    0x10,
                ]),
            ),
            (
                "device info end",
                notified(&[0xC3, 0x01, 0x01, 0x18, 0x02, 0x20, 0x03, 0xAB, 0xCD]),
            ),
            ("transfer size", notified(&TRANSFER_SIZE)),
            ("late inquiry written", Event::Written(COMMANDS)),
            ("first clock packet written", Event::Written(COMMANDS)),
            ("last clock packet written", Event::Written(COMMANDS)),
            ("clock set", notified(&clock_reply(0))),
            ("support inquiry written", Event::Written(COMMANDS)),
            ("supported histories", notified(&SUPPORTED_HISTORIES)),
            ("pending size written", Event::Written(COMMANDS)),
            ("pending size written", Event::Written(COMMANDS)),
            ("pending size written", Event::Written(COMMANDS)),
            ("pending size", notified(&PENDING_128_BYTES)),
            ("heart rate start written", Event::Written(COMMANDS)),
            (
                "first heart rate chunk, first packet",
                notified(&FIRST_HEART_RATE_CHUNK_START),
            ),
            (
                "first heart rate chunk",
                notified(&FIRST_HEART_RATE_CHUNK_END),
            ),
            ("last heart rate chunk", notified(&LAST_HEART_RATE_CHUNK)),
            ("heart rate end written", Event::Written(COMMANDS)),
            ("stress start written", Event::Written(COMMANDS)),
            ("late heart rate chunk", notified(&LATE_HEART_RATE_CHUNK)),
            ("stress chunk", notified(&STRESS_CHUNK)),
            ("stress end written", Event::Written(COMMANDS)),
            ("spo2 start written", Event::Written(COMMANDS)),
            ("spo2 chunk", notified(&SPO2_CHUNK)),
            ("spo2 end written", Event::Written(COMMANDS)),
            ("sleep start written", Event::Written(COMMANDS)),
            ("sleep chunk", notified(&SLEEP_CHUNK)),
            ("sleep end written", Event::Written(COMMANDS)),
            ("activity start written", Event::Written(COMMANDS)),
            ("activity chunk", notified(&ACTIVITY_CHUNK)),
            ("activity end written", Event::Written(COMMANDS)),
            ("hrv start written", Event::Written(COMMANDS)),
            ("hrv chunk", notified(&HRV_CHUNK)),
            ("hrv end written", Event::Written(COMMANDS)),
            ("respiratory rate start written", Event::Written(COMMANDS)),
            ("respiratory rate chunk", notified(&RESPIRATORY_RATE_CHUNK)),
            ("respiratory rate end written", Event::Written(COMMANDS)),
            ("body temperature start written", Event::Written(COMMANDS)),
            ("body temperature chunk", notified(&BODY_TEMPERATURE_CHUNK)),
            ("body temperature end written", Event::Written(COMMANDS)),
            ("blood pressure ask written", Event::Written(COMMANDS)),
            ("blood pressure page 0", notified(&BLOOD_PRESSURE_PAGE_0)),
            ("blood pressure page 1", notified(&BLOOD_PRESSURE_PAGE_1)),
        ]
    }

    /// Plays the whole conversation; an error ends it and names the event that caused it.
    fn converse() -> Result<Vec<(&'static str, Progress)>, String> {
        let mut session = CreekSession::new(config());
        conversation_events()
            .into_iter()
            .map(|(label, event)| {
                session
                    .handle(event)
                    .map(|progress| (label, progress))
                    .map_err(|error| format!("{label}: {error}"))
            })
            .collect()
    }

    fn progress_after(label: &str) -> Option<Progress> {
        converse()
            .ok()?
            .into_iter()
            .find(|(event, _)| *event == label)
            .map(|(_, progress)| progress)
    }

    #[test]
    fn conversation_subscribes_then_binds_with_the_whole_frame() {
        assert_eq!(
            progress_after("connected").map(|progress| progress.requests),
            Some(vec![
                Request::Subscribe(REPLIES),
                write(&[
                    0xC1, 0x00, 0x01, 0x01, 0x00, 0x05, 0x1B, 0x00, 0x00, 0x00, 0x00, 0x08, 0x01,
                    0x18, 0x00, 0x22, 0x0A, 0x31, 0x30, 0x32, 0x39, 0x33, 0x38, 0x34, 0x37, 0x35,
                    0x36
                ]),
            ])
        );
    }

    #[test]
    fn conversation_reads_the_device_info_once_bound() {
        assert_eq!(
            progress_after("bound").map(|progress| progress.requests),
            Some(vec![write(&DEVICE_INFO_REQUEST)])
        );
    }

    #[test]
    fn conversation_asks_the_transfer_size_once_the_device_info_is_joined() {
        assert_eq!(
            progress_after("device info end").map(|progress| progress.requests),
            Some(vec![write(&[
                0xC1, 0x02, 0x01, 0x01, 0x00, 0x22, 0x0D, 0x00, 0x00, 0x00, 0x00, 0x08, 0x01
            ])])
        );
    }

    #[test]
    fn conversation_sets_the_clock_in_packets_of_the_transfer_size() {
        assert_eq!(
            progress_after("transfer size").map(|progress| progress.requests),
            Some(vec![
                write(&[
                    0xC1, 0x03, 0x01, 0x01, 0x00, 0x02, 0x27, 0x00, 0x00, 0x00, 0x00, 0x08, 0x02,
                    0x12, 0x18, 0x08, 0xEA, 0x0F, 0x10, 0x0B, 0x18
                ]),
                write(&[
                    0xC3, 0x03, 0x1D, 0x20, 0x0E, 0x28, 0x05, 0x30, 0x1E, 0x38, 0x06, 0x40, 0xD2,
                    0xC7, 0xAF, 0xD8, 0x06, 0x48, 0xCA, 0x02
                ]),
            ])
        );
    }

    #[test]
    fn conversation_ignores_what_no_stage_waits_for() {
        let ignored = [
            "subscribed",
            "bind written",
            "battery level",
            "live totals",
            "file transfer packet",
            "device info start",
            "late inquiry written",
            "first clock packet written",
            "last clock packet written",
            "support inquiry written",
            "first heart rate chunk, first packet",
            "late heart rate chunk",
            "stress end written",
        ];

        assert_eq!(
            ignored.map(progress_after),
            ignored.map(|_| Some(Progress::default()))
        );
    }

    #[test]
    fn conversation_asks_the_supported_histories_once_the_clock_is_set() {
        assert_eq!(
            progress_after("clock set").map(|progress| progress.requests),
            Some(vec![write(&SUPPORT_REQUEST)])
        );
    }

    #[test]
    fn conversation_sends_the_start_offset_of_each_history_it_reads() {
        assert_eq!(
            progress_after("supported histories").map(|progress| progress.requests),
            Some(vec![
                write(&PENDING_SIZE_REQUEST_START),
                write(&PENDING_SIZE_REQUEST_MIDDLE),
                write(&PENDING_SIZE_REQUEST_END),
            ])
        );
    }

    #[test]
    fn conversation_ends_each_history_before_starting_the_next() {
        let labels = [
            "pending size",
            "first heart rate chunk",
            "last heart rate chunk",
            "stress chunk",
            "spo2 chunk",
            "sleep chunk",
            "activity chunk",
            "hrv chunk",
            "respiratory rate chunk",
            "body temperature chunk",
        ];

        assert_eq!(
            labels.map(|label| progress_after(label).map(|progress| progress.requests)),
            [
                Some(vec![write(&START_HEART_RATE)]),
                Some(Vec::new()),
                Some(vec![write(&END_HEART_RATE), write(&START_STRESS)]),
                Some(vec![write(&END_STRESS), write(&START_SPO2)]),
                Some(vec![write(&END_SPO2), write(&START_SLEEP)]),
                Some(vec![write(&END_SLEEP), write(&START_ACTIVITY)]),
                Some(vec![write(&END_ACTIVITY), write(&START_HRV)]),
                Some(vec![write(&END_HRV), write(&START_RESPIRATORY_RATE)]),
                Some(vec![
                    write(&END_RESPIRATORY_RATE),
                    write(&START_BODY_TEMPERATURE)
                ]),
                Some(vec![
                    write(&END_BODY_TEMPERATURE),
                    write(&ASK_BLOOD_PRESSURE_PAGE_0),
                    blood_pressure_timer_request(0)
                ]),
            ]
        );
    }

    #[test]
    fn conversation_asks_the_next_blood_pressure_page_while_the_reply_names_more() {
        assert_eq!(
            progress_after("blood pressure page 0").map(|progress| progress.requests),
            Some(vec![
                write(&ASK_BLOOD_PRESSURE_PAGE_1),
                blood_pressure_timer_request(1)
            ])
        );
    }

    /// Page n runs timer n + 1 for 5 s.
    fn blood_pressure_timer_request(page_index: u32) -> Request {
        Request::StartTimer {
            id: TimerId(page_index + 1),
            milliseconds: 5_000,
        }
    }

    fn converse_until(last: &str) -> CreekSession {
        let mut session = CreekSession::new(config());
        for (label, event) in conversation_events() {
            let _ = session.handle(event);
            if label == last {
                break;
            }
        }
        session
    }

    #[test]
    fn finishes_with_no_more_samples_when_the_watch_never_answers_a_page() {
        let progress =
            converse_until("blood pressure page 0").handle(Event::TimerFired(TimerId(2)));

        assert_eq!(progress.ok(), Some(finished()));
    }

    #[test]
    fn finishes_when_the_first_page_is_never_answered() {
        let progress =
            converse_until("blood pressure ask written").handle(Event::TimerFired(TimerId(1)));

        assert_eq!(progress.ok(), Some(finished()));
    }

    #[test]
    fn ignores_the_timer_of_a_page_already_answered() {
        let progress =
            converse_until("blood pressure page 0").handle(Event::TimerFired(TimerId(1)));

        assert_eq!(progress.ok(), Some(Progress::default()));
    }

    #[test]
    fn ignores_a_timer_while_no_page_is_waited_for() {
        let progress = health_session().handle(Event::TimerFired(TimerId(1)));

        assert_eq!(progress.ok(), Some(Progress::default()));
    }

    fn page_of(records: Vec<BloodPressureRecord>, page_count: Option<u32>) -> BloodPressurePage {
        BloodPressurePage {
            page_index: Some(0),
            page_count,
            records,
        }
    }

    fn any_record() -> BloodPressureRecord {
        BloodPressureRecord {
            at: LocalDateTime {
                year: 2026,
                month: 11,
                day: 29,
                hour: 8,
                minute: 30,
                second: 0,
            },
            pulse_bpm: 70,
            systolic_mmhg: 121,
            diastolic_mmhg: 79,
        }
    }

    #[test]
    fn stops_paging_when_the_reply_names_no_page_count() {
        assert_eq!(
            next_blood_pressure_page(0, &page_of(vec![any_record()], None)),
            None
        );
    }

    #[test]
    fn stops_paging_at_a_page_without_records() {
        assert_eq!(
            next_blood_pressure_page(0, &page_of(Vec::new(), Some(2))),
            None
        );
    }

    #[test]
    fn stops_paging_at_the_last_named_page() {
        assert_eq!(
            next_blood_pressure_page(1, &page_of(vec![any_record()], Some(2))),
            None
        );
    }

    #[test]
    fn conversation_finishes_after_the_last_blood_pressure_page() {
        assert_eq!(
            progress_after("blood pressure page 1").map(|progress| progress.finished),
            Some(true)
        );
    }

    #[test]
    fn conversation_turns_every_synced_history_into_samples() {
        let samples = converse().map(|transcript| {
            transcript
                .into_iter()
                .flat_map(|(_, progress)| progress.samples)
                .collect::<Vec<Sample>>()
        });
        let at = |seconds, measurement| Sample {
            start: UnixSeconds(seconds),
            end: UnixSeconds(seconds),
            measurement,
        };
        let slot = |start: u32, steps, meters, joules| {
            let over_15_minutes = |measurement| Sample {
                start: UnixSeconds(start),
                end: UnixSeconds(start + 900),
                measurement,
            };
            [
                over_15_minutes(Measurement::StepCount(steps)),
                over_15_minutes(Measurement::Distance { meters }),
                over_15_minutes(Measurement::ActiveEnergy { joules }),
            ]
        };
        let sleep = |start, end, stage| Sample {
            start: UnixSeconds(start),
            end: UnixSeconds(end),
            measurement: Measurement::Sleep(stage),
        };
        let blood_pressure = |systolic_mmhg, diastolic_mmhg| Measurement::BloodPressure {
            systolic_mmhg,
            diastolic_mmhg,
        };
        let resting_day = Sample {
            start: UnixSeconds(1_795_890_600),
            end: UnixSeconds(1_795_977_000),
            measurement: Measurement::RestingHeartRate { bpm: 60 },
        };

        assert_eq!(
            samples,
            Ok([
                vec![
                    resting_day,
                    at(1_795_890_630, Measurement::HeartRate { bpm: 70 }),
                    at(1_795_890_690, Measurement::HeartRate { bpm: 72 }),
                    at(1_795_890_990, Measurement::HeartRate { bpm: 80 }),
                    at(1_795_892_400, Measurement::Stress { score: 40 }),
                    at(1_795_893_300, Measurement::Stress { score: 55 }),
                    at(1_795_892_400, Measurement::OxygenSaturation { percent: 97 }),
                    at(1_795_896_000, Measurement::OxygenSaturation { percent: 95 }),
                    sleep(1_795_887_630, 1_795_893_030, SleepStage::Light),
                    sleep(1_795_893_030, 1_795_896_630, SleepStage::Deep),
                    sleep(1_795_896_630, 1_795_898_430, SleepStage::Rem),
                    sleep(1_795_898_430, 1_795_898_730, SleepStage::Awake),
                ],
                slot(1_795_890_600, 100, 90, 62_760).to_vec(),
                slot(1_795_891_500, 0, 0, 0).to_vec(),
                slot(1_795_892_400, 250, 500, 41_840).to_vec(),
                vec![
                    at(
                        1_795_892_400,
                        Measurement::HeartRateVariability { milliseconds: 45 }
                    ),
                    at(
                        1_795_893_900,
                        Measurement::HeartRateVariability { milliseconds: 38 }
                    ),
                    at(
                        1_795_891_800,
                        Measurement::RespiratoryRate {
                            breaths_per_minute: 16
                        }
                    ),
                    at(
                        1_795_894_800,
                        Measurement::RespiratoryRate {
                            breaths_per_minute: 14
                        }
                    ),
                    at(
                        1_795_892_400,
                        Measurement::SkinTemperature { deci_celsius: 341 }
                    ),
                    at(
                        1_795_897_800,
                        Measurement::SkinTemperature { deci_celsius: 346 }
                    ),
                ],
                vec![
                    at(1_795_921_200, blood_pressure(121, 79)),
                    at(1_795_923_930, blood_pressure(135, 88)),
                ],
            ]
            .concat())
        );
    }

    const LIVE_CLOCK_SECONDS: u32 = 1_796_000_000;
    const START_HEART_RATE_MEASURE: [u8; 17] = [
        0xC1, 0x04, 0x01, 0x01, 0x00, 0x36, 0x11, 0x00, 0x00, 0x00, 0x00, 0x08, 0x01, 0x10, 0x00,
        0x18, 0x00,
    ];
    const INQUIRE_HEART_RATE_MEASURE: [u8; 17] = [
        0xC1, 0x05, 0x01, 0x01, 0x00, 0x36, 0x11, 0x00, 0x00, 0x00, 0x00, 0x08, 0x01, 0x10, 0x00,
        0x18, 0x03,
    ];
    const STOP_HEART_RATE_MEASURE: [u8; 17] = [
        0xC1, 0x05, 0x01, 0x01, 0x00, 0x36, 0x11, 0x00, 0x00, 0x00, 0x00, 0x08, 0x01, 0x10, 0x00,
        0x18, 0x02,
    ];
    /// Status MEASURING, with an interim value of 72.
    const MEASURING_72: [u8; 23] = [
        0xC1, 0x04, 0x01, 0x01, 0x00, 0x36, 0x15, 0x00, 0x00, 0x00, 0x00, 0x08, 0x01, 0x10, 0x00,
        0x18, 0x03, 0x20, 0x48, 0x30, 0x00, 0xAB, 0xCD,
    ];
    const RESULT_72: [u8; 23] = [
        0xC1, 0x05, 0x01, 0x01, 0x00, 0x36, 0x15, 0x00, 0x00, 0x00, 0x00, 0x08, 0x01, 0x10, 0x00,
        0x18, 0x03, 0x20, 0x48, 0x30, 0x02, 0xAB, 0xCD,
    ];
    const NOT_WORN: [u8; 21] = [
        0xC1, 0x04, 0x01, 0x01, 0x00, 0x36, 0x13, 0x00, 0x00, 0x00, 0x00, 0x08, 0x01, 0x10, 0x00,
        0x18, 0x00, 0x30, 0x01, 0xAB, 0xCD,
    ];
    const MEASUREMENT_FAILED: [u8; 21] = [
        0xC1, 0x04, 0x01, 0x01, 0x00, 0x36, 0x13, 0x00, 0x00, 0x00, 0x00, 0x08, 0x01, 0x10, 0x00,
        0x18, 0x00, 0x30, 0x03, 0xAB, 0xCD,
    ];
    const STOPPED: [u8; 21] = [
        0xC1, 0x05, 0x01, 0x01, 0x00, 0x36, 0x13, 0x00, 0x00, 0x00, 0x00, 0x08, 0x01, 0x10, 0x00,
        0x18, 0x02, 0x30, 0x00, 0xAB, 0xCD,
    ];

    fn live_clock() -> UnixSeconds {
        UnixSeconds(LIVE_CLOCK_SECONDS)
    }

    fn live_session(measurement: LiveMeasurement) -> Result<CreekSession, UnsupportedMeasurement> {
        let live = LiveSettings {
            measurement,
            clock: live_clock,
        };
        CreekSession::live(config(), live)
    }

    /// A live heart-rate session as the clock is answered, before START goes out.
    fn clock_set_live_session() -> CreekSession {
        let mut session = live_session(LiveMeasurement::HeartRate).expect("heart rate streams");
        let connected = Event::Connected {
            characteristics: vec![COMMANDS, REPLIES],
        };
        for event in [
            connected,
            notified(&BOUND_REPLY),
            notified(&DEVICE_INFO),
            notified(&TRANSFER_SIZE),
        ] {
            session.handle(event).expect("the handshake goes through");
        }
        session
    }

    /// A live heart-rate session whose START has gone out.
    fn measuring_session() -> CreekSession {
        let mut session = clock_set_live_session();
        session
            .handle(notified(&clock_reply(0)))
            .expect("the clock is set");
        session
    }

    /// A live heart-rate session whose poll timer runs after a MEASURING reply.
    fn polling_session() -> CreekSession {
        let mut session = measuring_session();
        session
            .handle(notified(&MEASURING_72))
            .expect("the reply is read");
        session
    }

    fn poll_timer_fired() -> Event {
        Event::TimerFired(POLL_TIMER)
    }

    #[test]
    fn starts_a_heart_rate_measurement_once_the_clock_is_set() {
        let mut session = clock_set_live_session();

        assert_eq!(
            session
                .handle(notified(&clock_reply(0)))
                .map(|progress| progress.requests)
                .ok(),
            Some(vec![write(&START_HEART_RATE_MEASURE)])
        );
    }

    #[test]
    fn waits_a_second_after_each_measure_result_before_polling() {
        let mut session = measuring_session();

        assert_eq!(
            session
                .handle(notified(&MEASURING_72))
                .map(|progress| progress.requests)
                .ok(),
            Some(vec![Request::StartTimer {
                id: POLL_TIMER,
                milliseconds: 1_000
            }])
        );
    }

    #[test]
    fn inquires_when_the_poll_timer_fires() {
        let mut session = polling_session();

        assert_eq!(
            session
                .handle(poll_timer_fired())
                .map(|progress| progress.requests)
                .ok(),
            Some(vec![write(&INQUIRE_HEART_RATE_MEASURE)])
        );
    }

    #[test]
    fn dates_a_measured_heart_rate_by_the_clock() {
        let mut session = measuring_session();

        assert_eq!(
            session
                .handle(notified(&RESULT_72))
                .map(|progress| progress.samples)
                .ok(),
            Some(vec![Sample {
                start: live_clock(),
                end: live_clock(),
                measurement: Measurement::HeartRate { bpm: 72 },
            }])
        );
    }

    #[test]
    fn gives_no_heart_rate_before_the_result() {
        let mut session = measuring_session();

        assert_eq!(
            session
                .handle(notified(&MEASURING_72))
                .map(|progress| progress.samples)
                .ok(),
            Some(Vec::new())
        );
    }

    #[test]
    fn ignores_a_measure_result_the_watch_sends_while_the_poll_timer_runs() {
        let mut session = polling_session();

        assert_eq!(
            session.handle(notified(&RESULT_72)).ok(),
            Some(Progress::default())
        );
    }

    #[test]
    fn sends_stop_when_the_watch_is_not_worn() {
        let mut session = measuring_session();

        assert_eq!(
            session
                .handle(notified(&NOT_WORN))
                .map(|progress| progress.requests)
                .ok(),
            Some(vec![write(&STOP_HEART_RATE_MEASURE)])
        );
    }

    #[test]
    fn fails_as_not_worn_once_the_watch_answers_the_stop() {
        let mut session = measuring_session();
        session
            .handle(notified(&NOT_WORN))
            .expect("the stop goes out");

        assert_eq!(
            creek_error(session.handle(notified(&STOPPED))),
            Some(Error::NotWorn)
        );
    }

    #[test]
    fn fails_a_measurement_the_watch_could_not_take_once_it_answers_the_stop() {
        let mut session = measuring_session();
        session
            .handle(notified(&MEASUREMENT_FAILED))
            .expect("the stop goes out");

        assert_eq!(
            creek_error(session.handle(notified(&STOPPED))),
            Some(Error::MeasurementFailed)
        );
    }

    #[test]
    fn sends_stop_once_stopped_while_measuring() {
        let mut session = measuring_session();

        assert_eq!(
            session.stop().map(|progress| progress.requests).ok(),
            Some(vec![write(&STOP_HEART_RATE_MEASURE)])
        );
    }

    #[test]
    fn stays_open_until_the_watch_answers_the_stop() {
        let mut session = polling_session();

        assert_eq!(
            session.stop().map(|progress| progress.finished).ok(),
            Some(false)
        );
    }

    #[test]
    fn finishes_once_the_watch_answers_the_stop() {
        let mut session = polling_session();
        session.stop().expect("the stop goes out");

        assert_eq!(
            session
                .handle(notified(&STOPPED))
                .map(|progress| progress.finished)
                .ok(),
            Some(true)
        );
    }

    #[test]
    fn ignores_the_poll_timer_once_stopped() {
        let mut session = polling_session();
        session.stop().expect("the stop goes out");

        assert_eq!(
            session.handle(poll_timer_fired()).ok(),
            Some(Progress::default())
        );
    }

    #[test]
    fn finishes_at_once_when_stopped_before_measuring() {
        let mut session = live_session(LiveMeasurement::HeartRate).expect("heart rate streams");

        assert_eq!(
            session.stop().map(|progress| progress.finished).ok(),
            Some(true)
        );
    }

    #[test]
    fn refuses_a_live_measurement_creek_cannot_stream() {
        assert_eq!(
            live_session(LiveMeasurement::OxygenSaturation).err(),
            Some(UnsupportedMeasurement(LiveMeasurement::OxygenSaturation))
        );
    }
}
