import { Fragment } from "react";
import { Photo, Scene } from "@/components/shop/scene";
import { ProductCard } from "@/components/shop/product-card";
import { SafeLink } from "@/components/shop/safe-link";
import { ShopIcon, type ShopIconName } from "@/components/shop/shop-icon";
import { storageUrl } from "@/lib/api";
import { assignCategoryScenes, isSafeHref, sceneFrom, type Store, type StoreSection } from "@/lib/shop/store-config";
import type { Category, Product } from "@/lib/types";

const BENEFIT_ICONS: Record<string, ShopIconName> = {
  store: "store",
  truck: "truck",
  globe: "globe",
  heart: "heart",
  shield: "shield",
  gift: "gift",
  card: "card",
  star: "star",
};

const hasLink = (label: string | undefined, href: string | undefined) =>
  Boolean(label?.trim()) && isSafeHref((href ?? "").trim());

function Cta({
  label,
  href,
  className,
  arrow = false,
}: {
  label?: string;
  href?: string;
  className: string;
  arrow?: boolean;
}) {
  if (!hasLink(label, href)) return null;
  return (
    <SafeLink href={href ?? ""} className={className}>
      {label}
      {arrow && <ShopIcon name="arrow" />}
    </SafeLink>
  );
}

function Banner({ banner }: { banner: Store["banner"] }) {
  const photo = banner.image && sceneFrom(banner.image) === null ? banner.image : null;
  return (
    <section className={photo ? "hero" : "hero hero-texto"} aria-label="Portada">
      <div className="hero-txt sobre-bloque">
        {banner.eyebrow && <p className="hero-eyebrow caps">{banner.eyebrow}</p>}
        <h1>
          {banner.title_main}
          {banner.title_accent && <em>{banner.title_accent}</em>}
        </h1>
        {banner.subtitle && <p className="bajada">{banner.subtitle}</p>}
        <Cta label={banner.cta_label} href={banner.cta_href} className="btn sobre" arrow />
      </div>
      {photo && (
        <div className="hero-img">
          <Photo src={photo} alt="Portada de Cinnamon" />
        </div>
      )}
    </section>
  );
}

function SectionHead({ title, children }: { title: string; children?: React.ReactNode }) {
  return (
    <div className="sec-cab">
      <h2>{title}</h2>
      {children}
    </div>
  );
}

function Wrap({ children }: { children: React.ReactNode }) {
  return (
    <section className="sec">
      <div className="cont">{children}</div>
    </section>
  );
}

function renderSection(
  section: StoreSection,
  categories: Category[],
  products: Record<string, Product[]>,
) {
  switch (section.type) {
    case "benefits": {
      const items = section.data.items ?? [];
      if (items.length === 0) return null;
      return (
        <section className="benef" aria-label="Beneficios">
          <div className="cont">
            <div className="benef-fila" style={{ "--n": items.length } as React.CSSProperties}>
              {items.map((x, i) => (
                <div className="benef-item" key={i}>
                  <ShopIcon name={BENEFIT_ICONS[x.icon] ?? "star"} />
                  <div>
                    <b>{x.title}</b>
                    <span>{x.detail}</span>
                  </div>
                </div>
              ))}
            </div>
          </div>
        </section>
      );
    }
    case "products": {
      const list = products[section.id] ?? [];
      const shown = section.data.mode === "manual" ? list : list.slice(0, section.data.count === 8 ? 8 : 4);
      if (shown.length === 0) return null;
      return (
        <Wrap>
          <SectionHead title={section.data.title}>
            <SafeLink href="/categoria" className="enlace-ver">
              Ver todo
            </SafeLink>
          </SectionHead>
          <div className="grilla-prod">
            {shown.map((p) => (
              <ProductCard key={p.id} product={p} />
            ))}
          </div>
        </Wrap>
      );
    }
    case "image_text": {
      const panels = section.data.panels ?? [];
      if (panels.length === 0) return null;
      return (
        <Wrap>
          <div className="imgtexto">
            {panels.map((x, i) => (
              <div className={`it-bloque sobre-bloque${panels.length === 1 ? " solo" : ""}`} key={i}>
                <div className="it-txt">
                  <h3>{x.title}</h3>
                  {x.body && <p>{x.body}</p>}
                  <Cta label={x.cta_label} href={x.cta_href} className="btn sobre" />
                </div>
                <div className="it-img">
                  <Scene image={x.image} alt={x.title} />
                </div>
              </div>
            ))}
          </div>
        </Wrap>
      );
    }
    case "categories": {
      if (categories.length === 0) return null;
      const scenes = assignCategoryScenes(categories.filter((c) => !c.image));
      return (
        <Wrap>
          <SectionHead title={section.data.title}>
            <SafeLink href="/categoria" className="enlace-ver">
              Ver todo
            </SafeLink>
          </SectionHead>
          <div className="cats">
            {categories.map((c) => (
              <SafeLink key={c.id} href={`/categoria/${c.slug ?? c.id}`} className="cat">
                {c.image ? (
                  <Photo src={storageUrl(c.image)} alt={c.title} sizes="(max-width: 900px) 50vw, 33vw" />
                ) : (
                  <Scene image={`scene:${scenes.get(c.id) ?? "crema"}`} alt={c.title} />
                )}
                <span className="cat-rot caps">
                  {c.title}
                  <ShopIcon name="arrow" />
                </span>
              </SafeLink>
            ))}
          </div>
        </Wrap>
      );
    }
    case "text":
      return (
        <Wrap>
          <div className="bienvenida">
            <h2>{section.data.title}</h2>
            {section.data.body && <p>{section.data.body}</p>}
            <Cta label={section.data.cta_label} href={section.data.cta_href} className="btn linea" />
          </div>
        </Wrap>
      );
    case "image_grid": {
      const items = section.data.items ?? [];
      return (
        <Wrap>
          <SectionHead title={section.data.title}>
            <Cta label={section.data.link_label} href={section.data.link_href} className="enlace-ver" />
          </SectionHead>
          <div className="grilla-img" style={{ "--n": Math.max(1, items.length) } as React.CSSProperties}>
            {items.map((x, i) => {
              const body = (
                <>
                  <span className="gi-img">
                    <Scene image={x.image} alt={x.title} />
                    <span className="gi-marco" />
                  </span>
                  {x.title && <span className="gi-t">{x.title}</span>}
                </>
              );
              return isSafeHref((x.href ?? "").trim()) ? (
                <SafeLink key={i} href={x.href} className="gi">
                  {body}
                </SafeLink>
              ) : (
                <div key={i} className="gi">
                  {body}
                </div>
              );
            })}
          </div>
        </Wrap>
      );
    }
    default:
      return null;
  }
}

export function HomeView({
  store,
  categories,
  products,
}: {
  store: Store;
  categories: Category[];
  products: Record<string, Product[]>;
}) {
  return (
    <>
      {store.banner.enabled === false ? (
        <h1 className="solo-lectores">Cinnamon</h1>
      ) : (
        <Banner banner={store.banner} />
      )}
      {store.sections
        .filter((s) => !s.hidden)
        .map((s) => (
          <Fragment key={s.id}>{renderSection(s, categories, products)}</Fragment>
        ))}
    </>
  );
}
