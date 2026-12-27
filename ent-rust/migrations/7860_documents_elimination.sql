-- Socle 7, lot D9 : élimination des documents en fin de conservation (lots validés du socle 27).
-- L'effacement des fichiers est ÉTEINT par défaut : il attend l'avis du délégué à la protection des données.
CREATE TABLE IF NOT EXISTS public.ent_doc_elimination_reglage (
    etablissement_id UUID PRIMARY KEY CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    effacement_actif BOOLEAN NOT NULL DEFAULT false,
    modifie_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
SELECT ent_rls_poser(ARRAY['ent_doc_elimination_reglage']);

-- Les documents passent par un lot : le catalogue les destine à la destruction (durées fixées par le délégué).
-- Établissement par établissement : sous un rôle soumis à la RLS stricte, une mise à jour globale ne toucherait rien (comme 656).
DO $$
DECLARE
    precedent TEXT := pg_catalog.current_setting('app.etablissement_id', true);
    e UUID;
BEGIN
    FOR e IN SELECT id FROM public.ent_etablissement
             UNION SELECT etablissement_id FROM public.ent_membership LOOP
        PERFORM pg_catalog.set_config('app.etablissement_id', e::text, true);
        UPDATE public.cons_regle SET sort_final = 'destruction'
         WHERE etablissement_id = e AND categorie_code = 'doc.document' AND sort_final = 'autre_socle' AND etat = 'proposee';
    END LOOP;
    PERFORM pg_catalog.set_config('app.etablissement_id', COALESCE(precedent, ''), true);
END
$$;

-- Un document annulé garde la trace de son annulation une fois éliminé (la vérification publique la dit encore).
ALTER TABLE public.ent_doc_document DROP CONSTRAINT IF EXISTS ent_doc_document_annulation_chk;
ALTER TABLE public.ent_doc_document ADD CONSTRAINT ent_doc_document_annulation_chk CHECK (
    (etat = 'annule' AND annule_le IS NOT NULL OR etat = 'elimine' OR etat NOT IN ('annule', 'elimine') AND annule_le IS NULL)
    AND (annule_le IS NULL) = (annule_par IS NULL)
    AND (annule_le IS NULL) = (annule_motif IS NULL));

-- Seule l'élimination (marqueur de transaction) fait passer un document à « éliminé ».
CREATE OR REPLACE FUNCTION ent_doc_document_garde() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_doc_document : suppression interdite (le sort final passe par la conservation, lot D9)'
            USING ERRCODE = '23001';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id
       OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.nature_code IS DISTINCT FROM OLD.nature_code
       OR NEW.entite_id IS DISTINCT FROM OLD.entite_id
       OR NEW.sujet_type IS DISTINCT FROM OLD.sujet_type
       OR NEW.sujet_id IS DISTINCT FROM OLD.sujet_id
       OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id
       OR NEW.personne_id IS DISTINCT FROM OLD.personne_id
       OR NEW.agent_id IS DISTINCT FROM OLD.agent_id
       OR NEW.annee_scolaire_id IS DISTINCT FROM OLD.annee_scolaire_id
       OR NEW.origine IS DISTINCT FROM OLD.origine
       OR NEW.sensibilite IS DISTINCT FROM OLD.sensibilite
       OR NEW.domaine IS DISTINCT FROM OLD.domaine
       OR NEW.titre IS DISTINCT FROM OLD.titre
       OR NEW.titre_neutre IS DISTINCT FROM OLD.titre_neutre
       OR NEW.verification_publique IS DISTINCT FROM OLD.verification_publique
       OR NEW.source_brique IS DISTINCT FROM OLD.source_brique
       OR NEW.source_type IS DISTINCT FROM OLD.source_type
       OR NEW.source_id IS DISTINCT FROM OLD.source_id
       OR NEW.categorie_conservation IS DISTINCT FROM OLD.categorie_conservation
       OR NEW.cree_le IS DISTINCT FROM OLD.cree_le
       OR NEW.cree_par IS DISTINCT FROM OLD.cree_par THEN
        RAISE EXCEPTION 'ent_doc_document : identité du document immuable' USING ERRCODE = '23001';
    END IF;
    -- Numéro : attribué une seule fois, à l'émission.
    IF OLD.numero IS NOT NULL AND (NEW.numero IS DISTINCT FROM OLD.numero
                                   OR NEW.numero_annee IS DISTINCT FROM OLD.numero_annee
                                   OR NEW.serie_code IS DISTINCT FROM OLD.serie_code) THEN
        RAISE EXCEPTION 'ent_doc_document : numéro immuable' USING ERRCODE = '23001';
    END IF;
    -- Transitions admises à ce lot (les états de pièces, gel et sort final viennent avec D5 et D9).
    IF NEW.etat IS DISTINCT FROM OLD.etat
       AND NOT ((OLD.etat = 'brouillon' AND NEW.etat IN ('emis', 'annule'))
             OR (OLD.etat = 'emis' AND NEW.etat IN ('annule', 'gele'))
             OR (OLD.etat = 'gele' AND NEW.etat = 'emis')
             OR (OLD.etat IN ('emis', 'annule') AND NEW.etat = 'elimine'
                 AND COALESCE(current_setting('ent.elimination_documents', true), '') = 'on')) THEN
        RAISE EXCEPTION 'ent_doc_document : transition % → % interdite', OLD.etat, NEW.etat USING ERRCODE = '23001';
    END IF;
    -- La version courante ne fait qu'avancer, d'une version à la fois (jamais en retrait).
    IF NEW.version_courante < OLD.version_courante OR NEW.version_courante > OLD.version_courante + 1 THEN
        RAISE EXCEPTION 'ent_doc_document : la version courante avance d''un pas' USING ERRCODE = '23001';
    END IF;
    -- Un document annulé ou éliminé ne reçoit plus de version.
    IF OLD.etat IN ('annule', 'elimine') AND NEW.version_courante IS DISTINCT FROM OLD.version_courante THEN
        RAISE EXCEPTION 'ent_doc_document : document annulé ou éliminé' USING ERRCODE = '23001';
    END IF;
    RETURN NEW;
END
$$;

-- Les valeurs figées (nom, naissance…) restent en ajout seul, sauf à l'élimination.
CREATE OR REPLACE FUNCTION public.ent_doc_donnee_ajout_seul() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'DELETE' AND current_setting('ent.elimination_documents', true) = 'on' THEN RETURN OLD; END IF;
    RAISE EXCEPTION '% : ajout seul (% interdit)', TG_TABLE_NAME, TG_OP USING ERRCODE = '23001';
END
$$;
DROP TRIGGER IF EXISTS ent_doc_version_donnee_ajout_seul_trg ON public.ent_doc_version_donnee;
CREATE TRIGGER ent_doc_version_donnee_ajout_seul_trg
    BEFORE UPDATE OR DELETE ON public.ent_doc_version_donnee
    FOR EACH ROW EXECUTE FUNCTION public.ent_doc_donnee_ajout_seul();
