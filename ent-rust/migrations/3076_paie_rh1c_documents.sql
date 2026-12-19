-- 3076 — Socle 49 (paie), lot RH1c : téléversement et liste des documents RH d'un agent (socle 7, domaine « rh »).
-- Aucune table nouvelle : le fichier est un document du socle 7 (`ent_doc_document`, sujet = l'agent) et sa version 1
-- (`ent_doc_version`, objet du registre). Seul le journal RH gagne un geste. Additive et rejouable.
SELECT public.ent_rh_journal_autoriser('document_televerse');
