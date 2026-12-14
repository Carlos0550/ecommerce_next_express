import { redirect } from "next/navigation";

export default function BulkNewProductPage() {
  redirect("/admin/products/new");
}
