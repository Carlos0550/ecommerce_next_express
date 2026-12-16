import type { CSSProperties } from "react";
import Image from "next/image";
import { sceneFrom, type SceneId } from "@/lib/shop/store-config";

type Texture = { id: "trazo" | "crema"; tint: "a" | "b"; size: string; pos: string };
type Item = { art: string; dx: number; w: number; by: number };
type SceneDef = { bg: "e1" | "e2" | "e3"; tex?: Texture[]; items?: Item[] };

const SCENES: Record<SceneId | "apagada", SceneDef> = {
  trazo: { bg: "e1", tex: [{ id: "trazo", tint: "a", size: "150%", pos: "30% 70%" }] },
  crema: { bg: "e3", tex: [{ id: "crema", tint: "b", size: "cover", pos: "center" }] },
  banner: {
    bg: "e1",
    tex: [{ id: "trazo", tint: "a", size: "135%", pos: "100% 0%" }],
    items: [
      { art: "base", dx: -26, w: 50, by: 91 },
      { art: "labial-podio", dx: 0, w: 58, by: 91 },
      { art: "gloss", dx: 25, w: 50, by: 91 },
    ],
  },
  "labial-grande": { bg: "e2", items: [{ art: "labial", dx: 0, w: 86, by: 97 }] },
  "gloss-grande": { bg: "e2", items: [{ art: "gloss", dx: 0, w: 72, by: 96 }] },
  "base-grande": { bg: "e2", items: [{ art: "base", dx: 0, w: 68, by: 98 }] },
  "paleta-grande": { bg: "e1", items: [{ art: "paleta", dx: 0, w: 67, by: 95 }] },
  "rubor-grande": { bg: "e1", items: [{ art: "rubor", dx: 0, w: 70, by: 94 }] },
  "set-grande": { bg: "e3", items: [{ art: "brochas", dx: 0, w: 74, by: 97 }] },
  "brocha-grande": { bg: "e3", items: [{ art: "brocha", dx: 0, w: 63, by: 99 }] },
  "espejo-grande": { bg: "e2", items: [{ art: "espejo", dx: 0, w: 65, by: 99 }] },
  "serum-grande": { bg: "e1", items: [{ art: "serum", dx: 0, w: 76, by: 98 }] },
  apagada: { bg: "e1", tex: [{ id: "trazo", tint: "a", size: "auto 128%", pos: "55% 100%" }] },
};

export function Photo({
  src,
  alt,
  className,
  sizes = "(max-width: 900px) 100vw, 50vw",
}: {
  src: string;
  alt: string;
  className?: string;
  sizes?: string;
}) {
  return (
    <div className={`escena escena-subida${className ? ` ${className}` : ""}`}>
      <Image src={src} alt={alt} fill sizes={sizes} />
    </div>
  );
}

export function Scene({
  image,
  alt,
  className,
  sizes = "(max-width: 900px) 100vw, 50vw",
}: {
  image: string;
  alt: string;
  className?: string;
  sizes?: string;
}) {
  const id = image === "scene:apagada" ? "apagada" : sceneFrom(image);

  if (id === null) {
    return <Photo src={image} alt={alt} className={className} sizes={sizes} />;
  }

  const def = SCENES[id];
  return (
    <div
      className={`escena bg-${def.bg}${className ? ` ${className}` : ""}`}
      role="img"
      aria-label={alt}
    >
      {def.tex?.map((t) => (
        <span
          key={t.id}
          className="tex"
          style={
            {
              "--tx-img": `url(/tienda/texturas/${t.id}.webp)`,
              "--tx-size": t.size,
              "--tx-pos": t.pos,
              "--tx-color": `var(--tinte-${t.tint})`,
            } as CSSProperties
          }
        />
      ))}
      {def.items?.map((it) => (
        <span
          key={it.art}
          className="escena-item"
          style={{ "--w": it.w, "--dx": it.dx, "--by": it.by } as CSSProperties}
        >
          <Image src={`/tienda/arte/${it.art}.svg`} alt="" width={200} height={240} unoptimized loading="eager" />
        </span>
      ))}
    </div>
  );
}
