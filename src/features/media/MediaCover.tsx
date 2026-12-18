import { useState } from "react";

function fallbackCover(url: string): string | null {
  if (url.endsWith("/library_600x900.jpg")) {
    return `${url.slice(0, -"/library_600x900.jpg".length)}/header.jpg`;
  }
  return null;
}

export function MediaCover({ title, coverUrl, compact = false, square = false }: {
  title: string; coverUrl: string | null; compact?: boolean; square?: boolean;
}) {
  const [failed, setFailed] = useState<string[]>([]);
  const secondary = coverUrl ? fallbackCover(coverUrl) : null;
  const activeUrl = coverUrl && !failed.includes(coverUrl)
    ? coverUrl
    : secondary && !failed.includes(secondary)
      ? secondary
      : null;
  const size = square ? (compact ? "size-11" : "size-24") : (compact ? "w-16 aspect-[2/3]" : "w-24 aspect-[2/3]");
  return (
    <div aria-hidden="true" className={`grid shrink-0 place-items-center self-start overflow-hidden
      rounded-lg border border-subtle bg-elevated text-xl font-semibold text-secondary ${size}`}>
      {activeUrl ? (
        <img className="h-full min-h-0 w-full object-cover" src={activeUrl} alt="" loading="lazy" decoding="async"
          referrerPolicy="no-referrer" onError={() => setFailed((prev) => [...prev, activeUrl])} />
      ) : Array.from(title.trim())[0]?.toLocaleUpperCase("pt-BR")}
    </div>
  );
}
