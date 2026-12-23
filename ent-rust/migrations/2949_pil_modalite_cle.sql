-- Socle 47 (pilotage), lot PI4 : une modalité d'axe par clé source et par établissement. Les ports des socles créent leurs modalités à la
-- demande (« niveau 4e » → une ligne) ; l'unicité rend la création idempotente et sans doublon sous concurrence.
-- Additif, idempotent, rejoué à chaque démarrage.

CREATE UNIQUE INDEX IF NOT EXISTS pil_modalite_cle_source_uq
    ON public.pil_modalite (etablissement_id, axe_code, cle_source)
    WHERE cle_source IS NOT NULL;
