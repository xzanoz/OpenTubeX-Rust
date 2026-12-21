//! Port of the `poll`/`stopCasting` state machine in
//! `src/renderer/components/WatchChromecast/WatchChromecast.vue` (tested by
//! `tests/unit/cast-stop-poll.test.mjs`).
//!
//! The caller (Vue component) owns the cast API promises, the poll timer,
//! and the local player: it starts a status request when [`CastStopPoll::
//! begin_poll`] returns a session id, feeds the settled result back, and
//! performs the returned [`CastEffect`]s. An intentional stop makes any
//! in-flight poll outcome stale, whether it settles during or after the
//! stop completes, and repeated stops join the one already in flight.

/// Playback status reported by the cast device. Fields the device may omit
/// stay `None` so merges keep the previous value, like the JS object spread.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CastStatus {
    pub connected: bool,
    pub current_time: Option<f64>,
    pub paused: bool,
    pub ended: bool,
    pub error: Option<String>,
    pub error_code: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum CastEffect {
    /// `emit('playback-state', status)`.
    EmitPlaybackState(CastStatus),
    /// `emit('ended')` after an ended status stopped the session.
    EmitEnded,
    /// `releaseLocalPlayer(time, resume)`.
    ReleaseLocalPlayer { time: f64, resume: bool },
    /// `reportError(error)`; the code defaults to `CAST_DISCONNECTED`.
    ReportError { message: String, code: String },
    /// Arm the 1s poll timer again.
    SchedulePoll,
    /// The caller must call `cast.stop(id)` and feed the outcome to
    /// [`CastStopPoll::complete_stop`].
    RequestStop { id: String },
}

struct PendingStop {
    previous: CastStatus,
    resume: bool,
    /// The stop was started by an `ended` poll result.
    ended: bool,
    /// A failed poll reports its error once the stop settles.
    poll_error: Option<String>,
}

pub struct CastStopPoll {
    cast_id: Option<String>,
    status: CastStatus,
    disposed: bool,
    pending_stop: Option<PendingStop>,
}

impl CastStopPoll {
    pub fn new(cast_id: Option<String>, status: CastStatus) -> Self {
        Self {
            cast_id,
            status,
            disposed: false,
            pending_stop: None,
        }
    }

    pub fn cast_id(&self) -> Option<&str> {
        self.cast_id.as_deref()
    }

    pub fn status(&self) -> &CastStatus {
        &self.status
    }

    pub fn set_disposed(&mut self, disposed: bool) {
        self.disposed = disposed;
    }

    /// Starts a poll: returns the session id to query, or `None` when there
    /// is no session, the component is disposed, or a stop is in flight.
    pub fn begin_poll(&self) -> Option<String> {
        if self.disposed || self.pending_stop.is_some() {
            return None;
        }
        self.cast_id.clone()
    }

    fn poll_is_stale(&self, id: &str) -> bool {
        self.disposed || self.cast_id.as_deref() != Some(id) || self.pending_stop.is_some()
    }

    /// A settled `cast.status(id)` request.
    pub fn poll_succeeded(&mut self, id: &str, result: CastStatus) -> Vec<CastEffect> {
        if self.poll_is_stale(id) {
            return Vec::new();
        }
        if !result.connected {
            self.cast_id = None;
            let time = result
                .current_time
                .unwrap_or_else(|| self.status.current_time.unwrap_or(0.0));
            return vec![
                CastEffect::ReleaseLocalPlayer {
                    time,
                    resume: false,
                },
                CastEffect::ReportError {
                    message: result
                        .error
                        .unwrap_or_else(|| "Cast device disconnected".to_string()),
                    code: result
                        .error_code
                        .unwrap_or_else(|| "CAST_DISCONNECTED".to_string()),
                },
            ];
        }
        self.status = result;
        let mut effects = vec![CastEffect::EmitPlaybackState(self.status.clone())];
        if self.status.ended {
            if let Some(stop) = self.begin_stop_inner(false, true, None) {
                effects.push(stop);
            }
            return effects;
        }
        if self.cast_id.is_some() && !self.disposed {
            effects.push(CastEffect::SchedulePoll);
        }
        effects
    }

