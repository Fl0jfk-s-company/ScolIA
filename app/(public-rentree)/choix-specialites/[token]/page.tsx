import type { Metadata } from "next";
import SpeChoixEleveClient from "@/app/components/spe-choix/SpeChoixEleveClient";
import { getEleveDossier } from "@/app/lib/spe-choix-db";

export const dynamic = "force-dynamic";

// Le jeton personnel est dans l'URL : ni indexation, ni Referer transmis.
export const metadata: Metadata = {
  title: "Mes choix de spécialités",
  robots: { index: false, follow: false },
  referrer: "no-referrer",
};

type Props = { params: Promise<{ token: string }> };

export default async function ChoixSpecialitesPage({ params }: Props) {
  const { token } = await params;
  const dossier = await getEleveDossier(token).catch((e) => {
    console.error("[choix-specialites/page]", e);
    return null;
  });
  if (!dossier) {
    return (
      <div className="min-h-screen bg-slate-50">
        <div className="mx-auto max-w-xl px-4 py-16">
          <div className="rounded-2xl bg-white p-6 text-center shadow-sm ring-1 ring-slate-200">
            <h1 className="text-xl font-semibold text-slate-900">QR code invalide ou expiré</h1>
            <p className="mt-3 text-sm leading-relaxed text-slate-600">
              Ce lien ne fonctionne pas (ou plus). Demande à ton professeur principal ou à la vie scolaire de
              te donner un nouveau QR code.
            </p>
          </div>
        </div>
      </div>
    );
  }
  return <SpeChoixEleveClient token={token} initial={dossier} />;
}
