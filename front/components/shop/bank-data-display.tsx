"use client";

import { useState } from "react";
import { toast } from "sonner";
import { ShopIcon } from "@/components/shop/shop-icon";
import type { BankData } from "@/lib/types";

type Props = {
  accounts: BankData[] | null | undefined;
};

export function BankDataDisplay({ accounts }: Props) {
  const list = (accounts ?? []).filter(
    (a) => a.bank_name || a.account_holder || a.account_number || a.cbu || a.alias,
  );

  if (list.length === 0) {
    return (
      <div className="aviso-carga">
        El negocio aún no cargó datos bancarios. Elegí otro método o contactanos.
      </div>
    );
  }

  return (
    <div className="banc-caja">
      <div className="banc-tit">Datos para transferencia</div>
      {list.map((a, i) => (
        <div className="banc" key={a.id ?? i}>
          <BankRow label="Banco" value={a.bank_name || "Banco"} />
          {a.account_holder && <BankRow label="Titular" value={a.account_holder} />}
          {a.cbu && <BankRow label="CBU" value={a.cbu} copy />}
          {a.alias && <BankRow label="Alias" value={a.alias} copy />}
          {a.account_number && <BankRow label="Nº cuenta" value={a.account_number} copy />}
        </div>
      ))}
      <p className="nota-banc">
        Realizá la transferencia y confirmá tu pedido. Te contactaremos para verificar el comprobante.
      </p>
    </div>
  );
}

function BankRow({ label, value, copy }: { label: string; value: string; copy?: boolean }) {
  const [copied, setCopied] = useState(false);

  const onCopy = async () => {
    try {
      await navigator.clipboard.writeText(value);
      setCopied(true);
      toast.success(`${label} copiado`);
      setTimeout(() => setCopied(false), 1600);
    } catch {
      toast.error("No pudimos copiar al portapapeles");
    }
  };

  return (
    <div>
      <span>{label}</span>
      <b>{value}</b>
      {copy && (
        <button type="button" className="copiar" onClick={onCopy} aria-label={`Copiar ${label}`}>
          <ShopIcon name={copied ? "check" : "copy"} className="chico" />
          {copied ? "Copiado" : "Copiar"}
        </button>
      )}
    </div>
  );
}
