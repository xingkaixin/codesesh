/* oxlint-disable shadcn/no-raw-colors -- Multi-stop SVG material gradients and miniature illustration palettes. */
import { useCallback, useEffect, useId, useRef, useState } from "react";

function prefersReducedMotion(): boolean {
  return (
    typeof window !== "undefined" &&
    typeof window.matchMedia === "function" &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches
  );
}

const SPARK_ANGLES = [-152, -121, -90, -59, -28] as const;
const COIN_EDGE_DEPTHS = [-2.1, -1.4, -0.7, 0, 0.7, 1.4, 2.1] as const;

export function ResumeSticker() {
  const id = useId();
  const gradId = `${id}-grad`;
  const shapeId = `${id}-shape`;

  return (
    <span data-tactile-sticker="resume" aria-hidden="true">
      <svg viewBox="0 0 118 82">
        <defs>
          <linearGradient id={gradId} x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor="#27272c" />
            <stop offset="100%" stopColor="#16161a" />
          </linearGradient>
          <path
            id={shapeId}
            d="M 34,12 L 84,12 A 23,23 0 0 1 91.2,56.8 C 91.4,61.2 93.6,64.2 96.2,66.2 C 90.2,65.7 84.2,63.2 79.2,58 L 34,58 A 23,23 0 0 1 34,12 Z"
          />
        </defs>
        <use
          href={`#${shapeId}`}
          fill="var(--tactile-cut)"
          stroke="var(--tactile-cut)"
          strokeWidth="9.5"
          strokeLinejoin="round"
          strokeLinecap="round"
        />
        <use href={`#${shapeId}`} fill={`url(#${gradId})`} />
        <rect
          data-tactile-resume-caret=""
          x="21.5"
          y="26.5"
          width="2.3"
          height="17"
          rx="1.15"
          fill="#ff7a45"
        />
        <text data-tactile-resume-text="" x="56" y="40" textAnchor="middle">
          <tspan fill="#ff7a45">$_</tspan>
          <tspan fill="#f3f2ef"> bash</tspan>
        </text>
        <g
          data-tactile-resume-ret=""
          fill="none"
          stroke="#8be6cf"
          strokeWidth="2"
          strokeLinecap="round"
          strokeLinejoin="round"
        >
          <path d="M 96,31 L 96,38 L 89.5,38" />
          <path d="M 92,35.3 L 89.2,38 L 92,40.7" />
        </g>
      </svg>
    </span>
  );
}

export function ReplaySticker() {
  return (
    <span data-tactile-sticker="replay" aria-hidden="true">
      <svg data-tactile-nb-backing="" viewBox="0 0 70 62">
        <g
          fill="var(--tactile-cut)"
          stroke="var(--tactile-cut)"
          strokeWidth="8"
          strokeLinejoin="round"
          strokeLinecap="round"
        >
          <rect x="6" y="6" width="58" height="50" rx="9" />
          <polygon points="32.6,54.5 37.4,54.5 37.4,60.5 35,59 32.6,60.5" />
        </g>
      </svg>
      <span data-tactile-nb-body="">
        <span data-tactile-nb-ribbon="" />
        <span data-tactile-nb-spread="">
          <span data-tactile-nb-page="left">
            <svg width="100%" height="100%" viewBox="0 0 50 86">
              <rect x="9" y="14" width="22" height="5" rx="2.5" fill="#a85f82" opacity="0.85" />
              <rect x="9" y="25" width="32" height="3.5" rx="1.75" fill="#45403b" opacity="0.7" />
              <rect x="9" y="33" width="24" height="3.5" rx="1.75" fill="#45403b" opacity="0.5" />
              <rect
                x="9"
                y="47"
                width="31"
                height="8"
                rx="3"
                fill="#e4f5f0"
                stroke="#478b7d"
                strokeWidth="1.4"
              />
              <rect x="9" y="63" width="28" height="3.5" rx="1.75" fill="#45403b" opacity="0.65" />
              <rect x="9" y="71" width="18" height="3.5" rx="1.75" fill="#45403b" opacity="0.45" />
            </svg>
          </span>
          <span data-tactile-nb-page="right">
            <svg width="100%" height="100%" viewBox="0 0 50 86">
              <rect x="7" y="13" width="22" height="6" rx="2.5" fill="#e8622e" />
              <rect x="7" y="26" width="36" height="9" rx="2.5" fill="#dcfce7" />
              <line
                x1="11"
                y1="30.5"
                x2="36"
                y2="30.5"
                stroke="#15803d"
                strokeWidth="2.4"
                strokeLinecap="round"
              />
              <rect x="7" y="39" width="36" height="9" rx="2.5" fill="#dcfce7" />
              <line
                x1="11"
                y1="43.5"
                x2="31"
                y2="43.5"
                stroke="#15803d"
                strokeWidth="2.4"
                strokeLinecap="round"
              />
              <rect x="7" y="52" width="36" height="9" rx="2.5" fill="#fee2e2" />
              <line
                x1="11"
                y1="56.5"
                x2="29"
                y2="56.5"
                stroke="#b91c1c"
                strokeWidth="2.4"
                strokeLinecap="round"
              />
              <rect x="7" y="68" width="28" height="3.5" rx="1.75" fill="#5c5b63" opacity="0.55" />
            </svg>
          </span>
          <span data-tactile-nb-leaf="">
            <span data-tactile-nb-face="front">
              <svg width="100%" height="100%" viewBox="0 0 50 86">
                <rect x="9" y="16" width="26" height="4" rx="2" fill="#5e86aa" opacity="0.85" />
                <rect
                  x="9"
                  y="29"
                  width="31"
                  height="3.5"
                  rx="1.75"
                  fill="#45403b"
                  opacity="0.65"
                />
                <rect
                  x="9"
                  y="38"
                  width="27"
                  height="3.5"
                  rx="1.75"
                  fill="#45403b"
                  opacity="0.65"
                />
                <rect
                  x="9"
                  y="51"
                  width="31"
                  height="10"
                  rx="3"
                  fill="#fdede5"
                  stroke="#e8622e"
                  strokeWidth="1.3"
                />
                <rect x="9" y="68" width="22" height="3.5" rx="1.75" fill="#45403b" opacity="0.5" />
              </svg>
            </span>
            <span data-tactile-nb-face="back">
              <svg width="100%" height="100%" viewBox="0 0 50 86">
                <rect x="9" y="15" width="31" height="7" rx="3" fill="#edeae2" />
                <rect x="11" y="17" width="6" height="3" rx="1" fill="#a85f82" />
                <rect x="19" y="17" width="8" height="3" rx="1" fill="#478b7d" />
                <rect x="29" y="17" width="9" height="3" rx="1" fill="#e8622e" />
                <rect x="9" y="31" width="30" height="3.5" rx="1.75" fill="#5c5b63" opacity="0.6" />
                <rect
                  x="9"
                  y="40"
                  width="24"
                  height="3.5"
                  rx="1.75"
                  fill="#5c5b63"
                  opacity="0.45"
                />
                <rect x="9" y="55" width="31" height="3.5" rx="1.75" fill="#5c5b63" opacity="0.6" />
                <rect
                  x="9"
                  y="64"
                  width="19"
                  height="3.5"
                  rx="1.75"
                  fill="#5c5b63"
                  opacity="0.45"
                />
              </svg>
            </span>
          </span>
          <span data-tactile-nb-spine="" />
        </span>
      </span>
    </span>
  );
}

