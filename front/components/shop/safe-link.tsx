import Link from "next/link";
import { isSafeHref } from "@/lib/shop/store-config";

export function SafeLink({
  href,
  className,
  children,
}: {
  href: string;
  className?: string;
  children: React.ReactNode;
}) {
  const target = href.trim();
  if (!isSafeHref(target)) return <>{children}</>;
  if (target.startsWith("/")) {
    return (
      <Link href={target} className={className}>
        {children}
      </Link>
    );
  }
  return (
    <a href={target} className={className} rel="noopener noreferrer">
      {children}
    </a>
  );
}
