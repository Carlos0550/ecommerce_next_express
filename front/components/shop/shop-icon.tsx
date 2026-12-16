const PATHS = {
  store: "M4 9.5V20h16V9.5M3 9.5 4.5 4h15L21 9.5c0 1.4-1.1 2.5-2.5 2.5S16 10.9 16 9.5c0 1.4-1.1 2.5-2.5 2.5S11 10.9 11 9.5C11 10.9 9.9 12 8.5 12S6 10.9 6 9.5c0 1.4-1.1 2.5-2.5 2.5S3 10.9 3 9.5ZM9.5 20v-5h5v5",
  truck:
    "M2 6h12v10H2zM14 9h4l3 3v4h-7zM6.5 19a1.8 1.8 0 1 0 0-3.6 1.8 1.8 0 0 0 0 3.6ZM17.5 19a1.8 1.8 0 1 0 0-3.6 1.8 1.8 0 0 0 0 3.6Z",
  globe:
    "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18ZM3 12h18M12 3c2.6 2.6 3.8 5.6 3.8 9s-1.2 6.4-3.8 9c-2.6-2.6-3.8-5.6-3.8-9S9.4 5.6 12 3Z",
  card: "M4 6h16v12H4zM3 10h18M7 15h4",
  shield: "M12 3 5 6v5.5c0 4.4 3 7.6 7 9.5 4-1.9 7-5.1 7-9.5V6l-7-3ZM9 12l2.2 2.2L15.5 10",
  heart: "M12 20s-7.5-4.6-7.5-10A4.3 4.3 0 0 1 12 7.4 4.3 4.3 0 0 1 19.5 10c0 5.4-7.5 10-7.5 10Z",
  star: "m12 3.5 2.6 5.4 5.9.8-4.3 4.1 1 5.9L12 17l-5.2 2.7 1-5.9-4.3-4.1 5.9-.8L12 3.5Z",
  gift: "M3.5 8.5h17v4h-17zM5 12.5V20h14v-7.5M12 8.5V20M12 8.5C10 8.5 7.5 7.8 7.5 6A2 2 0 0 1 9.5 4C11 4 12 6 12 8.5Zm0 0c2 0 4.5-.7 4.5-2.5a2 2 0 0 0-2-2C13 4 12 6 12 8.5Z",
  search: "M11 4.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13ZM16 16l4.5 4.5",
  user: "M12 4.7a3.8 3.8 0 1 0 0 7.6 3.8 3.8 0 0 0 0-7.6ZM4.5 20c.6-3.8 3.7-6 7.5-6s6.9 2.2 7.5 6",
  bag: "M5 8h14l-1 12H6L5 8ZM9 8V6.5a3 3 0 0 1 6 0V8",
  home: "M4 11 12 4l8 7v9h-5.5v-6h-5v6H4v-9Z",
  grid: "M4 4h6.5v6.5H4zM13.5 4H20v6.5h-6.5zM4 13.5h6.5V20H4zM13.5 13.5H20V20h-6.5z",
  orders: "M6 3h12v18l-3-2-3 2-3-2-3 2V3ZM9 8h6M9 12h6",
  minus: "M6 12h12",
  plus: "M12 6v12M6 12h12",
  arrow: "M4 12h15M13 6l6 6-6 6",
  check: "m5 12.5 4.5 4.5L19 7.5",
  chevron: "m9 6 6 6-6 6",
  copy: "M8 8h11v12H8zM5 16V4h11",
} as const;

export type ShopIconName = keyof typeof PATHS;

export function ShopIcon({ name, className }: { name: ShopIconName; className?: string }) {
  return (
    <svg
      className={className ? `ico ${className}` : "ico"}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.4"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      focusable="false"
    >
      <path d={PATHS[name]} />
    </svg>
  );
}
