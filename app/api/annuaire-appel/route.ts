import { NextResponse } from "next/server";
import { getAppSession } from "@/app/lib/app-session";
import { resolveActiveSupervision } from "@/app/lib/supervision";
import { requireTenantId } from "@/app/lib/tenant-scope";
import { createMemoryRateLimiter } from "@/app/lib/memory-rate-limit";
import { MISTRAL_SMALL_MODEL, mistralMessageText } from "@/app/lib/mistral-models";
import { chargerAnnuaire, infosComptesLies } from "@/app/lib/annuaire-appel-store";
import {
  annuairePourIa,
  peutUtiliserAnnuaireAppel,
  questionDeRelance,
  rechercherAnnuaire,
  versFiche,
  type AnnuaireEntree,
} from "@/app/lib/annuaire-appel";

/**
 * « Qui voulez-vous contacter ? » — personnel sauf professeurs.
 * POST JSON { question, parmi? } ou multipart { audio, parmi? } (voix → Voxtral).
 * Réponse : { transcription, resultats, question } ; `question` = relance si plusieurs fiches.
 */

export const dynamic = "force-dynamic";

const headers = { "Cache-Control": "no-store" };
const AUDIO_MAX = 4 * 1024 * 1024;
const MISTRAL_BASE = "https://api.mistral.ai/v1";

const limiter = createMemoryRateLimiter({
  windowMs: 10 * 60 * 1000,
  max: 60,
  name: "annuaire-appel",
});

// Aperçu en direct pendant qu'on parle : transcription seule, sans recherche (quelques appels par phrase).
const limiterApercu = createMemoryRateLimiter({
  windowMs: 10 * 60 * 1000,
  max: 400,
  name: "annuaire-appel-apercu",
});

function err(message: string, status: number) {
  return NextResponse.json({ error: message }, { status, headers });
}

function lireParmi(value: unknown, ids: Set<string>): string[] | undefined {
  let v = value;
  if (typeof v === "string") {
    try {
      v = JSON.parse(v);
    } catch {
      return undefined;
    }
  }
  if (!Array.isArray(v)) return undefined;
  const out = v.filter((x): x is string => typeof x === "string" && ids.has(x)).slice(0, 20);
  return out.length ? out : undefined;
}

async function transcrire(audio: Blob, apiKey: string): Promise<string> {
  const form = new FormData();
  form.append("model", "voxtral-mini-latest");
  form.append("language", "fr");
  const nom = audio instanceof File && /^[\w.-]{1,40}$/.test(audio.name) ? audio.name : "appel.webm";
  form.append("file", audio, nom);
  const res = await fetch(`${MISTRAL_BASE}/audio/transcriptions`, {
    method: "POST",
    headers: { Authorization: `Bearer ${apiKey}` },
    body: form,
  });
  if (!res.ok) throw new Error(`voxtral ${res.status}`);
  const json = (await res.json()) as { text?: unknown };
  return typeof json.text === "string" ? json.text.trim() : "";
}

/** Mistral Small : quand la recherche simple ne trouve rien (nom mal dicté, synonyme). */
async function demanderMistral(
  question: string,
  pool: AnnuaireEntree[],
  apiKey: string,
): Promise<{ ids: string[]; question: string | null }> {
  const res = await fetch(`${MISTRAL_BASE}/chat/completions`, {
    method: "POST",
    headers: { "Content-Type": "application/json", Authorization: `Bearer ${apiKey}` },
    body: JSON.stringify({
      model: MISTRAL_SMALL_MODEL,
      temperature: 0,
      max_tokens: 300,
      response_format: { type: "json_object" },
      messages: [
        {
          role: "system",
          content:
            "Tu aides le personnel d'un établissement scolaire à trouver qui contacter (téléphone ou e-mail) dans l'annuaire " +
            "téléphonique interne ci-dessous (une fiche par ligne : id | nom | fonction | mots-clés). " +
            "La demande vient souvent d'une dictée vocale : les noms propres peuvent être mal écrits, " +
            "rapproche-les à l'oreille. Réponds uniquement en JSON : " +
            '{"ids": [ids des fiches qui correspondent, 6 au plus, meilleure d\'abord], ' +
            '"question": null ou une question courte en français pour départager s\'il reste plusieurs fiches}. ' +
            "N'invente jamais d'id. Si rien ne correspond : ids vide.\n\nAnnuaire :\n" +
            annuairePourIa(pool),
        },
        { role: "user", content: question.slice(0, 300) },
      ],
    }),
  });
  if (!res.ok) throw new Error(`mistral ${res.status}`);
  const json = (await res.json()) as { choices?: Array<{ message?: { content?: unknown } }> };
  const texte = mistralMessageText(json.choices?.[0]?.message?.content);
  const parsed = JSON.parse(texte) as { ids?: unknown; question?: unknown };
  const valides = new Set(pool.map((e) => e.id));
  const ids = Array.isArray(parsed.ids)
    ? parsed.ids.filter((x): x is string => typeof x === "string" && valides.has(x)).slice(0, 6)
    : [];
  const q = typeof parsed.question === "string" && parsed.question.trim() ? parsed.question.trim() : null;
  return { ids, question: q };
}

