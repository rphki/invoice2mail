export function Icon({ d, size = 20 }: { d: string; size?: number }) {
  return (
    <svg aria-hidden="true" width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" style={{ flex: "none" }}>
      <path d={d} />
    </svg>
  );
}

export const paths = {
  overview: "M3 11.5 12 4l9 7.5M5.5 10v10h13V10",
  invoices: "M6 3h9l4 4v14H6zM14.5 3v5H19M9 12.5h7M9 16.5h7",
  history: "M12 7.5V12l3 2M4.5 12a7.5 7.5 0 1 0 2.4-5.5L4.5 8.700M4.500 4.500v4.200h4.200",
  settings: "M4 7h9M17 7h3M4 17h3M11 17h9M15 4.800v4.400M9 14.800v4.400",
  help: "M12 3.500a8.500 8.500 0 1 0 0 17 8.500 8.500 0 0 0 0-17M9.600 9.500a2.400 2.400 0 1 1 3.500 2.200c-.8.4-1.100.9-1.100 1.800M12 16.500v.1",
  ok: "M5 12.500l4.500 4.500L19 7.500",
  warn: "M12 4 2.800 19.500h18.400zM12 10v4.500M12 17v.1",
  dash: "M6 12h12",
  chev: "M9 6l6 6-6 6",
  cloud: "M7 18.500h10a4 4 0 0 0 .6-7.950A5.700 5.700 0 0 0 6.700 9.800 4.400 4.400 0 0 0 7 18.500M12 9.500v5.500M9.800 13l2.200 2.200 2.200-2.200",
  folder: "M3.500 6h6l2 2.500h9V19h-17z",
  mail: "M3.500 6h17v12.500h-17zM3.500 7l8.500 6.500L20.500 7",
  arrow: "M4 12h16M14 6l6 6-6 6",
};