export function QuerySticker() {
  const id = useId();
  const gradId = `${id}-grad`;
  const shapeId = `${id}-shape`;

  return (
    <span data-tactile-sticker="query" aria-hidden="true">
      <svg viewBox="0 0 116 86">
        <defs>
          <linearGradient id={gradId} x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor="#e5e3dc" />
            <stop offset="100%" stopColor="#d7d4cb" />
          </linearGradient>
          <path
            id={shapeId}
            d="M 41,14 L 71,14 A 25,25 0 0 1 71,64 L 38.5,64 C 33.8,68.6 28.4,70.7 22.8,71.2 C 25.3,69 27.1,65.9 27.4,62.2 A 25,25 0 0 1 41,14 Z"
          />
        </defs>
        <use
          href={`#${shapeId}`}
          fill="var(--tactile-cut)"
          stroke="var(--tactile-cut)"
          strokeWidth="9.5"
          strokeLinejoin="round"
          strokeLinecap="round"
        />
        <use href={`#${shapeId}`} fill={`url(#${gradId})`} />

        <g data-tactile-q-idle="">
          <circle cx="43.5" cy="38" r="7.5" fill="none" stroke="#16161a" strokeWidth="2.9" />
          <line
            x1="49"
            y1="43.5"
            x2="54.2"
            y2="48.7"
            stroke="#16161a"
            strokeWidth="2.9"
            strokeLinecap="round"
          />
          <text
            x="69"
            y="43.5"
            textAnchor="middle"
            fill="#16161a"
            fontFamily="var(--font-mono)"
            fontSize="13.5"
            fontWeight="600"
          >
            #
          </text>
        </g>

        <g data-tactile-q-hits="">
          <rect
            data-tactile-q-bar="1"
            x="36"
            y="29"
            width="26"
            height="4.8"
            rx="2.4"
            fill="#e8622e"
          />
          <rect
            data-tactile-q-bar="2"
            x="36"
            y="37.2"
            width="38"
            height="4.8"
            rx="2.4"
            fill="#16161a"
          />
          <rect
            data-tactile-q-bar="3"
            x="36"
            y="45.4"
            width="22"
            height="4.8"
            rx="2.4"
            fill="#218c77"
          />
        </g>

        <g data-tactile-q-badge="">
          <circle cx="88" cy="58" r="17" fill="var(--tactile-cut)" />
          <circle cx="88" cy="58" r="13.6" fill="#e8622e" />
          <text
            x="88"
            y="62.2"
            textAnchor="middle"
            fill="#ffffff"
            fontFamily="var(--font-mono)"
            fontSize="10.5"
            fontWeight="700"
          >
            ⌘K
          </text>
        </g>
      </svg>
    </span>
  );
}

