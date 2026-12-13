import type { Metadata } from "next";
import PartenariatDossierFamilleClient from "@/app/components/partenariats/PartenariatDossierFamilleClient";
import { getFamilyDossier } from "@/app/lib/partenariats-parcours-db";

export const dynamic = "force-dynamic";

// Le jeton personnel est dans l’URL : ni indexation, ni Referer transmis.
export const metadata: Metadata = {
  title: "Dossier de votre enfant",
  robots: { index: false, follow: false },
  referrer: "no-referrer",
};

type Props = { params: Promise<{ token: string }> };

export default async function PartenariatDossierFamillePage({ params }: Props) {
  const { token } = await params;
  const dossier = await getFamilyDossier(token).catch((e) => {
    console.error("[partenariats/dossier/page]", e);
    return null;
  });

  if (!dossier) {
    return (
      <div className="min-h-screen bg-[radial-gradient(1000px_500px_at_0%_0%,#dbeafe_0%,transparent_50%),linear-gradient(180deg,#f8fafc,#eef2ff)]">
        <div className="mx-auto max-w-xl px-4 py-16">
          <div className="rounded-2xl bg-white/95 p-6 text-center shadow-sm ring-1 ring-slate-200/80">
            <h1 className="text-xl font-semibold text-slate-900">Lien invalide ou expiré</h1>
            <p className="mt-3 text-sm leading-relaxed text-slate-600">
              Ce lien ne permet pas d’ouvrir le dossier. Vérifiez que vous avez bien copié
              l’adresse reçue par e-mail, ou contactez l’établissement pour recevoir un nouveau lien.
            </p>
          </div>
        </div>
      </div>
    );
  }

  return <PartenariatDossierFamilleClient token={token} dossier={dossier} />;
}
