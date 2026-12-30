import { useEffect, useRef } from "react";
import type { CoreState } from "../../hooks/useAssistant";

type Point = [number, number, number];

/** Two half-ellipsoids with a gap, dotted along winding ridges, plus a stem.
 *  A fixed sequence keeps the shape identical on every start. */
function brain(count: number): Point[] {
  let seed = 7;
  const random = () => ((seed = (seed * 16807) % 2147483647) / 2147483647);
  const points: Point[] = [];
  while (points.length < count) {
    const side = points.length % 2 ? 1 : -1;
    const u = random() * Math.PI * 2;
    const v = Math.acos(2 * random() - 1);
    // Keeping only the ridges gives the surface its folds.
    const ridge = Math.abs(Math.sin(5 * u + 2.5 * Math.sin(4 * v) + 3 * v));
    if (ridge < 0.72 && random() > 0.06) continue;
    const r = 1 + 0.07 * Math.sin(7 * u) * Math.sin(5 * v);
    const x = side * (0.07 + Math.abs(Math.sin(v) * Math.cos(u)) * 0.68 * r);
    const y = Math.cos(v) * 0.72 * r * (Math.cos(v) < 0 ? 0.66 : 1);
    const z = Math.sin(v) * Math.sin(u) * 1.02 * r;
    points.push([x, y, z]);
  }
  for (let i = 0; i < 60; i++) {
    const t = random();
    const a = random() * Math.PI * 2;
    points.push([Math.cos(a) * 0.1, -0.42 - t * 0.42, -0.22 - t * 0.18 + Math.sin(a) * 0.1]);
  }
  return points;
}

const POINTS = brain(750);
/** Each point's two nearest neighbours, for the thin network lines. */
const LINKS = POINTS.map((a, i) =>
  POINTS.map((b, j) => [j, j === i ? Infinity : (a[0] - b[0]) ** 2 + (a[1] - b[1]) ** 2 + (a[2] - b[2]) ** 2])
    .sort((p, q) => p[1] - q[1])
    .slice(0, 1)
    .map(([j]) => j),
);

const MOOD: Record<CoreState, { spin: number; ring: number; glow: number }> = {
  standby: { spin: 0.18, ring: 0.12, glow: 0.55 },
  listening: { spin: 0.35, ring: 0.3, glow: 0.85 },
  thinking: { spin: 0.9, ring: 1.5, glow: 0.95 },
  speaking: { spin: 0.45, ring: 0.5, glow: 1 },
};

const red = (alpha: number) => `rgba(255, 75, 53, ${Math.max(0, Math.min(1, alpha))})`;