export function PairSticker({ sparkSignal = 0 }: { sparkSignal?: number }) {
  const id = useId();
  const plugId = `${id}-plug`;
  const pillId = `${id}-pill`;
  const sparksRef = useRef<SVGGElement>(null);

  useEffect(() => {
    if (sparkSignal === 0 || prefersReducedMotion()) return;
    const group = sparksRef.current;
    if (!group) return;
    const rays = Array.from(group.querySelectorAll<SVGLineElement>("[data-tactile-spark-ray]"));
    let rafId = 0;
    const t0 = performance.now();
    const duration = 430;

    const step = (now: number) => {
      const t = Math.min(1, (now - t0) / duration);
      const eOut = 1 - Math.pow(1 - t, 3);
      const eIn = t * t;
      const inner = 3 + 12 * eIn;
      const outer = 6 + 15 * eOut;
      const opacity = t < 0.2 ? t / 0.2 : Math.max(0, 1 - (t - 0.2) / 0.8);

      for (let i = 0; i < rays.length; i++) {
        const ray = rays[i]!;
        const rad = (SPARK_ANGLES[i]! * Math.PI) / 180;
        const cos = Math.cos(rad);
        const sin = Math.sin(rad);
        ray.setAttribute("x1", (cos * inner).toFixed(2));
        ray.setAttribute("y1", (sin * inner).toFixed(2));
        ray.setAttribute("x2", (cos * outer).toFixed(2));
        ray.setAttribute("y2", (sin * outer).toFixed(2));
        ray.style.opacity = opacity.toFixed(2);
      }
      if (t < 1) {
        rafId = requestAnimationFrame(step);
      } else {
        for (const ray of rays) ray.style.opacity = "0";
      }
    };

    rafId = requestAnimationFrame(step);
    return () => cancelAnimationFrame(rafId);
  }, [sparkSignal]);

  return (
    <span data-tactile-pair-stage="" aria-hidden="true">
      <span data-tactile-sticker="pair">
        <svg viewBox="0 0 116 96">
          <defs>
            <g id={plugId} transform="translate(49, 55) rotate(-24)">
              <rect x="-10" y="-31" width="6.5" height="14" rx="2.4" />
              <rect x="3.5" y="-31" width="6.5" height="14" rx="2.4" />
              <rect x="-17" y="-18" width="34" height="31" rx="8.5" />
              <rect x="-7.5" y="13" width="15" height="13" rx="3.8" />
              <path
                d="M 0,26 C 0,34 -8,36 -14,34"
                fill="none"
                strokeWidth="6.5"
                strokeLinecap="round"
              />
            </g>
            <g id={pillId} transform="translate(83, 35) rotate(5)">
              <rect x="-23" y="-11" width="46" height="22" rx="11" />
            </g>
          </defs>
          <g
            fill="var(--tactile-cut)"
            stroke="var(--tactile-cut)"
            strokeWidth="11"
            strokeLinejoin="round"
            strokeLinecap="round"
          >
            <use href={`#${plugId}`} />
            <use href={`#${pillId}`} />
          </g>
          <g transform="translate(49, 55) rotate(-24)">
            <path
              d="M 0,25 C 0,33 -8,35 -14,33"
              fill="none"
              stroke="#16161a"
              strokeWidth="5.2"
              strokeLinecap="round"
            />
            <rect
              x="-10"
              y="-31"
              width="6.5"
              height="14"
              rx="2.2"
              fill="#e6e4de"
              stroke="#16161a"
              strokeWidth="3.1"
            />
            <rect
              x="3.5"
              y="-31"
              width="6.5"
              height="14"
              rx="2.2"
              fill="#e6e4de"
              stroke="#16161a"
              strokeWidth="3.1"
            />
            <rect
              x="-7"
              y="12.5"
              width="14"
              height="12.5"
              rx="3.2"
              fill="#27272c"
              stroke="#16161a"
              strokeWidth="2.8"
            />
            <rect
              x="-17"
              y="-18"
              width="34"
              height="31"
              rx="8.5"
              fill="#ffffff"
              stroke="#16161a"
              strokeWidth="3.4"
            />
            <line
              x1="-10"
              y1="-5"
              x2="10"
              y2="-5"
              stroke="#d6d3cb"
              strokeWidth="2.6"
              strokeLinecap="round"
            />
            <circle data-tactile-pair-led="" cx="0" cy="4" r="3.6" fill="#e8622e" />
          </g>
          <g transform="translate(83, 35) rotate(5)">
            <rect x="-23" y="-11" width="46" height="22" rx="11" fill="#16161a" />
            <text
              x="0"
              y="4"
              textAnchor="middle"
              fill="#ffffff"
              fontFamily="var(--font-mono)"
              fontSize="11.2"
              fontWeight="700"
              letterSpacing="0.06em"
            >
              HUB
            </text>
          </g>
        </svg>
      </span>
      <svg data-tactile-pair-sparks="" viewBox="0 0 116 96">
        <g ref={sparksRef} transform="translate(49, 55) rotate(-24) translate(0, -33)">
          {SPARK_ANGLES.map((angle) => (
            <line key={angle} data-tactile-spark-ray="" x1="0" y1="0" x2="0" y2="0" />
          ))}
        </g>
      </svg>
    </span>
  );
}

