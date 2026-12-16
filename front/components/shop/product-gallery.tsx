"use client";

import Image from "next/image";
import { useState } from "react";
import { storageUrl } from "@/lib/api";
import type { ProductImage } from "@/lib/types";

export function ProductGallery({ images, title }: { images: ProductImage[]; title: string }) {
  const [index, setIndex] = useState(0);
  const current = images[index] ?? images[0];

  return (
    <div className={`gal${images.length > 1 ? "" : " una"}`}>
      {images.length > 1 && (
        <div className="gal-min">
          {images.map((im, i) => (
            <button
              key={im.id}
              type="button"
              aria-label={`Ver imagen ${i + 1}`}
              aria-current={i === index}
              onClick={() => setIndex(i)}
            >
              <Image src={storageUrl(im.url)} alt="" fill sizes="84px" />
            </button>
          ))}
        </div>
      )}
      <div className={`gal-main${current ? "" : " sin-foto"}`} data-nombre={current ? undefined : title}>
        {current && (
          <Image
            src={storageUrl(current.url)}
            alt={title}
            fill
            priority
            sizes="(max-width: 900px) 100vw, 50vw"
          />
        )}
      </div>
    </div>
  );
}
