"use client";

import { Suspense } from "react";
import { usePathname } from "next/navigation";
import { Announcement } from "@/components/shop/announcement";
import { ReducedHeader } from "@/components/shop/reduced-header";
import { ShopBottomBar } from "@/components/shop/shop-bottom-bar";
import { ShopFooter } from "@/components/shop/shop-footer";
import { ShopHeader } from "@/components/shop/shop-header";
import { StoreClosed } from "@/components/shop/store-closed";
import type { DeliveryOption, StoreAnnouncement } from "@/lib/shop/store-config";
import type { Category } from "@/lib/types";

const ACCOUNT_PATHS = ["/account", "/orders"];

export function ShopChrome({
  closed,
  announcement,
  categories,
  deliveryOptions,
  children,
}: {
  closed: boolean;
  announcement: StoreAnnouncement;
  categories: Category[];
  deliveryOptions: DeliveryOption[];
  children: React.ReactNode;
}) {
  const pathname = usePathname();
  const isAccount = ACCOUNT_PATHS.some((p) => pathname === p || pathname.startsWith(`${p}/`));

  if (closed && !isAccount) {
    return (
      <main id="main">
        <StoreClosed />
      </main>
    );
  }

  if (closed) {
    return (
      <>
        <ReducedHeader />
        <main id="main">{children}</main>
      </>
    );
  }

  return (
    <>
      <Announcement announcement={announcement} />
      <Suspense fallback={null}>
        <ShopHeader categories={categories} />
      </Suspense>
      <main id="main">{children}</main>
      <ShopFooter categories={categories} deliveryOptions={deliveryOptions} />
      <ShopBottomBar />
    </>
  );
}
