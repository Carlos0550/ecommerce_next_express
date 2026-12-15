import { cn } from "@/lib/utils";
import { STORE } from "@/lib/shop/store";

interface Props {
  size?: number;
  showTag?: boolean;
  className?: string;
}

export function BrandLogo({ size = 20, showTag = true, className }: Props) {
  const logoSize = Math.round(size * 2.2);

  return (
    <div className={cn("flex items-center gap-[10px]", className)}>
      {/* eslint-disable-next-line @next/next/no-img-element */}
      <img
        src={STORE.logo}
        alt=""
        width={logoSize}
        height={logoSize}
        style={{ width: logoSize, height: logoSize }}
        className="shrink-0 rounded-[8px] object-cover"
      />
      <div className="flex flex-col leading-none">
        <span
          className="font-grotesk font-semibold tracking-[-0.5px]"
          style={{ fontSize: size, color: "var(--color-text)" }}
        >
          {STORE.name}
        </span>
        {showTag ? (
          <span
            className="mt-[3px] font-medium uppercase tracking-[1.5px]"
            style={{ fontSize: size * 0.42, color: "var(--color-text-dim)" }}
          >
            {STORE.tagline}
          </span>
        ) : null}
      </div>
    </div>
  );
}
