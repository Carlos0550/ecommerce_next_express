import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import { Photo, Scene } from "@/components/shop/scene";

afterEach(cleanup);

describe("Scene", () => {
  it("una URL se muestra como foto con su alt", () => {
    render(<Scene image="https://cdn.test/foto.jpg" alt="Labial rojo" />);
    const foto = screen.getByRole("img", { name: "Labial rojo" });
    expect(foto.tagName).toBe("IMG");
    expect(foto.getAttribute("src")).toContain("cdn.test");
  });

  it("una escena se dibuja con su alt", () => {
    render(<Scene image="scene:labial-grande" alt="Labios" />);
    expect(screen.getByRole("img", { name: "Labios" })).toBeInTheDocument();
  });

  it("una escena desconocida se dibuja como crema", () => {
    const desconocida = render(<Scene image="scene:no-existe" alt="x" />).container.innerHTML;
    cleanup();
    const crema = render(<Scene image="scene:crema" alt="x" />).container.innerHTML;
    expect(desconocida).toBe(crema);
  });

  it("escenas distintas se dibujan distinto", () => {
    const a = render(<Scene image="scene:crema" alt="x" />).container.innerHTML;
    cleanup();
    const b = render(<Scene image="scene:labial-grande" alt="x" />).container.innerHTML;
    expect(a).not.toBe(b);
  });

  it("la misma escena se dibuja siempre igual", () => {
    const a = render(<Scene image="scene:rubor-grande" alt="x" />).container.innerHTML;
    cleanup();
    const b = render(<Scene image="scene:rubor-grande" alt="x" />).container.innerHTML;
    expect(a).toBe(b);
  });
});

describe("Scene: casos", () => {
  it("scene:apagada se dibuja con su propio fondo", () => {
    render(<Scene image="scene:apagada" alt="Apagada" />);
    expect(screen.getByRole("img", { name: "Apagada" })).toBeInTheDocument();
  });

  it("acepta una clase extra tanto en escenas como en fotos", () => {
    const a = render(<Scene image="scene:crema" alt="x" className="extra" />).container;
    expect(a.querySelector(".extra")).not.toBeNull();
    cleanup();
    const b = render(<Scene image="https://cdn.test/a.jpg" alt="x" className="extra" />).container;
    expect(b.querySelector(".extra")).not.toBeNull();
  });

  it("Photo muestra la imagen con su alt", () => {
    render(<Photo src="https://cdn.test/p.jpg" alt="Una foto" />);
    expect(screen.getByRole("img", { name: "Una foto" })).toBeInTheDocument();
  });

  it.each(["banner", "trazo", "crema", "labial-grande", "gloss-grande", "base-grande", "paleta-grande", "rubor-grande", "set-grande", "brocha-grande", "espejo-grande", "serum-grande"])(
    "la escena %s se dibuja",
    (id) => {
      render(<Scene image={`scene:${id}`} alt={id} />);
      expect(screen.getByRole("img", { name: id })).toBeInTheDocument();
    },
  );
});
