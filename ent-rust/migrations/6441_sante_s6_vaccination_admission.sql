-- 6441 — Socle 34 santé, lot S6 (N-1) « Statut vaccinal d'admission » (`34_SANTE.md` §10.9, §14.11 ; SAN-250, SAN-251 ;
-- CSP R3111-8). Réserve 6410–6489 du socle 34, au-dessus de 6440.
--
-- `ent_san_vaccination_admission` : statut d'admission d'un élève d'après le carnet (conforme / provisoire jusqu'au
-- [date, 3 mois au plus] / non conforme), saisi par le secrétariat ou l'infirmerie. **Aucune valence, aucune date de
-- vaccin** (N-2). Ajout seul : un nouveau statut remplace le précédent sans l'effacer ; le statut courant est le dernier.
-- Journal des accès : catégorie `vaccination`.
-- Additive et rejouable ; relations `public.` ; RLS par `ent_rls_poser`.

CREATE TABLE IF NOT EXISTS public.ent_san_vaccination_admission (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    statut TEXT NOT NULL CHECK (statut IN ('conforme', 'provisoire', 'non_conforme')),
    -- Admission provisoire : échéance obligatoire (3 mois au plus, vérifié par le service) ; sinon aucune.
    echeance DATE,
    saisi_par UUID NOT NULL,
    saisi_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_san_vaccination_admission_echeance_chk CHECK ((statut = 'provisoire') = (echeance IS NOT NULL)),
    CONSTRAINT ent_san_vaccination_admission_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_san_vaccination_admission_idx
    ON public.ent_san_vaccination_admission (etablissement_id, eleve_id, saisi_le DESC);
DROP TRIGGER IF EXISTS ent_san_vaccination_admission_ajout_seul_trg ON public.ent_san_vaccination_admission;
CREATE TRIGGER ent_san_vaccination_admission_ajout_seul_trg BEFORE UPDATE OR DELETE ON public.ent_san_vaccination_admission
    FOR EACH ROW EXECUTE FUNCTION public.ent_san_ajout_seul();

ALTER TABLE public.ent_san_acces DROP CONSTRAINT IF EXISTS ent_san_acces_categorie_check;
ALTER TABLE public.ent_san_acces ADD CONSTRAINT ent_san_acces_categorie_check CHECK (categorie IN ('fiche', 'fiche_pdf',
    'pai', 'pai_piece', 'pai_organisation', 'pai_a_reviser', 'passages', 'fiche_urgence', 'fiche_urgence_complete',
    'journal', 'configuration', 'dossier_dpo', 'registre', 'registre_export', 'mouvements', 'consignes',
    'consignes_export', 'trousses', 'crise', 'evictions', 'crise_contacts', 'vaccination')) NOT VALID;

SELECT public.ent_rls_poser(ARRAY['ent_san_vaccination_admission']);
