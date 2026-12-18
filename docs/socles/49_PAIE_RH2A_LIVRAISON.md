# Socle 49 (paie) — livraison du lot RH2a : contrats, avenants, rémunération de référence

Migration 2984. Contrat préparé (`rh.contrat.preparer`) puis signé (`rh.contrat.signer`, immuable ensuite : déclencheur) ; règles du CDD (RR-11) : motif, terme précis ou imprécis (remplacement, objet défini), remplaçant ; un seul contrat vivant par salarié (exclusion). Avenants sur contrat signé, quotité effective à la date. Rémunération de référence en centimes (`paie.remunerations.gerer`, lecture `paie.lire_remunerations` journalisée), périodes sans chevauchement. « Mes contrats » du salarié sans identifiant en paramètre, sans rémunération.

Ferme les trois points de la contre-revue de RH1b : le type de contrat du dossier est **tiré du contrat** (plus d'argument de l'appelant), le journal garde le type (`detail`), un dépôt concurrent de même nature renvoie un conflit explicite.

Hors lot (RH2b et suivants) : modèles et génération des documents (juriste, Q-RH5), signature électronique du socle 7, DPAE, engagement du socle 6, période d'essai et alertes, ruptures, titres de séjour, registre unique.
Tests : `tests_paie_rh2` (5), `tests_paie_rh1b` (3, adaptés). Compte RLS : +3.
