import type { SVGAttributes } from "react";

// Monochrome SVG pictograms: stroke currentColor, no fill, no hardcoded
// color - they follow the theme (M1-12).

type PictogramProps = SVGAttributes<SVGSVGElement>;

function base(props: PictogramProps) {
  return {
    width: 24,
    height: 24,
    viewBox: "0 0 24 24",
    fill: "none",
    stroke: "currentColor",
    strokeWidth: 1.8,
    "aria-hidden": true as const,
    ...props,
  };
}

export function DiagramPictogram(props: PictogramProps) {
  return (
    <svg {...base(props)}>
      <circle cx="12" cy="5" r="2.4" />
      <circle cx="5" cy="19" r="2.4" />
      <circle cx="19" cy="19" r="2.4" />
      <path d="M12 7.4 5 16.6M12 7.4l7 9.2M7.4 19h9.2" />
    </svg>
  );
}

export function PlayPictogram(props: PictogramProps) {
  return (
    <svg {...base(props)}>
      <circle cx="12" cy="12" r="9" />
      <path d="M10 8.5v7l6-3.5z" />
    </svg>
  );
}

export function TracePictogram(props: PictogramProps) {
  return (
    <svg {...base(props)}>
      <path d="M4 6h16M4 12h10M4 18h13" />
      <circle cx="18" cy="12" r="1.6" />
      <circle cx="20" cy="18" r="1.6" />
    </svg>
  );
}
