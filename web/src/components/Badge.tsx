import type { HTMLAttributes } from "react";

export type BadgeProps = HTMLAttributes<HTMLSpanElement> & {
  tone?: "neutral" | "accent";
};

export function Badge({ tone = "neutral", children, ...rest }: BadgeProps) {
  return (
    <span data-tone={tone} {...rest}>
      {children}
    </span>
  );
}
