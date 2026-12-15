"use client";

import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { api, unwrapError } from "@/lib/api";
import { AdminShell } from "@/components/admin/admin-shell";
import { BankDialog, type BankForm } from "@/components/admin/bank-dialog";
import { ConfirmDialog } from "@/components/admin/confirm-dialog";
import { LoadError } from "@/components/admin/load-error";
import { Icon } from "@/components/brand";
import { BANK_ACCOUNTS_KEY, fetchBankAccounts } from "@/lib/shop/bank-accounts";
import type { BankData } from "@/lib/types";

const iconButton =
  "flex h-8 w-8 items-center justify-center rounded-md border border-[var(--color-border)] bg-[var(--color-bg-card)] hover:bg-[var(--color-bg-input)]";

const toPayload = (account: BankForm | BankData) => ({
  bank_name: account.bank_name,
  account_holder: account.account_holder,
  account_number: account.account_number,
  alias: account.alias || null,
  cbu: account.cbu || null,
});

export default function AdminBankAccountsPage() {
  const accountsQ = useQuery({ queryKey: BANK_ACCOUNTS_KEY, queryFn: fetchBankAccounts });

  return (
    <AdminShell
      title="Cuentas bancarias"
      subtitle="Se muestran al cliente cuando elige pagar por transferencia"
    >
      {accountsQ.isPending ? (
        <div className="rounded-2xl border border-[var(--color-border)] bg-[var(--color-bg-card)] p-10 text-center text-sm text-[var(--color-text-dim)]">
          Cargando…
        </div>
      ) : accountsQ.isError ? (
        <LoadError message="No pudimos cargar las cuentas." onRetry={() => accountsQ.refetch()} />
      ) : (
        <AccountList accounts={accountsQ.data} />
      )}
    </AdminShell>
  );
}

function AccountList({ accounts }: { accounts: BankData[] }) {
  const qc = useQueryClient();
  const [open, setOpen] = useState(false);
  const [editing, setEditing] = useState<BankData | null>(null);
  const [deleting, setDeleting] = useState<BankData | null>(null);

  const saveMut = useMutation({
    mutationFn: async (next: (BankForm | BankData)[]) => {
      const { data } = await api.put<{ accounts: BankData[] }>("/bank-accounts", {
        accounts: next.map(toPayload),
      });
      return data.accounts;
    },
    onSuccess: (saved) => {
      toast.success("Cuentas guardadas");
      qc.setQueryData(BANK_ACCOUNTS_KEY, saved);
      setOpen(false);
      setDeleting(null);
    },
    onError: (err) => toast.error(unwrapError(err)),
  });

  const openDialog = (account: BankData | null) => {
    setEditing(account);
    setOpen(true);
  };

  const handleSave = (values: BankForm) =>
    saveMut.mutate(
      editing ? accounts.map((a) => (a.id === editing.id ? values : a)) : [...accounts, values],
    );

  return (
    <div className="rounded-2xl border border-[var(--color-border)] bg-[var(--color-bg-card)] p-5">
      {accounts.length === 0 ? (
        <div className="rounded-xl border border-dashed border-[var(--color-border)] p-8 text-center">
          <div className="font-grotesk text-[14px] font-semibold text-[var(--color-text)]">
            Sin cuentas cargadas
          </div>
          <div className="mt-1 text-[12px] text-[var(--color-text-dim)]">
            Sumá al menos una para recibir transferencias.
          </div>
          <button
            type="button"
            onClick={() => openDialog(null)}
            className="mt-3 inline-flex items-center gap-1.5 rounded-[10px] bg-[var(--color-accent)] px-3 py-1.5 text-[12px] font-semibold text-[var(--color-button-text)] hover:bg-[var(--color-accent-strong)]"
          >
            <Icon name="plus" size={12} />
            Agregar primera cuenta
          </button>
        </div>
      ) : (
        <>
          <div className="flex justify-end">
            <button
              type="button"
              onClick={() => openDialog(null)}
              className="inline-flex items-center gap-1.5 rounded-[10px] bg-[var(--color-accent)] px-3 py-1.5 text-[12px] font-semibold text-[var(--color-button-text)] hover:bg-[var(--color-accent-strong)]"
            >
              <Icon name="plus" size={12} />
              Agregar cuenta
            </button>
          </div>
          <ul className="mt-4 flex flex-col gap-2">
            {accounts.map((a) => (
              <li
                key={a.id}
                className="flex items-center gap-3 rounded-xl border border-[var(--color-border)] bg-[var(--color-bg-input)] px-3 py-2.5"
              >
                <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-[var(--color-bg-card)] text-[var(--color-accent)]">
                  <Icon name="wallet" size={16} />
                </div>
                <div className="min-w-0 flex-1">
                  <div className="flex flex-wrap items-baseline gap-x-2 gap-y-0.5">
                    <div className="truncate text-[13px] font-semibold text-[var(--color-text)]">
                      {a.bank_name}
                    </div>
                    <div className="truncate text-[11px] text-[var(--color-text-dim)]">
                      {a.account_holder}
                    </div>
                  </div>
                  <div className="mt-0.5 flex flex-wrap gap-x-3 gap-y-0.5 font-mono text-[11px] text-[var(--color-text-dim)]">
                    {a.alias && <span>{a.alias}</span>}
                    {a.cbu && <span>CBU {a.cbu}</span>}
                    <span>Cta {a.account_number}</span>
                  </div>
                </div>
                <div className="flex shrink-0 gap-1.5">
                  <button
                    type="button"
                    onClick={() => openDialog(a)}
                    className={iconButton + " text-[var(--color-text-dim)]"}
                    aria-label={`Editar ${a.bank_name}`}
                  >
                    <Icon name="edit" size={13} />
                  </button>
                  <button
                    type="button"
                    onClick={() => setDeleting(a)}
                    className={iconButton + " text-[var(--color-danger)]"}
                    aria-label={`Eliminar ${a.bank_name}`}
                  >
                    <Icon name="trash" size={13} />
                  </button>
                </div>
              </li>
            ))}
          </ul>
        </>
      )}

      <BankDialog
        open={open}
        onOpenChange={setOpen}
        bank={editing}
        onSave={handleSave}
        busy={saveMut.isPending}
      />

      <ConfirmDialog
        open={!!deleting}
        title="Eliminar cuenta"
        description={
          deleting
            ? `Los clientes dejarán de ver ${deleting.bank_name} (${deleting.account_holder}) al pagar por transferencia.`
            : ""
        }
        confirmLabel="Eliminar"
        tone="danger"
        loading={saveMut.isPending}
        onConfirm={() => saveMut.mutate(accounts.filter((a) => a.id !== deleting?.id))}
        onCancel={() => setDeleting(null)}
      />
    </div>
  );
}
