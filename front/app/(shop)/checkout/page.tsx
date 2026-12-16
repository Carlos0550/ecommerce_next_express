"use client";

import { forwardRef, useEffect, useMemo, useState } from "react";
import { useRouter } from "next/navigation";
import Link from "next/link";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useForm, type Resolver } from "react-hook-form";
import { zodResolver } from "@hookform/resolvers/zod";
import { z } from "zod";
import { toast } from "sonner";
import { AxiosError } from "axios";
import { api, unwrapError } from "@/lib/api";
import { useCartStore } from "@/stores/cart.store";
import { useAuthStore } from "@/stores/auth.store";
import { BankDataDisplay } from "@/components/shop/bank-data-display";
import { DeliveryPicker } from "@/components/shop/delivery-picker";
import { ShopIcon } from "@/components/shop/shop-icon";
import { StoreClosed } from "@/components/shop/store-closed";
import { BANK_ACCOUNTS_KEY, fetchBankAccounts } from "@/lib/shop/bank-accounts";
import { deliveryCost } from "@/lib/shop/store-config";
import { STORE_KEY, useStoreQuery } from "@/lib/shop/use-store";
import { CART_CHANGED_NOTICE, useCartSync } from "@/lib/shop/use-cart-sync";
import { formatARS } from "@/lib/utils";
import type { User } from "@/lib/types";

const BaseSchema = z.object({
  name: z.string().min(2, "Requerido"),
  email: z.string().email("Email inválido"),
  phone: z.string().optional(),
});
const AddressSchema = BaseSchema.extend({
  street: z.string().min(3, "Requerido"),
  city: z.string().min(2, "Requerido"),
  postal_code: z.string().min(3, "Requerido"),
});

type Input = {
  name: string;
  email: string;
  phone?: string;
  street?: string;
  city?: string;
  postal_code?: string;
};

const DELIVERY_REQUIRED = "Elegí una forma de entrega";

