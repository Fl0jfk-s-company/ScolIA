import type { Metadata } from "next";
import PortesOuvertesAvisClient from "./PortesOuvertesAvisClient";

export const metadata: Metadata = {
  title: "Votre avis — Portes ouvertes",
  robots: { index: false, follow: false },
  referrer: "no-referrer",
};

export default async function PortesOuvertesAvisPage({
  searchParams,
}: {
  searchParams: Promise<{ t?: string; n?: string }>;
}) {
  const sp = await searchParams;
  const token = typeof sp.t === "string" ? sp.t.slice(0, 100) : "";
  const n = Number(sp.n);
  const initialScore = Number.isInteger(n) && n >= 0 && n <= 10 ? n : null;
  return <PortesOuvertesAvisClient token={token} initialScore={initialScore} />;
}
