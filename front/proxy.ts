import { NextResponse, type NextRequest } from "next/server";

export function proxy(req: NextRequest) {
  const host = req.headers.get("x-forwarded-host") ?? req.headers.get("host") ?? "";
  if (host.startsWith("admin.") && req.nextUrl.pathname === "/") {
    const proto = req.headers.get("x-forwarded-proto") ?? "https";
    return NextResponse.redirect(`${proto}://${host}/admin`);
  }
  return NextResponse.next();
}

export const config = { matcher: "/" };
