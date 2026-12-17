import { useState } from "react";

export function MediaCover({ title, coverUrl, compact = false }: {
  title: string; coverUrl: string | null; compact?: boolean;
}) {
  const [failed, setFailed] = useState<string>();
  return (
    <div aria-hidden="true" className={`grid aspect-[2/3] shrink-0 place-items-center self-start overflow-hidden
      rounded-lg border border-subtle bg-elevated text-xl font-semibold text-secondary ${compact ? "w-16" : "w-24"}`}>
      {coverUrl && failed !== coverUrl ? (
        <img className="h-full min-h-0 w-full object-cover" src={coverUrl} alt="" loading="lazy" decoding="async"
          referrerPolicy="no-referrer" onError={() => setFailed(coverUrl)} />
      ) : Array.from(title.trim())[0]?.toLocaleUpperCase("pt-BR")}
    </div>
  );
}
