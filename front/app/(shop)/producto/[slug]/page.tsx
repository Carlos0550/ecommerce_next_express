import type { Metadata } from "next";
import { notFound } from "next/navigation";
import Link from "next/link";
import { StoreClosed } from "@/components/shop/store-closed";
import { AddToCart } from "@/components/shop/add-to-cart";
import { ProductCard } from "@/components/shop/product-card";
import { ProductDeliveries } from "@/components/shop/product-deliveries";
import { ProductGallery } from "@/components/shop/product-gallery";
import {
  fetchPublicProduct,
  fetchPublicProducts,
  fetchStore,
} from "@/lib/shop/server";
import { isStoreOpen } from "@/lib/shop/store-config";
import { STORE } from "@/lib/shop/store";
import { productMetaDescription } from "@/lib/shop/product-meta";
import { formatARS } from "@/lib/utils";
import type { Product } from "@/lib/types";

export const revalidate = 60;

type Params = { slug: string };

export async function generateMetadata({
  params,
}: {
  params: Promise<Params>;
}): Promise<Metadata> {
  const { slug } = await params;
  const store = await fetchStore();
  if (!isStoreOpen(store)) return { title: "Cinnamon" };
  const product = await fetchPublicProduct(slug);
  if (!product) return { title: "Producto" };
  const description = productMetaDescription(product.title, product.price, STORE.name);
  return {
    title: product.title,
    description,
    openGraph: {
      title: product.title,
      description,
      images: product.images?.[0]?.url ? [product.images[0].url] : undefined,
    },
  };
}

async function relatedProducts(product: Product): Promise<Product[]> {
  const same = product.category_id
    ? (await fetchPublicProducts({ categoryId: product.category_id, limit: 5 })).filter(
        (p) => p.id !== product.id,
      )
    : [];
  const related = same.slice(0, 4);
  if (related.length >= 4) return related;
  const taken = new Set([product.id, ...related.map((p) => p.id)]);
  const newest = (await fetchPublicProducts({ limit: 8 })).filter((p) => !taken.has(p.id));
  return [...related, ...newest].slice(0, 4);
}

export default async function ProductPage({ params }: { params: Promise<Params> }) {
  const { slug } = await params;
  const store = await fetchStore();
  if (!isStoreOpen(store)) return <StoreClosed />;
  const product = await fetchPublicProduct(slug);
  if (!product) notFound();

  const related = await relatedProducts(product);
  const images = product.images ?? [];
  const stock = Number(product.stock) || 0;
  const outOfStock = stock <= 0 || product.state === "out_stock";
  const catHref = product.category ? `/categoria/${product.category.slug ?? product.category.id}` : "/categoria";

  return (
    <div className="cont">
      <nav className="mig" aria-label="Ruta">
        <Link href="/">Inicio</Link>
        <span>/</span>
        {product.category?.title ? (
          <>
            <Link href={catHref}>{product.category.title}</Link>
            <span>/</span>
          </>
        ) : (
          <>
            <Link href="/categoria">Catálogo</Link>
            <span>/</span>
          </>
        )}
        <span aria-current="page">{product.title}</span>
      </nav>
      <div className="prod">
        <ProductGallery images={images} title={product.title} />
        <div className="prod-info">
          {product.category?.title && (
            <Link className="tarj-cat" href={catHref} style={{ textDecoration: "none" }}>
              {product.category.title}
            </Link>
          )}
          <h1>{product.title}</h1>
          <div className="prod-precio">{formatARS(Number(product.price))}</div>
          <div className="stock">
            {outOfStock
              ? "Sin stock"
              : `Stock disponible: ${stock} ${stock === 1 ? "unidad" : "unidades"}`}
          </div>
          <AddToCart product={product} />
          <ProductDeliveries options={store.delivery_options ?? []} />
        </div>
      </div>
      {related.length > 0 && (
        <section className="rel">
          <div className="sec-cab">
            <h2>También te puede gustar</h2>
          </div>
          <div className="grilla-prod">
            {related.map((p) => (
              <ProductCard key={p.id} product={p} />
            ))}
          </div>
        </section>
      )}
    </div>
  );
}
