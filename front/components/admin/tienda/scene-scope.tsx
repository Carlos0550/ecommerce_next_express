"use client";

import type { CSSProperties } from "react";
import "@/components/shop/tienda.css";
import type { Palette } from "@/lib/shop/store-config";

export const PALETTE_INFO: Record<
  Palette,
  { name: string; vars: Record<string, string>; swatches: string[] }
> = {
  rosa: {
    name: "Rosa",
    vars: {
      "--fondo": "#ffffff",
      "--superficie": "#fbf1f0",
      "--bloque": "#e6c1c0",
      "--barra": "#d9a09f",
      "--texto": "#161314",
      "--boton": "#161314",
      "--detalle": "#b4585f",
      "--tinte-a": "#c9767e",
      "--tinte-b": "#f0c9c6",
      "--tinte-c": "#e2b9a6",
      "--e1": "#f7e6e4",
      "--e2": "#f0d5d3",
      "--e3": "#faefee",
    },
    swatches: ["#ffffff", "#e6c1c0", "#d9a09f", "#161314", "#b4585f"],
  },
  bordo: {
    name: "Bordó",
    vars: {
      "--fondo": "#f8f2ea",
      "--superficie": "#ede2d3",
      "--bloque": "#2e0e12",
      "--barra": "#2e0e12",
      "--texto": "#2a1214",
      "--boton": "#4a1319",
      "--detalle": "#9c7443",
      "--tinte-a": "#7a2733",
      "--tinte-b": "#c9a07f",
      "--tinte-c": "#b98a63",
      "--e1": "#eadbc7",
      "--e2": "#dcc4a6",
      "--e3": "#f1e6d6",
    },
    swatches: ["#f8f2ea", "#ede2d3", "#2e0e12", "#4a1319", "#9c7443"],
  },
  dorado: {
    name: "Dorado",
    vars: {
      "--fondo": "#ffffff",
      "--superficie": "#f6efe6",
      "--bloque": "#d8be9f",
      "--barra": "#6b4e3b",
      "--texto": "#2a211b",
      "--boton": "#6b4e3b",
      "--detalle": "#a67c37",
      "--tinte-a": "#a97a4b",
      "--tinte-b": "#d9b98e",
      "--tinte-c": "#c9a06a",
      "--e1": "#f3e7d6",
      "--e2": "#e7d3b8",
      "--e3": "#f9f2e6",
    },
    swatches: ["#ffffff", "#f6efe6", "#d8be9f", "#6b4e3b", "#a67c37"],
  },
};

export function SceneScope({
  palette = "rosa",
  className,
  style,
  children,
}: {
  palette?: Palette;
  className?: string;
  style?: CSSProperties;
  children: React.ReactNode;
}) {
  return (
    <div
      className={`tienda${className ? ` ${className}` : ""}`}
      style={
        {
          ...PALETTE_INFO[palette].vars,
          minHeight: 0,
          background: "transparent",
          overflow: "hidden",
          ...style,
        } as CSSProperties
      }
    >
      {children}
    </div>
  );
}