export default function NeuralCore({ state, level }: { state: CoreState; level: number }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  // Read by the animation loop without restarting it.
  const live = useRef({ state, level });
  live.current = { state, level };

  useEffect(() => {
    const element = canvas.current!;
    const ctx = element.getContext("2d")!;
    const calm = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    let frame = 0;
    let last = 0;
    let time = 0;
    let angle = 0;
    let turn = 0;
    const now = { ...MOOD.standby, level: 0 };

    const draw = (stamp: number) => {
      frame = requestAnimationFrame(draw);
      // Slow at rest, smoother while busy, so the processor stays free for speech.
      const resting = live.current.state === "standby";
      // Barely moving while another window has the focus.
      const wait = calm ? 500 : !resting ? 32 : document.hasFocus() ? 62 : 250;
      if (document.hidden || stamp - last < wait) return;
      const step = Math.min(0.1, (stamp - last) / 1000);
      last = stamp;
      const { state, level } = live.current;
      const goal = MOOD[state];
      now.spin += (goal.spin - now.spin) * 0.08;
      now.ring += (goal.ring - now.ring) * 0.08;
      now.glow += (goal.glow - now.glow) * 0.08;
      now.level += (level - now.level) * 0.35;
      if (!calm) {
        time += step;
        angle += step * now.spin;
        turn += step * now.ring;
      }

      const box = element.getBoundingClientRect();
      // Drawing at more than screen size would only cost processor time.
      const scale = Math.min(1, window.devicePixelRatio || 1);
      if (element.width !== Math.round(box.width * scale) || element.height !== Math.round(box.height * scale)) {
        element.width = Math.round(box.width * scale);
        element.height = Math.round(box.height * scale);
      }
      ctx.setTransform(scale, 0, 0, scale, 0, 0);
      ctx.clearRect(0, 0, box.width, box.height);
      ctx.translate(box.width / 2, box.height / 2);
      const R = Math.min(box.width, box.height) / 2 - 4;
      if (R <= 0) return;

      const halo = ctx.createRadialGradient(0, 0, 0, 0, 0, R * 0.75);
      halo.addColorStop(0, red(0.16 * now.glow + now.level * 0.25));
      halo.addColorStop(1, red(0));
      ctx.fillStyle = halo;
      ctx.fillRect(-R, -R, R * 2, R * 2);

      // Radar ticks.
      ctx.lineWidth = 1;
      for (let i = 0; i < 96; i++) {
        const a = (i / 96) * Math.PI * 2 + turn * 0.15;
        const long = i % 8 === 0;
        ctx.strokeStyle = red(long ? 0.65 : 0.22);
        ctx.beginPath();
        ctx.moveTo(Math.cos(a) * R, Math.sin(a) * R);
        ctx.lineTo(Math.cos(a) * (R - (long ? 10 : 5)), Math.sin(a) * (R - (long ? 10 : 5)));
        ctx.stroke();
      }

      // Rotating broken rings.
      const pulse = state === "listening" ? 1 + Math.sin(time * 5) * 0.015 + now.level * 0.09 : 1;
      [
        [0.9, 1, 3, 0.55, 1.5],
        [0.83, -1.6, 2, 0.3, 1],
        [0.75, 0.7, 5, 0.4, 3],
        [0.68, -0.4, 1, 0.25, 1],
      ].forEach(([size, speed, parts, alpha, width]) => {
        ctx.strokeStyle = red(alpha * (0.6 + now.glow * 0.5));
        ctx.lineWidth = width;
        for (let p = 0; p < parts; p++) {
          const start = turn * speed + (p * Math.PI * 2) / parts;
          ctx.beginPath();
          ctx.arc(0, 0, R * size * pulse, start, start + (Math.PI * 2 * 0.68) / parts);
          ctx.stroke();
        }
      });

      // Scanning sweep.
      const sweep = turn * 1.3 + time * 0.5;
      for (let i = 0; i < 18; i++) {
        ctx.strokeStyle = red(0.2 * (1 - i / 18));
        ctx.beginPath();
        ctx.moveTo(0, 0);
        ctx.lineTo(Math.cos(sweep - i * 0.025) * R * 0.66, Math.sin(sweep - i * 0.025) * R * 0.66);
        ctx.stroke();
      }

      // The brain.
      const cos = Math.cos(angle);
      const sin = Math.sin(angle);
      const size = R * 0.62 * (1 + now.level * 0.08);
      const flat = POINTS.map(([x, y, z]) => {
        const rx = x * cos + z * sin;
        const rz = z * cos - x * sin;
        const depth = 3 / (3 - rz);
        // Tipped towards the viewer so the gap between the halves shows.
        const ty = y * 0.94 - rz * 0.34;
        return [rx * size * depth, -ty * size * depth, rz] as const;
      });
            ctx.lineWidth = 0.6;
      ctx.strokeStyle = red(0.42 * now.glow);
      ctx.beginPath();
      flat.forEach(([x, y], i) => {
        for (const j of LINKS[i]) {
          ctx.moveTo(x, y);
          ctx.lineTo(flat[j][0], flat[j][1]);
        }
      });
      ctx.stroke();
      flat.forEach(([x, y, z], i) => {
        const spark = state === "speaking" || state === "thinking" ? Math.max(0, Math.sin(time * 6 + i * 1.7)) ** 8 : 0;
        const alpha = (0.55 + (z + 1) * 0.3) * Math.max(0.75, now.glow) + spark;
        const dot = 1.4 + (z + 1) * 0.7 + spark * 1.6;
        ctx.fillStyle = spark > 0.5 ? `rgba(255, 190, 170, ${alpha})` : red(alpha);
        ctx.fillRect(x - dot / 2, y - dot / 2, dot, dot);
      });

      // Voice waveform while speaking or listening.
      const loud = state === "speaking" ? 0.6 + 0.4 * Math.sin(time * 9) : state === "listening" ? now.level * 2 : 0;
      if (loud > 0.02) {
        ctx.strokeStyle = red(0.8);
        ctx.lineWidth = 2;
        for (let i = -24; i <= 24; i++) {
          const h = 3 + loud * R * 0.11 * Math.abs(Math.sin(time * 11 + i * 0.6)) * (1 - Math.abs(i) / 26);
          ctx.beginPath();
          ctx.moveTo((i * R) / 48, R * 0.66 - h);
          ctx.lineTo((i * R) / 48, R * 0.66 + h);
          ctx.stroke();
        }
      }
    };
    frame = requestAnimationFrame(draw);
    return () => cancelAnimationFrame(frame);
  }, []);

  return <canvas ref={canvas} className="absolute inset-0 h-full w-full" aria-hidden />;
}
