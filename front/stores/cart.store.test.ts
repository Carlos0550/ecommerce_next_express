import { beforeEach, describe, expect, it } from "vitest";
import { useCartStore } from "@/stores/cart.store";
import type { Product } from "@/lib/types";

const producto = (parcial: Partial<Product> = {}): Product =>
  ({ id: 1, title: "Labial", price: 100, stock: 10, category_id: 1, images: [], ...parcial }) as Product;

const item = (parcial: Record<string, unknown> = {}) => ({
  product_id: 1,
  title: "Labial",
  price: 100,
  quantity: 2,
  stock: 10,
  ...parcial,
});

const estado = () => useCartStore.getState();

beforeEach(() => useCartStore.setState({ items: [] } as never));

describe("add", () => {
  it("agrega un producto nuevo con su foto y su stock", () => {
    estado().add(producto({ images: [{ id: 1, url: "u.jpg" }] }), 2);
    expect(estado().items).toEqual([{ product_id: 1, quantity: 2, title: "Labial", price: 100, image: "u.jpg", stock: 10 }]);
  });

  it("topa la cantidad en el stock", () => {
    estado().add(producto({ stock: 3 }), 5);
    expect(estado().items[0]!.quantity).toBe(3);
  });

  it("de un producto que ya estaba suma la cantidad y actualiza precio, título y stock", () => {
    useCartStore.setState({ items: [item({ price: 100, quantity: 2, unavailable: true })] } as never);
    estado().add(producto({ price: "150", title: "Labial nuevo", stock: 4 }), 1);
    expect(estado().items).toEqual([
      expect.objectContaining({ quantity: 3, price: 150, title: "Labial nuevo", stock: 4, unavailable: false }),
    ]);
  });

  it("conserva la foto anterior si el producto no trae", () => {
    useCartStore.setState({ items: [item({ image: "vieja.jpg" })] } as never);
    estado().add(producto(), 1);
    expect(estado().items[0]!.image).toBe("vieja.jpg");
  });

  it("sin stock no queda en el carrito", () => {
    estado().add(producto({ stock: 0 }), 1);
    expect(estado().items).toEqual([]);
  });
});

describe("setQty, remove y clear", () => {
  it("setQty respeta el mínimo 1 y el stock", () => {
    useCartStore.setState({ items: [item({ stock: 4 })] } as never);
    estado().setQty(1, 0);
    expect(estado().items[0]!.quantity).toBe(1);
    estado().setQty(1, 9);
    expect(estado().items[0]!.quantity).toBe(4);
  });

  it("remove y clear vacían", () => {
    useCartStore.setState({ items: [item(), item({ product_id: 2 })] } as never);
    estado().remove(1);
    expect(estado().items.map((i) => i.product_id)).toEqual([2]);
    estado().clear();
    expect(estado().items).toEqual([]);
  });
});

describe("count y subtotal", () => {
  it("no cuentan los no disponibles", () => {
    useCartStore.setState({
      items: [item({ quantity: 2, price: 100 }), item({ product_id: 2, quantity: 5, price: 1000, unavailable: true })],
    } as never);
    expect(estado().count()).toBe(2);
    expect(estado().subtotal()).toBe(200);
  });
});

describe("syncProducts", () => {
  it("actualiza el precio y avisa", () => {
    useCartStore.setState({ items: [item()] } as never);
    expect(estado().syncProducts([producto({ price: 120 })])).toBe(true);
    expect(estado().items[0]!.price).toBe(120);
  });

  it("baja la cantidad si no alcanza el stock y avisa", () => {
    useCartStore.setState({ items: [item({ quantity: 5 })] } as never);
    expect(estado().syncProducts([producto({ stock: 2 })])).toBe(true);
    expect(estado().items[0]).toMatchObject({ quantity: 2, stock: 2 });
  });

  it("si solo cambia el stock sobrante, el título o la foto actualiza sin avisar", () => {
    useCartStore.setState({ items: [item({ quantity: 2, stock: 10 })] } as never);
    const cambio = estado().syncProducts([
      producto({ stock: 50, title: "Nuevo", images: [{ id: 1, url: "n.jpg" }] }),
    ]);
    expect(cambio).toBe(false);
    expect(estado().items[0]).toMatchObject({ stock: 50, title: "Nuevo", image: "n.jpg", quantity: 2 });
  });

  it("sin cambios no avisa ni toca nada", () => {
    useCartStore.setState({ items: [item()] } as never);
    const antes = estado().items;
    expect(estado().syncProducts([producto()])).toBe(false);
    expect(estado().items).toBe(antes);
  });

  it("un producto revisado que no viene queda no disponible y avisa", () => {
    useCartStore.setState({ items: [item(), item({ product_id: 2 })] } as never);
    expect(estado().syncProducts([producto()], [1, 2])).toBe(true);
    expect(estado().items.map((i) => i.unavailable)).toEqual([false, true]);
  });

  it("uno ya marcado no avisa de nuevo", () => {
    useCartStore.setState({ items: [item({ unavailable: true })] } as never);
    expect(estado().syncProducts([], [1])).toBe(false);
  });

  it("uno que no se revisó no se marca", () => {
    useCartStore.setState({ items: [item({ product_id: 3 })] } as never);
    expect(estado().syncProducts([producto()], [1])).toBe(false);
    expect(estado().items[0]!.unavailable).toBeUndefined();
  });

  it("uno que vuelve a estar disponible se rehabilita y avisa", () => {
    useCartStore.setState({ items: [item({ unavailable: true })] } as never);
    expect(estado().syncProducts([producto()])).toBe(true);
    expect(estado().items[0]!.unavailable).toBe(false);
  });

  it("uno sin stock disponible se quita del carrito", () => {
    useCartStore.setState({ items: [item()] } as never);
    expect(estado().syncProducts([producto({ stock: 0 })])).toBe(true);
    expect(estado().items).toEqual([]);
  });

  it("sin stock en la respuesta conserva el stock guardado", () => {
    useCartStore.setState({ items: [item({ stock: 7 })] } as never);
    estado().syncProducts([producto({ stock: undefined as never })]);
    expect(estado().items[0]!.stock).toBe(7);
  });
});

