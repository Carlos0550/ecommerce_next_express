import type { ZodType } from "zod";

export type Falla = { path: string; message: string };

export function parsear(schema: ZodType, entrada: unknown) {
  const r = schema.safeParse(entrada);
  if (r.success) return { ok: true as const, data: r.data as unknown, fallas: [] as Falla[] };
  const fallas = r.error.issues.map((i) => ({
    path: i.path.join("."),
    message: i.message,
  }));
  return { ok: false as const, data: undefined, fallas };
}
