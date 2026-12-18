# Socle 49 (paie) — livraison du lot RH1b : dossier du salarié et pièces

Migration 2982. Pièces attendues par type de contrat (`rh.parametrer`, liste fermée, ni pièce médicale ni disciplinaire) ; pièces déposées au dossier (`rh.dossier.gerer`) comme liens vers des documents du socle 7 (domaine « rh », sujet = l'agent, ni brouillon ni annulé) ; remplacement tracé ; complétude et expiration (`rh.dossier.lire`, lecture journalisée) ; « mon dossier » du salarié sans identifiant en paramètre (§22.2). Le type de contrat est fourni par l'appelant jusqu'au lot RH2.
Tests : `tests_paie_rh1b` (3). Compte RLS : +2.
