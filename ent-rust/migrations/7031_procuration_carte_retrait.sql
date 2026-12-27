-- 9991 (provisoire) — Socle 4, lot A5 : procuration temporaire (ADM-83, R-A16) et carte de retrait (ADM-92, R-A15).
-- La fiche de secours (ADM-91) n'a pas de table : elle est produite à la demande et journalisée.
-- La procuration vaut à la remise par la fonction unique `ent_internat_remise` (porte « procuration », interdictions
-- toujours prioritaires ; l'acte tombe avec le droit de celui qui l'a demandé). Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_procuration (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    -- Identité déclarée par le titulaire ; la fiche personne n'est rattachée ou créée qu'à la validation.
    nom TEXT NOT NULL CHECK (length(btrim(nom)) BETWEEN 1 AND 120),
    prenom TEXT NOT NULL CHECK (length(btrim(prenom)) BETWEEN 1 AND 120),
    telephone TEXT CHECK (telephone IS NULL OR length(telephone) <= 40),
    relation TEXT NOT NULL CHECK (length(btrim(relation)) BETWEEN 1 AND 60),
    personne_id UUID,
    demande_par_personne_id UUID NOT NULL,
    demande_par_user_id UUID NOT NULL,
    du DATE NOT NULL,
    au DATE NOT NULL,
    droits TEXT[] NOT NULL CHECK (cardinality(droits) >= 1
        AND droits <@ ARRAY['signer_quotidien', 'justifier_absence', 'remise', 'recevoir_urgences']::text[]),
    statut TEXT NOT NULL DEFAULT 'demandee' CHECK (statut IN ('demandee', 'active', 'refusee', 'revoquee')),
    decide_par UUID,
    decide_le TIMESTAMPTZ,
    refus_motif TEXT CHECK (refus_motif IS NULL OR length(refus_motif) <= 300),
    revoque_par UUID,
    revoque_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_procuration_dates_chk CHECK (au >= du AND au <= (du + interval '3 months')::date),
    CONSTRAINT ent_procuration_active_chk CHECK (statut <> 'active' OR personne_id IS NOT NULL),
    CONSTRAINT ent_procuration_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_procuration_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id),
    CONSTRAINT ent_procuration_personne_fk FOREIGN KEY (etablissement_id, personne_id)
        REFERENCES public.ent_personne (etablissement_id, id),
    CONSTRAINT ent_procuration_demandeur_fk FOREIGN KEY (etablissement_id, demande_par_personne_id)
        REFERENCES public.ent_personne (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_procuration_eleve_idx
    ON public.ent_procuration (etablissement_id, eleve_id) WHERE statut IN ('demandee', 'active');
CREATE INDEX IF NOT EXISTS ent_procuration_demandeur_idx
    ON public.ent_procuration (etablissement_id, demande_par_user_id);

CREATE TABLE IF NOT EXISTS public.ent_carte_retrait (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    personne_id UUID NOT NULL,
    -- SHA-256 du code : le code lui-même n'est jamais conservé.
    empreinte TEXT NOT NULL CHECK (empreinte ~ '^[0-9a-f]{64}$'),
    emise_par UUID NOT NULL,
    emise_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    expire_le DATE NOT NULL,
    revoquee_par UUID,
    revoquee_le TIMESTAMPTZ,
    CONSTRAINT ent_carte_retrait_empreinte_uq UNIQUE (empreinte),
    CONSTRAINT ent_carte_retrait_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id),
    CONSTRAINT ent_carte_retrait_personne_fk FOREIGN KEY (etablissement_id, personne_id)
        REFERENCES public.ent_personne (etablissement_id, id)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_carte_retrait_active_uq
    ON public.ent_carte_retrait (etablissement_id, eleve_id, personne_id) WHERE revoquee_le IS NULL;

-- Porte unique de remise : même définition que 2827 plus la porte « procuration ». Relations qualifiées et aucune
-- clause `SET` (fonction listée dans QUALIFIEES par 690 : inlinée).
CREATE OR REPLACE FUNCTION ent_internat_remise(
    p_etab UUID, p_eleve UUID, p_personne UUID, p_jour DATE, p_sans_cible_levee BOOLEAN)
RETURNS TABLE (code TEXT, relation TEXT) LANGUAGE sql STABLE AS $$
    WITH base AS (
        SELECT ent_internat_personne_visee(p_etab, p_eleve, p_personne, p_jour) IS NOT NULL AS visee,
               (NOT p_sans_cible_levee
                AND ent_internat_interdiction_sans_cible(p_etab, p_eleve, p_jour, false) IS NOT NULL) AS sans_cible,
               (SELECT x.rel FROM (
                    SELECT 1 AS ord, COALESCE(NULLIF(btrim(l.lien), ''), 'titulaire') AS rel
                      FROM public.ent_eleve_lien l
                      JOIN public.ent_personne p ON p.etablissement_id = l.etablissement_id AND p.id = l.personne_id
                     WHERE l.etablissement_id = p_etab AND l.eleve_id = p_eleve AND l.personne_id = p_personne
                       AND l.suspendu_le IS NULL AND l.autorite_parentale AND COALESCE(l.garde, '') <> 'aucune'
                       AND (l.date_debut IS NULL OR l.date_debut <= p_jour)
                       AND (l.date_fin IS NULL OR l.date_fin >= p_jour)
                       AND p.fusionnee_dans IS NULL
                    UNION ALL
                    SELECT 2, COALESCE(NULLIF(btrim(c.relation), ''), 'personne autorisée')
                      FROM public.ent_eleve_contact_urgence c
                      JOIN public.ent_personne p ON p.etablissement_id = c.etablissement_id AND p.id = c.personne_id
                     WHERE c.etablissement_id = p_etab AND c.eleve_id = p_eleve AND c.personne_id = p_personne
                       AND c.peut_recuperer AND c.statut = 'valide' AND p.fusionnee_dans IS NULL
                       AND NOT ent_internat_lien_ecarte(p_etab, p_eleve, p_personne, p_jour)
                       AND NOT ent_internat_contact_suspect(p_etab, p_eleve, p_personne, p_jour)
                    UNION ALL
                    SELECT 3, 'tiers autorisé'
                      FROM public.ent_internat_tiers_autorise t
                      JOIN public.ent_personne p ON p.etablissement_id = t.etablissement_id AND p.id = t.personne_id
                     WHERE t.etablissement_id = p_etab AND t.eleve_id = p_eleve AND t.personne_id = p_personne
                       AND t.statut = 'actif' AND t.du <= p_jour AND t.au >= p_jour AND p.fusionnee_dans IS NULL
                       AND NOT ent_internat_lien_ecarte(p_etab, p_eleve, p_personne, p_jour)
                       AND GREATEST(
                            ent_internat_personne_visee(p_etab, p_eleve, t.demande_par_personne_id, p_jour),
                            ent_internat_perte_droit(p_etab, p_eleve, ARRAY[t.demande_par_personne_id], NULL,
                                                     p_jour, true)) IS NULL
                    UNION ALL
                    SELECT 4, 'procuration'
                      FROM public.ent_procuration pr
                      JOIN public.ent_personne p ON p.etablissement_id = pr.etablissement_id AND p.id = pr.personne_id
                     WHERE pr.etablissement_id = p_etab AND pr.eleve_id = p_eleve AND pr.personne_id = p_personne
                       AND pr.statut = 'active' AND 'remise' = ANY (pr.droits)
                       AND pr.du <= p_jour AND pr.au >= p_jour AND p.fusionnee_dans IS NULL
                       AND NOT ent_internat_lien_ecarte(p_etab, p_eleve, p_personne, p_jour)
                       AND GREATEST(
                            ent_internat_personne_visee(p_etab, p_eleve, pr.demande_par_personne_id, p_jour),
                            ent_internat_perte_droit(p_etab, p_eleve, ARRAY[pr.demande_par_personne_id], NULL,
                                                     p_jour, true)) IS NULL
                ) x ORDER BY x.ord, x.rel LIMIT 1) AS rel
    )
    SELECT CASE WHEN visee THEN 'interdite'
                WHEN sans_cible THEN 'sans_cible'
                WHEN rel IS NOT NULL THEN 'autorisee'
                ELSE 'non_autorisee' END,
           CASE WHEN visee OR sans_cible THEN NULL ELSE rel END
      FROM base
$$;

SELECT public.ent_rls_poser(ARRAY['ent_procuration', 'ent_carte_retrait']);
