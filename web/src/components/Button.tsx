import type { ButtonHTMLAttributes, ReactNode } from "react";

export type ButtonProps = ButtonHTMLAttributes<HTMLButtonElement> & {
  variant?: "primary" | "ghost";
  /** Loading state (M1-12): disables the button and shows a busy label. */
  loading?: boolean;
  children: ReactNode;
};

export function Button({ variant = "primary", loading = false, children, ...rest }: ButtonProps) {
  return (
    <button type="button" data-variant={variant} disabled={loading || rest.disabled} {...rest}>
      {loading ? "…" : children}
    </button>
  );
}
