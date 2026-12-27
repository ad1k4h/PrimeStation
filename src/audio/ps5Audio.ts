/**
 * Procedural PrimeStation 2026 acoustic synthesizer (Web Audio API).
 * Supports independent toggles for UI Menu Sound Effects, Boot Intro Audio,
 * and Home Ambient Soundscape with zero latency.
 */
class PrimeAudioEngine {
  private ctx: AudioContext | null = null;
  private sfxEnabled = true;
  private bootSoundEnabled = true;
  private sfxVolume = 0.85;
  private ambientEnabled = true;
  private ambientVolume = 0.25;
  private ambientNodes: {
    gain: GainNode;
    oscs: OscillatorNode[];
    lfo: OscillatorNode;
  } | null = null;
  private ambientSuspended = false;

  private ensureContext(): AudioContext | null {
    if (typeof window === "undefined") return null;
    if (!this.ctx) {
      const AudioCtx =
        window.AudioContext ||
        (window as unknown as { webkitAudioContext?: typeof AudioContext })
          .webkitAudioContext;
      if (!AudioCtx) return null;
      this.ctx = new AudioCtx();
    }
    if (this.ctx.state === "suspended") {
      void this.ctx.resume();
    }
    return this.ctx;
  }

  public configure(
    sfxEnabled: boolean,
    sfxVol: number,
    ambientEnabled: boolean,
    ambientVol: number,
    bootSoundEnabled = true,
  ) {
    this.sfxEnabled = sfxEnabled;
    this.bootSoundEnabled = bootSoundEnabled;
    this.sfxVolume = Math.max(0, Math.min(1, sfxVol));
    this.ambientEnabled = ambientEnabled;
    this.ambientVolume = Math.max(0, Math.min(1, ambientVol));
    this.syncAmbient();
  }

  public setAmbientSuspended(suspended: boolean) {
    this.ambientSuspended = suspended;
    this.syncAmbient();
  }

  public startAmbientIfReady() {
    this.syncAmbient();
  }

  private syncAmbient() {
    const shouldPlay = this.ambientEnabled && !this.ambientSuspended && this.ambientVolume > 0.01;
    if (!shouldPlay) {
      if (this.ambientNodes && this.ctx) {
        const now = this.ctx.currentTime;
        this.ambientNodes.gain.gain.setTargetAtTime(0.0001, now, 0.35);
      }
      return;
    }

    const ctx = this.ensureContext();
    if (!ctx) return;

    if (!this.ambientNodes) {
      const masterGain = ctx.createGain();
      masterGain.gain.setValueAtTime(0.0001, ctx.currentTime);

      const filter = ctx.createBiquadFilter();
      filter.type = "lowpass";
      filter.frequency.setValueAtTime(340, ctx.currentTime);
      filter.Q.setValueAtTime(1.2, ctx.currentTime);

      const freqs = [65.41, 98.0, 146.83, 246.94];
      const oscs = freqs.map((f, idx) => {
        const osc = ctx.createOscillator();
        const oscGain = ctx.createGain();
        osc.type = idx % 2 === 0 ? "sine" : "triangle";
        osc.frequency.setValueAtTime(f, ctx.currentTime);
        osc.detune.setValueAtTime((idx - 1.5) * 4.5, ctx.currentTime);
        oscGain.gain.setValueAtTime(idx === 0 ? 0.28 : 0.14 / idx, ctx.currentTime);
        osc.connect(oscGain);
        oscGain.connect(filter);
        osc.start();
        return osc;
      });

      const lfo = ctx.createOscillator();
      const lfoGain = ctx.createGain();
      lfo.type = "sine";
      lfo.frequency.setValueAtTime(0.09, ctx.currentTime);
      lfoGain.gain.setValueAtTime(140, ctx.currentTime);
      lfo.connect(lfoGain);
      lfoGain.connect(filter.frequency);
      lfo.start();

      filter.connect(masterGain);
      masterGain.connect(ctx.destination);

      this.ambientNodes = { gain: masterGain, oscs, lfo };
    }

    this.ambientNodes.gain.gain.setTargetAtTime(
      this.ambientVolume * 0.14,
      ctx.currentTime,
      0.8,
    );
  }