export async function POST(request: Request) {
  try {
    const session = await getAppSession();
    if (!session) return err("Non autorisé.", 401);
    const user = session.user;
    if (await resolveActiveSupervision({ actorUserId: user.id })) {
      return err("Indisponible en supervision.", 403);
    }
    if (!peutUtiliserAnnuaireAppel(user.roles) || !user.etablissementId) {
      return err("Accès refusé.", 403);
    }
    const tenant = await requireTenantId();
    if (!tenant.ok) return tenant.response;
    if (tenant.ctx.etablissementId !== user.etablissementId) return err("Accès refusé.", 403);

    const contentType = request.headers.get("content-type") || "";
    const form = contentType.includes("multipart/form-data") ? await request.formData() : null;
    const apiKey = process.env.MISTRAL_API_KEY?.trim() || "";

    if (form?.get("apercu") === "1") {
      const audio = form.get("audio");
      if (!(audio instanceof Blob) || audio.size === 0 || audio.size > AUDIO_MAX || !apiKey) {
        return NextResponse.json({ transcription: "" }, { headers });
      }
      if (!(await limiterApercu.allow(user.id))) return NextResponse.json({ transcription: "" }, { headers });
      try {
        return NextResponse.json({ transcription: (await transcrire(audio, apiKey)).slice(0, 300) }, { headers });
      } catch {
        return NextResponse.json({ transcription: "" }, { headers });
      }
    }

    if (!(await limiter.allow(user.id))) {
      return err("Trop de demandes. Réessayez dans quelques minutes.", 429);
    }

    const annuaire = await chargerAnnuaire();
    if (annuaire.length === 0) {
      return NextResponse.json(
        {
          transcription: "",
          resultats: [],
          question: "L'annuaire est vide. Un administrateur peut le remplir dans Paramètres → Annuaire téléphonique.",
        },
        { headers },
      );
    }
    const idsConnus = new Set(annuaire.map((e) => e.id));

    let question = "";
    let parmi: string[] | undefined;

    if (form) {
      parmi = lireParmi(form.get("parmi"), idsConnus);
      const audio = form.get("audio");
      if (!(audio instanceof Blob) || audio.size === 0) return err("Aucun son reçu.", 400);
      if (audio.size > AUDIO_MAX) return err("Enregistrement trop long.", 413);
      if (!apiKey) return err("La reconnaissance vocale n'est pas configurée.", 503);
      try {
        question = await transcrire(audio, apiKey);
      } catch (e) {
        console.error("[annuaire-appel] transcription", (e as Error)?.message);
        return err("Je n'ai pas pu comprendre l'enregistrement. Réessayez ou tapez le nom.", 502);
      }
    } else {
      const body = (await request.json().catch(() => ({}))) as { question?: unknown; parmi?: unknown };
      question = typeof body.question === "string" ? body.question.trim().slice(0, 300) : "";
      parmi = lireParmi(body.parmi, idsConnus);
    }

    if (!question) {
      return NextResponse.json(
        { transcription: "", resultats: [], question: "Je n'ai rien entendu. Qui voulez-vous contacter ?" },
        { headers },
      );
    }

    const pool = parmi ? annuaire.filter((e) => parmi!.includes(e.id)) : annuaire;
    const parId = new Map(annuaire.map((e) => [e.id, e]));
    let ids = rechercherAnnuaire(question, annuaire, parmi).ids;
    let relance: string | null = null;

    // Relance sans réponse claire : on cherche à nouveau dans tout l'annuaire.
    if (ids.length === 0 && parmi) ids = rechercherAnnuaire(question, annuaire).ids;

    if (ids.length === 0 && apiKey) {
      try {
        let ia = await demanderMistral(question, pool, apiKey);
        if (ia.ids.length === 0 && parmi) ia = await demanderMistral(question, annuaire, apiKey);
        ids = ia.ids;
        relance = ia.question;
      } catch (e) {
        console.error("[annuaire-appel] mistral", (e as Error)?.message);
      }
    }

    const resultats = ids.map((id) => parId.get(id)).filter((e): e is AnnuaireEntree => Boolean(e));
    if (resultats.length > 1 && !relance) relance = questionDeRelance(question, resultats);
    if (resultats.length <= 1) relance = null;
    if (resultats.length === 0) relance = `Je n'ai trouvé personne pour « ${question} ». Essayez avec le nom ou la fonction.`;

    // Fiches liées à un compte ScolIA : e-mail et photo du compte, toujours à jour.
    const comptes = await infosComptesLies(
      user.etablissementId,
      resultats.map((e) => e.compteId),
    ).catch(() => new Map<string, { email: string; photo: string | null }>());

    return NextResponse.json(
      {
        transcription: question,
        resultats: resultats.map((e) => versFiche(e, comptes.get(e.compteId))),
        question: relance,
      },
      { headers },
    );
  } catch (error) {
    console.error("[api/annuaire-appel]", error instanceof Error ? error.name : "error");
    return err("Service indisponible.", 503);
  }
}
