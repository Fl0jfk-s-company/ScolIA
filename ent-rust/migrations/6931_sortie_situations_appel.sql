-- 6931 — Socle 42 × socle 12 (R-SV24, NX-35, NX-82) : un élève parti en sortie ou en voyage est « en sortie » à
-- l'appel, à l'accueil, à la vie scolaire et à l'internat ; jamais compté absent ni signalé à la famille.
-- Même mécanisme que « en stage » : une situation `ent_asd_situation` (nature `sortie`, source `socle`), une par
-- participant, qui PRÉ-REMPLIT l'appel. Tenue à jour par déclencheurs, pour couvrir tous les chemins d'écriture
-- (automate, appel de départ, désistement, annulation, reprise de Next.js). Rejouable ; rien n'est supprimé.
--
-- Qui est « en sortie » : sortie `prete` et participant `inscrit` ou `pret` ; sortie `en_cours`, `rentree` ou `close` et
-- participant parti (`parti`, `rentre`, `remis`, `parti_seul_autorise`). Rentré plus tôt que prévu (la sortie ou l'élève),
-- il est de nouveau attendu en classe dès son retour réel ; les heures passées dehors restent. Tout autre cas (absent au
-- départ, désistement, attente, blocage, annulation, réouverture) annule la situation. Une situation levée à la main
-- (`close`, `venu`) n'est pas rouverte.
--
-- Seule source des situations de sortie : `assiduite_attendus.rs`, qui les recalculait à l'ouverture d'un appel, ne le
-- fait plus. Son type d'origine (`socle_voyage`) est repris, pour que les situations déjà posées soient reconnues.

CREATE OR REPLACE FUNCTION public.ent_sortie_situer(p_etab uuid, p_sortie uuid, p_participant uuid DEFAULT NULL)
RETURNS void
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    r record;
    sit record;
    fuseau text;
    deb timestamp;
    fi timestamp;
    h_deb time;
    h_fin time;
    nouvel_id uuid;
BEGIN
    SELECT p.fuseau INTO fuseau FROM public.ent_etablissement_parametre p WHERE p.etablissement_id = p_etab;
    fuseau := COALESCE(fuseau, 'Europe/Paris');
    FOR r IN
        SELECT sp.id AS participant_id, sp.eleve_id, s.debut, retour.a AS fin, s.etat = 'close' AS archive,
               (retour.a > s.debut
                 AND ((s.etat = 'prete' AND sp.etat IN ('inscrit', 'pret'))
                   OR (s.etat IN ('en_cours', 'rentree', 'close')
                       AND sp.etat IN ('parti', 'rentre', 'remis', 'parti_seul_autorise')))) AS voulu
          FROM public.ent_sortie_participant sp
          JOIN public.ent_sortie s ON s.etablissement_id = sp.etablissement_id AND s.id = sp.sortie_id
         CROSS JOIN LATERAL (
               SELECT LEAST(s.fin, s.rentree_le,
                            (SELECT max(f.a) FROM public.ent_sortie_participant_fait f
                              WHERE sp.etat IN ('rentre', 'remis', 'parti_seul_autorise')
                                AND f.etablissement_id = sp.etablissement_id AND f.participant_id = sp.id
                                AND f.etat_apres = 'rentre')) AS a) retour
         WHERE sp.etablissement_id = p_etab AND sp.sortie_id = p_sortie
           AND (p_participant IS NULL OR sp.id = p_participant)
         ORDER BY sp.eleve_id
    LOOP
        deb := r.debut AT TIME ZONE fuseau;
        fi := r.fin AT TIME ZONE fuseau;
        h_deb := NULLIF(deb::time, time '00:00');
        h_fin := fi::time;
        -- Passage à l'heure d'hiver : une heure murale de fin antérieure au début couvrirait moins que rien.
        IF deb::date = fi::date AND h_fin <= deb::time THEN
            h_deb := NULL;
            h_fin := NULL;
        END IF;
        SELECT x.id, x.etat, x.eleve_id, x.debut_jour, x.debut_heure, x.fin_jour, x.fin_heure INTO sit
          FROM public.ent_asd_situation x
         WHERE x.etablissement_id = p_etab AND x.origine_ref_type = 'socle_voyage'
           AND x.origine_ref_id = r.participant_id
           FOR UPDATE;
        IF NOT FOUND THEN
            -- Une sortie close n'en reçoit plus de nouvelle (reprise d'archives de Next.js).
            IF r.voulu AND NOT r.archive THEN
                nouvel_id := gen_random_uuid();
                INSERT INTO public.ent_asd_situation
                    (id, etablissement_id, eleve_id, nature, debut_jour, debut_heure, fin_jour, fin_heure, source,
                     origine_ref_type, origine_ref_id, declarant_verifie, canal)
                VALUES (nouvel_id, p_etab, r.eleve_id, 'sortie', deb::date, h_deb, fi::date, h_fin, 'socle',
                        'socle_voyage', r.participant_id, true, 'systeme')
                ON CONFLICT (etablissement_id, origine_ref_type, origine_ref_id) WHERE origine_ref_id IS NOT NULL
                DO NOTHING;
                IF FOUND THEN
                    INSERT INTO public.ent_asd_situation_version (id, etablissement_id, situation_id, etat_avant, etat_apres)
                    VALUES (gen_random_uuid(), p_etab, nouvel_id, NULL, 'active');
                END IF;
            END IF;
        ELSIF r.voulu THEN
            IF sit.etat = 'annulee' OR (sit.etat = 'active' AND (sit.eleve_id, sit.debut_jour, sit.debut_heure,
                    sit.fin_jour, sit.fin_heure) IS DISTINCT FROM (r.eleve_id, deb::date, h_deb, fi::date, h_fin)) THEN
                UPDATE public.ent_asd_situation
                   SET etat = 'active', eleve_id = r.eleve_id, debut_jour = deb::date, debut_heure = h_deb,
                       fin_jour = fi::date, fin_heure = h_fin, modifie_le = now()
                 WHERE etablissement_id = p_etab AND id = sit.id;
                IF sit.etat = 'annulee' THEN
                    INSERT INTO public.ent_asd_situation_version (id, etablissement_id, situation_id, etat_avant, etat_apres)
                    VALUES (gen_random_uuid(), p_etab, sit.id, 'annulee', 'active');
                END IF;
            END IF;
        ELSIF sit.etat = 'active' THEN
            UPDATE public.ent_asd_situation SET etat = 'annulee', modifie_le = now()
             WHERE etablissement_id = p_etab AND id = sit.id;
            INSERT INTO public.ent_asd_situation_version (id, etablissement_id, situation_id, etat_avant, etat_apres)
            VALUES (gen_random_uuid(), p_etab, sit.id, 'active', 'annulee');
        END IF;
    END LOOP;