export function TokenCoinIllustration() {
  const id = useId();
  const paperId = `${id}-paper`;
  const shadowId = `${id}-sh`;
  const rimId = `${id}-rim`;
  const faceId = `${id}-face`;

  const coinRef = useRef<HTMLDivElement>(null);
  const shadowRef = useRef<HTMLDivElement>(null);
  const stateRef = useRef({
    angle: 0,
    hovering: false,
    target: null as number | null,
    rafId: 0,
    last: 0,
  });

  const applyAngle = (deg: number) => {
    if (coinRef.current) coinRef.current.style.transform = `rotateY(${deg}deg)`;
    if (shadowRef.current) {
      const cos = Math.abs(Math.cos((deg * Math.PI) / 180));
      shadowRef.current.style.transform = `scaleX(${0.38 + 0.62 * cos})`;
    }
  };

  const kick = useCallback(() => {
    const s = stateRef.current;
    if (s.rafId) return;
    s.last = 0;

    const tick = (now: number) => {
      const dt = s.last ? Math.min(0.05, (now - s.last) / 1000) : 0.016;
      s.last = now;

      if (s.hovering) {
        s.angle += 248 * dt;
        applyAngle(s.angle);
        s.rafId = requestAnimationFrame(tick);
        return;
      }

      if (s.target !== null) {
        const remaining = s.target - s.angle;
        if (remaining <= 0.6) {
          s.angle = 0;
          s.target = null;
          applyAngle(0);
          s.rafId = 0;
          return;
        }
        s.angle += Math.max(remaining * 9.5, 115) * dt;
        if (s.angle >= s.target) {
          s.angle = 0;
          s.target = null;
          applyAngle(0);
          s.rafId = 0;
          return;
        }
        applyAngle(s.angle);
        s.rafId = requestAnimationFrame(tick);
        return;
      }

      s.rafId = 0;
    };

    s.rafId = requestAnimationFrame(tick);
  }, []);

  useEffect(() => {
    const s = stateRef.current;
    return () => {
      if (s.rafId) cancelAnimationFrame(s.rafId);
    };
  }, []);

  const handleEnter = () => {
    if (prefersReducedMotion()) return;
    stateRef.current.hovering = true;
    stateRef.current.target = null;
    kick();
  };

  const handleLeave = () => {
    const s = stateRef.current;
    s.hovering = false;
    const mod = ((s.angle % 360) + 360) % 360;
    if (mod > 1) {
      s.target = s.angle + (360 - mod);
      kick();
    }
  };

  const handleClick = () => {
    if (prefersReducedMotion()) return;
    stateRef.current.target = stateRef.current.angle + 360;
    kick();
  };

  return (
    <div
      data-tactile-object=""
      aria-hidden="true"
      onMouseEnter={handleEnter}
      onMouseLeave={handleLeave}
      onClick={handleClick}
    >
      <svg
        className="absolute inset-0 size-full"
        viewBox="0 0 112 108"
        fill="none"
        aria-hidden="true"
      >
        <defs>
          <linearGradient
            id={paperId}
            x1="20"
            y1="12"
            x2="72"
            y2="88"
            gradientUnits="userSpaceOnUse"
          >
            <stop offset="0%" stopColor="#ffffff" />
            <stop offset="100%" stopColor="#f3efe7" />
          </linearGradient>
          <filter id={shadowId} x="-20%" y="-15%" width="145%" height="145%">
            <feDropShadow
              dx="0"
              dy="4"
              stdDeviation="3.5"
              floodColor="#16161a"
              floodOpacity="0.11"
            />
          </filter>
        </defs>
        <g transform="rotate(-7.5 48 52)" filter={`url(#${shadowId})`}>
          <rect
            x="20"
            y="15"
            width="56"
            height="72"
            rx="7.5"
            fill={`url(#${paperId})`}
            stroke="#d6d1c6"
            strokeWidth="1.2"
          />
          <rect
            x="21.2"
            y="16.2"
            width="53.6"
            height="69.6"
            rx="6.4"
            stroke="#ffffff"
            strokeWidth="0.9"
            opacity="0.9"
          />
          <rect x="28" y="24.5" width="22" height="4.2" rx="2.1" fill="#16161a" />
          <rect x="28" y="32.5" width="32" height="2.4" rx="1.2" fill="#d8d3c9" />
          <rect x="28" y="42" width="6" height="6" rx="1.5" fill="#7a3410" />
          <rect x="35.5" y="42" width="9" height="6" rx="1.5" fill="#b4501c" />
          <rect x="46" y="42" width="12" height="6" rx="1.5" fill="#e07a3a" />
          <rect x="59.5" y="42" width="8.5" height="6" rx="1.5" fill="#f2a877" />
          <path
            d="M28.5 66 L40 56 L49 60.5 L62 50"
            stroke="#e8622e"
            strokeWidth="2.7"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
          <path
            d="M55.5 50 L62.5 49.5 L62 56.5"
            stroke="#e8622e"
            strokeWidth="2.7"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
          <rect x="28" y="74" width="24" height="2.4" rx="1.2" fill="#d8d3c9" />
        </g>
      </svg>
      <div ref={shadowRef} data-tactile-coin-shadow="" />
      <div data-tactile-coin-scene="">
        <div ref={coinRef} data-tactile-coin-3d="">
          {COIN_EDGE_DEPTHS.map((z) => (
            <div key={z} data-tactile-coin-edge="" style={{ transform: `translateZ(${z}px)` }} />
          ))}
          <svg data-tactile-coin-layer="front" viewBox="0 0 44 44" fill="none">
            <defs>
              <linearGradient
                id={rimId}
                x1="6"
                y1="4"
                x2="38"
                y2="40"
                gradientUnits="userSpaceOnUse"
              >
                <stop offset="0%" stopColor="#ffe1b8" />
                <stop offset="48%" stopColor="#e8793b" />
                <stop offset="100%" stopColor="#a84114" />
              </linearGradient>
              <radialGradient id={faceId} cx="38%" cy="32%" r="70%">
                <stop offset="0%" stopColor="#ffebd2" />
                <stop offset="52%" stopColor="#f29254" />
                <stop offset="100%" stopColor="#cc521b" />
              </radialGradient>
            </defs>
            <circle
              cx="22"
              cy="22"
              r="20.5"
              fill={`url(#${rimId})`}
              stroke="#9e3d12"
              strokeWidth="1"
            />
            <circle
              cx="22"
              cy="22"
              r="16.8"
              fill={`url(#${faceId})`}
              stroke="#b84917"
              strokeWidth="1"
            />
            <circle cx="22" cy="22" r="15.8" stroke="#fff3e2" strokeWidth="0.8" opacity="0.8" />
            <text
              x="22.4"
              y="29.4"
              textAnchor="middle"
              fontFamily="var(--font-mono)"
              fontWeight="700"
              fontSize="20"
              fill="#ffebd2"
              opacity="0.65"
            >
              $
            </text>
            <text
              x="22"
              y="29"
              textAnchor="middle"
              fontFamily="var(--font-mono)"
              fontWeight="700"
              fontSize="20"
              fill="#7a2a08"
            >
              $
            </text>
          </svg>
          <svg data-tactile-coin-layer="back" viewBox="0 0 44 44" fill="none">
            <circle
              cx="22"
              cy="22"
              r="20.5"
              fill={`url(#${rimId})`}
              stroke="#9e3d12"
              strokeWidth="1"
            />
            <circle
              cx="22"
              cy="22"
              r="16.8"
              fill={`url(#${faceId})`}
              stroke="#b84917"
              strokeWidth="1"
            />
            <circle cx="22" cy="22" r="15.8" stroke="#fff3e2" strokeWidth="0.8" opacity="0.8" />
            <text
              x="22"
              y="25.5"
              textAnchor="middle"
              fontFamily="var(--font-mono)"
              fontWeight="700"
              fontSize="11.5"
              fill="#7a2a08"
            >
              TOK
            </text>
          </svg>
        </div>
      </div>
    </div>
  );
}

