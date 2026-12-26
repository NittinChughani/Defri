import React, { useEffect, useRef } from "react";

// Two translucent sheets of fine strands. The shader-free rendering also runs
// on integrated graphics. Redraw only when the page is visible and focused.
export default function Silk({ motion }: { motion: boolean }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const canvas = ref.current!,
      ctx = canvas.getContext("2d")!;
    let frame = 0,
      last = 0,
      w = 0,
      h = 0,
      phase = 0,
      visible = true;
    const media = matchMedia("(prefers-reduced-motion: reduce)");
    function paint() {
      ctx.clearRect(0, 0, w, h);
      for (let layer = 0; layer < 2; layer++) {
        const grad = ctx.createLinearGradient(0, 0, w, 0);
        const colors = layer
          ? ["#678cff", "#7f96ff", "#bbdcff", "#52baff", "#57cbff"]
          : ["#9188ff", "#7888ff", "#779bff", "#76bbff", "#91f3ff"];
        colors.forEach((c, i) => grad.addColorStop(i / 4, c));
        ctx.strokeStyle = grad;
        for (let i = 0; i < 76; i++) {
          let u = i / 75,
            t = phase * (layer ? 1 : -1),
            a = Math.sin(t + u * 0.65),
            b = Math.cos(t * 0.75 + u);
          ctx.beginPath();
          if (!layer) {
            ctx.moveTo(-5, h * (0.15 + u * 0.55 + 0.09 * a));
            ctx.bezierCurveTo(
              w * 0.25,
              h * (0.12 + 0.12 * b + u * 0.38),
              w * 0.27,
              h * (0.92 - 0.24 * u),
              w * 0.53,
              h * (0.59 + 0.06 * a - 0.11 * u),
            );
            ctx.bezierCurveTo(
              w * 0.73,
              h * (0.32 + 0.2 * u + 0.05 * a),
              w * 0.77,
              h * (-0.05 + 0.69 * u + 0.11 * b),
              w + 5,
              h * (0.3 + 0.15 * u + 0.07 * b),
            );
          } else {
            ctx.moveTo(-5, h * (0.52 + 0.25 * u - 0.06 * b));
            ctx.bezierCurveTo(
              w * 0.19,
              h * (0.86 - 0.7 * u + 0.06 * a),
              w * 0.34,
              h * (0.04 + u * 0.64 + 0.04 * b),
              w * 0.55,
              h * (0.48 + 0.19 * u),
            );
            ctx.bezierCurveTo(
              w * 0.73,
              h * (0.8 - 0.22 * u),
              w * 0.85,
              h * (0.3 + 0.16 * u + 0.11 * a),
              w + 5,
              h * (0.45 - 0.35 * u + 0.06 * a),
            );
          }
          ctx.globalAlpha = (layer ? 0.12 : 0.19) * (0.35 + u * u * 1.7);
          ctx.lineWidth = 0.65;
          ctx.stroke();
        }
      }
    }
    function animate(ts: number) {
      if (ts - last >= 33) {
        phase += 0.012;
        paint();
        last = ts;
      }
      frame = requestAnimationFrame(animate);
    }
    function refresh() {
      cancelAnimationFrame(frame);
      const ratio = Math.min(2, devicePixelRatio);
      w = canvas.clientWidth;
      h = canvas.clientHeight;
      canvas.width = w * ratio;
      canvas.height = h * ratio;
      ctx.scale(ratio, ratio);
      paint();
      if (
        visible &&
        motion &&
        !media.matches &&
        document.hasFocus() &&
        !document.hidden
      )
        frame = requestAnimationFrame(animate);
    }
    const resize = new ResizeObserver(refresh);
    resize.observe(canvas);
    const io = new IntersectionObserver(([e]) => {
      visible = e.isIntersecting;
      refresh();
    });
    io.observe(canvas);
    window.addEventListener("blur", refresh);
    window.addEventListener("focus", refresh);
    media.addEventListener("change", refresh);
    document.addEventListener("visibilitychange", refresh);
    return () => {
      cancelAnimationFrame(frame);
      resize.disconnect();
      io.disconnect();
      media.removeEventListener("change", refresh);
      window.removeEventListener("blur", refresh);
      window.removeEventListener("focus", refresh);
      document.removeEventListener("visibilitychange", refresh);
    };
  }, [motion]);
  return <canvas ref={ref} aria-hidden="true" />;
}
