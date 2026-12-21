import { afterEach, describe, expect, it, vi } from "vitest";
import { createSoundEngine } from "./index";

function createMockAudioContext(initialState: AudioContextState = "running") {
  const createdOscillators: { start: ReturnType<typeof vi.fn>; stop: ReturnType<typeof vi.fn> }[] =
    [];
  const instances: MockAudioContext[] = [];
  const mockParam = () => ({
    value: 0,
    setValueAtTime: vi.fn(),
    linearRampToValueAtTime: vi.fn(),
    exponentialRampToValueAtTime: vi.fn(),
  });
  const mockNode = () => ({ connect: vi.fn() });

  class MockAudioContext {
    state: AudioContextState = initialState;
    currentTime = 0;
    sampleRate = 44100;
    destination = mockNode();
    resume = vi.fn().mockResolvedValue(undefined);
    suspend = vi.fn().mockResolvedValue(undefined);

    constructor() {
      instances.push(this);
    }

    createGain() {
      return { ...mockNode(), gain: mockParam() };
    }
    createBiquadFilter() {
      return {
        ...mockNode(),
        type: "lowpass",
        frequency: mockParam(),
        gain: mockParam(),
        Q: mockParam(),
      };
    }
    createBuffer(_channels: number, length: number) {
      const data = new Float32Array(length);
      return { getChannelData: () => data };
    }
    createBufferSource() {
      return { ...mockNode(), buffer: null, start: vi.fn(), stop: vi.fn() };
    }
    createOscillator() {
      const osc = {
        ...mockNode(),
        type: "sine",
        frequency: mockParam(),
        start: vi.fn(),
        stop: vi.fn(),
      };
      createdOscillators.push(osc);
      return osc;
    }
  }

  return { MockAudioContext, instances, createdOscillators };
}

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe("createSoundEngine", () => {
  it("gates requireUnlocked before mutating cooldown state", () => {
    const { MockAudioContext, instances, createdOscillators } = createMockAudioContext("running");
    vi.stubGlobal("AudioContext", MockAudioContext);
    const now = vi.spyOn(performance, "now");

    const engine = createSoundEngine({ isEnabled: () => true });
    try {
      now.mockReturnValue(1000);
      engine.playSound("copy.confirm", { requireUnlocked: true });
      expect(instances).toHaveLength(0);
      expect(createdOscillators).toHaveLength(0);

      engine.playSound("copy.confirm");
      const countAfterUnlock = createdOscillators.length;
      expect(countAfterUnlock).toBeGreaterThan(0);

      const ctx = instances[0];
      if (ctx) ctx.state = "suspended";
      now.mockReturnValue(2000);
      engine.playSound("copy.confirm", { requireUnlocked: true });
      expect(createdOscillators).toHaveLength(countAfterUnlock);

      if (ctx) ctx.state = "running";
      engine.playSound("copy.confirm", { requireUnlocked: true });
      expect(createdOscillators.length).toBeGreaterThan(countAfterUnlock);
    } finally {
      engine.resetForTests();
    }
  });

  it("dispatches extra recipes and honors extraCooldowns", () => {
    const { MockAudioContext } = createMockAudioContext();
    vi.stubGlobal("AudioContext", MockAudioContext);
    const now = vi.spyOn(performance, "now");

    const extraPlayed: string[] = [];
    const engine = createSoundEngine<"custom.chime">({
      isEnabled: () => true,
      extraCooldowns: { "custom.chime": 500 },
      playExtra: (id, { t, playTone }) => {
        extraPlayed.push(id);
        playTone({ at: t, dur: 0.05, freq: 880, gain: 0.2 });
      },
    });
    try {
      now.mockReturnValue(1000);
      engine.playSound("custom.chime");
      now.mockReturnValue(1200);
      engine.playSound("custom.chime");
      now.mockReturnValue(1600);
      engine.playSound("custom.chime");
      expect(extraPlayed).toEqual(["custom.chime", "custom.chime"]);
    } finally {
      engine.resetForTests();
    }
  });
});
