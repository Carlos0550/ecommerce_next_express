import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import { DEFAULT_STORE, type Store } from "@/lib/shop/store-config";
import FaqPage from "./page";

const server = vi.hoisted(() => ({ fetchStore: vi.fn(), fetchFaqs: vi.fn() }));
vi.mock("@/lib/shop/server", () => server);

afterEach(cleanup);
beforeEach(() => {
  Object.values(server).forEach((f) => f.mockReset());
  server.fetchStore.mockResolvedValue({ ...DEFAULT_STORE } as Store);
});

describe("Preguntas frecuentes", () => {
  it("lista las preguntas", async () => {
    server.fetchFaqs.mockResolvedValue([{ id: 1, question: "¿Hacen envíos?", answer: "Sí, a todo el país." }]);
    render(await FaqPage());
    expect(screen.getByRole("heading", { level: 1, name: "Preguntas frecuentes" })).toBeInTheDocument();
    expect(screen.getByText("¿Hacen envíos?")).toBeInTheDocument();
  });

  it("sin preguntas lo dice", async () => {
    server.fetchFaqs.mockResolvedValue([]);
    render(await FaqPage());
    expect(screen.getByText("Todavía no hay preguntas publicadas")).toBeInTheDocument();
  });

  it.each([
    ["con la tienda apagada", { ...DEFAULT_STORE, visible: false } as Store],
    ["si no se puede leer la configuración", null],
  ])("%s muestra solo el cartel", async (_caso, store) => {
    server.fetchStore.mockResolvedValue(store);
    render(await FaqPage());
    expect(screen.getByText("Tienda por el momento no disponible")).toBeInTheDocument();
    expect(server.fetchFaqs).not.toHaveBeenCalled();
  });
});
