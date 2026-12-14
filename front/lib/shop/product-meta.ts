import { formatARS } from "@/lib/utils";

export function productMetaDescription(
  title: string,
  price: string | number,
  businessName: string | null | undefined
): string {
  const base = `${title} — ${formatARS(price)}`;
  const name = businessName?.trim();
  return name ? `${base} en ${name}` : base;
}
