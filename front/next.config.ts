import type { NextConfig } from "next";
import path from "node:path";
import { remotePatternsFromHosts } from "./lib/next/remote-patterns";

const nextConfig: NextConfig = {
  turbopack: {
    root: path.resolve(__dirname),
  },
  images: {
    remotePatterns: [
      { protocol: "http", hostname: "localhost", port: "9000", pathname: "/images/**" },
      { protocol: "http", hostname: "127.0.0.1", port: "9000", pathname: "/images/**" },
      { protocol: "http", hostname: "192.168.18.6", port: "9000", pathname: "/images/**" },
      { protocol: "https", hostname: "**.railway.app", pathname: "/api/storage/**" },
      { protocol: "https", hostname: "**.railway.app", pathname: "/images/**" },
      { protocol: "https", hostname: "**.up.railway.app", pathname: "/**" },
      { protocol: "http", hostname: "**.sslip.io", port: "9010", pathname: "/images/**" },
      { protocol: "https", hostname: "**.sslip.io", port: "9010", pathname: "/images/**" },
      { protocol: "https", hostname: "s3.cinnamon-makeup.com", pathname: "/images/**" },
      ...remotePatternsFromHosts(process.env.IMAGES_REMOTE_HOSTS),
    ],
    dangerouslyAllowLocalIP: true,
    // En Docker de desarrollo el front no llega a http://localhost:9000 (RustFS),
    // así que el navegador pide las imágenes directo en vez del optimizador.
    unoptimized: process.env.IMAGES_UNOPTIMIZED === "true",
    qualities: [75, 90],
  },
  output: "standalone",
  experimental: {
    optimizePackageImports: ["lucide-react", "date-fns", "recharts"],
  },
};

export default nextConfig;