export function NodeMapIllustration() {
  const id = useId();
  const [dropping, setDropping] = useState(false);
  const timerRef = useRef<number | null>(null);

  const playDrop = useCallback(() => {
    if (prefersReducedMotion()) return;
    if (timerRef.current !== null) window.clearTimeout(timerRef.current);
    setDropping(false);
    requestAnimationFrame(() => {
      setDropping(true);
      timerRef.current = window.setTimeout(() => setDropping(false), 900);
    });
  }, []);

  useEffect(() => {
    return () => {
      if (timerRef.current !== null) window.clearTimeout(timerRef.current);
    };
  }, []);

  const gL = `${id}-l`;
  const gM = `${id}-m`;
  const gR = `${id}-r`;
  const gHead = `${id}-h`;
  const gNeedle = `${id}-n`;
  const clipId = `${id}-c`;
  const fMap = `${id}-fm`;
  const fPin = `${id}-fp`;

  return (
    <div data-tactile-object="" aria-hidden="true" onMouseEnter={playDrop} onClick={playDrop}>
      <svg
        data-tactile-map=""
        data-dropping={dropping ? "true" : undefined}
        viewBox="0 0 112 108"
        width="112"
        height="108"
        fill="none"
      >
        <defs>
          <linearGradient id={gL} x1="16" y1="36" x2="42" y2="86" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#ffffff" />
            <stop offset="100%" stopColor="#f3efe7" />
          </linearGradient>
          <linearGradient id={gM} x1="42" y1="32" x2="68" y2="88" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#efeae0" />
            <stop offset="100%" stopColor="#e3ddd2" />
          </linearGradient>
          <linearGradient id={gR} x1="68" y1="36" x2="94" y2="86" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#ffffff" />
            <stop offset="100%" stopColor="#f0ece3" />
          </linearGradient>
          <radialGradient id={gHead} cx="34%" cy="28%" r="68%">
            <stop offset="0%" stopColor="#ffaa82" />
            <stop offset="36%" stopColor="#e8622e" />
            <stop offset="82%" stopColor="#b4441a" />
            <stop offset="100%" stopColor="#7a2c0e" />
          </radialGradient>
          <linearGradient id={gNeedle} x1="0" y1="0" x2="1" y2="0">
            <stop offset="0%" stopColor="#d4d1c9" />
            <stop offset="50%" stopColor="#ffffff" />
            <stop offset="100%" stopColor="#86837c" />
          </linearGradient>
          <clipPath id={clipId}>
            <polygon points="18,41 42,31 67,38 92,31 95,77 70,86 45,79 21,88" />
          </clipPath>
          <filter id={fMap} x="-15%" y="-15%" width="135%" height="145%">
            <feDropShadow
              dx="0"
              dy="4"
              stdDeviation="3.2"
              floodColor="#16161a"
              floodOpacity="0.12"
            />
          </filter>
          <filter id={fPin} x="-30%" y="-25%" width="165%" height="165%">
            <feDropShadow
              dx="0"
              dy="3"
              stdDeviation="2.2"
              floodColor="#7a2c0e"
              floodOpacity="0.25"
            />
          </filter>
        </defs>
        <g filter={`url(#${fMap})`}>
          <polygon points="18,41 42,31 45,79 21,88" fill={`url(#${gL})`} />
          <polygon points="42,31 67,38 70,86 45,79" fill={`url(#${gM})`} />
          <polygon points="67,38 92,31 95,77 70,86" fill={`url(#${gR})`} />
          <g clipPath={`url(#${clipId})`}>
            <g stroke="#dfd9ce" strokeWidth="0.9">
              <line x1="18" y1="53" x2="43" y2="43" />
              <line x1="19" y1="65" x2="44" y2="55" />
              <line x1="20" y1="76" x2="45" y2="67" />
              <line x1="30" y1="35" x2="33" y2="84" />
              <line x1="43" y1="45" x2="68" y2="52" />
              <line x1="44" y1="58" x2="69" y2="65" />
              <line x1="45" y1="70" x2="70" y2="77" />
              <line x1="68" y1="50" x2="93" y2="43" />
              <line x1="69" y1="63" x2="94" y2="56" />
              <line x1="80" y1="33" x2="83" y2="83" />
            </g>
            <polygon points="20,44 31,40 32,52 21,56" fill="#d3efe6" />
            <polygon points="81,59 92,55 93,71 82,75" fill="#fdede5" />
            <path
              d="M54 31 C50 45 59 54 55 66 C52 75 58 80 57 87"
              stroke="#d5e5f2"
              strokeWidth="5"
              strokeLinecap="round"
              fill="none"
            />
          </g>
          <polygon
            points="18,41 42,31 67,38 92,31 95,77 70,86 45,79 21,88"
            stroke="#cfc9bd"
            strokeWidth="1.15"
            strokeLinejoin="round"
            fill="none"
          />
          <line x1="42" y1="31" x2="45" y2="79" stroke="#cfc9bd" strokeWidth="1" />
          <line x1="67" y1="38" x2="70" y2="86" stroke="#c8c2b6" strokeWidth="1" />
        </g>
        <path
          d="M31 70 C39 66 44 63 50 65 C57 67 64 65 71 58.5"
          stroke="#16161a"
          strokeWidth="2"
          strokeDasharray="3.2 2.8"
          strokeLinecap="round"
          fill="none"
        />
        <circle cx="31" cy="70" r="3.4" fill="#16161a" />
        <circle
          data-tactile-map-ripple=""
          cx="71.5"
          cy="58"
          r="5"
          stroke="#218c77"
          strokeWidth="2.2"
          fill="none"
        />
        <circle cx="71.5" cy="58" r="3.6" fill="#ffffff" />
        <circle cx="71.5" cy="58" r="2.5" fill="#218c77" />
        <g data-tactile-map-pin="" filter={`url(#${fPin})`}>
          <path
            d="M71.5 57.5 L77.5 34.5 L80 35.2 L72.3 57.8 Z"
            fill={`url(#${gNeedle})`}
            stroke="#9e9a92"
            strokeWidth="0.4"
          />
          <circle cx="81.5" cy="27.5" r="11.5" fill={`url(#${gHead})`} />
          <ellipse
            cx="77.8"
            cy="23.2"
            rx="3.7"
            ry="2.2"
            transform="rotate(-28 77.8 23.2)"
            fill="#ffffff"
            opacity="0.46"
          />
        </g>
      </svg>
    </div>
  );
}

