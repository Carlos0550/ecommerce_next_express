"use client";

import Link from "next/link";
import { useMutation } from "@tanstack/react-query";
import { useForm } from "react-hook-form";
import { zodResolver } from "@hookform/resolvers/zod";
import { toast } from "sonner";
import { api, unwrapError } from "@/lib/api";
import { Icon } from "@/components/brand";
import { NewPasswordSchema, type NewPasswordInput } from "@/lib/schemas/password";
import { cn } from "@/lib/utils";

type Props = { token: string; cuenta: string | null | undefined };

const FIELDS = [
  { name: "password", label: "Contraseña nueva", autoComplete: "new-password" },
  { name: "confirm", label: "Repetila", autoComplete: "new-password" },
] as const;

export function ResetConfirmForm({ token, cuenta }: Props) {
  const admin = cuenta === "admin";
  const loginHref = admin ? "/admin/login" : "/login";

  const {
    register,
    handleSubmit,
    formState: { errors },
  } = useForm<NewPasswordInput>({
    resolver: zodResolver(NewPasswordSchema),
    defaultValues: { password: "", confirm: "" },
  });

  const mutation = useMutation({
    mutationFn: async (input: NewPasswordInput) => {
      const url = admin
        ? "/admin/password/reset/confirm"
        : "/shop/password/reset/confirm";
      const { data } = await api.post(url, {
        token,
        new_password: input.password,
      });
      return data;
    },
    onError: (err) => toast.error(unwrapError(err)),
  });

  if (mutation.isSuccess) {
    return (
      <div className="flex flex-col items-center text-center">
        <div className="mb-5 flex h-14 w-14 items-center justify-center rounded-2xl bg-[var(--color-accent-soft)]">
          <Icon name="check" size={22} className="text-[var(--color-accent)]" />
        </div>
        <h2 className="font-grotesk text-[22px] font-semibold tracking-[-0.4px] text-[var(--color-text)]">
          Listo, ya podés entrar
        </h2>
        <p className="mt-2 text-[13px] leading-relaxed text-[var(--color-text-dim)]">
          Guardamos tu contraseña nueva.
        </p>
        <Link
          href={loginHref}
          className="mt-6 inline-flex h-11 items-center justify-center gap-2 rounded-xl bg-[var(--color-accent)] px-5 text-[13px] font-semibold text-[var(--color-button-text)] hover:bg-[var(--color-accent-strong)]"
        >
          Ir a iniciar sesión
        </Link>
      </div>
    );
  }

  return (
    <>
      <div className="text-[11px] font-semibold uppercase tracking-[1.5px] text-[var(--color-text-dim)]">
        Recuperar acceso
      </div>
      <h1 className="mb-6 mt-1.5 font-grotesk text-[26px] font-semibold tracking-[-0.5px] text-[var(--color-text)]">
        Elegí tu contraseña nueva
      </h1>
      <p className="mb-6 text-[13px] leading-relaxed text-[var(--color-text-dim)]">
        Tiene que tener al menos 6 caracteres, una minúscula, una mayúscula y
        un número.
      </p>
      <form
        onSubmit={handleSubmit((d) => mutation.mutate(d))}
        className="flex flex-col gap-3.5"
      >
        {FIELDS.map((field) => {
          const error = errors[field.name];
          const id = `reset-${field.name}`;
          return (
            <div key={field.name}>
              <label
                htmlFor={id}
                className="mb-1.5 block text-[11px] font-semibold text-[var(--color-text-dim)]"
              >
                {field.label}
              </label>
              <div
                className={cn(
                  "flex h-11 items-center gap-2 rounded-xl border bg-[var(--color-bg-input)] px-3 transition focus-within:border-[var(--color-accent)]",
                  error
                    ? "border-[var(--color-danger)]"
                    : "border-[var(--color-border)]"
                )}
              >
                <Icon name="lock" size={14} className="text-[var(--color-text-dim)]" />
                <input
                  id={id}
                  {...register(field.name)}
                  type="password"
                  autoComplete={field.autoComplete}
                  className="flex-1 bg-transparent text-[13px] text-[var(--color-text)] outline-none"
                />
              </div>
              {error && (
                <div className="mt-1 text-[11px] text-[var(--color-danger)]">
                  {error.message}
                </div>
              )}
            </div>
          );
        })}
        <button
          type="submit"
          disabled={mutation.isPending}
          className="inline-flex h-12 w-full items-center justify-center gap-2 rounded-xl bg-[var(--color-accent)] text-[14px] font-semibold text-[var(--color-button-text)] transition hover:bg-[var(--color-accent-strong)] disabled:opacity-60"
        >
          Guardar contraseña
        </button>
      </form>
    </>
  );
}