    /// A rejected `cast.status(id)` request: stop the remote session and
    /// release local controls, then report the error once the stop settles.
    pub fn poll_failed(&mut self, id: &str, error: String) -> Vec<CastEffect> {
        if self.poll_is_stale(id) {
            return Vec::new();
        }
        match self.begin_stop_inner(false, false, Some(error)) {
            Some(stop) => vec![stop],
            None => Vec::new(),
        }
    }

    /// `stopCasting(resume)`: `None` when a stop is already in flight (the
    /// caller joins it) or there is no session. The caller clears its poll
    /// timer when this returns a request.
    pub fn begin_stop(&mut self, resume: bool) -> Option<CastEffect> {
        self.begin_stop_inner(resume, false, None)
    }

    fn begin_stop_inner(
        &mut self,
        resume: bool,
        ended: bool,
        poll_error: Option<String>,
    ) -> Option<CastEffect> {
        if self.pending_stop.is_some() {
            return None;
        }
        let id = self.cast_id.clone()?;
        self.pending_stop = Some(PendingStop {
            previous: self.status.clone(),
            resume,
            ended,
            poll_error,
        });
        Some(CastEffect::RequestStop { id })
    }

    /// The settled `cast.stop(id)` request. `None` is a rejected stop: the
    /// previous status stands, and the session is still released (the JS
    /// `finally` block). A successful result merges over the status from
    /// before the stop.
    pub fn complete_stop(&mut self, result: Option<CastStatus>) -> Vec<CastEffect> {
        let Some(pending) = self.pending_stop.take() else {
            return Vec::new();
        };
        let mut effects = Vec::new();
        if let Some(result) = result {
            self.status = CastStatus {
                connected: result.connected,
                current_time: result.current_time.or(pending.previous.current_time),
                paused: result.paused,
                ended: result.ended,
                error: result.error.or(pending.previous.error.clone()),
                error_code: result.error_code.or(pending.previous.error_code.clone()),
            };
            if !self.disposed {
                effects.push(CastEffect::EmitPlaybackState(self.status.clone()));
            }
        }
        self.cast_id = None;
        effects.push(CastEffect::ReleaseLocalPlayer {
            time: self.status.current_time.unwrap_or(0.0),
            resume: pending.resume && !self.status.paused && !pending.previous.ended,
        });
        if pending.ended && !self.disposed {
            effects.push(CastEffect::EmitEnded);
        }
        if let Some(message) = pending.poll_error {
            effects.push(CastEffect::ReportError {
                message,
                code: "CAST_POLL_FAILED".to_string(),
            });
        }
        effects
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(connected: bool, current_time: f64, paused: bool) -> CastStatus {
        CastStatus {
            connected,
            current_time: Some(current_time),
            paused,
            ..Default::default()
        }
    }

    fn player() -> CastStopPoll {
        CastStopPoll::new(Some("session".to_string()), status(true, 18.0, false))
    }

    // The JS test matrix: an intentional stop ignores a disconnect,
    // rejection, or stale playback outcome, whether it settles after the
    // stop completes or while the stop is still in flight.
    #[test]
    fn intentional_stop_ignores_poll_outcomes_during_and_after_stop() {
        for outcome in ["disconnect", "rejection", "stale playback"] {
            for after_stop in [false, true] {
                let mut cast = player();
                let id = cast.begin_poll().expect("poll starts");
                let stop = cast.begin_stop(true);
                assert_eq!(
                    stop,
                    Some(CastEffect::RequestStop {
                        id: "session".to_string()
                    }),
                    "{outcome} after_stop={after_stop}"
                );
                // A repeated stop joins the in-flight one: still one stop.
                assert_eq!(cast.begin_stop(true), None);

                let mut effects = Vec::new();
                if after_stop {
                    effects.extend(cast.complete_stop(Some(status(false, 19.0, false))));
                }
                let poll_effects = if outcome == "rejection" {
                    cast.poll_failed(&id, "Sender closed".to_string())
                } else {
                    cast.poll_succeeded(&id, status(outcome != "disconnect", 1.0, true))
                };
                assert_eq!(poll_effects, [], "{outcome} after_stop={after_stop}");
                if !after_stop {
                    assert_eq!(cast.cast_id(), Some("session"));
                    assert_eq!(cast.status().current_time, Some(18.0));
                    effects.extend(cast.complete_stop(Some(status(false, 19.0, false))));
                }

                assert_eq!(cast.cast_id(), None);
                assert_eq!(cast.status().current_time, Some(19.0));
                assert_eq!(
                    effects,
                    [
                        CastEffect::EmitPlaybackState(status(false, 19.0, false)),
                        CastEffect::ReleaseLocalPlayer {
                            time: 19.0,
                            resume: true
                        },
                    ],
                    "{outcome} after_stop={after_stop}"
                );
            }
        }
    }

    #[test]
    fn connected_poll_updates_status_and_reschedules() {
        let mut cast = player();
        let id = cast.begin_poll().unwrap();
        let effects = cast.poll_succeeded(&id, status(true, 20.0, false));
        assert_eq!(
            effects,
            [
                CastEffect::EmitPlaybackState(status(true, 20.0, false)),
                CastEffect::SchedulePoll,
            ]
        );
    }

    #[test]
    fn disconnected_poll_releases_and_reports_without_resuming() {
        let mut cast = player();
        let id = cast.begin_poll().unwrap();
        let effects = cast.poll_succeeded(&id, status(false, 21.0, false));
        assert_eq!(cast.cast_id(), None);
        assert_eq!(
            effects,
            [
                CastEffect::ReleaseLocalPlayer {
                    time: 21.0,
                    resume: false
                },
                CastEffect::ReportError {
                    message: "Cast device disconnected".to_string(),
                    code: "CAST_DISCONNECTED".to_string(),
                },
            ]
        );
    }

    #[test]
    fn failed_poll_stops_the_session_then_reports_the_error() {
        let mut cast = player();
        let id = cast.begin_poll().unwrap();
        assert_eq!(
            cast.poll_failed(&id, "Sender closed".to_string()),
            [CastEffect::RequestStop {
                id: "session".to_string()
            }]
        );
        let effects = cast.complete_stop(Some(status(false, 22.0, true)));
        assert_eq!(
            effects,
            [
                CastEffect::EmitPlaybackState(status(false, 22.0, true)),
                CastEffect::ReleaseLocalPlayer {
                    time: 22.0,
                    resume: false
                },
                CastEffect::ReportError {
                    message: "Sender closed".to_string(),
                    code: "CAST_POLL_FAILED".to_string(),
                },
            ]
        );
    }

    #[test]
    fn ended_poll_stops_without_resuming_and_emits_ended() {
        let mut cast = player();
        let id = cast.begin_poll().unwrap();
        let mut ended = status(true, 30.0, true);
        ended.ended = true;
        let effects = cast.poll_succeeded(&id, ended.clone());
        assert_eq!(
            effects,
            [
                CastEffect::EmitPlaybackState(ended),
                CastEffect::RequestStop {
                    id: "session".to_string()
                },
            ]
        );
        let effects = cast.complete_stop(Some(status(false, 30.0, true)));
        assert!(effects.contains(&CastEffect::EmitEnded));
        assert!(effects.contains(&CastEffect::ReleaseLocalPlayer {
            time: 30.0,
            resume: false
        }));
    }

    #[test]
    fn failed_stop_still_releases_the_session() {
        let mut cast = player();
        assert!(cast.begin_stop(true).is_some());
        let effects = cast.complete_stop(None);
        assert_eq!(cast.cast_id(), None);
        assert_eq!(
            effects,
            [CastEffect::ReleaseLocalPlayer {
                time: 18.0,
                resume: true
            }]
        );
    }

    #[test]
    fn disposed_or_sessionless_component_never_polls_or_stops() {
        let mut cast = player();
        cast.set_disposed(true);
        assert_eq!(cast.begin_poll(), None);

        let mut cast = CastStopPoll::new(None, CastStatus::default());
        assert_eq!(cast.begin_poll(), None);
        assert_eq!(cast.begin_stop(true), None);
    }
}
