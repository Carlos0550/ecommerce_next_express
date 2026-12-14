import { z } from "zod";

export const PasswordSchema = z
  .string()
  .refine((v) => [...v].length >= 6, "Mínimo 6 caracteres")
  .refine((v) => /[a-z]/.test(v), "Tiene que tener una minúscula")
  .refine((v) => /[A-Z]/.test(v), "Tiene que tener una mayúscula")
  .refine((v) => /[0-9]/.test(v), "Tiene que tener un número");

export const NewPasswordSchema = z
  .object({ password: PasswordSchema, confirm: z.string() })
  .refine((v) => v.password === v.confirm, {
    message: "Las contraseñas no coinciden",
    path: ["confirm"],
  });

export type NewPasswordInput = z.infer<typeof NewPasswordSchema>;
