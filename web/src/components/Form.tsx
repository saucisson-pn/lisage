import type { InputHTMLAttributes, LabelHTMLAttributes, ReactNode } from "react";

export type FieldProps = LabelHTMLAttributes<HTMLLabelElement> & {
  label: string;
  children: ReactNode;
};

export function Field({ label, children, ...rest }: FieldProps) {
  return (
    <label {...rest}>
      <span>{label}</span>
      {children}
    </label>
  );
}

export type InputProps = InputHTMLAttributes<HTMLInputElement>;

export function Input(props: InputProps) {
  return <input {...props} />;
}
