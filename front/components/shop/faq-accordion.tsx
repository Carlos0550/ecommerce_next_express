"use client";

import { useState } from "react";
import { ShopIcon } from "@/components/shop/shop-icon";
import type { FAQ } from "@/lib/types";

export function FaqAccordion({ items }: { items: FAQ[] }) {
  const [open, setOpen] = useState<number | null>(items[0]?.id ?? null);
  return (
    <div>
      {items.map((f) => {
        const isOpen = open === f.id;
        return (
          <div key={f.id} className="faq-i">
            <button
              type="button"
              aria-expanded={isOpen}
              aria-controls={`faq-${f.id}`}
              onClick={() => setOpen(isOpen ? null : f.id)}
            >
              <span>{f.question}</span>
              <ShopIcon name="chevron" />
            </button>
            {isOpen && <p id={`faq-${f.id}`}>{f.answer}</p>}
          </div>
        );
      })}
    </div>
  );
}
