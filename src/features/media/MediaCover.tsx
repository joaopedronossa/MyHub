import { useState } from "react";

export function MediaCover({ title, coverUrl, compact = false, square = false }: {
  title: string; coverUrl: string | null; compact?: boolean; square?: boolean;
}) {
  const [failed, setFailed] = useState<string>();
  const size = square ? (compact ? "size-11" : "size-24") : (compact ? "w-16 aspect-[2/3]" : "w-24 aspect-[2/3]");
  return (
    <div aria-hidden="true" className={`grid shrink-0 place-items-center self-start overflow-hidden
      rounded-lg border border-subtle bg-elevated text-xl font-semibold text-secondary ${size}`}>
      {coverUrl && failed !== coverUrl ? (
        <img className="h-full min-h-0 w-full object-cover" src={coverUrl} alt="" loading="lazy" decoding="async"
          referrerPolicy="no-referrer" onError={() => setFailed(coverUrl)} />
      ) : Array.from(title.trim())[0]?.toLocaleUpperCase("pt-BR")}
    </div>
  );
}
