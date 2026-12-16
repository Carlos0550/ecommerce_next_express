import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, screen, within } from "@testing-library/react";
import { api } from "@/lib/api";
import { renderConProviders } from "@/test/render-form";
import AdminDashboardPage from "./page";

vi.mock("next/navigation", () => ({
  usePathname: () => "/admin",
  useRouter: () => ({ replace: vi.fn(), push: vi.fn() }),
}));

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe("Dashboard", () => {
  it("el acceso rápido Tienda lleva a /admin/tienda", async () => {
    vi.spyOn(api, "get").mockResolvedValue({ data: { analytics: { totals: {} }, sales: [] } });
    renderConProviders(<AdminDashboardPage />);
    const caja = (await screen.findByText("Accesos rápidos")).parentElement as HTMLElement;
    expect(within(caja).getByRole("link", { name: "Tienda" })).toHaveAttribute("href", "/admin/tienda");
    expect(within(caja).queryByRole("link", { name: /Banner/ })).not.toBeInTheDocument();
  });
});
