import { useEffect, useRef, useState, type CSSProperties } from "react";

export interface StudioSelectOption<T extends string = string> {
  value: T;
  label: string;
}

interface StudioSelectProps<T extends string> {
  id: string;
  value: T;
  options: Array<StudioSelectOption<T>>;
  onChange: (value: T) => void;
}

export function StudioSelect<T extends string>({
  id,
  value,
  options,
  onChange,
}: StudioSelectProps<T>) {
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement | null>(null);
  const selected = options.find((opt) => opt.value === value) ?? options[0];

  useEffect(() => {
    if (!open) return;
    const onDocClick = (e: MouseEvent) => {
      if (rootRef.current && !rootRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    document.addEventListener("mousedown", onDocClick);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDocClick);
      document.removeEventListener("keydown", onKey);
    };
  }, [open]);

  return (
    <div className="studio-select" ref={rootRef}>
      <button
        id={id}
        type="button"
        role="combobox"
        aria-expanded={open}
        aria-haspopup="listbox"
        className={`studio-select-trigger${open ? " open" : ""}`}
        onClick={() => setOpen((cur) => !cur)}
      >
        <span className="studio-select-value">{selected?.label ?? ""}</span>
        <svg
          width="12"
          height="12"
          viewBox="0 0 12 12"
          fill="none"
          aria-hidden="true"
          className={`studio-select-chevron${open ? " open" : ""}`}
        >
          <path
            d="M2.5 4.5L6 8l3.5-3.5"
            stroke="currentColor"
            strokeWidth="1.6"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        </svg>
      </button>
      {open && (
        <div role="listbox" className="studio-select-menu">
          {options.map((opt) => {
            const active = opt.value === value;
            return (
              <button
                key={opt.value}
                type="button"
                role="option"
                aria-selected={active}
                className={`studio-select-option${active ? " active" : ""}`}
                onClick={() => {
                  onChange(opt.value);
                  setOpen(false);
                }}
              >
                {opt.label}
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
}

interface StudioSwitchProps {
  id: string;
  label: string;
  description?: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
}

export function StudioSwitch({ id, label, description, checked, onChange }: StudioSwitchProps) {
  return (
    <div className="switch-row">
      <div className="switch-meta">
        <label htmlFor={id} className="switch-label">
          {label}
        </label>
        {description && <span className="hint-text">{description}</span>}
      </div>
      <button
        id={id}
        type="button"
        role="switch"
        aria-checked={checked}
        className={`studio-switch${checked ? " checked" : ""}`}
        onClick={() => onChange(!checked)}
      >
        <span className="studio-switch-thumb" aria-hidden="true" />
      </button>
    </div>
  );
}

interface StudioRangeProps {
  id: string;
  label: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  unit?: string;
  onChange: (value: number) => void;
}

export function StudioRange({
  id,
  label,
  value,
  min,
  max,
  step = 1,
  unit = "",
  onChange,
}: StudioRangeProps) {
  const clamped = Math.max(min, Math.min(max, value));
  const pct = max > min ? ((clamped - min) / (max - min)) * 100 : 0;
  const style = { "--pct": `${pct}%` } as CSSProperties;

  return (
    <div className="field">
      <div className="range-head">
        <label htmlFor={id}>{label}</label>
        <span className="range-val mono">
          {clamped}
          {unit}
        </span>
      </div>
      <input
        id={id}
        type="range"
        className="studio-range"
        min={min}
        max={max}
        step={step}
        value={clamped}
        style={style}
        onChange={(e) => onChange(Number(e.target.value))}
      />
    </div>
  );
}

interface StudioColorFieldProps {
  id: string;
  label: string;
  value: string;
  onChange: (hex: string) => void;
}

const HEX_RE = /^#[0-9a-fA-F]{6}$/;

export function StudioColorField({ id, label, value, onChange }: StudioColorFieldProps) {
  const [text, setText] = useState(value.toUpperCase());

  useEffect(() => {
    setText(value.toUpperCase());
  }, [value]);

  const safeColor = HEX_RE.test(value) ? value : "#181A1E";

  const handleText = (raw: string) => {
    setText(raw);
    const trimmed = raw.trim();
    const withHash = trimmed.startsWith("#") ? trimmed : `#${trimmed}`;
    if (HEX_RE.test(withHash)) {
      onChange(withHash.toUpperCase());
    }
  };

  return (
    <div className="field">
      <label htmlFor={id}>{label}</label>
      <div className="studio-color-row">
        <label className="studio-color-swatch" style={{ backgroundColor: safeColor }} title={safeColor}>
          <input
            type="color"
            value={safeColor}
            aria-label={`${label}: выбрать цвет`}
            onChange={(e) => onChange(e.target.value.toUpperCase())}
          />
        </label>
        <input
          id={id}
          type="text"
          className="input mono studio-color-hex"
          value={text}
          maxLength={7}
          spellCheck={false}
          onChange={(e) => handleText(e.target.value)}
          onBlur={() => {
            if (!HEX_RE.test(text.trim())) {
              setText(safeColor.toUpperCase());
            }
          }}
        />
      </div>
    </div>
  );
}
