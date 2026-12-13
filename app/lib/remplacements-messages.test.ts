import assert from "node:assert/strict";
import test from "node:test";
import {
  buildEmailHtml,
  buildEmailSubject,
  buildEmailText,
  buildSmsText,
  escapeHtml,
  formatDateLongue,
  formatHeure,
  formatJourCourt,
  smsSegmentCount,
} from "@/app/lib/remplacements-messages";

const demande = {
  date: "2026-12-15",
  remplaceLabel: "Mme Dupont <b>",
  note: 'Prévoir "badge" & clés',
  creneaux: [
    { debut: "14:00", fin: "17:00", mission: "Étude", lieu: "Salle 12" },
    { debut: "08:00", fin: "12:00", mission: "Cour <script>", lieu: "" },
  ],
};

test("formats de date et d'heure", () => {
  assert.equal(formatJourCourt("2026-12-15"), "mar 15/12");
  assert.equal(formatDateLongue("2026-12-01"), "mardi 1er décembre 2026");
  assert.equal(formatHeure("08:00"), "8h");
  assert.equal(formatHeure("08:30"), "8h30");
});

test("SMS : format, ordre des plages, pas de nom de la personne remplacée", () => {
  const sms = buildSmsText(demande, "https://x.fr/r/abc");
  assert.equal(sms, "Remplacement mar 15/12 8h-12h, 14h-17h. Dispo ? Repondez : https://x.fr/r/abc");
  assert.ok(!sms.includes("Dupont"));
  assert.equal(smsSegmentCount(sms), 1);
});

test("SMS : reste en 1 segment avec un lien de longueur raisonnable", () => {
  const link = "https://ent.exemple.fr/remplacement-reponse/" + "a".repeat(40);
  const sms = buildSmsText(demande, link);
  assert.equal(smsSegmentCount(sms), 1);
  assert.ok(sms.endsWith(link));
});

test("SMS : lien très long, raccourcit le libellé sans jamais perdre le lien", () => {
  const link = "https://ent.exemple.fr/remplacement-reponse/" + "a".repeat(80);
  const sms = buildSmsText(demande, link);
  assert.ok(sms.endsWith(link));
  assert.ok(sms.length < buildSmsText(demande, "x").length + link.length);
});

test("e-mail : objet et échappement", () => {
  assert.equal(buildEmailSubject(demande), "Remplacement le mardi 15 décembre 2026 — êtes-vous disponible ?");
  const html = buildEmailHtml(demande, "https://x.fr/r/a?b=1&c=\"2\"", "Lycée <X>");
  assert.ok(!html.includes("<script>"));
  assert.ok(!html.includes("<b>"));
  assert.ok(html.includes("Mme Dupont &lt;b&gt;"));
  assert.ok(html.includes("&amp;c=&quot;2&quot;"));
  assert.ok(html.includes("Lycée &lt;X&gt;"));
  assert.ok(html.includes("Répondre"));
});

test("e-mail texte : créneaux, remplacé, note, lien", () => {
  const t = buildEmailText(demande, "https://x.fr/r/a", "Lycée");
  assert.ok(t.includes("- 8h-12h — Cour <script>"));
  assert.ok(t.includes("- 14h-17h — Étude · Salle 12"));
  assert.ok(t.includes("Personne remplacée : Mme Dupont"));
  assert.ok(t.includes("https://x.fr/r/a"));
  assert.ok(t.includes("personnel"));
});

test("escapeHtml", () => {
  assert.equal(escapeHtml(`<a href="x">&'`), "&lt;a href=&quot;x&quot;&gt;&amp;&#39;");
});

import {
  buildDecisionEmailHtml,
  buildDecisionEmailSubject,
  buildDecisionEmailText,
  buildDecisionPush,
  buildSmsAnnulation,
  buildSmsNonRetenu,
  buildSmsRetenu,
} from "@/app/lib/remplacements-messages";

test("SMS décision : 1 segment, sans lien ni nom du remplacé", () => {
  const r = buildSmsRetenu(demande);
  assert.equal(r, "Confirme : remplacement mar 15/12 8h-12h, 14h-17h. Merci !");
  const manyCren = {
    ...demande,
    creneaux: Array.from({ length: 12 }, (_, i) => ({ debut: `0${i % 10}:15`, fin: `1${i % 10}:45` })),
  };
  for (const s of [r, buildSmsRetenu(manyCren), buildSmsNonRetenu(demande), buildSmsAnnulation(demande)]) {
    assert.equal(smsSegmentCount(s), 1);
    assert.ok(!s.includes("Dupont"));
    assert.ok(!s.includes("http"));
  }
  assert.equal(buildSmsNonRetenu(demande), "Remplacement mar 15/12 pourvu. Merci pour votre reponse.");
  assert.equal(buildSmsAnnulation(demande), "Remplacement mar 15/12 annule. Merci.");
});

test("e-mails décision : retenu détaille créneaux et remplacé, HTML échappé", () => {
  const t = buildDecisionEmailText("retenu", demande, "Lycée");
  assert.ok(t.includes("- 8h-12h — Cour <script>"));
  assert.ok(t.includes("- 14h-17h — Étude · Salle 12"));
  assert.ok(t.includes("Personne remplacée : Mme Dupont"));
  const html = buildDecisionEmailHtml("retenu", demande, "Lycée <X>");
  assert.ok(!html.includes("<script>") && !html.includes("<b>"));
  assert.ok(html.includes("Mme Dupont &lt;b&gt;") && html.includes("Lycée &lt;X&gt;"));
  for (const k of ["non_retenu", "annule"] as const) {
    assert.ok(!buildDecisionEmailText(k, demande, "L").includes("Dupont"));
    assert.ok(!buildDecisionEmailHtml(k, demande, "L").includes("Dupont"));
    assert.ok(buildDecisionEmailSubject(k, demande).includes("15 décembre 2026"));
  }
  assert.ok(buildDecisionEmailSubject("retenu", demande).includes("retenu"));
});

test("push décision", () => {
  assert.equal(buildDecisionPush("annule", demande).title, "Remplacement annulé");
  assert.ok(!buildDecisionPush("retenu", demande).body.includes("Dupont"));
});