export function WorkerPassportIllustration({ autoPlay = false }: { autoPlay?: boolean }) {
  const id = useId();
  const [open, setOpen] = useState(false);
  const [stamped, setStamped] = useState(false);
  const [stampPhase, setStampPhase] = useState<"idle" | "hover" | "press" | "lift">("idle");
  const timersRef = useRef<number[]>([]);

  const clearTimers = useCallback(() => {
    for (const timer of timersRef.current) window.clearTimeout(timer);
    timersRef.current = [];
  }, []);

  const playStamp = useCallback(() => {
    clearTimers();
    if (prefersReducedMotion()) {
      setOpen(true);
      setStamped(true);
      setStampPhase("idle");
      return;
    }
    setStampPhase("idle");
    setStamped(false);
    setOpen(true);
    const later = (fn: () => void, ms: number) => {
      timersRef.current.push(window.setTimeout(fn, ms));
    };
    later(() => setStampPhase("hover"), 240);
    later(() => setStampPhase("press"), 460);
    later(() => setStamped(true), 560);
    later(() => setStampPhase("lift"), 660);
    later(() => setStampPhase("idle"), 920);
  }, [clearTimers]);

  const closePassport = useCallback(() => {
    clearTimers();
    setStampPhase("idle");
    setOpen(false);
    timersRef.current.push(window.setTimeout(() => setStamped(false), 340));
  }, [clearTimers]);

  useEffect(() => {
    if (autoPlay) {
      const t = window.setTimeout(() => playStamp(), 80);
      return () => {
        window.clearTimeout(t);
        clearTimers();
      };
    }
    return clearTimers;
  }, [autoPlay, clearTimers, playStamp]);

  const gCov = `${id}-cov`;
  const gKnob = `${id}-knob`;
  const gBase = `${id}-base`;
  const gNeck = `${id}-neck`;
  const fSt = `${id}-fsh`;

  return (
    <div
      data-tactile-object=""
      aria-hidden="true"
      onMouseEnter={playStamp}
      onMouseLeave={autoPlay ? undefined : closePassport}
      onClick={playStamp}
    >
      <div
        data-tactile-pass=""
        data-open={open ? "true" : undefined}
        data-stamped={stamped ? "true" : undefined}
        data-stamp={stampPhase === "idle" ? undefined : stampPhase}
      >
        <div data-tactile-pass-book="">
          <div data-tactile-pass-right="">
            <div data-tactile-pass-page="">
              <svg viewBox="0 0 48 68" width="100%" height="100%" fill="none">
                <rect x="9" y="8" width="19" height="2.4" rx="1.2" fill="#9c988f" opacity="0.75" />
                <g opacity="0.6" fill="#aca89f">
                  <rect x="7" y="57.5" width="4.5" height="2" rx="1" />
                  <rect x="14" y="57.5" width="4.5" height="2" rx="1" />
                  <rect x="21" y="57.5" width="4.5" height="2" rx="1" />
                  <rect x="28" y="57.5" width="4.5" height="2" rx="1" />
                  <rect x="35" y="57.5" width="4.5" height="2" rx="1" />
                </g>
                <g data-tactile-pass-ink="">
                  <g transform="rotate(-7 24 35)">
                    <circle cx="24" cy="35" r="14.5" stroke="#218c77" strokeWidth="2" />
                    <circle
                      cx="24"
                      cy="35"
                      r="12.2"
                      stroke="#218c77"
                      strokeWidth="0.65"
                      opacity="0.5"
                    />
                    <text
                      x="24"
                      y="38.2"
                      textAnchor="middle"
                      fontFamily="var(--font-mono)"
                      fontSize="7.4"
                      fontWeight="700"
                      fill="#218c77"
                    >
                      PAIRED
                    </text>
                  </g>
                </g>
              </svg>
            </div>
          </div>

          <div data-tactile-pass-leaf="">
            <svg data-tactile-pass-face="front" viewBox="0 0 52 74" fill="none">
              <defs>
                <linearGradient
                  id={gCov}
                  x1="4"
                  y1="2"
                  x2="48"
                  y2="72"
                  gradientUnits="userSpaceOnUse"
                >
                  <stop offset="0%" stopColor="#854428" />
                  <stop offset="48%" stopColor="#582a17" />
                  <stop offset="100%" stopColor="#35180d" />
                </linearGradient>
              </defs>
              <rect x="2.5" y="68.5" width="48" height="4.5" rx="2.2" fill="#e6e1d7" />
              <rect x="1.5" y="70.5" width="49" height="3.2" rx="1.6" fill="#3a1c10" />
              <rect
                x="0.5"
                y="0.5"
                width="50.5"
                height="69.5"
                rx="5.5"
                fill={`url(#${gCov})`}
                stroke="rgba(255,214,186,0.28)"
                strokeWidth="1"
              />
              <line
                x1="6.5"
                y1="1.5"
                x2="6.5"
                y2="69"
                stroke="#0c0c0f"
                strokeWidth="1.2"
                opacity="0.55"
              />
              <line
                x1="7.7"
                y1="1.5"
                x2="7.7"
                y2="69"
                stroke="#ffffff"
                strokeWidth="0.7"
                opacity="0.16"
              />
              <text
                x="28"
                y="15"
                textAnchor="middle"
                fontFamily="var(--font-mono)"
                fontSize="6.1"
                fontWeight="600"
                letterSpacing="0.12em"
                fill="#f2a877"
              >
                WORKER
              </text>
              <g transform="translate(28 36.5)" stroke="#f2a877" strokeWidth="1.35" fill="none">
                <circle cx="0" cy="0" r="11.5" />
                <circle cx="0" cy="-4.5" r="2.2" fill="#e8622e" stroke="none" />
                <circle cx="-5.5" cy="4.2" r="2" fill="#f2a877" stroke="none" />
                <circle cx="5.5" cy="4.2" r="2" fill="#f2a877" stroke="none" />
                <line x1="0" y1="-2.2" x2="-4.3" y2="2.6" />
                <line x1="0" y1="-2.2" x2="4.3" y2="2.6" />
              </g>
              <rect
                x="19"
                y="54.5"
                width="18"
                height="5.5"
                rx="2.75"
                stroke="#f2a877"
                strokeWidth="1.1"
              />
            </svg>
            <div data-tactile-pass-face="inside">
              <div data-tactile-pass-page="">
                <svg viewBox="0 0 48 68" width="100%" height="100%" fill="none">
                  <rect
                    x="18"
                    y="8"
                    width="20"
                    height="2.4"
                    rx="1.2"
                    fill="#9c988f"
                    opacity="0.75"
                  />
                  <g transform="rotate(-3.5 24 35)">
                    <rect
                      x="7"
                      y="24"
                      width="34"
                      height="22"
                      rx="3.5"
                      stroke="#b4441a"
                      strokeWidth="1.8"
                    />
                    <text
                      x="24"
                      y="38.2"
                      textAnchor="middle"
                      fontFamily="var(--font-mono)"
                      fontSize="8.6"
                      fontWeight="700"
                      fill="#b4441a"
                    >
                      NODE
                    </text>
                  </g>
                </svg>
              </div>
            </div>
          </div>
        </div>

        <svg data-tactile-pass-rubber="" viewBox="0 0 48 54" fill="none">
          <defs>
            <radialGradient id={gKnob} cx="35%" cy="28%" r="68%">
              <stop offset="0%" stopColor="#ffaa82" />
              <stop offset="35%" stopColor="#e8622e" />
              <stop offset="82%" stopColor="#b4441a" />
              <stop offset="100%" stopColor="#7a2c0e" />
            </radialGradient>
            <linearGradient
              id={gBase}
              x1="8"
              y1="33"
              x2="40"
              y2="48"
              gradientUnits="userSpaceOnUse"
            >
              <stop offset="0%" stopColor="#ffffff" />
              <stop offset="55%" stopColor="#dfdcd4" />
              <stop offset="100%" stopColor="#9e9a92" />
            </linearGradient>
            <linearGradient
              id={gNeck}
              x1="19"
              y1="24"
              x2="29"
              y2="34"
              gradientUnits="userSpaceOnUse"
            >
              <stop offset="0%" stopColor="#f7d698" />
              <stop offset="50%" stopColor="#d49535" />
              <stop offset="100%" stopColor="#9a6818" />
            </linearGradient>
            <filter id={fSt} x="-25%" y="-25%" width="150%" height="150%">
              <feDropShadow
                dx="0"
                dy="3"
                stdDeviation="2.5"
                floodColor="#16161a"
                floodOpacity="0.24"
              />
            </filter>
          </defs>
          <g filter={`url(#${fSt})`}>
            <ellipse cx="24" cy="41.5" rx="16" ry="8.5" fill="#827e77" />
            <ellipse
              cx="24"
              cy="39"
              rx="16"
              ry="8.2"
              fill={`url(#${gBase})`}
              stroke="#b0aca4"
              strokeWidth="0.8"
            />
            <ellipse
              cx="24"
              cy="38.5"
              rx="11.5"
              ry="5.5"
              fill="#eeebe4"
              stroke="#ffffff"
              strokeWidth="0.7"
            />
            <path d="M19.5 26.5 L28.5 26.5 L30 37.5 Q24 40 18 37.5 Z" fill={`url(#${gNeck})`} />
            <circle cx="24" cy="17" r="11.5" fill={`url(#${gKnob})`} />
            <ellipse
              cx="20.2"
              cy="12.5"
              rx="3.8"
              ry="2.4"
              transform="rotate(-24 20.2 12.5)"
              fill="#ffffff"
              opacity="0.45"
            />
          </g>
        </svg>
      </div>
    </div>
  );
}

