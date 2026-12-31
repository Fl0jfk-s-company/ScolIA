-- 8128 — Socle 48, lot CG11 (compléments) : répartition analytique automatique par nature d'article ou par compte. Les règles
-- s'appliquent à la VALIDATION d'une écriture, sur les lignes de charge et de produit que personne n'a réparties sur l'axe : un
-- recalcul en brouillard n'est jamais gêné, une répartition à la main l'emporte.

CREATE TABLE IF NOT EXISTS public.ent_cg_regle_analytique (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    -- Soit un début de numéro de compte, soit une catégorie d'article de facturation.
    compte_prefixe TEXT CHECK (compte_prefixe IS NULL OR compte_prefixe ~ '^[67][0-9]{0,11}$'),
    categorie_article TEXT CHECK (categorie_article IS NULL OR categorie_article IN
        ('scolarite', 'restauration', 'internat', 'activite', 'frais', 'bourse', 'reduction')),
    section_id UUID NOT NULL,
    actif BOOLEAN NOT NULL DEFAULT true,
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_regle_analytique_critere_chk CHECK ((compte_prefixe IS NULL) <> (categorie_article IS NULL)),
    CONSTRAINT ent_cg_regle_analytique_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_regle_analytique_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_regle_analytique_section_fk FOREIGN KEY (etablissement_id, section_id)
        REFERENCES public.ent_cg_section (etablissement_id, id) ON DELETE RESTRICT
);

CREATE OR REPLACE FUNCTION public.ent_trg_cg_ventiler_auto() RETURNS trigger AS $$
BEGIN
    INSERT INTO public.ent_cg_ecriture_analytique (id, etablissement_id, ligne_id, section_id, montant_centimes)
    SELECT gen_random_uuid(), x.etablissement_id, x.ligne_id, x.section_id, x.montant
      FROM (
        SELECT DISTINCT ON (l.id, s.axe_id) l.etablissement_id, l.id AS ligne_id, r.section_id,
               l.debit_centimes + l.credit_centimes AS montant
          FROM public.ent_cg_ecriture_ligne l
          JOIN public.ent_cg_compte c ON c.etablissement_id = l.etablissement_id AND c.id = l.compte_id AND c.classe IN (6, 7)
          JOIN public.ent_cg_regle_analytique r ON r.etablissement_id = l.etablissement_id AND r.entite_id = NEW.entite_id AND r.actif
          JOIN public.ent_cg_section s ON s.etablissement_id = r.etablissement_id AND s.id = r.section_id AND s.actif
         WHERE l.etablissement_id = NEW.etablissement_id AND l.ecriture_id = NEW.id AND l.debit_centimes + l.credit_centimes > 0
           AND ((r.compte_prefixe IS NOT NULL AND c.numero LIKE r.compte_prefixe || '%')
             OR (r.categorie_article IS NOT NULL AND EXISTS (SELECT 1 FROM public.ent_fin_article a
                    WHERE a.etablissement_id = l.etablissement_id AND a.categorie = r.categorie_article AND a.compte_produit = c.numero)))
           AND NOT EXISTS (SELECT 1 FROM public.ent_cg_ecriture_analytique y
                             JOIN public.ent_cg_section z ON z.etablissement_id = y.etablissement_id AND z.id = y.section_id
                            WHERE y.etablissement_id = l.etablissement_id AND y.ligne_id = l.id AND z.axe_id = s.axe_id)
         ORDER BY l.id, s.axe_id, COALESCE(length(r.compte_prefixe), 6) DESC, r.cree_le DESC, r.id
      ) x;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_ventiler_auto ON public.ent_cg_ecriture;
CREATE TRIGGER ent_cg_ventiler_auto BEFORE UPDATE ON public.ent_cg_ecriture
    FOR EACH ROW WHEN (OLD.etat = 'brouillard' AND NEW.etat = 'validee') EXECUTE FUNCTION public.ent_trg_cg_ventiler_auto();

SELECT ent_rls_poser(ARRAY['ent_cg_regle_analytique']);

-- Indicateur de pilotage (socle 47) : charges validées de la période.
INSERT INTO public.ref_pil_indicateur (code, domaine_code, libelle, sensibilite, unite, lecteurs_action) VALUES
    ('finances.charges', 'finances', 'charges comptables validées de la période (euros)', 'S0', 'montant', 'pilotage.lire + facturation.pilotage')
ON CONFLICT (code) DO NOTHING;
INSERT INTO public.ref_pil_indicateur_version (id, indicateur_code, version, valide_du, definition, periode_min, k_defaut, complement)
VALUES (md5('pil:finances.charges:1')::uuid, 'finances.charges', 1, DATE '2026-09-01',
        'charges comptables validées de la période (euros)', 'mois', 5, false)
ON CONFLICT (indicateur_code, version) DO NOTHING;

DO $$
DECLARE
    v_def TEXT;
    v_actions TEXT[];
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO v_def FROM pg_constraint c
     WHERE c.conrelid = 'public.ent_cg_geste'::regclass AND c.conname = 'ent_cg_geste_action_check';
    SELECT COALESCE(array_agg(DISTINCT m[1]), ARRAY[]::TEXT[]) INTO v_actions
      FROM regexp_matches(COALESCE(v_def, ''), '([a-z][a-z0-9]*_[a-z_0-9]+)', 'g') AS m;
    v_actions := v_actions || ARRAY['regle_analytique_creee', 'regle_analytique_desactivee'];
    ALTER TABLE public.ent_cg_geste DROP CONSTRAINT IF EXISTS ent_cg_geste_action_check;
    EXECUTE format('ALTER TABLE public.ent_cg_geste ADD CONSTRAINT ent_cg_geste_action_check CHECK (action = ANY (%L::text[]))',
                   (SELECT array_agg(DISTINCT a) FROM unnest(v_actions) AS a));
END
$$;
