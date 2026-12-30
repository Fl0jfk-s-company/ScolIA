-- 8630 — Socle 17, lot AN1c : reprise de l'ancien module d'annonces (§28).
--
-- Chaque annonce publiée ou retirée de `ent_annonce` a sa publication (historique et suivi d'auteur au même endroit).
-- Reprise additive, puis écriture miroir par déclencheur, quel que soit le chemin d'écriture de l'ancien module.
-- La **lecture** par les familles et les personnels reste jugée sur `ent_annonce` (audience vivante, mêmes droits) :
-- la publication miroir n'a donc aucun destinataire et n'envoie aucun avis (jamais deux avis pour une information).
-- Un retrait vaut des deux côtés. Une publication miroir ne se corrige pas (elle se retire).

ALTER TABLE public.ent_pub_publication ADD COLUMN IF NOT EXISTS annonce_id UUID;
CREATE UNIQUE INDEX IF NOT EXISTS ent_pub_publication_annonce_uq
    ON public.ent_pub_publication (etablissement_id, annonce_id) WHERE annonce_id IS NOT NULL;

CREATE OR REPLACE FUNCTION public.ent_pub_reprendre_annonce(p_etab UUID, p_annonce UUID) RETURNS void
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    a public.ent_annonce%ROWTYPE;
    v_pub UUID;
    v_statut TEXT;
    v_annee UUID;
    v_titre TEXT;
    v_corps TEXT;
BEGIN
    SELECT * INTO a FROM public.ent_annonce WHERE etablissement_id = p_etab AND id = p_annonce;
    IF NOT FOUND OR a.statut NOT IN ('publiee', 'retiree') THEN
        RETURN;
    END IF;
    SELECT id, statut INTO v_pub, v_statut FROM public.ent_pub_publication
     WHERE etablissement_id = p_etab AND annonce_id = p_annonce;
    IF v_pub IS NULL THEN
        SELECT id INTO v_annee FROM public.ent_annee_scolaire WHERE etablissement_id = p_etab
         ORDER BY (date_debut <= a.created_at::date AND date_fin >= a.created_at::date) DESC, date_debut DESC LIMIT 1;
        -- Sans année scolaire ou sans compte auteur : rien à reprendre (l'annonce reste lue à sa place).
        IF v_annee IS NULL OR NOT EXISTS (SELECT 1 FROM public.ent_user WHERE id = a.auteur_user_id) THEN
            RETURN;
        END IF;
        v_pub := gen_random_uuid();
        v_titre := left(COALESCE(NULLIF(btrim(a.titre), ''), 'Annonce'), 120);
        v_corps := left(COALESCE(NULLIF(btrim(a.corps), ''), v_titre), 8000);
        INSERT INTO public.ent_pub_publication
            (id, etablissement_id, nature, trame_code, auteur_user_id, statut, public_vise, annee_scolaire_id,
             cree_le, publiee_le, publiee_par_user_id, annonce_id)
        VALUES (v_pub, p_etab, 'annonce', 'annonce_simple', a.auteur_user_id, 'publiee',
                CASE a.audience WHEN 'personnels' THEN 'personnels' WHEN 'tous' THEN 'responsables_et_eleves'
                                ELSE 'responsables' END,
                v_annee, a.created_at, a.created_at, a.auteur_user_id, p_annonce);
        INSERT INTO public.ent_pub_version
            (id, etablissement_id, publication_id, numero, titre, corps, empreinte, cree_par_user_id, cree_le)
        VALUES (gen_random_uuid(), p_etab, v_pub, 1, v_titre, v_corps,
                encode(sha256(convert_to(v_titre || E'\n' || v_corps, 'UTF8')), 'hex'), a.auteur_user_id, a.created_at);
        IF a.audience IN ('tous', 'parents') THEN
            INSERT INTO public.ent_pub_audience_critere (id, etablissement_id, publication_id, sens, type)
            VALUES (gen_random_uuid(), p_etab, v_pub, 'inclure', 'etablissement');
        ELSIF a.audience = 'classe' AND a.classe_id IS NOT NULL THEN
            INSERT INTO public.ent_pub_audience_critere (id, etablissement_id, publication_id, sens, type, classe_id)
            VALUES (gen_random_uuid(), p_etab, v_pub, 'inclure', 'classe', a.classe_id);
        END IF;
        INSERT INTO public.ent_pub_journal (id, etablissement_id, publication_id, acte, acteur_user_id, le)
        VALUES (gen_random_uuid(), p_etab, v_pub, 'publiee', a.auteur_user_id, a.created_at);
        v_statut := 'publiee';
    END IF;
    IF a.statut = 'retiree' AND v_statut <> 'retiree' AND v_statut <> 'archivee' THEN
        UPDATE public.ent_pub_publication
           SET statut = 'retiree', retiree_le = a.retiree_le, retiree_par_user_id = a.retiree_par,
               retrait_motif = left(btrim(a.retiree_motif), 300), modifie_le = now()
         WHERE etablissement_id = p_etab AND id = v_pub
           AND EXISTS (SELECT 1 FROM public.ent_user WHERE id = a.retiree_par);
    END IF;
END
$$;

CREATE OR REPLACE FUNCTION public.ent_trg_annonce_miroir() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    PERFORM public.ent_pub_reprendre_annonce(NEW.etablissement_id, NEW.id);
    RETURN NULL;
END
$$;

DROP TRIGGER IF EXISTS ent_annonce_miroir ON public.ent_annonce;
-- Différé à la validation : une restauration qui réinsère annonce et publication dans la même transaction ne crée
-- pas de doublon.
CREATE CONSTRAINT TRIGGER ent_annonce_miroir
    AFTER INSERT OR UPDATE OF statut ON public.ent_annonce
    DEFERRABLE INITIALLY DEFERRED
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_annonce_miroir();

CREATE OR REPLACE FUNCTION public.ent_trg_pub_miroir_sans_correction() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF NEW.numero > 1 AND EXISTS (SELECT 1 FROM public.ent_pub_publication p
         WHERE p.etablissement_id = NEW.etablissement_id AND p.id = NEW.publication_id AND p.annonce_id IS NOT NULL) THEN
        RAISE EXCEPTION 'publication reprise d''une annonce : elle se retire, elle ne se corrige pas'
            USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END
$$;

DROP TRIGGER IF EXISTS ent_pub_miroir_sans_correction ON public.ent_pub_version;
CREATE TRIGGER ent_pub_miroir_sans_correction
    BEFORE INSERT ON public.ent_pub_version
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_pub_miroir_sans_correction();

-- Reprise de l'existant (rejouable : une annonce déjà reprise est laissée telle quelle).
DO $$
DECLARE
    r RECORD;
BEGIN
    FOR r IN SELECT etablissement_id, id FROM public.ent_annonce ORDER BY created_at LOOP
        PERFORM public.ent_pub_reprendre_annonce(r.etablissement_id, r.id);
    END LOOP;
END
$$;
