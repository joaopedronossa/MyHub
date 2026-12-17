// Ilustração vetorial local do briefing.
export function Landscape() {
  return (
    <svg aria-hidden="true" viewBox="0 0 540 180" preserveAspectRatio="none"
      className="pointer-events-none absolute inset-y-0 right-0 hidden h-full w-[42%] md:block">
      <defs>
        <linearGradient id="sky" x2="0" y2="1">
          <stop stopColor="#1b2543" />
          <stop offset=".55" stopColor="#526397" />
          <stop offset="1" stopColor="#e0a693" />
        </linearGradient>
        <linearGradient id="haze">
          <stop stopColor="var(--bg-surface)" />
          <stop offset=".58" stopColor="var(--bg-surface)" stopOpacity="0" />
        </linearGradient>
        <path id="pine" d="M0 0l-4 15 2-1-5 11 4-2-7 13 6-3-9 15 12-4v9h2v-9l12 4-9-15 6 3-7-13 4 2-5-11 2 1Z" />
      </defs>
      <path fill="url(#sky)" d="M0 0h540v180H0z" />
      <g fill="#ffdfa9">
        <circle cx="352" cy="80" r="28" />
        <circle cx="210" cy="58" r="1.2" /><circle cx="419" cy="32" r="1" />
        <circle cx="289" cy="25" r="1" /><circle cx="475" cy="49" r="1.4" />
      </g>
      <path fill="#6478ae" d="M90 94l76-31 45 17 46-11 78 37 51-26 21 6 68-42 65 25v111H90Z" />
      <path fill="#394d7d" d="M50 130l91-66 48 12 33 17 25-1 79 29 52-16 45-10 60-36 57 21v100H50Z" />
      <path fill="#273963" d="M0 85Q113 59 173 95T322 135L420 109Q504 88 540 46V180H0Z" />
      <path fill="#192744" d="M0 80Q111 85 205 129T403 145Q478 116 540 100V180H0Z" />
      <g fill="#101a30">
        <path d="M0 113Q106 98 244 161T540 118V180H0Z" />
        {[[374, 149, .6], [396, 137, .7], [421, 122, 1], [438, 137, .6],
          [455, 109, 1], [474, 77, 1.5], [495, 95, 1], [514, 42, 2], [538, 56, 1.7],
          [169, 107, .7], [189, 102, 1], [211, 124, .65]].map(([x, y, scale]) => (
          <use key={x} href="#pine" transform={`translate(${x} ${y}) scale(${scale})`} />
        ))}
      </g>
      <path fill="url(#haze)" d="M0 0h540v180H0z" />
    </svg>
  );
}
