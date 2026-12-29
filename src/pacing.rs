use mido::pacing::prebuffer_surplus as spare_time;
#[derive(Default)]
struct Boost {
    active: bool,
    down: bool,
    trigger: bool,
}
impl Boost {
    fn sample(&mut self, key: bool, rt: f32, enabled: bool, toggle: bool) {
        self.trigger = rt > if self.trigger { 0.4 } else { 0.6 };
        let down = key || self.trigger;
        if !enabled {
            self.active = false;
        } else if toggle {
            self.active ^= down && !self.down;
        } else {
            self.active = down;
        }
        self.down = down;
    }
}
#[test]
fn boost_is_edge_triggered_and_cleared_on_focus_loss() {
    let mut state = Boost::default();
    for (key, rt, enabled, active) in [
        (true, 0., true, true),
        (true, 0., true, true),
        (false, 0., true, true),
        (false, 0.8, true, false),
        (false, 0.5, true, false),
        (false, 0., true, false),
        (false, 0.8, true, true),
        (false, 0.8, false, false),
        (false, 0.8, true, false),
    ] {
        state.sample(key, rt, enabled, true);
        assert_eq!(state.active, active);
    }
    state.sample(true, 0., true, false);
    assert!(state.active);
    state.sample(false, 0., true, false);
    assert!(!state.active);
}
impl Desktop {
    pub fn configure_pacing(&mut self, unpaced: bool) {
        self.unpaced = unpaced;
        if self.shared.is_none() {
            return;
        }
        self.cadence = configure(
            &mut self.canvas,
            self._sdl.video().map_or("", |v| v.current_video_driver()),
            &mut self.fifo,
            unpaced,
        );
        self.cadence.sampling(
            crate::developer_env("SAMPLING").as_deref(),
            self.ramp_play && self.prefs.interpolation,
        );
    }

    // The original FFWD action retains its 2x clock. A separate host key
    // accelerates every guest tick without sending a button to the game.
    pub fn update_rate(&mut self, live: bool, dialogue: bool) -> Result<()> {
        let rate = if live && self.boost.active {
            self.prefs.speed_tenths
        } else if dialogue {
            20
        } else {
            10
        };
        self.fast_forward(rate)
    }
    pub fn fast_forward(&mut self, rate: u8) -> Result<()> {
        if self.rate == rate {
            return Ok(());
        }
        self.rate = rate;
        self.fast_phase = 0;
        self.cadence.pending = 0;
        self.cadence.recovery = Duration::ZERO;
        self.playback.suspend();
        if let Some(stream) = &self.audio {
            stream.pause()?;
            stream.clear()?;
            set_frequency(stream, rate as f32 / 10.)?;
        }
        self.deadline = Instant::now();
        Ok(())
    }

    pub fn request_sample(&mut self, gpu: &mut zakuro_gpu::Gpu) {
        self.cadence.request_sample(gpu, self.rate > 10);
    }

    pub fn midpoint(&self) -> bool {
        self.cadence.budget.midpoint()
    }

    pub fn sample_due(&self) -> bool {
        self.rate == 10 && self.cadence.pending != 0 && self.cadence.period.is_some()
    }

    pub fn push_audio(&mut self, samples: &[[i16; 2]]) -> Result<()> {
        self.playback.available = -1;
        let Some(stream) = &self.audio else {
            return Ok(());
        };
        let speed = self.rate as f32 / 10.;
        self.playback
            .push_audio(stream, samples, speed, 0, self.stages.is_some())?;
        Ok(())
    }

