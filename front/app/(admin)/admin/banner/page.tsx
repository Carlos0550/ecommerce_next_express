import type { ReactNode } from "react";
import { redirect } from "next/navigation";

export default function AdminBannerPage(): ReactNode {
  redirect("/admin/tienda");
}
