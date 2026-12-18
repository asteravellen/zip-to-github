import type { ReactNode } from "react";
import "./globals.css";

export const metadata = {
  title: "Pouchly",
  description: "Multi-provider AI workspace with MCP tool execution.",
};

export default function RootLayout({ children }: { children: ReactNode }) {
  return (
    <html lang="en">
      <body>{children}</body>
    </html>
  );
}
