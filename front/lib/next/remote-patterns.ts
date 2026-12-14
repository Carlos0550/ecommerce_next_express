export type RemotePattern = {
  protocol: "https";
  hostname: string;
  pathname: string;
};

function hostOf(entry: string): string {
  if (!/^[a-z]+:\/\//i.test(entry)) return entry;
  try {
    return new URL(entry).hostname;
  } catch {
    return "";
  }
}

export function remotePatternsFromHosts(raw: string | undefined): RemotePattern[] {
  const hosts = (raw ?? "")
    .split(",")
    .map((entry) => hostOf(entry.trim()))
    .filter((host) => host.length > 0);
  return [...new Set(hosts)].map((hostname) => ({
    protocol: "https",
    hostname,
    pathname: "/**",
  }));
}