export default function CheckoutPage() {
  const router = useRouter();
  const qc = useQueryClient();
  const allItems = useCartStore((s) => s.items);
  const items = useMemo(() => allItems.filter((i) => !i.unavailable), [allItems]);
  const { changed, sync } = useCartSync();
  const clear = useCartStore((s) => s.clear);
  const token = useAuthStore((s) => s.token);
  const storedUser = useAuthStore((s) => s.user);
  const storeQ = useStoreQuery();
  const accountsQ = useQuery({ queryKey: BANK_ACCOUNTS_KEY, queryFn: fetchBankAccounts });
  const bankAccounts = accountsQ.data ?? [];
  const [method, setMethod] = useState("TRANSFERENCIA");
  const [receiptFile, setReceiptFile] = useState<File | null>(null);
  const [receiptError, setReceiptError] = useState("");
  const [deliveryId, setDeliveryId] = useState("");
  const [submitted, setSubmitted] = useState(false);
  const [done, setDone] = useState(false);

  const subtotal = items.reduce((n, i) => n + i.price * i.quantity, 0);
  const options = useMemo(
    () => (storeQ.data?.delivery_options ?? []).filter((o) => o.active !== false),
    [storeQ.data],
  );
  const storeReady = storeQ.isSuccess;
  const hasOptions = options.length > 0;
  const selected = options.find((o) => o.id === deliveryId);
  const needsAddress = storeReady && (!hasOptions || selected?.kind === "shipping");
  const coordinate = storeReady && (!hasOptions || selected?.pricing === "arrange");
  const cost = selected ? deliveryCost(selected, subtotal) : 0;
  const total = subtotal + cost;

  const meQ = useQuery({
    queryKey: ["shop", "me"],
    enabled: !!token,
    queryFn: async () => {
      const { data } = await api.get<{ user?: User } & User>("/profile/me");
      return (data?.user ?? data) as User;
    },
  });
  const user = meQ.data ?? storedUser;

  const resolver = zodResolver(needsAddress ? AddressSchema : BaseSchema) as Resolver<Input>;

  const {
    register,
    handleSubmit,
    reset,
    formState: { errors },
  } = useForm<Input>({
    resolver,
    defaultValues: {
      name: storedUser?.name ?? "",
      email: storedUser?.email ?? "",
      phone: storedUser?.phone ?? "",
      street: storedUser?.shipping_street ?? "",
      city: storedUser?.shipping_city ?? "",
      postal_code: storedUser?.shipping_postal_code ?? "",
    },
  });

  useEffect(() => {
    if (!user) return;
    reset({
      name: user.name ?? "",
      email: user.email ?? "",
      phone: user.phone ?? "",
      street: user.shipping_street ?? "",
      city: user.shipping_city ?? "",
      postal_code: user.shipping_postal_code ?? "",
    });
  }, [user, reset]);

  const createMut = useMutation({
    mutationFn: async (customer: Input) => {
      const { data } = await api.post("/orders/create", {
        items: items.map((i) => ({ product_id: i.product_id, quantity: i.quantity })),
        payment_method: method,
        customer: needsAddress
          ? customer
          : { name: customer.name, email: customer.email, phone: customer.phone },
        ...(hasOptions ? { delivery_option_id: deliveryId } : {}),
        expected_total: total,
      });
      const orderId: string | undefined = data?.order_id;
      if (method === "TRANSFERENCIA") {
        if (!orderId) throw new Error("missing_order_id");
        if (!receiptFile) throw new Error("missing_receipt");
        const form = new FormData();
        form.append("file", receiptFile);
        await api.post(`/orders/${orderId}/receipt`, form, {
          headers: { "Content-Type": "multipart/form-data" },
        });
      }
      return data;
    },
    onSuccess: () => {
      toast.success("¡Orden creada!");
      clear();
      setDone(true);
    },
    onError: (err) => {
      toast.error(unwrapError(err));
      const code = err instanceof AxiosError ? (err.response?.data as { error?: string })?.error : undefined;
      if (code === "total_changed" || code === "delivery_unavailable" || code === "insufficient_stock") {
        qc.invalidateQueries({ queryKey: STORE_KEY });
        if (code !== "delivery_unavailable") void sync();
      } else if (code === "store_closed") {
        qc.invalidateQueries({ queryKey: STORE_KEY });
        router.refresh();
      }
    },
  });

  const deliveryError = submitted && hasOptions && !selected ? DELIVERY_REQUIRED : undefined;

  const onValid = (d: Input) => {
    if (!storeReady || items.length === 0) return;
    if (hasOptions && !selected) return;
    if (method === "TRANSFERENCIA" && !receiptFile) {
      setReceiptError("Tenés que adjuntar el comprobante de transferencia");
      return;
    }
    setReceiptError("");
    createMut.mutate(d);
  };

  const onSubmit = (e: React.FormEvent<HTMLFormElement>) => {
    setSubmitted(true);
    return handleSubmit(onValid)(e);
  };

  if (storeQ.data?.visible === false) return <StoreClosed />;

  if (done) {
    return (
      <div className="cont">
        <div className="gracias">
          <span className="marca-ok">
            <ShopIcon name="check" />
          </span>
          <h1>¡Gracias por tu compra!</h1>
          <p>Un administrador se va a poner en contacto para concretar tu orden.</p>
          <p>Te invitamos a revisar tu correo electrónico para ver el resumen de tu compra.</p>
          <button type="button" className="btn" onClick={() => router.push("/")}>
            Volver a la tienda
          </button>
        </div>
      </div>
    );
  }

  if (allItems.length === 0) {
    return (
      <div className="cont">
        <div className="pg-t">
          <h1>Checkout</h1>
        </div>
        <div className="vacio">
          <h2>No hay nada para pagar</h2>
          <p>Tu carrito está vacío.</p>
          <Link className="btn" href="/">
            Ver productos
          </Link>
        </div>
      </div>
    );
  }

  const efectivoNota =
    selected?.kind === "pickup"
      ? "Pagás al retirar"
      : selected?.kind === "shipping"
        ? "Pagás al recibir"
        : "Pagás al retirar o al recibir";
  const transferNota = accountsQ.isPending
    ? "Cargando…"
    : bankAccounts.length > 0
      ? "CBU/Alias disponibles"
      : "No disponible";
  const payLabel = createMut.isPending
    ? "Procesando…"
    : `Pagar ${formatARS(total)}${coordinate ? " + envío" : ""}`;

  return (
    <div className="cont">
      <nav className="mig" aria-label="Ruta">
        <Link href="/">Inicio</Link>
        <span>/</span>
        <Link href="/cart">Carrito</Link>
        <span>/</span>
        <span aria-current="page">Checkout</span>
      </nav>
      <div className="pg-t">
        <h1>Checkout</h1>
      </div>
      {changed && (
        <p className="res-falta" role="status" style={{ marginBottom: 20 }}>
          {CART_CHANGED_NOTICE}
        </p>
      )}
      {items.length === 0 && (
        <p className="err" role="alert" style={{ marginBottom: 20 }}>
          Ya no hay productos disponibles en tu carrito. <Link href="/cart">Volver al carrito</Link>
        </p>
      )}
      <form className="co" onSubmit={onSubmit} noValidate>
        <div>
          <section className="paso">
            <h2>
              <span>1</span>Datos de contacto
            </h2>
            <div className="campos">
              <Field
                label="Nombre completo"
                wide
                autoComplete="name"
                error={errors.name?.message}
                {...register("name")}
              />
              <Field label="Teléfono" type="tel" autoComplete="tel" {...register("phone")} />
              <Field
                label="Email"
                type="email"
                autoComplete="email"
                error={errors.email?.message}
                {...register("email")}
              />
            </div>
          </section>

          <section className="paso">
            <h2>
              <span>2</span>Entrega
            </h2>
            {storeQ.isError ? (
              <div className="aviso-carga" role="alert">
                No pudimos cargar las formas de entrega.
                <button type="button" className="btn linea" onClick={() => storeQ.refetch()}>
                  Reintentar
                </button>
              </div>
            ) : !storeReady ? (
              <div className="aviso-carga">Cargando formas de entrega…</div>
            ) : hasOptions ? (
              <DeliveryPicker
                options={options}
                value={deliveryId}
                onChange={setDeliveryId}
                subtotal={subtotal}
                error={deliveryError}
              />
            ) : (
              <div className="opcion">
                <span />
                <span>
                  <b>Entrega a coordinar</b>
                  <small>Nos ponemos de acuerdo cuando confirmes la compra</small>
                </span>
                <span />
              </div>
            )}
            {needsAddress && (
              <div className="ext">
                <div className="campos">
                  <Field
                    label="Dirección"
                    wide
                    autoComplete="street-address"
                    error={errors.street?.message}
                    {...register("street")}
                  />
                  <Field
                    label="Ciudad"
                    autoComplete="address-level2"
                    error={errors.city?.message}
                    {...register("city")}
                  />
                  <Field
                    label="Código postal"
                    autoComplete="postal-code"
                    inputMode="numeric"
                    error={errors.postal_code?.message}
                    {...register("postal_code")}
                  />
                </div>
              </div>
            )}
          </section>

          <section className="paso">
            <h2>
              <span>3</span>Método de pago
            </h2>
            <div role="radiogroup" aria-label="Método de pago">
              <label className="opcion">
                <input
                  type="radio"
                  name="pago"
                  value="TRANSFERENCIA"
                  checked={method === "TRANSFERENCIA"}
                  onChange={() => setMethod("TRANSFERENCIA")}
                />
                <span>
                  <b>Transferencia</b>
                  <small>{transferNota}</small>
                </span>
                <span />
              </label>
              <label className="opcion">
                <input
                  type="radio"
                  name="pago"
                  value="EFECTIVO"
                  checked={method === "EFECTIVO"}
                  onChange={() => setMethod("EFECTIVO")}
                />
                <span>
                  <b>Efectivo</b>
                  <small>{efectivoNota}</small>
                </span>
                <span />
              </label>
            </div>
            {method === "TRANSFERENCIA" && (
              <div className="ext">
                {accountsQ.isPending ? (
                  <div className="aviso-carga">Cargando datos para transferencia…</div>
                ) : accountsQ.isError ? (
                  <div className="aviso-carga" role="alert">
                    No pudimos cargar los datos para transferencia.
                    <button type="button" className="btn linea" onClick={() => accountsQ.refetch()}>
                      Reintentar
                    </button>
                  </div>
                ) : (
                  <BankDataDisplay accounts={bankAccounts} />
                )}
                <div className={`campo${receiptError ? " error" : ""}`}>
                  <span className="lbl" id="l-comp">
                    Comprobante de transferencia
                  </span>
                  <p className="nota-banc">
                    Subí una imagen del comprobante. Es obligatorio para confirmar tu pedido.
                  </p>
                  <div className="archivo">
                    <input
                      id="f-comp"
                      className="archivo-in"
                      type="file"
                      accept="image/*"
                      aria-labelledby="l-comp"
                      aria-invalid={receiptError ? true : undefined}
                      aria-describedby={receiptError ? "e-comp" : undefined}
                      onChange={(e) => {
                        setReceiptFile(e.target.files?.[0] ?? null);
                        setReceiptError("");
                      }}
                    />
                    <label htmlFor="f-comp" className="btn linea">
                      Elegir archivo
                    </label>
                    <span className="archivo-n">
                      {receiptFile ? `Archivo: ${receiptFile.name}` : "Ningún archivo elegido"}
                    </span>
                  </div>
                  {receiptError && (
                    <span className="err" id="e-comp" role="alert">
                      {receiptError}
                    </span>
                  )}
                </div>
              </div>
            )}
          </section>
        </div>

        <aside className="resumen" aria-label="Resumen de la compra">
          <h2>Resumen</h2>
          <div className="res-items">
            {items.map((i) => (
              <div className="res-it" key={i.product_id}>
                <span>
                  {i.title} × {i.quantity}
                </span>
                <span>{formatARS(i.price * i.quantity)}</span>
              </div>
            ))}
          </div>
          <div className="res-f">
            <span>Subtotal</span>
            <span>{formatARS(subtotal)}</span>
          </div>
          <div className="res-f">
            <span>{selected ? `Entrega · ${selected.name}` : "Entrega"}</span>
            <span>
              {selected
                ? selected.pricing === "arrange"
                  ? "A coordinar"
                  : cost === 0
                    ? "Gratis"
                    : formatARS(cost)
                : storeReady && !hasOptions
                  ? "A coordinar"
                  : "Elegila en el paso 2"}
            </span>
          </div>
          <div className="res-f total">
            <span>Total</span>
            <span>{formatARS(total)}</span>
          </div>
          {coordinate && <p className="res-nota">+ envío a coordinar</p>}
          <button
            type="submit"
            className="btn bloque"
            disabled={createMut.isPending || !storeReady || items.length === 0}
          >
            {payLabel}
          </button>
        </aside>
      </form>
    </div>
  );
}

type FieldProps = React.InputHTMLAttributes<HTMLInputElement> & {
  label: string;
  error?: string;
  wide?: boolean;
};

const Field = forwardRef<HTMLInputElement, FieldProps>(function Field(
  { label, error, wide, id, ...props },
  ref,
) {
  const fieldId = id ?? `f-${props.name}`;
  return (
    <div className={`campo${wide ? " ancho" : ""}${error ? " error" : ""}`}>
      <label htmlFor={fieldId}>{label}</label>
      <input
        id={fieldId}
        ref={ref}
        aria-invalid={error ? true : undefined}
        aria-describedby={error ? `e-${props.name}` : undefined}
        {...props}
      />
      {error && (
        <span className="err" id={`e-${props.name}`} role="alert">
          {error}
        </span>
      )}
    </div>
  );
});