describe("casos de borde", () => {
  it("add sin cantidad suma 1 y un producto sin stock numérico no se topa", () => {
    estado().add(producto({ stock: undefined as never }));
    expect(estado().items[0]).toMatchObject({ quantity: 1, stock: undefined });
    estado().add(producto({ stock: undefined as never }), 50);
    expect(estado().items[0]!.quantity).toBe(51);
  });

  it("un precio inválido queda en 0", () => {
    estado().add(producto({ price: "abc" }));
    expect(estado().items[0]!.price).toBe(0);
  });

  it("syncProducts sin ids revisados usa los de los productos recibidos", () => {
    useCartStore.setState({ items: [item({ product_id: 3 })] } as never);
    expect(estado().syncProducts([producto({ id: 9 })])).toBe(false);
  });

  it("setQty de otro producto no toca el resto", () => {
    useCartStore.setState({ items: [item(), item({ product_id: 2, quantity: 1 })] } as never);
    estado().setQty(2, 3);
    expect(estado().items.map((i) => i.quantity)).toEqual([2, 3]);
  });

  it("syncProducts con precio inválido lo deja en 0", () => {
    useCartStore.setState({ items: [item()] } as never);
    estado().syncProducts([producto({ price: "x" })]);
    expect(estado().items[0]!.price).toBe(0);
  });
});

describe("ids de texto (cuid)", () => {
  const cuid = (id: string, parcial: Record<string, unknown> = {}) =>
    ({ id, title: "Labial", price: 100, stock: 10, category_id: "cmcat0001", images: [], ...parcial }) as never as Product;
  const fila = (id: string, parcial: Record<string, unknown> = {}) => ({
    product_id: id,
    title: "Labial",
    price: 100,
    quantity: 2,
    stock: 10,
    ...parcial,
  });

  it("add suma sobre el mismo id de texto y actualiza el precio", () => {
    estado().add(cuid("cmprod0001"), 1);
    estado().add(cuid("cmprod0001", { price: 150 }), 1);
    expect(estado().items).toEqual([expect.objectContaining({ product_id: "cmprod0001", quantity: 2, price: 150 })]);
  });

  it("syncProducts actualiza precio y baja la cantidad por id de texto", () => {
    useCartStore.setState({ items: [fila("cmprod0001", { quantity: 5 }), fila("cmprod0002")] } as never);
    expect(estado().syncProducts([cuid("cmprod0001", { price: 120, stock: 2 }), cuid("cmprod0002")], ["cmprod0001", "cmprod0002"] as never)).toBe(true);
    expect(estado().items[0]).toMatchObject({ product_id: "cmprod0001", price: 120, quantity: 2 });
    expect(estado().items[1]).toMatchObject({ product_id: "cmprod0002", price: 100, quantity: 2 });
  });

  it("marca no disponible solo al id de texto que no vino", () => {
    useCartStore.setState({ items: [fila("cmprod0001"), fila("cmprod0002")] } as never);
    estado().syncProducts([cuid("cmprod0001")], ["cmprod0001", "cmprod0002"] as never);
    expect(estado().items.map((i) => [i.product_id, i.unavailable])).toEqual([["cmprod0001", false], ["cmprod0002", true]]);
  });

  it("setQty y remove funcionan con ids de texto", () => {
    useCartStore.setState({ items: [fila("cmprod0001"), fila("cmprod0002")] } as never);
    estado().setQty("cmprod0002" as never, 4);
    expect(estado().items[1]!.quantity).toBe(4);
    estado().remove("cmprod0001" as never);
    expect(estado().items.map((i) => i.product_id)).toEqual(["cmprod0002"]);
  });
});
