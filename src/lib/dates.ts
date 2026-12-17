export function endOfDay(daysAhead = 0) {
  const date = new Date();
  date.setDate(date.getDate() + daysAhead);
  date.setHours(23, 59, 0, 0);
  return date.toISOString();
}

export function localDateTime(iso: string | null) {
  if (!iso) return "";
  const date = new Date(iso);
  return new Date(date.getTime() - date.getTimezoneOffset() * 60_000).toISOString().slice(0, 16);
}

const dateTime = new Intl.DateTimeFormat("pt-BR", { dateStyle: "short", timeStyle: "short" });
export const formatDateTime = (iso: string) => dateTime.format(new Date(iso));

// Avançar datas civis também funciona em dias que não têm exatamente 24 horas.
export function localDay(date: Date, offset = 0) {
  return new Date(date.getFullYear(), date.getMonth(), date.getDate() + offset);
}

export function localMidnightISO(date: Date) {
  const offset = -date.getTimezoneOffset();
  const pad = (value: number) => String(value).padStart(2, "0");
  const zone = pad(Math.floor(Math.abs(offset) / 60)) + ":" + pad(Math.abs(offset) % 60);
  return localDateTime(date.toISOString()) + ":00" + (offset < 0 ? "-" : "+") + zone;
}