  /**
   * 2026 4K Remastered Boot Intro — Act 1 ("ad1k4h Interactive Entertainment" Diamond):
   * Massive warm ascending cathedral chord swell with rich sub-bass & sweeping golden harmonics.
   */
  public playStartupAct1() {
    if (!this.bootSoundEnabled || this.sfxVolume <= 0.01) return;
    const ctx = this.ensureContext();
    if (!ctx) return;
    const now = ctx.currentTime;
    const vol = Math.max(0.25, this.sfxVolume) * 0.24;

    // Deep resonant sub-bass bed (D2 + A2)
    [73.42, 110.0].forEach((f, idx) => {
      const osc = ctx.createOscillator();
      const g = ctx.createGain();
      const lp = ctx.createBiquadFilter();
      osc.type = "sawtooth";
      osc.frequency.setValueAtTime(f, now);
      lp.type = "lowpass";
      lp.frequency.setValueAtTime(180, now);
      lp.frequency.exponentialRampToValueAtTime(620, now + 1.8);
      lp.frequency.exponentialRampToValueAtTime(160, now + 4.8);

      g.gain.setValueAtTime(0.0001, now);
      g.gain.exponentialRampToValueAtTime(vol * (idx === 0 ? 0.55 : 0.35), now + 0.85);
      g.gain.exponentialRampToValueAtTime(0.0001, now + 5.1);

      osc.connect(lp);
      lp.connect(g);
      g.connect(ctx.destination);
      osc.start(now);
      osc.stop(now + 5.2);
    });

    // Iconic soaring nostalgic synth chord bloom (D3, A3, D4, F#4, A4, C#5)
    const chord = [146.83, 220.0, 293.66, 369.99, 440.0, 554.37];
    chord.forEach((freq, i) => {
      const oscA = ctx.createOscillator();
      const oscB = ctx.createOscillator();
      const filter = ctx.createBiquadFilter();
      const gain = ctx.createGain();

      oscA.type = i < 2 ? "triangle" : "sawtooth";
      oscB.type = "sine";
      const t0 = now + i * 0.14;
      oscA.frequency.setValueAtTime(freq, t0);
      oscA.detune.setValueAtTime(-6, t0);
      oscB.frequency.setValueAtTime(freq * 2, t0);
      oscB.detune.setValueAtTime(6, t0);

      filter.type = "lowpass";
      filter.Q.setValueAtTime(2.2, t0);
      filter.frequency.setValueAtTime(420, t0);
      filter.frequency.exponentialRampToValueAtTime(3400, t0 + 1.4);
      filter.frequency.exponentialRampToValueAtTime(750, t0 + 4.2);

      gain.gain.setValueAtTime(0.0001, t0);
      gain.gain.exponentialRampToValueAtTime(vol / (2.2 + i * 0.4), t0 + 0.55);
      gain.gain.exponentialRampToValueAtTime(0.0001, t0 + 4.3);

      oscA.connect(filter);
      oscB.connect(filter);
      filter.connect(gain);
      gain.connect(ctx.destination);
      oscA.start(t0);
      oscB.start(t0);
      oscA.stop(t0 + 4.4);
      oscB.stop(t0 + 4.4);
    });
  }

  /**
   * 2026 4K Remastered Boot Intro — Act 2 ("PrimeStation" Dark Monolith Stage):
   * Ethereal shimmering crystalline bell arpeggio cascading over a deep cosmic velvet tail.
   */
  public playStartupAct2() {
    if (!this.bootSoundEnabled || this.sfxVolume <= 0.01) return;
    const ctx = this.ensureContext();
    if (!ctx) return;
    const now = ctx.currentTime;
    const vol = Math.max(0.25, this.sfxVolume) * 0.22;

    // Deep cosmic velvet pad (C2 + G2 + B3)
    [65.41, 98.0, 246.94].forEach((freq, idx) => {
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = idx === 0 ? "sine" : "triangle";
      osc.frequency.setValueAtTime(freq, now);
      gain.gain.setValueAtTime(0.0001, now);
      gain.gain.exponentialRampToValueAtTime(vol * (idx === 0 ? 0.55 : 0.24), now + 0.45);
      gain.gain.exponentialRampToValueAtTime(0.0001, now + 4.4);
      osc.connect(gain);
      gain.connect(ctx.destination);
      osc.start(now);
      osc.stop(now + 4.5);
    });

    // Shimmering retro-modern crystal bell cascade
    const bells = [1567.98, 1318.51, 1046.5, 1174.66, 987.77, 1567.98, 2093.0];
    bells.forEach((freq, i) => {
      const t0 = now + 0.12 + i * 0.22;
      const osc = ctx.createOscillator();
      const overtone = ctx.createOscillator();
      const gain = ctx.createGain();

      osc.type = "sine";
      overtone.type = "triangle";
      osc.frequency.setValueAtTime(freq, t0);
      overtone.frequency.setValueAtTime(freq * 1.5, t0);

      gain.gain.setValueAtTime(0.0001, t0);
      gain.gain.exponentialRampToValueAtTime(vol * 0.28, t0 + 0.025);
      gain.gain.exponentialRampToValueAtTime(0.0001, t0 + 1.85);

      osc.connect(gain);
      overtone.connect(gain);
      gain.connect(ctx.destination);
      osc.start(t0);
      overtone.start(t0);
      osc.stop(t0 + 1.95);
      overtone.stop(t0 + 1.95);
    });
  }

