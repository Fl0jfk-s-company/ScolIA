import type { Metadata } from "next";
import PartenariatEspacePartenaireClient from "@/app/components/partenariats/PartenariatEspacePartenaireClient";
import { getPartnerSpace } from "@/app/lib/partenariats-parcours-db";

export const dynamic = "force-dynamic";

export const metadata: Metadata = {
  title: "Espace partenaire",
  robots: { index: false, follow: false },
  referrer: "no-referrer",
};

type Props = { params: Promise<{ token: string }> };

export default async function PartenariatEspacePartenairePage({ params }: Props) {
  const { token } = await params;
  const space = await getPartnerSpace(token);

  if (!space) {
    return (
      <div className="min-h-screen bg-[linear-gradient(180deg,#f8fafc,#eef2ff)]">
        <div className="mx-auto max-w-xl px-4 py-16">
          <div className="rounded-2xl bg-white p-6 text-center shadow-sm ring-1 ring-slate-200">
            <h1 className="text-xl font-black text-slate-900">Lien invalide ou désactivé</h1>
            <p className="mt-2 text-sm text-slate-600">
              Ce lien ne fonctionne plus. Contactez l’établissement pour obtenir un nouveau lien.
            </p>
          </div>
        </div>
      </div>
    );
  }

  return <PartenariatEspacePartenaireClient token={token} initialSpace={space} />;
}
