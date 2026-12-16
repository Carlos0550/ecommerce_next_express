import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render } from "@testing-library/react";
import BannerPage from "./page";

const replace = vi.fn();
const push = vi.fn();
const redirect = vi.fn();
vi.mock("next/navigation", () => ({
  usePathname: () => "/admin/banner",
  useRouter: () => ({ replace, push }),
  redirect: (url: string) => redirect(url),
}));

afterEach(() => {
  cleanup();
  replace.mockReset();
  push.mockReset();
  redirect.mockReset();
});

describe("/admin/banner", () => {
  it("redirige a /admin/tienda", () => {
    try {
      render(<BannerPage />);
    } catch {
      expect(true).toBe(true);
    }
    const destinos = [...replace.mock.calls, ...redirect.mock.calls].map((c) => c[0]);
    expect(destinos).toEqual(["/admin/tienda"]);
  });
});