  public playStartup() {
    this.playStartupAct1();
  }

  /**
   * Volume-scaled DualSense/Controller speaker test chime (G5 -> C6) — always audible even if
   * menu clicks are disabled, so testing speaker volume over Bluetooth or Desktop gives instant feedback.
   */
  public playSpeakerTestChime(volume01: number) {
    const level = Math.max(0, Math.min(1, volume01));
    if (level <= 0.01) return;
    const ctx = this.ensureContext();
    if (!ctx) return;
    const now = ctx.currentTime;
    const peak = 0.06 + level * 0.28;
    [783.99, 1046.5].forEach((freq, i) => {
      const t0 = now + i * 0.065;
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = "sine";
      osc.frequency.setValueAtTime(freq, t0);
      gain.gain.setValueAtTime(0.0001, t0);
      gain.gain.exponentialRampToValueAtTime(peak, t0 + 0.01);
      gain.gain.exponentialRampToValueAtTime(0.0001, t0 + 0.14);
      osc.connect(gain);
      gain.connect(ctx.destination);
      osc.start(t0);
      osc.stop(t0 + 0.15);
    });
  }

  public playMove() {
    if (!this.sfxEnabled || this.sfxVolume <= 0.01) return;
    const ctx = this.ensureContext();
    if (!ctx) return;
    const now = ctx.currentTime;

    const osc = ctx.createOscillator();
    const gain = ctx.createGain();
    osc.type = "sine";
    osc.frequency.setValueAtTime(760, now);
    osc.frequency.exponentialRampToValueAtTime(1180, now + 0.032);

    gain.gain.setValueAtTime(0.0001, now);
    gain.gain.exponentialRampToValueAtTime(this.sfxVolume * 0.11, now + 0.006);
    gain.gain.exponentialRampToValueAtTime(0.0001, now + 0.048);

    osc.connect(gain);
    gain.connect(ctx.destination);
    osc.start(now);
    osc.stop(now + 0.055);
  }

  public playTab() {
    if (!this.sfxEnabled || this.sfxVolume <= 0.01) return;
    const ctx = this.ensureContext();
    if (!ctx) return;
    const now = ctx.currentTime;

    [587.33, 880].forEach((freq, i) => {
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = "sine";
      osc.frequency.setValueAtTime(freq, now + i * 0.045);

      gain.gain.setValueAtTime(0.0001, now + i * 0.045);
      gain.gain.exponentialRampToValueAtTime(this.sfxVolume * 0.1, now + i * 0.045 + 0.012);
      gain.gain.exponentialRampToValueAtTime(0.0001, now + i * 0.045 + 0.16);

      osc.connect(gain);
      gain.connect(ctx.destination);
      osc.start(now + i * 0.045);
      osc.stop(now + i * 0.045 + 0.18);
    });
  }

  public playSelect() {
    if (!this.sfxEnabled || this.sfxVolume <= 0.01) return;
    const ctx = this.ensureContext();
    if (!ctx) return;
    const now = ctx.currentTime;

    [659.25, 1318.5].forEach((freq, i) => {
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = i === 0 ? "sine" : "triangle";
      osc.frequency.setValueAtTime(freq, now + i * 0.025);
      osc.frequency.exponentialRampToValueAtTime(freq * 1.03, now + i * 0.025 + 0.14);

      gain.gain.setValueAtTime(0.0001, now + i * 0.025);
      gain.gain.exponentialRampToValueAtTime(
        this.sfxVolume * (i === 0 ? 0.15 : 0.07),
        now + i * 0.025 + 0.01,
      );
      gain.gain.exponentialRampToValueAtTime(0.0001, now + i * 0.025 + 0.22);

      osc.connect(gain);
      gain.connect(ctx.destination);
      osc.start(now + i * 0.025);
      osc.stop(now + i * 0.025 + 0.24);
    });
  }

  public playBack() {
    if (!this.sfxEnabled || this.sfxVolume <= 0.01) return;
    const ctx = this.ensureContext();
    if (!ctx) return;
    const now = ctx.currentTime;

    const osc = ctx.createOscillator();
    const gain = ctx.createGain();
    osc.type = "sine";
    osc.frequency.setValueAtTime(520, now);
    osc.frequency.exponentialRampToValueAtTime(280, now + 0.13);

    gain.gain.setValueAtTime(0.0001, now);
    gain.gain.exponentialRampToValueAtTime(this.sfxVolume * 0.13, now + 0.012);
    gain.gain.exponentialRampToValueAtTime(0.0001, now + 0.15);

    osc.connect(gain);
    gain.connect(ctx.destination);
    osc.start(now);
    osc.stop(now + 0.17);
  }