    pub fn draw_frame(&mut self, started: Instant, required: bool) -> bool {
        self.playback.measured = (0, 0);
        if self.rate > 10 {
            let draw = mido::pacing::fast_picture(&mut self.fast_phase, self.rate) || required;
            self.playback.started = draw.then_some(started);
            return draw;
        }
        let late = started.saturating_duration_since(self.deadline - self.playback.lead);
        let draw = self
            .playback
            .draw(late, self.unpaced || required || self.presented == 0);
        if draw {
            self.playback.started = Some(started)
        }
        draw
    }
    fn present(&mut self) {
        // Phase the submit, not just the start of each emulated VBlank.
        // The real and intermediate pictures have very different costs.
        let ready = Instant::now();
        if self.presented == 0 {
            self.deadline = ready;
        }
        if !self.unpaced && ready < self.deadline {
            std::thread::sleep(self.deadline - ready);
        }
        if !self.unpaced && ready > self.deadline + STEP {
            self.late += 1;
        }
        let submit = Instant::now();
        self.canvas.present();
        #[cfg(target_os = "linux")]
        if self.rate == 10 {
            self.cadence.align_submit(
                &self.canvas,
                &mut self.deadline,
                self.presented < 24,
                spare_time(self.playback.reserve),
            );
        }
        let done = Instant::now();
        self.playback.record_present(ready, submit, done);
        if let Some(started) = self.playback.started.take() {
            if self.fifo && self.rate == 10 {
                self.deadline = self.cadence.fifo_deadline(
                    &self.playback,
                    self.deadline,
                    started,
                    submit,
                    done,
                );
            }
            let work = ready.duration_since(started);
            self.work_time += work;
            self.present_time += done.duration_since(submit);
            if self.rate == 10 {
                self.playback.observe(work + done.duration_since(submit));
                self.playback.prepare(work);
            }
        }
        self.presented += 1;
    }
    pub fn pace(&mut self, transition: bool, guest_work: Option<Duration>) {
        if self.rate > 10 {
            if !self.unpaced {
                let now = Instant::now();
                self.deadline = (self.deadline + STEP * 10 / u32::from(self.rate)).max(now - STEP);
                if now < self.deadline {
                    std::thread::sleep(self.deadline - now);
                }
            }
            return;
        }
        // A skipped submission still ran the guest GPU. Ignoring that
        // work would mask overload on a run of alternating skipped ticks.
        if let (Some(_), Some(guest)) = (self.cadence.period, guest_work) {
            let measured = Duration::from_micros(self.playback.measured.0 as u64);
            self.cadence.budget.observe(measured.max(guest));
        } else {
            self.cadence.budget.discard_pair();
        }
        // The first visible picture after a load often needs a new set
        // of textures and a full overlay upload. Allow a tick of work
        // through that transition, then return to the measured lead.
        if transition && self.fifo {
            self.playback.lead = STEP;
        }
        if self.unpaced {
            return;
        }
        let step = self.cadence.advance() + self.cadence.recover(spare_time(self.playback.reserve));
        self.deadline += step;
        let now = Instant::now();
        if now.saturating_duration_since(self.deadline) > step * 3 {
            self.cadence.recovery = Duration::ZERO;
            self.deadline = now
        } else {
            let lead = if self.playback.navigating > 0 {
                self.playback.navigating -= 1;
                STEP
            } else {
                self.playback.lead
            };
            let poll = self.deadline - lead;
            if now < poll {
                std::thread::sleep(poll - now);
            }
        }
    }
    pub fn audio_timing(&self) -> (i32, i32) {
        (self.playback.available, self.playback.ratio_ppm)
    }
    pub fn timing(&self) -> (u128, u128, u128, u64, u64) {
        let p = &self.playback;
        (
            p.measured.0,
            p.measured.1,
            p.reserve.unwrap_or_default().as_millis(),
            p.starved,
            p.skipped,
        )
    }
    pub fn summary(&self) {
        let p = &self.playback;
        let ms = 1000. / self.presented.max(1) as f64;
        println!("presented={} starved={} late={} shared_frames={} host_composed={} sdl_uploads={} skipped={} dropped_samples={} avg_work_ms={:.3} avg_present_ms={:.3}",
        self.presented,p.starved,self.late,self.direct,self.host_copy,self.presented-self.direct-self.host_copy,p.skipped,p.discarded,self.work_time.as_secs_f64()*ms,self.present_time.as_secs_f64()*ms);
    }
}
#[cfg(test)]
mod clock_tests {
    use super::*;

    #[test]
    fn queue_recovery_is_bounded_by_time_and_audio() {
        let mut cadence = Cadence::new(60.);
        cadence.recovery = STEP;
        assert_eq!(cadence.recover(spare_time(Some(STEP * 2))), Duration::ZERO);
        let mut recovered = Duration::ZERO;
        for _ in 0..100 {
            let amount = cadence.recover(spare_time(Some(STEP * 5)));
            assert!(amount <= Duration::from_micros(250));
            recovered += amount;
        }
        assert_eq!(recovered, STEP);
        assert_eq!(cadence.recovery, Duration::ZERO);
    }

    #[test]
    fn repeated_present_stalls_preserve_the_next_audio_callback() {
        let due = Instant::now();
        let target = Duration::from_secs_f64(PREBUFFER as f64 / AUDIO_SAMPLE_RATE as f64);
        let mut cadence = Cadence::new(60.);
        cadence.recovery = STEP;
        // A callback can leave a short reserve even if the previous
        // frame had a full queue. Neither correction may spend it.
        for ms in [22, 36, 33, 39, 43, 56, 26, 60] {
            let reserve = Some(Duration::from_millis(ms));
            assert_eq!(cadence.recover(spare_time(reserve)), Duration::ZERO);
            assert_eq!(
                after_present(due, due, due + STEP * 3, spare_time(reserve)),
                due
            );
        }
        let surplus = Duration::from_micros(110);
        assert_eq!(cadence.recover(spare_time(Some(target + surplus))), surplus);
        assert_eq!(cadence.recovery, STEP - surplus);
    }
    #[test]
    fn fifo_stall_does_not_build_a_queue_of_late_input() {
        let due = Instant::now();
        let late = due + STEP * 3;
        assert_eq!(after_present(due, late, late + STEP, spare_time(None)), due);
        assert_eq!(after_present(due, due, due + STEP, spare_time(None)), due);
        assert_eq!(after_present(due, due, late, spare_time(None)) + STEP, late);
        assert_eq!(
            after_present(due, due, late, spare_time(Some(STEP * 3))),
            due
        );
        assert_eq!(
            after_present(due, due, late, spare_time(Some(STEP * 5))),
            due + STEP * 5 - Duration::from_secs_f64(PREBUFFER as f64 / AUDIO_SAMPLE_RATE as f64)
        );
        assert_eq!(after_present(due, due, late, spare_time(Some(STEP))), due);
    }
}
