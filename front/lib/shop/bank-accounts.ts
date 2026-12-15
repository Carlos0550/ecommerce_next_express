import { api } from "@/lib/api";
import type { BankData } from "@/lib/types";

export const BANK_ACCOUNTS_KEY = ["bank-accounts"];

export async function fetchBankAccounts(): Promise<BankData[]> {
  const { data } = await api.get<{ accounts: BankData[] }>("/bank-accounts");
  return data.accounts;
}
