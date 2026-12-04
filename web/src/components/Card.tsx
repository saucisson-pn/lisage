import type { HTMLAttributes, ReactNode } from "react";

export type CardProps = HTMLAttributes<HTMLDivElement> & {
  title?: string;
  children: ReactNode;
};

export function Card({ title, children, ...rest }: CardProps) {
  return (
    <section {...rest}>
      {title ? <h2>{title}</h2> : null}
      {children}
    </section>
  );
}
