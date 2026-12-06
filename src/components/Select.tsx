import type { SelectHTMLAttributes } from "react";
import { Field } from "./Input";

export interface SelectOption {
  value: string;
  label: string;
}

interface SelectProps extends Omit<SelectHTMLAttributes<HTMLSelectElement>, "children"> {
  label?: string;
  hint?: string;
  options: SelectOption[];
  placeholder?: string;
}

export function Select({ label, hint, options, placeholder, ...rest }: SelectProps) {
  return (
    <Field label={label} hint={hint}>
      <select className="select" {...rest}>
        {placeholder ? (
          <option value="" disabled>
            {placeholder}
          </option>
        ) : null}
        {options.map((o) => (
          <option key={o.value} value={o.value}>
            {o.label}
          </option>
        ))}
      </select>
    </Field>
  );
}
