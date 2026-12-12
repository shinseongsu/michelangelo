const PATHS = {
  move: 'M5 3l13 7-6 1.6L9.4 18z',
  frame: 'M7 3v18M17 3v18M3 7h18M3 17h18',
  rectangle: 'M4 5h16v14H4z',
  ellipse: 'M12 4a8 8 0 100 16 8 8 0 000-16z',
  text: 'M5 6V4h14v2M12 4v16M9 20h6',
  image: 'M4 5h16v14H4zM4 16l5-5 4 4 2-2 5 5M15 9.5a.5.5 0 110-1 .5.5 0 010 1z',
  video: 'M3 6h12v12H3zM15 10.5l6-3.5v10l-6-3.5z',
  lottie: 'M3 17c3 0 4-10 9-10s6 10 9 10',
  rive: 'M6 20V4h6a4 4 0 010 8H6M11.5 12L17 20',
  component: 'M12 2.5l3.5 3.5L12 9.5 8.5 6zM12 14.5l3.5 3.5-3.5 3.5-3.5-3.5zM6 8.5L9.5 12 6 15.5 2.5 12zM18 8.5l3.5 3.5-3.5 3.5-3.5-3.5z',
  instance: 'M12 3l9 9-9 9-9-9z',
  monitor: 'M3 5h18v11H3zM9 20h6M12 16v4',
  hand: 'M8 12V6a1.5 1.5 0 013 0v5-7a1.5 1.5 0 013 0v7-5a1.5 1.5 0 013 0v9c0 4-2.5 6-6 6-3 0-4.5-1.5-6-4l-2-4c-.8-1.6 1.4-2.7 2.5-1.3z',
  play: 'M7 4l13 8-13 8z',
  download: 'M12 4v11M7 11l5 5 5-5M5 20h14',
  eye: 'M2 12s4-7 10-7 10 7 10 7-4 7-10 7-10-7-10-7zM12 15a3 3 0 100-6 3 3 0 000 6z',
  eyeOff: 'M3 3l18 18M10 5.2A10 10 0 0112 5c6 0 10 7 10 7a18 18 0 01-3 3.7M6.5 6.8A17 17 0 002 12s4 7 10 7a10 10 0 004.5-1',
  lock: 'M6 11h12v9H6zM8.5 11V7.5a3.5 3.5 0 017 0V11',
  unlock: 'M6 11h12v9H6zM8.5 11V7.5a3.5 3.5 0 016.8-1.2',
  caret: 'M9 6l6 6-6 6',
  plus: 'M12 5v14M5 12h14',
  minus: 'M5 12h14',
  close: 'M6 6l12 12M18 6L6 18',
  check: 'M4 12.5l5 5L20 6.5',
  note: 'M5 4h14v12H10l-5 4z',
  library: 'M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM17 14v6M14 17h6',
  history: 'M4 12a8 8 0 1 0 2.4-5.7M4 4v4h4M12 8v4l3 2',
  branch: 'M7 4v16M7 15a5 5 0 0 0 5-5h2M17 10a2 2 0 1 0 0-.01M7 4a2 2 0 1 0 0 .01',
  arrowRight: 'M4 12h15M13 6l6 6-6 6',
  arrowDown: 'M12 4v15M6 13l6 6 6-6',
  grid: 'M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z',
  alignLeft: 'M4 3v18M8 7h12v4H8zM8 14h7v4H8z',
  alignCenterH: 'M12 3v18M6 7h12v4H6zM8.5 14h7v4h-7z',
  alignRight: 'M20 3v18M4 7h12v4H4zM9 14h7v4H9z',
  alignTop: 'M3 4h18M7 8v12h4V8zM14 8v7h4V8z',
  alignCenterV: 'M3 12h18M7 6v12h4V6zM14 8.5v7h4v-7z',
  alignBottom: 'M3 20h18M7 4v12h4V4zM14 9v7h4V9z',
} as const;

export type IconName = keyof typeof PATHS;

export function Icon({ name, size = 16 }: { name: IconName; size?: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.6"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <path d={PATHS[name]} />
    </svg>
  );
}
