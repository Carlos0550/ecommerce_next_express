"use client";

import { useEffect, useState } from "react";

export function PhotoImg({ file, className }: { file: File; className?: string }) {
  const [url, setUrl] = useState<string | null>(null);

  useEffect(() => {
    if (typeof URL.createObjectURL !== "function") return;
    const u = URL.createObjectURL(file);
    // eslint-disable-next-line react-hooks/set-state-in-effect
    setUrl(u);
    return () => {
      if (typeof URL.revokeObjectURL === "function") URL.revokeObjectURL(u);
    };
  }, [file]);

  if (!url) {
    return <span className={className} aria-hidden="true" />;
  }
  // eslint-disable-next-line @next/next/no-img-element
  return <img src={url} alt="" className={className} />;
}