END
$$;

CREATE OR REPLACE FUNCTION public.ent_sortie_situer_declencheur() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_TABLE_NAME = 'ent_sortie' THEN
        IF (NEW.etat, NEW.debut, NEW.fin, NEW.rentree_le) IS DISTINCT FROM (OLD.etat, OLD.debut, OLD.fin, OLD.rentree_le) THEN
            PERFORM public.ent_sortie_situer(NEW.etablissement_id, NEW.id);
        END IF;
    ELSIF TG_TABLE_NAME = 'ent_sortie_participant_fait' THEN
        PERFORM public.ent_sortie_situer(p.etablissement_id, p.sortie_id, p.id)
           FROM public.ent_sortie_participant p
          WHERE p.etablissement_id = NEW.etablissement_id AND p.id = NEW.participant_id;
    ELSE
        PERFORM public.ent_sortie_situer(NEW.etablissement_id, NEW.sortie_id, NEW.id);
    END IF;
    RETURN NULL;
END
$$;

DROP TRIGGER IF EXISTS ent_sortie_situations ON public.ent_sortie;
CREATE TRIGGER ent_sortie_situations AFTER UPDATE OF etat, debut, fin, rentree_le ON public.ent_sortie
    FOR EACH ROW EXECUTE FUNCTION public.ent_sortie_situer_declencheur();
DROP TRIGGER IF EXISTS ent_sortie_participant_situations ON public.ent_sortie_participant;
CREATE TRIGGER ent_sortie_participant_situations AFTER INSERT OR UPDATE OF etat, eleve_id ON public.ent_sortie_participant
    FOR EACH ROW EXECUTE FUNCTION public.ent_sortie_situer_declencheur();
-- L'heure du retour d'un élève est celle de son fait « rentré », écrit avant ou après l'état du participant.
DROP TRIGGER IF EXISTS ent_sortie_fait_situations ON public.ent_sortie_participant_fait;
CREATE TRIGGER ent_sortie_fait_situations AFTER INSERT ON public.ent_sortie_participant_fait
    FOR EACH ROW WHEN (NEW.etat_apres = 'rentre') EXECUTE FUNCTION public.ent_sortie_situer_declencheur();

-- Sorties déjà prêtes ou parties quand la migration passe (rejeu sans effet).
SELECT public.ent_sortie_situer(etablissement_id, id) FROM public.ent_sortie WHERE etat IN ('prete', 'en_cours');

-- L'internat a sa propre lecture des sorties (branche « sejour_scolaire » de `ent_internat_attendu_calcule` : seul le
-- départ constaté retire l'élève, et une annulation du CPE est respectée — 654). Les situations posées ci-dessus, faites
-- pour l'appel en classe dès que la sortie est prête, ne doivent pas la court-circuiter. Elles se reconnaissent à leur
-- nature et à leur source : le nom de la table d'origine, écrit dans le corps, passerait pour une relation non lue
-- (`garde_search_path`).
DO $$
DECLARE
    def text := pg_get_functiondef('public.ent_internat_attendu_calcule(uuid, date)'::regprocedure);
    cible constant text := 'AND sit.nature IN (';
    exclusion constant text := 'AND NOT (sit.nature = ''sortie'' AND sit.source = ''socle'') ';
BEGIN
    IF position(exclusion IN def) > 0 THEN
        RETURN;
    END IF;
    IF position(cible IN def) = 0 THEN
        RAISE EXCEPTION 'ent_internat_attendu_calcule : lecture des situations introuvable';
    END IF;
    EXECUTE replace(def, cible, exclusion || cible);
END
$$;
