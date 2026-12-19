import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { playSound, resetSoundEngineForTests, setSoundEnabled } from "./sound";

function createMockAudioContext() {
  const createdOscillators: { start: ReturnType<typeof vi.fn>; stop: ReturnType<typeof vi.fn> }[] =
    [];
  const mockParam = () => ({
    value: 0,
    setValueAtTime: vi.fn(),
    linearRampToValueAtTime: vi.fn(),
    exponentialRampToValueAtTime: vi.fn(),
  });
  const mockNode = () => ({ connect: vi.fn() });

  class MockAudioContext {
    state = "running";
    currentTime = 0;
    sampleRate = 44100;
    destination = mockNode();
    resume = vi.fn().mockResolvedValue(undefined);
    suspend = vi.fn().mockResolvedValue(undefined);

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

  return { MockAudioContext, createdOscillators };
}

beforeEach(() => {
  resetSoundEngineForTests();
});

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  resetSoundEngineForTests();
});

describe("playSound", () => {
  it("stays silent when disabled unless forced", () => {
    const { MockAudioContext, createdOscillators } = createMockAudioContext();
    vi.stubGlobal("AudioContext", MockAudioContext);
    vi.spyOn(performance, "now").mockReturnValue(1000);

    setSoundEnabled(false);
    playSound("copy.confirm");
    expect(createdOscillators).toHaveLength(0);

    playSound("toggle.on", { force: true });
    expect(createdOscillators.length).toBeGreaterThan(0);
  });

  it("throttles rapid repeats of the same sound within its cooldown window", () => {
    const { MockAudioContext, createdOscillators } = createMockAudioContext();
    vi.stubGlobal("AudioContext", MockAudioContext);
    const now = vi.spyOn(performance, "now");

    now.mockReturnValue(1000);
    playSound("segment.tick", { index: 0 });
    const countAfterFirst = createdOscillators.length;
    expect(countAfterFirst).toBeGreaterThan(0);

    now.mockReturnValue(1010);
    playSound("segment.tick", { index: 1 });
    expect(createdOscillators.length).toBe(countAfterFirst);

    now.mockReturnValue(1060);
    playSound("segment.tick", { index: 2 });
    expect(createdOscillators.length).toBeGreaterThan(countAfterFirst);
  });
});
