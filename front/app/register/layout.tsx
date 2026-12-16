import { StoreScope } from "@/components/shop/store-scope";

export default function Layout({ children }: { children: React.ReactNode }) {
  return <StoreScope>{children}</StoreScope>;
}
