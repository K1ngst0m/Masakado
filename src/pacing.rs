use mido::pacing::prebuffer_surplus as spare_time;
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
            self.deck_play && self.prefs.interpolation,
        );
    }

    // IV advances dialogue while FFWD is held but still plays scripted
    // waits and video on the guest clock. Run all guest ticks at twice
    // the rate and present once per pair to stay within a 60 Hz FIFO.
    pub fn fast_forward(&mut self, active: bool) -> Result<()> {
        if self.fast == active {
            return Ok(());
        }
        self.fast = active;
        self.fast_draw = false;
        self.cadence.pending = 0;
        self.cadence.recovery = Duration::ZERO;
        self.playback.suspend();
        if let Some(stream) = &self.audio {
            stream.pause()?;
            stream.clear()?;
            set_frequency(stream, if active { 2. } else { 1. })?;
        }
        self.deadline = Instant::now();
        Ok(())
    }

    pub fn request_sample(&mut self, gpu: &mut zakuro_gpu::Gpu) {
        if self.fast {
            gpu.display_phase(None, Some(false));
            return;
        }
        let paced = self.cadence.period.is_some();
        let request =
            (!paced || self.cadence.pending == 0).then(|| paced && self.cadence.request());
        let phase = self.cadence.sample_phase();
        gpu.display_phase(phase, request);
    }

    pub fn midpoint(&self) -> bool {
        self.cadence.budget.midpoint()
    }

    pub fn sample_due(&self) -> bool {
        !self.fast && self.cadence.pending != 0 && self.cadence.period.is_some()
    }

    pub fn push_audio(&mut self, samples: &[[i16; 2]]) -> Result<()> {
        self.playback.available = -1;
        let Some(stream) = &self.audio else {
            return Ok(());
        };
        if samples.is_empty() {
            return Ok(());
        }
        // Keep the reserve and drift controller in units of wall time.
        let speed = if self.fast { 2 } else { 1 };
        let queued = stream.queued_bytes()? as usize / STEREO_BYTES / speed;
        self.playback.low = self.playback.playing && queued < PREBUFFER / 2;
        self.playback.reserve = self
            .playback
            .playing
            .then(|| Duration::from_secs_f64(queued as f64 / AUDIO_SAMPLE_RATE as f64));
        // The resampler retains a handful of input samples even when the
        // device has run out of playable output.
        if self.stages.is_some() || (self.playback.playing && queued < PREBUFFER) {
            self.playback.available = stream.available_bytes()?;
        }
        if self.playback.playing && queued < PREBUFFER && self.playback.available == 0 {
            self.playback.starved += 1;
            log::debug!("Playback starved after {} pictures", self.presented);
            stream.pause()?;
            self.playback.playing = false;
        }
        if self.playback.playing {
            let ratio = self.playback.ratio(queued);
            self.playback.ratio_ppm = ((ratio - 1.) * 1e6).round() as i32;
            set_frequency(stream, ratio * speed as f32)?;
        }
        if queued < MAX_BUFFER {
            stream.put_data_i16(samples.as_flattened())?;
        } else {
            self.playback.discarded += samples.len() as u64;
        }
        if !self.playback.playing && queued + samples.len() / speed >= self.playback.target() {
            stream.resume()?;
            self.playback.playing = true;
        }
        Ok(())
    }

    pub fn draw_frame(&mut self, started: Instant, required: bool) -> bool {
        self.playback.measured = (0, 0);
        if self.fast {
            self.fast_draw = !self.fast_draw;
            let draw = self.fast_draw || required;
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
        if !self.fast && self.cadence.scanout.target_us > 0 {
            // SAFETY: SDL updates the renderer property on this same thread.
            let lag = unsafe {
                sdl3::sys::properties::SDL_GetNumberProperty(
                    sdl3::sys::render::SDL_GetRendererProperties(self.canvas.raw()),
                    c"dagda.present_us".as_ptr(),
                    0,
                )
            };
            let mut aligned = self.deadline;
            self.cadence
                .scanout
                .align(&mut aligned, lag, self.presented < 24);
            // Negative corrections refill the queue. Positive ones cost
            // audio even if SDL_RenderPresent itself returns immediately.
            if aligned <= self.deadline
                || self.presented < 24
                || aligned - self.deadline <= spare_time(self.playback.reserve)
            {
                self.deadline = aligned;
            }
        }
        if let Some(started) = self.playback.started.take() {
            let done = Instant::now();
            if self.fifo && !self.fast {
                // A one-off wait on a GPU fence can also happen before
                // SDL_RenderPresent. Avoid building permanent FIFO latency
                // after either kind of stall. Keep overload on its clock.
                let since = if self.playback.work < STEP * 19 / 20 {
                    started.max(self.deadline)
                } else {
                    submit
                };
                let due = self.deadline;
                self.deadline = after_present(due, since, done, spare_time(self.playback.reserve));
                if done.saturating_duration_since(since) >= STEP * 2 {
                    self.cadence.recovery = done
                        .saturating_duration_since(self.deadline + STEP / 2)
                        .min(STEP * 2);
                }
            }
            let work = ready.duration_since(started);
            self.playback.last_present = Some(done);
            self.playback.measured = (work.as_micros(), done.duration_since(submit).as_micros());
            self.work_time += work;
            self.present_time += done.duration_since(submit);
            if !self.fast {
                self.playback.observe(work + done.duration_since(submit));
                self.playback.prepare(work);
            }
        }
        self.presented += 1;
    }
    pub fn pace(&mut self, transition: bool, guest_work: Option<Duration>) {
        if self.fast {
            if !self.unpaced {
                let now = Instant::now();
                self.deadline = (self.deadline + STEP / 2).max(now - STEP);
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
