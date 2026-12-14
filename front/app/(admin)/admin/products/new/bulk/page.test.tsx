import { describe, expect, it, vi } from "vitest";
import BulkNewProductPage from "@/app/(admin)/admin/products/new/bulk/page";

const redirect = vi.hoisted(() => vi.fn());

vi.mock("next/navigation", () => ({ redirect }));

describe("/admin/products/new/bulk", () => {
  it("redirige a /admin/products/new", () => {
    BulkNewProductPage();
    expect(redirect).toHaveBeenCalledTimes(1);
    expect(redirect).toHaveBeenCalledWith("/admin/products/new");
  });
});