export function ActiveCalendarIllustration() {
  const id = useId();
  const [drawing, setDrawing] = useState(false);
  const timerRef = useRef<number | null>(null);

  const playDraw = useCallback(() => {
    if (prefersReducedMotion()) return;
    if (timerRef.current !== null) window.clearTimeout(timerRef.current);
    setDrawing(false);
    requestAnimationFrame(() => {
      setDrawing(true);
      timerRef.current = window.setTimeout(() => setDrawing(false), 640);
    });
  }, []);

  useEffect(() => {
    return () => {
      if (timerRef.current !== null) window.clearTimeout(timerRef.current);
    };
  }, []);

  const gBody = `${id}-body`;
  const gHead = `${id}-head`;
  const gRing = `${id}-ring`;
  const fSh = `${id}-sh`;

  return (
    <div data-tactile-object="" aria-hidden="true" onMouseEnter={playDraw} onClick={playDraw}>
      <svg
        data-tactile-cal=""
        data-drawing={drawing ? "true" : undefined}
        viewBox="0 0 112 108"
        width="112"
        height="108"
        fill="none"
      >
        <defs>
          <linearGradient id={gBody} x1="22" y1="24" x2="90" y2="92" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#ffffff" />
            <stop offset="100%" stopColor="#f3efe7" />
          </linearGradient>
          <linearGradient id={gHead} x1="56" y1="22" x2="56" y2="43" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#f07845" />
            <stop offset="100%" stopColor="#d4501d" />
          </linearGradient>
          <linearGradient id={gRing} x1="0" y1="0" x2="1" y2="0">
            <stop offset="0%" stopColor="#9e9a92" />
            <stop offset="38%" stopColor="#ffffff" />
            <stop offset="72%" stopColor="#d5d2ca" />
            <stop offset="100%" stopColor="#807d76" />
          </linearGradient>
          <filter id={fSh} x="-20%" y="-15%" width="145%" height="145%">
            <feDropShadow
              dx="0"
              dy="4"
              stdDeviation="3.5"
              floodColor="#16161a"
              floodOpacity="0.11"
            />
          </filter>
        </defs>
        <g filter={`url(#${fSh})`}>
          <rect
            x="21"
            y="23"
            width="70"
            height="67"
            rx="12"
            fill={`url(#${gBody})`}
            stroke="#d6d1c6"
            strokeWidth="1.2"
          />
          <path
            d="M21.6 35 C21.6 28.5 26.8 23.6 33 23.6 H79 C85.2 23.6 90.4 28.5 90.4 35 V42.5 H21.6 Z"
            fill={`url(#${gHead})`}
          />
          <line
            x1="22"
            y1="42.5"
            x2="90"
            y2="42.5"
            stroke="#b4441a"
            strokeWidth="0.8"
            opacity="0.5"
          />
        </g>
        <g>
          <circle cx="36" cy="31.5" r="3" fill="#9a3410" />
          <rect
            x="33.8"
            y="16.5"
            width="4.4"
            height="15.5"
            rx="2.2"
            fill={`url(#${gRing})`}
            stroke="#8e8a82"
            strokeWidth="0.6"
          />
          <circle cx="56" cy="31.5" r="3" fill="#9a3410" />
          <rect
            x="53.8"
            y="16.5"
            width="4.4"
            height="15.5"
            rx="2.2"
            fill={`url(#${gRing})`}
            stroke="#8e8a82"
            strokeWidth="0.6"
          />
          <circle cx="76" cy="31.5" r="3" fill="#9a3410" />
          <rect
            x="73.8"
            y="16.5"
            width="4.4"
            height="15.5"
            rx="2.2"
            fill={`url(#${gRing})`}
            stroke="#8e8a82"
            strokeWidth="0.6"
          />
        </g>
        <g>
          <rect x="31" y="51" width="5.8" height="5.8" rx="1.4" fill="#e5e1d8" />
          <rect x="42" y="51" width="5.8" height="5.8" rx="1.4" fill="#f6c7ae" />
          <rect x="53" y="51" width="5.8" height="5.8" rx="1.4" fill="#f2a877" />
          <rect x="64" y="51" width="5.8" height="5.8" rx="1.4" fill="#e5e1d8" />
          <rect x="75" y="51" width="5.8" height="5.8" rx="1.4" fill="#f6c7ae" />

          <rect x="31" y="62" width="5.8" height="5.8" rx="1.4" fill="#f2a877" />
          <rect x="42" y="62" width="5.8" height="5.8" rx="1.4" fill="#e07a3a" />
          <rect x="53" y="62" width="5.8" height="5.8" rx="1.4" fill="#e5e1d8" />
          <rect
            data-tactile-cal-hit=""
            x="64"
            y="62"
            width="5.8"
            height="5.8"
            rx="1.4"
            fill="#e8622e"
          />
          <rect x="75" y="62" width="5.8" height="5.8" rx="1.4" fill="#f2a877" />

          <rect x="31" y="73" width="5.8" height="5.8" rx="1.4" fill="#e5e1d8" />
          <rect x="42" y="73" width="5.8" height="5.8" rx="1.4" fill="#f6c7ae" />
          <rect x="53" y="73" width="5.8" height="5.8" rx="1.4" fill="#e07a3a" />
          <rect x="64" y="73" width="5.8" height="5.8" rx="1.4" fill="#f6c7ae" />
          <rect x="75" y="73" width="5.8" height="5.8" rx="1.4" fill="#e5e1d8" />
        </g>
        <path
          data-tactile-cal-circle=""
          d="M73.5 57.5 C66.5 53.6 56.2 58.2 55.6 66 C55.1 73.2 63.4 77.6 71.4 74.6 C78.6 71.9 81.2 63.4 76.2 58.1 C74.4 56.2 71.2 55.9 68.8 56.5"
          stroke="#c94e1f"
          strokeWidth="2.15"
          strokeLinecap="round"
          strokeLinejoin="round"
          fill="none"
        />
      </svg>
    </div>
  );
}