  public playLaunch() {
    if (!this.sfxEnabled || this.sfxVolume <= 0.01) return;
    const ctx = this.ensureContext();
    if (!ctx) return;
    const now = ctx.currentTime;

    const sub = ctx.createOscillator();
    const subGain = ctx.createGain();
    sub.type = "sine";
    sub.frequency.setValueAtTime(140, now);
    sub.frequency.exponentialRampToValueAtTime(48, now + 0.45);
    subGain.gain.setValueAtTime(0.0001, now);
    subGain.gain.exponentialRampToValueAtTime(this.sfxVolume * 0.26, now + 0.02);
    subGain.gain.exponentialRampToValueAtTime(0.0001, now + 0.55);
    sub.connect(subGain);
    subGain.connect(ctx.destination);
    sub.start(now);
    sub.stop(now + 0.6);

    [523.25, 783.99, 1046.5].forEach((freq, i) => {
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = "sine";
      osc.frequency.setValueAtTime(freq, now + i * 0.04);
      gain.gain.setValueAtTime(0.0001, now + i * 0.04);
      gain.gain.exponentialRampToValueAtTime(this.sfxVolume * 0.11, now + i * 0.04 + 0.03);
      gain.gain.exponentialRampToValueAtTime(0.0001, now + i * 0.04 + 0.7);
      osc.connect(gain);
      gain.connect(ctx.destination);
      osc.start(now + i * 0.04);
      osc.stop(now + i * 0.04 + 0.75);
    });
  }

  public playControlCenter(open: boolean) {
    if (!this.sfxEnabled || this.sfxVolume <= 0.01) return;
    const ctx = this.ensureContext();
    if (!ctx) return;
    const now = ctx.currentTime;

    const osc = ctx.createOscillator();
    const gain = ctx.createGain();
    osc.type = "sine";
    osc.frequency.setValueAtTime(open ? 320 : 620, now);
    osc.frequency.exponentialRampToValueAtTime(open ? 640 : 300, now + 0.16);

    gain.gain.setValueAtTime(0.0001, now);
    gain.gain.exponentialRampToValueAtTime(this.sfxVolume * 0.13, now + 0.02);
    gain.gain.exponentialRampToValueAtTime(0.0001, now + 0.2);

    osc.connect(gain);
    gain.connect(ctx.destination);
    osc.start(now);
    osc.stop(now + 0.22);
  }

  public playToast() {
    if (!this.sfxEnabled || this.sfxVolume <= 0.01) return;
    const ctx = this.ensureContext();
    if (!ctx) return;
    const now = ctx.currentTime;

    [880, 1174.66].forEach((freq, i) => {
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = "sine";
      osc.frequency.setValueAtTime(freq, now + i * 0.085);
      gain.gain.setValueAtTime(0.0001, now + i * 0.085);
      gain.gain.exponentialRampToValueAtTime(this.sfxVolume * 0.14, now + i * 0.085 + 0.012);
      gain.gain.exponentialRampToValueAtTime(0.0001, now + i * 0.085 + 0.42);
      osc.connect(gain);
      gain.connect(ctx.destination);
      osc.start(now + i * 0.085);
      osc.stop(now + i * 0.085 + 0.45);
    });
  }

  public playKey() {
    if (!this.sfxEnabled || this.sfxVolume <= 0.01) return;
    const ctx = this.ensureContext();
    if (!ctx) return;
    const now = ctx.currentTime;
    const osc = ctx.createOscillator();
    const gain = ctx.createGain();
    osc.type = "triangle";
    osc.frequency.setValueAtTime(980, now);
    osc.frequency.exponentialRampToValueAtTime(640, now + 0.025);
    gain.gain.setValueAtTime(0.0001, now);
    gain.gain.exponentialRampToValueAtTime(this.sfxVolume * 0.08, now + 0.004);
    gain.gain.exponentialRampToValueAtTime(0.0001, now + 0.032);
    osc.connect(gain);
    gain.connect(ctx.destination);
    osc.start(now);
    osc.stop(now + 0.04);
  }

  public playError() {
    if (!this.sfxEnabled || this.sfxVolume <= 0.01) return;
    const ctx = this.ensureContext();
    if (!ctx) return;
    const now = ctx.currentTime;
    const osc = ctx.createOscillator();
    const gain = ctx.createGain();
    osc.type = "triangle";
    osc.frequency.setValueAtTime(190, now);
    osc.frequency.exponentialRampToValueAtTime(115, now + 0.14);
    gain.gain.setValueAtTime(0.0001, now);
    gain.gain.exponentialRampToValueAtTime(this.sfxVolume * 0.15, now + 0.01);
    gain.gain.exponentialRampToValueAtTime(0.0001, now + 0.16);
    osc.connect(gain);
    gain.connect(ctx.destination);
    osc.start(now);
    osc.stop(now + 0.18);
  }
}

export const ps5Audio = new PrimeAudioEngine();
