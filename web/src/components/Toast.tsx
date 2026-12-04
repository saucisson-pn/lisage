import type { HTMLAttributes } from "react";

export type ToastProps = HTMLAttributes<HTMLDivElement> & {
  open: boolean;
};

export function Toast({ open, children, ...rest }: ToastProps) {
  if (!open) {
    return null;
  }
  return (
    <div role="status" {...rest}>
      {children}
    </div>
  );
}
