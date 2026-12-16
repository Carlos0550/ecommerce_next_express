import { SafeLink } from "@/components/shop/safe-link";
import type { StoreAnnouncement } from "@/lib/shop/store-config";

export function Announcement({ announcement }: { announcement: StoreAnnouncement }) {
  const text = announcement.text.trim();
  if (!announcement.enabled || !text) return null;

  return (
    <div className="anuncio">
      <p className="caps">
        {announcement.link ? <SafeLink href={announcement.link}>{text}</SafeLink> : text}
      </p>
    </div>
  );
}
