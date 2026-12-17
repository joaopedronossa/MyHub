interface ChoicesProps<T extends string> {
  label: string;
  options: readonly T[];
  labels?: Record<T, string>;
  value: T;
  onChange: (value: T) => void;
  disabled?: boolean;
}

export function Choices<T extends string>({ label, options, labels, value, onChange, disabled }: ChoicesProps<T>) {
  return (
    <div className="choices" role="group" aria-label={label}>
      {options.map((option) => (
        <button key={option} aria-pressed={option === value} disabled={disabled}
          onClick={() => onChange(option)}>
          {labels?.[option] ?? option}
        </button>
      ))}
    </div>
  );
}
