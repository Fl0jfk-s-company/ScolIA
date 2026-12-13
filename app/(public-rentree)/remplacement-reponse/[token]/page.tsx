import type { Metadata } from "next";
import RemplacementReponseClient from "@/app/components/remplacements/RemplacementReponseClient";

export const dynamic = "force-dynamic";

// Le jeton personnel est dans l'URL : ni indexation, ni Referer transmis.
export const metadata: Metadata = {
  title: "Remplacement : ma réponse",
  robots: { index: false, follow: false },
  referrer: "no-referrer",
};

type Props = { params: Promise<{ token: string }> };

export default async function RemplacementReponsePage({ params }: Props) {
  const { token } = await params;
  return <RemplacementReponseClient token={token} />;
}
