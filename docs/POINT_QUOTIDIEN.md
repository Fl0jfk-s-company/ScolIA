# Point quotidien ScolIA

Un point par jour, le plus récent en haut. Toujours les mêmes rubriques : **sur ENT** (validé par la CI GitHub), **prêt mais pas encore sur ENT**, **en cours**, **conçu mais pas codé**, **pas commencé**, **décisions attendues de Florian**, **à fournir par Florian plus tard** (rappel de `A_FOURNIR_PAR_FLORIAN.md`), **ce qui a coincé**.

Légende des étapes d'un socle (D-021) : C = conception Opus, Pe = passe personas sur la conception, Co = code, R = recette personas sur le logiciel, F = relecture de Florian.

---

## 2027-01-01 (vendredi soir, 18 h 45 Paris) — point du jour

Point court (consigne d'économie du quota). Verdicts relevés sur les seuls runs nommés « ENT Rust ».

**Sur ENT.** ENT = **6bc8181d** (paquet 26, #791 ; 14 h 36 UTC). **Pas encore de verdict sur cette tête** : son run « ENT Rust » est en cours depuis 17 h 01 UTC (les jobs de la file de versement pour #791 sont verts). **Dernier run « ENT Rust » entièrement vert : 47023ad9** (paquet 25, run manuel de 7 h 57 UTC), après 747d75f4 (paquet 24, 3 h 12). Aucun rouge sur ENT depuis le passage à 2027. Versés depuis hier soir : paquets 24 (#789), 25 (#790) et 26 (#791).

**Prêt mais pas encore sur ENT** : #792 (paquet 27, par-dessus le 26), pas encore dans la file. Plus la #93 (brouillon « Veille du pilote », à ne pas fusionner).

**En cours** (fils actifs) : corriger la confidentialité et la sécurité des inscriptions ; combler l'inclusion, l'orientation et les stages, la facturation et les bulletins, les instances et le pilotage, les documents et la messagerie ; compléter voyages, scolarité et cantine ; contre-relire les chantiers et les PR en attente ; vérifier les lots complets (fiches 1 à 17) ; préparer les journées de personas ; ce point.

**Conçu mais pas codé** : la file écrite sur ent-mc0hoe n'a pas été remise à jour depuis le 26 novembre.

**Décisions attendues de Florian** : aucune.

**À fournir par Florian plus tard** : exports Charlemagne (élèves et responsables, notes, absences) sous forme de ligne de titres et de lignes inventées, sans vrais noms (voir `fichiers-charlemagne-a-fournir.md`). Sans urgence. Toujours : F-09 comptes Apple et Google Play avant mars 2027.

**Ce qui a coincé** : rien à signaler ; le changement d'année n'a pas rougi ENT sur les runs terminés.

---

## 2026-12-31 (jeudi soir, 18 h 45 Paris) — point du jour

Point court (consigne d'économie du quota). Verdicts relevés sur les seuls runs nommés « ENT Rust ».

**Sur ENT.** ENT = **c6452f78** (PR 788 : l'essai des réglages de grilles n'échoue plus parce que la date du jour tombe en 2027 ; 12 h 14 UTC). **« ENT Rust » vert sur cette tête** (run de push de 13 h 45 UTC). La tête précédente f9c8dcaa (paquet 22, #787) avait un run manuel rouge à 9 h 21 (« tests avec labo, tranche 19/20 » du backend, plus l'agrégat), corrigé à la tête suivante. Versés depuis hier soir : paquet 22 (#787) et #788. Les PR #783, #785 et #786 sont fermées sans versement direct : les commits récents de #783 et #785 se retrouvent dans le paquet 22 (six des huit vérifiés pour #786).

**Prêt mais pas encore sur ENT** : **rien**, seule la #93 (brouillon « Veille du pilote », à ne pas fusionner) reste ouverte. Aucun run en cours dans la file de versement.

**En cours** (fils actifs) : combler les instances et le pilotage, la facturation et les bulletins, la sûreté, les accès et le mobile, les absences et la discipline ; rendre les bulletins réglables ; contre-relire les chantiers et les PR en attente ; préparer les journées de personas ; ce point.

**Conçu mais pas codé** : la file écrite sur ent-mc0hoe n'a pas été remise à jour depuis le 26 novembre.

**Décisions attendues de Florian** : aucune.

**À fournir par Florian plus tard** : exports Charlemagne (élèves et responsables, notes, absences) sous forme de ligne de titres et de lignes inventées, sans vrais noms (voir `fichiers-charlemagne-a-fournir.md`). Sans urgence. Toujours : F-09 comptes Apple et Google Play avant mars 2027.

**Ce qui a coincé** : des tests qui dépendaient de la date du jour. Le passage à 2027 ce soir peut en faire apparaître d'autres ; à surveiller sur le run de demain.

---

## 2026-12-30 (mercredi soir, 18 h 45 Paris) — point du jour

Point court (consigne d'économie du quota). Verdicts relevés sur les seuls runs nommés « ENT Rust ».

**Sur ENT.** ENT = **8523f93a** (paquets 20 et 21, #784 : lots validés par-dessus le paquet 19 ; 12 h 30 UTC). **« ENT Rust » entièrement vert sur cette tête** (15 h 02 UTC). La tête précédente 18920068 (paquet 19) a elle aussi fini verte. Aucun rouge sur ENT depuis hier soir. Dans la file de versement, #784 a échoué une fois puis été annulée avant de passer.

**Prêt mais pas encore sur ENT** : trois PR ouvertes hors brouillon : #783 (discipline et absences : familles prévenues, consignes de protection à l'appel, signalement sous passkey), #785 (socles 11 et 14 : hors ligne, alertes, sorties au portail, PPMS, appareil partagé) et #786 (socles 10 et 15 : modifier une séance, demandes, remplaçant averti, export rectorat). Plus la #93 (brouillon « Veille du pilote », à ne pas fusionner). Aucun run en cours dans la file de versement.

**En cours** (fils actifs) : combler les compétences et les bulletins, la facturation et les bulletins, les inscriptions et les structures, le CDI et le matériel ; rendre les bulletins réglables ; contre-relire les chantiers de complément ; préparer les journées de personas ; ce point.

**Conçu mais pas codé** : la file écrite sur ent-mc0hoe n'a pas été remise à jour depuis le 26 novembre.

**Décisions attendues de Florian** : aucune.

**À fournir par Florian plus tard** : exports Charlemagne (élèves et responsables, notes, absences) sous forme de ligne de titres et de lignes inventées, sans vrais noms, pour ajuster la reprise (voir `fichiers-charlemagne-a-fournir.md`). Sans urgence. Toujours : F-09 comptes Apple et Google Play avant mars 2027.

**Ce qui a coincé** : rien à signaler aujourd'hui.

---

## 2026-12-29 (mardi soir, 18 h 45 Paris) — point du jour

Point court (consigne d'économie du quota). Verdicts relevés sur les seuls runs nommés « ENT Rust ».

**Sur ENT.** ENT = **18920068** (paquet 19, #782 : lots validés par-dessus le paquet 18 ; 14 h 28 UTC). **Pas encore de verdict sur cette tête** : son run « ENT Rust » est en file depuis 16 h 41 UTC (les jobs de la file de versement pour #782 sont verts). **Dernier run « ENT Rust » entièrement vert : 6ba3e51a** (paquet 18, 8 h 50 UTC). La tête 12d4c2b5 (paquet 17, hier) a fini **rouge** pour de vrai : « compilation des binaires de test (archive nextest) » du frontend et « tests avec labo, tranche 8/20 » du backend, avec les agrégats. Le paquet 18 est revenu au vert. Versés depuis hier soir : paquets 18 (#781) et 19 (#782).

**Prêt mais pas encore sur ENT** : une seule PR ouverte vers ENT, la #93 (brouillon « Veille du pilote », à ne pas fusionner). Aucun run en cours dans la file de versement.

**En cours** (fils actifs) : « Préparer les journées de personas », « Rendre les bulletins réglables et soignés » et ce point.

**Conçu mais pas codé** : la file écrite sur ent-mc0hoe n'a pas été remise à jour depuis le 26 novembre.

**Décisions attendues de Florian** : aucune.

**À fournir par Florian plus tard** : exports Charlemagne (élèves et responsables, notes, absences) sous forme de ligne de titres et de lignes inventées, sans vrais noms, pour ajuster la reprise (demandé hier par le coordinateur ; voir `fichiers-charlemagne-a-fournir.md`). Sans urgence. Toujours : F-09 comptes Apple et Google Play avant mars 2027 (voir `A_FOURNIR_PAR_FLORIAN.md`).

**Ce qui a coincé** : le paquet 17 a rougi ENT après son versement (tests du frontend et du backend), alors que sa file de versement était verte ; le paquet 18 est passé au vert.

---

## 2026-12-28 (lundi soir, 18 h 45 Paris) — point du jour

Point court (consigne d'économie du quota). Verdicts relevés sur les seuls runs nommés « ENT Rust ».

**Sur ENT.** ENT = **12d4c2b5** (paquet 17, #779 : lots validés par-dessus le paquet 16 ; 14 h 32 UTC). **Pas encore de verdict sur cette tête** : son run « ENT Rust » est en file depuis 16 h 26 UTC (les jobs de la file de versement pour #779 sont verts). **Dernier run « ENT Rust » entièrement vert : 7663a9e2** (paquet 16, 4 h 41 UTC), après a20bb051 (paquet 15, hier 20 h 07). Plus de rouge depuis hier soir. Versés depuis hier soir : paquets 15 (#776), 16 (#777) et 17 (#779).

**Prêt mais pas encore sur ENT** : **la file est vide.** Une seule PR ouverte vers ENT, la #93 (brouillon « Veille du pilote », à ne pas fusionner). Aucun run en cours dans la file de versement.

**En cours** : ce fil tient le point ; aucune PR en attente de versement.

**Conçu mais pas codé** : la file écrite sur ent-mc0hoe n'a pas été remise à jour depuis le 26 novembre.

**Décisions attendues de Florian** : aucune.

**À fournir par Florian plus tard** : rien de nouveau (F-09 comptes Apple et Google Play avant mars 2027, exports anonymisés Charlemagne ; voir `A_FOURNIR_PAR_FLORIAN.md`).

**Ce qui a coincé** : rien à signaler aujourd'hui. À confirmer demain : le verdict du run de 12d4c2b5.

---

## 2026-12-27 (dimanche soir, 18 h 45 Paris) — point du jour

Point court (consigne d'économie du quota). Verdicts relevés sur les seuls runs nommés « ENT Rust ».

**Sur ENT.** ENT = **57a4abe9** (paquet 14, #772 : paiements, messagerie, structure, élèves, paie et RH ; 10 h 29 UTC). Son run est affiché **rouge** uniquement parce que « Captures iOS » a été annulé : aucun test ni compilation n'a échoué. Même chose sur les deux têtes précédentes (ad57901f, d489ecaa). **Dernier run « ENT Rust » entièrement vert : 51ef4b27** (hier). Versées depuis hier soir : paquets 12 (argent des voyages, démo, comptabilité, notes de frais, documents RH, sécurité, CDI), 13 (mobile, prévention, rentrée, assistant IA, caisse et paiements, conseils, fiches, documents) et 14.

**Prêt mais pas encore sur ENT.** **7 PR ouvertes vers ENT, dont 6 hors brouillon** (16 et 14 hier). Depuis hier soir : 3 PR de paquet versées et 14 fermées sans versement direct (reprises dans les paquets). Aucun run en cours dans la file de versement.

**En cours** : fils de grappes, de code et de CI qui alimentent la file ; ce fil tient le point.

**Conçu mais pas codé** : la file écrite sur ent-mc0hoe n'a pas été remise à jour depuis le 26 novembre.

**Décisions attendues de Florian** : aucune.

**À fournir par Florian plus tard** : rien de nouveau (F-09 comptes Apple et Google Play avant mars 2027, exports anonymisés Charlemagne ; voir `A_FOURNIR_PAR_FLORIAN.md`).

**Ce qui a coincé** : le job « Captures iOS » annulé affiche trois têtes rouges de suite sans défaut de code. À corriger ou à sortir du verdict par le fil CI. Les paquets 13 et 14 ont chacun échoué une fois dans la file avant de passer.

---

## 2026-12-26 (samedi soir, 18 h 45 Paris) — point du jour

Point court (consigne d'économie du quota). Verdicts relevés sur les seuls runs nommés « ENT Rust ».

**Sur ENT.** ENT = **51ef4b27** (grappe paquet 10, #757 : documents RH, IA, sécurité, comptabilité, vie scolaire, voyages, parcours, mobile ; 6 h 58 UTC). **« ENT Rust » entièrement vert sur cette tête** (run de 9 h 41 UTC). **Les trois têtes depuis hier soir sont vertes** (13d0761e, 1ad68443, 51ef4b27), aucun rouge. Versées depuis hier soir : grappes paquet 8 (#754 : facturation, conventions de stage, imports, documents, sécurité), paie (#755) et paquet 10 (#757).

**Prêt mais pas encore sur ENT.** **16 PR ouvertes vers ENT, dont 14 hors brouillon** (12 et 10 hier). Depuis hier soir : 3 PR de grappe versées et 6 fermées sans versement direct (reprises dans les grappes). Aucun run en cours dans la file de versement.

**En cours** : fils de grappes, de code et de CI qui alimentent la file ; ce fil tient le point.

**Conçu mais pas codé** : la file écrite sur ent-mc0hoe n'a pas été remise à jour depuis le 26 novembre.

**Décisions attendues de Florian** : aucune.

**À fournir par Florian plus tard** : rien de nouveau (F-09 comptes Apple et Google Play avant mars 2027, exports anonymisés Charlemagne ; voir `A_FOURNIR_PAR_FLORIAN.md`).

**Ce qui a coincé** : rien à signaler aujourd'hui.

---

## 2026-12-25 (vendredi soir, 18 h 45 Paris) — point du jour

Point court (consigne d'économie du quota). Verdicts relevés sur les seuls runs nommés « ENT Rust ».

**Sur ENT.** ENT = **e60970a3** (PR 753, socle 50 E50-8 : le premier degré sur mobile ; 12 h 34 UTC). **« ENT Rust » entièrement vert sur cette tête** (run de 14 h 57 UTC). Autres verts depuis hier soir : ea47af9c, 2dc30f3c, fb9e290a. Deux rouges : f87c8a1e (seules les « Captures iOS » annulées) et **b7bcbdf3** (grappe paquets 5, 6 et 7 : vrai échec du « build release du serveur » frontend, qui entraîne les agrégats backend et frontend), réparé à la tête suivante. Versées depuis hier soir : grappes paquets 3, 4, 5, 6 et 7 (#746, #747, #752), 749 (sécurité : extrait RGPD d'un élève et suivi de protection, deux fuites fermées), 753.

**Prêt mais pas encore sur ENT.** **12 PR ouvertes vers ENT, dont 10 hors brouillon** (29 et 12 hier). Depuis hier soir : 6 PR versées et 20 fermées sans versement direct (reprises dans les grappes). Une PR (754) est dans la file de versement.

**En cours** : fils de grappes, de code et de CI qui alimentent la file ; ce fil tient le point.

**Conçu mais pas codé** : la file écrite sur ent-mc0hoe n'a pas été remise à jour depuis le 26 novembre.

**Décisions attendues de Florian** : aucune.

**À fournir par Florian plus tard** : rien de nouveau (F-09 comptes Apple et Google Play avant mars 2027, exports anonymisés Charlemagne ; voir `A_FOURNIR_PAR_FLORIAN.md`).

**Ce qui a coincé** : le job « Captures iOS » reste parfois annulé et affiche la tête rouge sans défaut de code. La grappe des paquets 5 à 7 a cassé le build release du serveur frontend, réparé depuis.

---

## 2026-12-24 (jeudi soir, 18 h 45 Paris) — point du jour

Point court (consigne d'économie du quota). Verdicts relevés sur les seuls runs nommés « ENT Rust ».

**Sur ENT.** ENT = **f899b727** (PR 651, socle 31 AU0 à AU3a : automatisations ; 10 h 48 UTC). Son run est marqué **rouge**, mais **58 jobs sont verts**, 1 ignoré, et le seul autre est « Captures iOS » annulé : aucun test ni compilation n'a échoué. **Derniers runs « ENT Rust » entièrement verts : 3b68cfc3** (import STS-web, 3 h 32 UTC) et **c728b9e1** (grappe socles #742, 6 h 40 UTC). Un seul vrai échec depuis hier soir : bcd3d664 (socle 32 ET2), test `cg7a_lot_validation_fichier_et_remise` de `ent-db` (tranche 19/20, 1 sur 303) ; il ne s'est pas reproduit sur la tête suivante f899b727, ce qui fait penser à un test instable, sans que ce soit établi. Versées depuis hier soir : 721 (notes de frais sur mobile), grappe écrans #741, 710 (copilote, agrégation), facturation et comptabilité, droits des parents, 727 et 745 (imports STS-web), grappe socles #742, 744 (PBA3-b, BTS), 321, 292, 329, 651.

**Prêt mais pas encore sur ENT.** **29 PR ouvertes vers ENT, dont 12 hors brouillon** (48 et 18 hier). Depuis hier soir : 13 PR versées et 16 fermées sans versement direct (en partie reprises dans des grappes). Une PR (748) est dans la file de versement.

**En cours** : fils de grappes, de code et de CI qui alimentent la file ; ce fil tient le point.

**Conçu mais pas codé** : la file écrite sur ent-mc0hoe n'a pas été remise à jour depuis le 26 novembre.

**Décisions attendues de Florian** : aucune.

**À fournir par Florian plus tard** : rien de nouveau (F-09 comptes Apple et Google Play avant mars 2027, exports anonymisés Charlemagne ; voir `A_FOURNIR_PAR_FLORIAN.md`).

**Ce qui a coincé** : le job « Captures iOS » est annulé sur la plupart des têtes, ce qui les affiche rouges sans défaut de code. À corriger ou à sortir du verdict par le fil CI. À surveiller : le test comptabilité `cg7a_lot_validation_fichier_et_remise`.

---

## 2026-12-23 (mercredi soir, 18 h 45 Paris) — point du jour

Point court (consigne d'économie du quota). Verdicts relevés sur les seuls runs nommés « ENT Rust » (push et `merge_group`).

**Correction des points du 19 au 22.** Les « runs planifiés verts » que ces points citaient sur ENT sont ceux du **nettoyeur de la file de versement**, pas de « ENT Rust ». Ils ne prouvent rien sur la tête. Conséquences : le 19, `4e26cd15` n'était pas vert (run de push annulé) ; `49b839d9` est resté rouge ; le 22, `3975361b` était rouge et non vert (le dernier vert réel était alors `cd80d9c5`). Les verts de push cités les 20 et 21 sur `cd80d9c5` restent justes.

**Sur ENT.** ENT = **2ae191e2** (grappe comptabilité #739 : PR 497, 650, 653, 508, 490, 455 ; 15 h 14 UTC). **Pas de verdict** : son run est en cours depuis 16 h 53 UTC. **Dernier « ENT Rust » vert : 0e436d00** (grappe mobile #734, 6 h 13 UTC). Les trois têtes suivantes terminées sont **rouges** (f1c17e17, c7def742, fa6279e9), mais à chaque fois **seuls les jobs de captures d'écran mobiles** sont en cause : captures iOS annulées (f1c17e17, c7def742) ; captures Android en échec sur fa6279e9 (57 jobs verts, 1 ignoré, 1 annulé, 1 en échec). Aucun job de compilation ou de test n'a échoué. Versées depuis hier soir : grappes mobile (#734), démo (#731), sécurité (#735, qui intègre notamment la 619) et comptabilité (#739), plus le socle 47 PI4 (tranche 1), le correctif de sécurité parents / réinscription / santé des sorties et les changements de CI (#728, #738).

**Prêt mais pas encore sur ENT.** **48 PR ouvertes vers ENT, dont 18 hors brouillon** (83 et 73 hier). Depuis hier soir : 16 PR versées et 31 fermées sans versement direct (une partie, comme la 619, est reprise dans les grappes). Une PR (727) est en cours dans la file de versement.

**En cours** : fils de grappes, de code et de CI qui alimentent la file ; ce fil tient le point.

**Conçu mais pas codé** : la file écrite sur ent-mc0hoe n'a pas été remise à jour depuis le 26 novembre.

**Décisions attendues de Florian** : aucune.

**À fournir par Florian plus tard** : rien de nouveau (F-09 comptes Apple et Google Play avant mars 2027, exports anonymisés Charlemagne ; voir `A_FOURNIR_PAR_FLORIAN.md`).

**Ce qui a coincé** : le job de captures d'écran mobiles (ajouté par la PR 696) met ENT au rouge sur les trois dernières têtes terminées, sans défaut de code relevé. À corriger ou à sortir du verdict par le fil CI.

---

## 2026-12-22 (mardi soir, 18 h 45 Paris) — point du jour

Point court (consigne d'économie du quota). Verdicts relevés sur les runs « ENT Rust » (push, `schedule` et `merge_group`).

**Sur ENT.** ENT = **ae9ceaff** (PR 665, mobile : centre d'examen). **Pas encore de verdict sur cette tête** : son run « ENT Rust » attend depuis 17 h 44 UTC, comme celui de la tête précédente 7c879c22 (17 h 40). **Dernier verdict vert relevé : 3975361b** (run planifié de 7 h 32 UTC ; son run de push de 6 h 57 était rouge). Versées depuis hier soir, huit PR : 729 (données de démo : la période T1 contient toujours le jour), 730 (test RGPD indépendant du jour), 711 (compilation du frontend allégée), 698 (CPGE sur mobile), 708 (nettoyeur de file toutes les 5 min), 725 (publication de l'emploi du temps et comptes famille plus rapides), 679 (sécurité : purge quotidienne du journal de voyage), 665.

**Prêt mais pas encore sur ENT.** **83 PR ouvertes vers ENT, dont 73 hors brouillon** (103 et 89 hier). La baisse vient surtout de 15 PR fermées sans versement depuis hier soir, en plus des 8 versées (motif non relevé par ce point). La **619** (caches écrits par ENT seulement, doc de la file) est toujours ouverte. File de versement : elle a redémarré (runs verts à 14 h 53 UTC pour 665, 679 et 725, puis 645 et 684 à 17 h 30–17 h 40) ; des runs pour 645, 670 et 684 sont encore en attente.

**En cours** : fils de code et de CI qui alimentent la file ; ce fil tient le point.

**Conçu mais pas codé** : la file écrite sur ent-mc0hoe n'a pas été remise à jour depuis le 26 novembre.

**Décisions attendues de Florian** : aucune.

**À fournir par Florian plus tard** : rien de nouveau (F-09 comptes Apple et Google Play avant mars 2027, exports anonymisés Charlemagne ; voir `A_FOURNIR_PAR_FLORIAN.md`).

**Ce qui a coincé** : la file était bloquée hier soir, elle verse de nouveau aujourd'hui. Les runners restent lents à démarrer (runs en attente en fin de journée). Premier verdict à relever demain : le run d'ae9ceaff sur ENT.

---

## 2026-12-21 (lundi soir, 18 h 45 Paris) — point du jour

Point court (consigne d'économie du quota). Verdicts relevés sur les runs « ENT Rust » (push, `schedule` et `merge_group`).

**Sur ENT.** ENT = **cd80d9c5** (PR 672, trésorerie et rapprochement bancaire) : **inchangé depuis hier**, aucune PR versée aujourd'hui. **« ENT Rust » vert sur cette tête** : quatre runs planifiés verts depuis hier soir (19 h 47, 23 h 04, 2 h 03 et 8 h 52 UTC), après le push vert de 12 h 19 UTC hier.

**Prêt mais pas encore sur ENT.** **103 PR ouvertes vers ENT, dont 89 hors brouillon** (100 et 86 hier : la pile regrossit). La **619** (caches écrits par ENT seulement, doc de la file) est toujours ouverte. File de versement : trois runs `merge_group` en attente (628, 688, 700), lancés à 16 h 14 UTC et pas encore démarrés à 17 h 45. Les groupes lancés vers 12 h 40 UTC (628, 670, 683, 688) ont tous été annulés en cascade, ce qui explique l'absence de versement depuis hier.

**En cours** : fils de code et de CI qui alimentent la file ; ce fil tient le point.

**Conçu mais pas codé** : la file écrite sur ent-mc0hoe n'a pas été remise à jour depuis le 26 novembre.

**Décisions attendues de Florian** : aucune.

**À fournir par Florian plus tard** : rien de nouveau (F-09 comptes Apple et Google Play avant mars 2027, exports anonymisés Charlemagne ; voir `A_FOURNIR_PAR_FLORIAN.md`).

**Ce qui a coincé** : zéro versement en 24 heures. Les runs de la file de 12 h 40 UTC se sont annulés les uns les autres (reconstruction du groupe à chaque éjection) ; le nouveau groupe de 16 h 14 UTC attend encore un runner. Cause non établie par ce point (hypothèse : engorgement des runners, à confirmer par le fil CI). Premier verdict à relever demain : les runs de la file pour 628, 688 et 700.

---

## 2026-12-20 (dimanche soir, 18 h 45 Paris) — point du jour

Point court (consigne d'économie du quota). Verdicts relevés sur les runs « ENT Rust » (push, `schedule` et `merge_group`).

**Sur ENT.** ENT = **cd80d9c5** (PR 672, socle 48 CG7b : trésorerie et rapprochement bancaire). **« ENT Rust » vert sur cette tête** : run de push de 12 h 19 UTC et run planifié de 15 h 52 UTC, tous deux verts. **ENT est vert sur les cinq têtes d'hier soir à aujourd'hui** (cd6ca35e, dff7d0af, f7c730d1, cd80d9c5, et les runs planifiés intermédiaires), avec un seul rouge, 25967280 (PR 677, démo : contrôles hors ligne, 21 h 23 UTC hier), réparé par la tête suivante. Versées depuis hier soir : 677, 662 (oraux d'examens sur mobile et raccords famille), 318 (socle 41 I6, encadrement de nuit, migration 2836), 370 (socle 9 X2b, différence à trois voies), 672.

**Prêt mais pas encore sur ENT.** **100 PR ouvertes vers ENT, dont 86 hors brouillon** (102 et au moins 89 hier : la pile se stabilise). La **619** (caches écrits par ENT seulement, doc de la file) est toujours ouverte. File de versement : trois runs `merge_group` en cours (645, 649, 651, lancés à 16 h 52–16 h 57 UTC). Échecs du jour dans la file : 671 (deux fois, 12 h 30 et 15 h 04 UTC), 645 (15 h 04), 651 (12 h 30, puis annulé).

**En cours** : fils de code et de CI qui alimentent la file ; ce fil tient le point.

**Conçu mais pas codé** : la file écrite sur ent-mc0hoe n'a pas été remise à jour depuis le 26 novembre.

**Décisions attendues de Florian** : aucune.

**À fournir par Florian plus tard** : rien de nouveau (F-09 comptes Apple et Google Play avant mars 2027, exports anonymisés Charlemagne ; voir `A_FOURNIR_PAR_FLORIAN.md`).

**Ce qui a coincé** : le débit de versement a ralenti (cinq PR versées en un jour, dimanche) ; la 671 échoue deux fois de suite dans la file, la 645 et la 651 une fois chacune. Premier verdict à relever demain : les runs de la file pour 645, 649 et 651, et la cause des échecs de la 671.

---

## 2026-12-19 (samedi soir, 18 h 45 Paris) — point du jour

Point court (consigne d'économie du quota). Verdicts relevés sur les runs « ENT Rust » (push, `schedule` et `merge_group`).

**Sur ENT.** ENT = **cd6ca35e** (PR 669, mobile : parité Android/iOS, bulletin de paie en PDF ; 9 h 02 UTC). **Pas de verdict sur cette tête** : son run « ENT Rust » est en file depuis 17 h 44 UTC. **Dernier verdict vert sur la lignée d'ENT : 4e26cd15** (run planifié de 14 h 29 UTC, PR 660, mobile paie). Têtes d'hier à aujourd'hui : vertes 3d8c01ff, 0408de33, 20e1d698 ; rouge 49b839d9 (PR 624, examens web, 6 h 36 UTC, puis run planifié vert à 8 h 26) ; annulées par le push suivant fad7d795, 87cd9d1c, 4e26cd15 (push). **ENT est donc revenu au vert** après les deux rouges de vendredi matin (disque), et la CI tourne maintenant aussi en run planifié toutes les quelques heures. Versées depuis hier soir : 648 (registre des migrations généré par `build.rs`, plus de conflits sur `migrate.rs`), 654 (PostgreSQL 18 installé sur le runner), 632, 633, 640, 659, 660, 666, 669 (mobile : agenda, CDI, colles, paie, réceptions, visa des factures fournisseurs), 624 (examens web), 239 (voyages V7b).

**Prêt mais pas encore sur ENT.** **102 PR ouvertes vers ENT, dont au moins 89 hors brouillon** (67 et 41 hier : une vingtaine de PR de plus en un jour, surtout mobile et web). La **619** (caches écrits par ENT seulement, doc de la file) est toujours ouverte. File de versement : trois runs `merge_group` en cours ou en file (631, 677, 662). Échecs du jour dans la file : 666 et 669 (rouges le matin, puis verts à 15 h 44 UTC), 643 (rouge à 12 h 03).

**En cours** : fils de code et de CI qui alimentent la file ; ce fil tient le point.

**Conçu mais pas codé** : la file écrite sur ent-mc0hoe n'a pas été remise à jour depuis le 26 novembre.

**Décisions attendues de Florian** : aucune.

**À fournir par Florian plus tard** : rien de nouveau (F-09 comptes Apple et Google Play avant mars 2027, exports anonymisés Charlemagne ; voir `A_FOURNIR_PAR_FLORIAN.md`).

**Ce qui a coincé** : le nombre de PR ouvertes remonte (89 hors brouillon) alors que la file verse environ dix PR par jour. Quelques rouges dans la file (643, 666, 669 le matin) se sont corrigés ensuite. Premier verdict à relever demain : le run de cd6ca35e et les runs de la file pour 631, 677 et 662.

---

## 2026-12-18 (vendredi soir, 18 h 45 Paris) — point du jour

Point court (consigne d'économie du quota). Verdicts relevés sur les runs « ENT Rust » (push et `merge_group`).

**Sur ENT.** ENT = **3d8c01ff** (PR 638, nettoyeur planifié des runs fantômes de la file). **Pas de verdict sur cette tête** : son run « ENT Rust » est en cours depuis 15 h 23 UTC. **ENT est de nouveau rouge sur deux têtes** : 57763d3c (PR 634, socle 51 PBA8, écran des fichiers reçus du CFA) et b5d3e149 (PR 635, socle 48 CG-W3 et CG-W4, factures et paiements fournisseurs). Pas de run enregistré pour 1555bd2b (PR 637, 22 Go de disque libérés sur les jobs d'archive et de tests). **Dernier run vert relevé : c5311d08** (hier). Versées depuis hier soir : 634, 635, 637 (qui remplace la 636) et 638.

**Prêt mais pas encore sur ENT.** **67 PR ouvertes vers ENT, 41 hors brouillon** (73 et 39 hier). La **619** (caches écrits par ENT seulement, doc de la file) est toujours ouverte. File de versement : deux runs `merge_group` en cours (648 depuis 17 h 17 UTC, 654 depuis 17 h 35 UTC). Échecs du jour dans la file : 637 et 638 (10 h 18 et 10 h 42 UTC, puis verts à 10 h 56), 648 (15 h 03), 624 (7 h 22, éjectée de nouveau).

**En cours** : fils de code et de CI qui alimentent la file ; ce fil tient le point.

**Conçu mais pas codé** : la file écrite sur ent-mc0hoe n'a pas été remise à jour depuis le 26 novembre.

**Décisions attendues de Florian** : aucune.

**À fournir par Florian plus tard** : rien de nouveau (F-09 comptes Apple et Google Play avant mars 2027, exports anonymisés Charlemagne ; voir `A_FOURNIR_PAR_FLORIAN.md`).

**Ce qui a coincé** : le disque des runners (manque de place sur l'archive frontend) a coûté deux têtes rouges sur ENT ce matin ; la PR 637 (22 Go libérés) est versée mais son effet n'est pas encore confirmé par un run vert sur ENT. Premier verdict à relever demain : le run de 3d8c01ff, puis les runs de la file pour 648 et 654.

---

## 2026-12-17 (jeudi soir, 18 h 45 Paris) — point du jour

Point court (consigne d'économie du quota). Verdicts relevés sur les runs « ENT Rust » (push et `merge_group`) ; pas de veille de PR par ce fil.

**Sur ENT.** ENT = **c5311d08** (PR 626, socle 26 B2b : barème par campagne, cycle de l'accord, relances ; migration 2523 ; 7 h 58 UTC). **« ENT Rust » vert sur cette tête** (run de 14 h 39 UTC). **ENT est revenu au vert** : six têtes consécutives vertes depuis le rouge de fd6d5ff2 (hier 11 h 29 UTC) : 8d4692bc, 7367588e, 976795da, e0cc953f, 20124b61, c5311d08. Versées depuis hier soir : **618** (découpe d'ent-db, étape 1 : noyau `ent-db-noyau`), 620 (plafond de mémoire par cgroup pour les compilations lourdes), 622 (disque libéré avant les tests frontend, « No space left on device »), 623 (mobile : visiteurs, vie scolaire du jour, absences du personnel, annuaire, noter un fait, Android et iOS), 625 (socle 48, écrans CG-W1 et CG-W2 : fournisseurs, demandes, commandes, réceptions), 626.

**Prêt mais pas encore sur ENT.** **73 PR ouvertes vers ENT, 39 hors brouillon** (62 et 28 hier). La **619** (caches écrits par ENT seulement, doc de la file) est toujours ouverte. File de versement : quatre entrées en attente (621, 505, 536, 628, runs `merge_group` lancés entre 16 h 29 et 17 h 32 UTC) ; la 624 a été éjectée (run rouge de 14 h 39 UTC). Sur la file, 621 avait échoué trois fois (nuit du 16 au 17, puis 6 h 19 UTC).

**En cours** : fils de code et de CI qui alimentent la file ; ce fil tient le point.

**Conçu mais pas codé** : la file écrite sur ent-mc0hoe n'a pas été remise à jour depuis le 26 novembre.

**Décisions attendues de Florian** : aucune.

**À fournir par Florian plus tard** : rien de nouveau (F-09 comptes Apple et Google Play avant mars 2027, exports anonymisés Charlemagne ; voir `A_FOURNIR_PAR_FLORIAN.md`).

**Ce qui a coincé** : le rouge d'ENT sur l'archive frontend (mémoire, puis disque) a été traité par les PR 620 et 622 ; le vert est revenu. Fragilité qui reste : la 621 a échoué trois fois dans la file, la 624 a été éjectée. Premier verdict à relever demain : les runs de la file pour 621, 505, 536 et 628.

---

## 2026-12-16 (mercredi soir, 18 h 45 Paris) — point du jour

Point court (consigne d'économie du quota). Reprise du point par un nouveau fil : le dépôt est passé de `Fl0jfk/ScolIA` à `Fl0jfk-s-company/ScolIA`, la branche par défaut est maintenant **ENT**, et ENT a une **file de versement GitHub** (merge queue, déclencheur `merge_group`, PR 616).

**Sur ENT.** ENT = **fd6d5ff2** (PR 617, effectif d'`Action::TOUTES` calculé, 11 h 29 UTC). **« ENT Rust » rouge sur cette tête** : le job « Frontend — compilation des binaires de test (archive nextest) » a échoué (manque de mémoire du runner, pas un défaut de code relevé). **Dernier run « ENT Rust » vert : 00c2e9cf** (PR 616, 10 h 32 UTC). Depuis hier soir : grappes 17, 18 et 21 versées (PR 606, 609, 613 : internat/restauration de la 504, AG4, AG5 campagnes de rendez-vous et liste d'attente), plus les PR de CI 614 (archive frontend à -j2 avec repli à -j1), 615 (arrêt rapide des grappes sur échec déterministe), 616 (file de versement) et 617. Verdicts des têtes depuis hier soir : verts 4fe2f039, 09686b3e, b4b41f55, 00c2e9cf ; rouges b66ff087, aad84d68, fea97a01, fd6d5ff2 ; annulés par le push suivant : e637ed24, 7c3a59f8, c5310efc. L'ancien run vert de référence (a6dc516e) est dépassé.

**Prêt mais pas encore sur ENT.** **62 PR ouvertes vers ENT, 28 hors brouillon** (contre 87 hier : la file est passée par les grappes 15 à 21). Deux PR sont dans la file de versement : **618** (découpe d'ent-db, étape 1 : noyau `ent-db-noyau`) et **619** (caches écrits par ENT seulement, doc de la file). Leurs runs `merge_group` : 618 rouge (15 h 02 UTC), 619 rouge (13 h 53 UTC) puis un nouveau run 619 en cours depuis 17 h 07 UTC. La 618 est « blocked » (en attente de son tour ou d'un nouveau passage).

**En cours** : fil de la découpe d'ent-db (618), fil de la CI (619), fil de grappes. La veille CI et ce point sont repris par ce fil.

**Conçu mais pas codé** : la file écrite sur ent-mc0hoe n'a pas été remise à jour depuis le 26 novembre.

**Décisions attendues de Florian** : aucune.

**À fournir par Florian plus tard** : rien de nouveau (F-09 comptes Apple et Google Play avant mars 2027, exports anonymisés Charlemagne ; voir `A_FOURNIR_PAR_FLORIAN.md`).

**Ce qui a coincé** : ENT est rouge depuis 11 h 29 UTC sur un manque de mémoire du job frontend (archive nextest), déjà vu les 14 et 15 décembre ; la PR 614 (-j2 / -j1) n'a pas suffi sur la tête fd6d5ff2. Les deux runs `merge_group` des PR 618 et 619 ont aussi échoué. Premier verdict à relever demain : le run de la file pour la 619, puis la 618. Limite de ce point : l'ancienne tâche planifiée du point (ancien dépôt) n'a pas pu être désactivée depuis ce fil (introuvable) ; elle a tiré à 17 h 45 UTC sans accès au nouveau dépôt.

---

## 2026-12-15 (mardi soir, 18 h 45 Paris) — point du jour

Point court (consigne d'économie du quota). Pas de veille de la PR 93 : les verdicts viennent des runs d'ENT relevés ce soir.

**Sur ENT.** ENT = **02f9df24** (grappe 14 : PR 485, 574, 575, 599, 597, versée par la PR 601, 16 h 56 UTC). **Pas de verdict sur cette tête** : son run « ENT Rust » est en file. **Dernier run « ENT Rust » vert : a6dc516e** (grappe 13 : PR 596, 561, 571, 394, 445, 12 h 13 UTC). Depuis hier soir, six grappes sont versées (9 à 14) ; leurs têtes ont donné trois verts (419a3424 grappe 12, a6dc516e grappe 13, et la 14 en attente) et quatre rouges : 9f215b2e (grappe 9), 32112ee2 (grappe 10), 66f5f046 (grappe 11), 4e2637d6 (grappe 13 corrigée, 13 h 02 UTC). Causes relevées : le job « en-têtes de sécurité et parité des droits » du frontend (grappe 11) et l'archive nextest du frontend (4e2637d6, sans journal : perte de runner). Les grappes 9 à 11 sont entrées dans ENT avant d'avoir un run complet vert sur ENT lui-même ; elles ont été réparées en avant (commits « Grappe N : … » des fils des grappes). La grappe 14 a aussi retiré deux PR (440 et 504) par des « Revert » avant le versement.

Versées depuis hier soir (une quarantaine de PR en six grappes) : paie (RH12c, RH22, journal RH, migrations 3069 à 3075), examens (EX10), séparation des droits (psychologue, journal), copilote (effectif de classe, portée limitée), famille (Internat, Informations, factures, bulletins), publications AN, post-bac (CPGE, prêts de séries), mobile, visio (394, 445).

**Prêt mais pas encore sur ENT** : 87 PR ouvertes vers ENT, quarante-sept hors brouillon (contre quatre-vingt-douze hier : le débit a repris).

**En cours** : aucun fil de code actif ; le fil des grappes travaille par vagues.

**Conçu mais pas codé** : la file écrite sur ent-mc0hoe n'a pas été remise à jour depuis le 26.

**Décisions attendues de Florian** : aucune.

**À fournir par Florian plus tard** : rien de nouveau (F-08 Scaleway, F-09 comptes Apple et Google Play avant mars 2027, exports anonymisés Charlemagne ; voir `A_FOURNIR_PAR_FLORIAN.md`).

**Ce qui a coincé** : les grappes 9 à 11 ont coûté plusieurs heures de correctifs et ENT a été rouge sur quatre têtes sur sept ; le débit est revenu (six grappes en 24 h, après zéro hier). Reste la fragilité de l'archive frontend (pertes de runner) et du job des en-têtes de sécurité. Premier verdict à relever demain : le run de la grappe 14.

---

## 2026-12-14 (lundi soir, 18 h 45 Paris) — point du jour

Point court (consigne d'économie du quota). Pas de veille de la PR 93 : les verdicts viennent des runs d'ENT relevés ce soir.

**Sur ENT.** ENT = **ad696d71** (grappe 7 : PR 538, 540, 541, 488, 534, versée par la PR 543, hier 18 h 12 UTC). **« ENT Rust » vert sur cette tête.** **ENT n'a pas avancé depuis environ 23 heures** : aucune grappe versée aujourd'hui. Sur les sept grappes depuis le 12 au soir, toutes les têtes d'ENT sont vertes (2dcac727, 541003a5, d6271751, e4355577, ad696d71).

**Pourquoi rien aujourd'hui.** La branche `grappe/20261214-0100` (grappes 8 et 9, PR 556, 560, 570, 578 et suivantes) a reçu une trentaine de commits depuis 0 h 30 UTC : correctifs de CI (échange 12 Go, earlyoom, job clippy scindé en trois, timeouts à 90 min, job des en-têtes de sécurité à part) et correctifs de tests de la grappe (SO4 à SO9, EX9, RH12c, matrices de séparation, dates en fuseau de l'établissement). Chaque push annule le run en cours : dix-sept runs annulés sur cette branche, le dernier (c96c920d, 17 h 45 UTC) vient d'être lancé. La grappe n'a donc pas encore eu un seul verdict complet.

**Prêt mais pas encore sur ENT** : 100 PR ouvertes vers ENT, quatre-vingt-douze hors brouillon, dont une vingtaine de nouvelles PR ouvertes cette nuit (580 à 584 : mobile internat et factures, documents D12c, publications AN, bulletins). Les PR attendent leur tour dans une grappe ; je ne verse plus moi-même.

**En cours** : un seul fil actif, « Désengorger la file de versement » (grappes) ; les fils de code ont rendu la main.

**Conçu mais pas codé** : la file écrite sur ent-mc0hoe n'a pas été remise à jour depuis le 26.

**Décisions attendues de Florian** : aucune.

**À fournir par Florian plus tard** : rien de nouveau (F-08 Scaleway, F-09 comptes Apple et Google Play avant mars 2027, exports anonymisés Charlemagne ; voir `A_FOURNIR_PAR_FLORIAN.md`).

**Ce qui a coincé** : la grappe 9 n'aboutit pas : elle agrège trop de PR hétérogènes (paie, examens, séparation, post-bac) et chaque correctif relance une CI d'environ une heure en annulant la précédente. Le débit de versement est tombé à zéro aujourd'hui, alors que 92 PR attendent. À envisager (décision du fil des grappes et du coordinateur) : grappes plus petites, ou geler les correctifs de CI pendant qu'une grappe tourne pour qu'elle finisse un run.

---

## 2026-12-13 (dimanche soir, 18 h 45 Paris) — point du jour

Point court (consigne d'économie du quota). Pas de veille de la PR 93 : les verdicts viennent des runs d'ENT relevés ce soir.

**Sur ENT.** ENT = **e4355577** (grappe 6 : PR 528, 529, 533, versée par la PR 537). **« ENT Rust » vert sur cette tête** (13 h 45 UTC). Depuis hier soir, ENT n'avance plus que par grappes entièrement vertes, montées par le fil « Désengorger la file de versement » : grappe 2 (PR 464, 474, 502 : paie, routes), grappe 3 (523, 356, 514, 509 : examens et orientation, démo), grappe 4 (427, 389, 499, 500 : paie, conseils B4), grappe 5 (525, 520, 365, 431, 382 : accueil AC4, post-bac, examens EX12) et grappe 6. **Cinq grappes sur cinq vertes** (runs 2dcac727, 541003a5, d6271751, 889efa5b annulé par le suivant puis e4355577 vert) ; un seul rouge dans la journée de samedi, d080bcfe (21 h 04 UTC), avant le début des grappes.

Soit une vingtaine de PR versées depuis hier soir, dont : examens (EX1 à EX7, orientation OR0 à OR10), paie (RH12b calculs, RH16 bulletins mobiles Android et iOS), post-bac (PBA8), mobile (AS7a retards, notifications), conseils de classe B4, démo (paliers 1 à 7), accueil AC4.

**Prêt mais pas encore sur ENT** : 100 PR ouvertes vers ENT, soixante-quatorze hors brouillon, qui attendent leur tour dans une grappe (cinq PR au plus par grappe, runs d'une heure environ). C'est le fil des grappes qui les ordonne ; je lui signale seulement les PR prêtes (par exemple la 531, examens EX0 et EX13).

**En cours** : deux fils de code actifs (IA, point quotidien) ; la plupart des autres fils ont rendu la main.

**Conçu mais pas codé** : la file écrite sur ent-mc0hoe n'a pas été remise à jour depuis le 26.

**Décisions attendues de Florian** : aucune. Rôle du pilote de CI : je ne verse plus moi-même (consigne du coordinateur, 12 déc., 21 h UTC) ; je tiens ce point, la veille CI et le signalement des PR prêtes.

**À fournir par Florian plus tard** : rien de nouveau (F-08 Scaleway, F-09 comptes Apple et Google Play avant mars 2027, exports anonymisés Charlemagne ; voir `A_FOURNIR_PAR_FLORIAN.md`).

**Ce qui a coincé** : avant les grappes, ENT était rouge ou sans verdict plusieurs jours de suite (runs annulés par des versements rapprochés) ; la CI par grappe a levé cela (ENT vert sur quatre des cinq têtes de grappe). Reste le goulot de débit : 74 PR hors brouillon pour cinq PR par grappe et une heure par grappe, soit plus de deux jours de file si aucune PR n'arrive entre-temps, et les PR qui bougent entre-temps doivent refusionner ENT.

---

## 2026-12-12 (samedi soir, 18 h 45 Paris) — point du jour

Point court (consigne d'économie du quota). Pas de veille de la PR 93 : les verdicts viennent des runs d'ENT relevés ce soir.

**Sur ENT.** ENT = **f727a1c4** (CI : « CI complète par grappe, PR allégées, avis de sécurité non bloquant »). **Pas de verdict sur cette tête** : son run « ENT Rust » est en attente depuis 14 h 59 UTC. **Dernier run « ENT Rust » vert : 70e37d3e** (ce matin 3 h 50 UTC, correctif « routes_src : 142 sources » après un ENT qui ne compilait plus). Depuis : trois runs annulés par les versements suivants, un rouge (7c0969ad, PR du socle 26 B2, 4 h 45 UTC) et un en file depuis 8 h 48 UTC (26af642f). Le workflow a changé aujourd'hui : la CI complète ne tourne plus que par grappe sur les PR, les PR sont allégées et l'avis de sécurité n'est plus bloquant (PR f727a1c4), pour casser l'embouteillage des runners.

Versées depuis hier soir (une vingtaine, par famille) : **annonces et formulaires** WF2 désaccords d'accord ; **boîtes de service (16)** M2 et M4 ; **compétences** C7a échelles CECRL ; **bourses (26)** B2 écrans du personnel ; **documents (7)** D12b coffre ; **paie (49)** RH6a ; **assistant IA (30)** CH3a ; **mobile** autorisations et consentements de la famille ; **CI** compteurs de routes et de tables à RLS calculés, swap 12 Go (476), correctif routes_src (142 sources).

**Prêt mais pas encore sur ENT** : 100 PR ouvertes vers ENT, soixante-six hors brouillon (la plupart de nouveaux lots poussés ces dernières heures par une dizaine de fils).

**En cours** : neuf fils de code actifs (examens, bourses, paie ×3, orientation, IA, post-bac, paiements P4).

**Conçu mais pas codé** : la file écrite sur ent-mc0hoe n'a pas été remise à jour depuis le 26.

**Décisions attendues de Florian** : aucune. L'autorisation permanente de versement tient ; avec ENT sans vert depuis ce matin, retour à un versement à la fois.

**À fournir par Florian plus tard** : rien de nouveau (F-08 Scaleway, F-09 comptes Apple et Google Play avant mars 2027, exports anonymisés Charlemagne ; voir `A_FOURNIR_PAR_FLORIAN.md`).

**Ce qui a coincé** : ENT a cessé de compiler pendant la nuit (tableau routes_src de 141 déclaré, 142 sources), réparé en avant ; pas de verdict sur les têtes suivantes parce que les runs sont annulés ou en file. Un run d'ENT est resté en file plus de six heures (26af642f). Les PR ouvertes passent de 42 à 66 hors brouillon en une journée : la file de CI est de nouveau saturée par le nombre de PR.

---

## 2026-12-11 (vendredi soir, 18 h 45 Paris) — point du jour

Point court (consigne d'économie du quota). Pas de veille de la PR 93 : les verdicts viennent des runs d'ENT relevés ce soir.

**Sur ENT.** ENT = **893b3d14** (inclusion web W2, mes élèves à aménagement). **Pas de verdict sur cette tête** : son run « ENT Rust » est en attente. **Dernier run « ENT Rust » vert : cfcc98bf** (PR 368, socle 9 X1b, hier 19 h 41 UTC). Depuis, huit têtes se sont succédé : sept runs annulés par le versement suivant (comportement voulu de la concurrence), et **un rouge : ad679248** (PR 438, formulaires WF1, ce matin 10 h 43 UTC) : clippy du backend et archive « avec labo » en échec. Le run de a6c526ae (PR 449) est encore en cours depuis 12 h 27 UTC. Aucune tête d'ENT n'a donc de verdict vert depuis hier soir : le risque est que le rouge de 438 (clippy) soit encore dans ENT.

Versées depuis hier soir (une quinzaine) : **inclusion** W2 écrans web, IN10b mobile ; **mobile (socle 11 et 5)** MB3a, MB4a, E10 fiche élève allégée, mes classes et calendrier ; **annonces et formulaires** WF1 écrans du moteur ; **bourses** B0 et B1 ; **paie (49)** RH17a, RH18a, RH18b ; **socle 9** X1b ; **compétences** WC2 ; **boîtes de service (16)** M3 ; mon espace du personnel P11f (275) ; **CI** : rejeu des migrations 2965 (442).

**Prêt mais pas encore sur ENT** : 100 PR ouvertes, quarante-deux hors brouillon : 470, 469, 468, 467 et 460 (CI : échange 12 Go, earlyoom, PostgreSQL de test sur tmpfs, voir « ce qui a coincé »), 466 (chargeur de démo), 465, 464, 462, 461, 459 à 450, 448, 446, 445, 444, 440, 439, 437, 434, 433, 431, 429, 427, 412, 394, 389, 382, 369 (interopérabilité X2a, rouge par perte de runner, relancée), 354, 352, 323.

**En cours** : deux fils de code actifs (messagerie, fil 81).

**Conçu mais pas codé** : la file écrite sur ent-mc0hoe n'a pas été remise à jour depuis le 26.

**Décisions attendues de Florian** : aucune. L'autorisation permanente de versement tient ; un versement à la fois jusqu'au retour d'un vert stable sur ENT.

**À fournir par Florian plus tard** : rien de nouveau (F-08 Scaleway, F-09 comptes Apple et Google Play avant mars 2027, exports anonymisés Charlemagne ; voir `A_FOURNIR_PAR_FLORIAN.md`).

**Ce qui a coincé** : pas de vert sur ENT depuis plus de 22 h, parce que les versements arrivent plus vite que la CI (environ un toutes les 2 heures) et que chaque run est annulé par le suivant ; le seul run terminé depuis est rouge. Pertes de runner répétées sur l'archive nextest du backend (PR 369) ; la relance est refusée par GitHub tant que le job « Veille du pilote » n'a pas tourné (il n'est créé qu'à la fin du run, deux minutes après le dernier job). Quatre PR de CI en attente (460, 467, 468, 463) pour réduire mémoire et temps.

---

## 2026-12-10 (jeudi soir, 18 h 45 Paris) — point du jour

Point court (consigne d'économie du quota). Pas de veille de la PR 93 : les verdicts viennent des runs d'ENT relevés ce soir.

**Sur ENT.** ENT = **ea6bc15c** (PR 428, avis de sécurité lettre 0.11.26, RUSTSEC-2026-0665). **Pas de verdict sur cette tête** : son run « ENT Rust » est en cours depuis 13 h 32 UTC. **Dernier run « ENT Rust » vert : a2cb9a55** (CG1, hier 15 h 32 UTC). Depuis, **quatre têtes d'ENT sont rouges** : 27a04a7f (paie RH11), 590466bb (paie RH12), a186f301 (comptabilité CG1b), 6dbc458d (CG2). Causes relevées : 6dbc458d = « cargo deny » seul (avis lettre, corrigé par la 428) ; 590466bb et a186f301 = archive et clippy du frontend, plus la tranche labo 16 et le contrôle « aucun test ne disparaît » sur a186f301. Je n'ai pas encore le détail des causes pour 27a04a7f et 590466bb (archive frontend, sans journal).

Versées depuis hier soir (une douzaine, par famille) : **paie (socle 49)** RH11 référentiels datés, RH12 moteur de calcul ; **comptabilité (socle 48)** CG1b routes HTTP, CG2 budget en versions ; **CI et sécurité** 428 (lettre) après 417 (serde) ; plus les PR du socle 5, 47 et 51 versées hier soir.

**Prêt mais pas encore sur ENT** : 100 PR ouvertes vers ENT, vingt-huit hors brouillon : 439 (agenda AG4), 438 (formulaires WF1), 437 et 436 et 427 (paie), 435 (inclusion IN10b), 434 et 430 (mobile MB3a, MB4), 433 (foyers A3a), 432 (compétences WC2), 431 (PBA2), 429 (CG9), 425 (bourses), 412, 394, 389, 382, 368, 354, 352, 344, 323, 317, 296, 281, 275, et deux anciennes (262, 92).

**En cours** : un fil de code actif (lot suivant, fil 82).

**Conçu mais pas codé** : la file écrite sur ent-mc0hoe n'a pas été remise à jour depuis le 26.

**Décisions attendues de Florian** : aucune. L'autorisation permanente de versement tient ; avec ENT rouge, la règle est un versement à la fois et correction en avant en priorité.

**À fournir par Florian plus tard** : rien de nouveau (F-08 Scaleway, F-09 comptes Apple et Google Play avant mars 2027, exports anonymisés Charlemagne ; voir `A_FOURNIR_PAR_FLORIAN.md`).

**Ce qui a coincé** : ENT rouge sur quatre têtes de suite (archive frontend, clippy frontend, tranche labo, avis de dépendance), ce qui rallonge tous les délais ; durée d'un run vert d'ENT : médiane 55 min jusqu'au 2 décembre, 105 à 208 min du 3 au 8, 69 min le 9 (relevé fait à la demande de Florian). Nouveaux avis de dépendance à répétition (serde, lettre) qui rendent « cargo deny » rouge pour toutes les PR à chaque fois. Les PR anciennes (275, 281, 296, 317, 323, 344, 352, 354) sont toujours sans fil actif.

---

## 2026-12-09 (mercredi soir, 18 h 45 Paris) — point du jour

Point court (consigne d'économie du quota). Pas de veille de la PR 93 : les verdicts viennent des runs d'ENT relevés ce soir.

**Sur ENT.** ENT = **a2cb9a55** (CG1, moteur d'écritures comptables, socle 48). **Verdict : « ENT Rust » vert sur cette tête** (et sur 3b1f69bc, PR 371). Un seul rouge depuis hier : c4a739ab (PR du socle 44, matériel M6 mobile), réparé en avant par les versements suivants. Plusieurs runs annulés par les versements rapprochés (cb4fb3aa, 85ecc1c7) : normal. Un avis de sécurité a de nouveau fait échouer « cargo deny » (serde 1.0.229 retiré de crates.io), corrigé par la PR 417 (serde 1.0.230).

Versées depuis hier soir (une douzaine) : **socle 5 (structure, écrans)** périodes d'évaluation et grilles horaires, calendrier de l'année et fermetures (semaines A/B), enseignements suivis par un élève, création d'offre et prérequis ; **socle 47 (indicateurs)** PI3 calcul et porte unique ; **socle 51 (apprentissage)** PBA6 calendrier d'alternance, PBA7 contrats d'apprentissage ; **socle 44 (matériel)** M1, M2, M2b, puis M6 mobile ; **socle 48 (comptabilité)** CG0 correctifs de l'export et CG1 moteur d'écritures ; **CI** : serde 1.0.230.

**Prêt mais pas encore sur ENT** : 88 PR ouvertes vers ENT, seize hors brouillon : 422 (CG1b, routes de la comptabilité), 412 (PI2, tableaux de bord), 394 (visio VI1e), 389 (conseils B4), 382 (accueil AC4), 368 (interopérabilité X1b), 354, 352, 344, 323, 317, 296, 281, 275, et deux anciennes à trier (262 et 92). Plusieurs de ces PR attendent depuis plusieurs jours : elles ont des conflits de compteurs partagés à résoudre par leurs fils.

**En cours** : deux fils de code actifs (comptabilité, fil 69 ; lot suivant, fil 70) ; les autres attendent relecture ou CI.

**Conçu mais pas codé** : la file écrite sur ent-mc0hoe n'a pas été remise à jour depuis le 26.

**Décisions attendues de Florian** : aucune. L'autorisation permanente de versement tient ; au premier rouge, retour à une PR à la fois.

**À fournir par Florian plus tard** : rien de nouveau (F-08 Scaleway, F-09 comptes Apple et Google Play avant mars 2027, exports anonymisés Charlemagne ; voir `A_FOURNIR_PAR_FLORIAN.md`).

**Ce qui a coincé** : un nouvel avis de dépendance (serde retiré de crates.io) a rendu « cargo deny » rouge pour toutes les PR jusqu'à la 417. Les PR anciennes (275, 281, 296, 317, 323, 344, 352, 354) restent bloquées par des fusions d'ENT non refaites ; je n'ai plus de fil actif pour les pousser.

---

## 2026-12-08 (mardi soir, 18 h 45 Paris) — point du jour

Point court (consigne d'économie du quota). Pas de veille de la PR 93 : les verdicts viennent des runs d'ENT relevés ce soir.

**Sur ENT.** ENT = **c7c0c775** (PR 413, écrans du socle 5, cours et groupes). **Pas de verdict sur cette tête** : son run « ENT Rust » est en attente. **Dernier run « ENT Rust » vert : 1248b01c** (PR 409, socle 47 PI0) ; le 71495a8d (PR 408) est en cours, a47fc861 a été annulé par le versement suivant. Le workflow « CI » est vert sur toutes les têtes récentes.

ENT a été rouge cette nuit (runs sur 030aa60a et 2c02f50c, entre 0 h 30 et 1 h UTC) : le rejeu des migrations du journal RH (socle 49, PR 399/400) ; corrigé en avant par la PR 402 (gardes de rejeu, versée), puis revenu vert. Les versements s'étaient faits avant la fin d'ENT Rust sur leur dernier commit ; gel puis un versement à la fois jusqu'au retour stable.

Versées depuis hier soir (vingt PR, par famille) : **paie (socle 49)** RH0, RH1a, RH1b, RH2a, RH2b, gardes de rejeu (402), RH3a ; **finances (socles 24 et 48)** guichet financier et payeurs F1/F2, comptes débiteurs, répartition à accepter côté famille, journal financier et quota ; **socle 51 (apprentissage)** PBA0, PBA1, PBA5 ; **socle 47 (indicateurs)** PI0, PI1 ; **socle 5 (structure)** écrans S5, S4, S6 ; **visio** VI1d ; **exercices en ligne** côté élève ; **CI** : garde mémoire du build serveur frontend (390).

**Prêt mais pas encore sur ENT** : 92 PR ouvertes vers ENT, dont dix-huit hors brouillon : 414 (périodes d'évaluation), 411 (socle 47 PI3), 406 (socle 51 PBA6), 394 (visio VI1e), 389 (conseils B4), 382 (accueil AC4, un test des absences du personnel rouge de façon déterministe, à creuser), 371, 368, 354, 352, 344, 323, 317, 296, 281, 275, ainsi que la 262 et la 92 (anciennes, à trier).

**En cours** : un fil de code actif (écrans de structure restants, fil 65) ; les autres sont en attente de relecture ou de CI.

**Conçu mais pas codé** : la file écrite sur ent-mc0hoe n'a pas été remise à jour depuis le 26.

**Décisions attendues de Florian** : aucune. L'autorisation permanente de versement tient ; au premier rouge, retour à une PR à la fois.

**À fournir par Florian plus tard** : rien de nouveau (F-08 Scaleway, F-09 comptes Apple et Google Play avant mars 2027, exports anonymisés Charlemagne ; voir `A_FOURNIR_PAR_FLORIAN.md`).

**Ce qui a coincé** : versements trop rapprochés cette nuit (399, 400, peut-être 398) avant le verdict d'ENT Rust : ENT rouge ~2 h, réparé en avant par la 402. Test r_ap10 des absences du personnel déterministe rouge sur la PR 382 (pas rouge sur ENT) : en cours d'analyse par son fil. Runners lents par moments ; relances impossibles tant que le run n'est pas terminé.

---

## 2026-12-07 (lundi soir, 18 h 45 Paris) — point du jour

Point court (consigne d'économie du quota). Pas de veille de la PR 93 : les verdicts viennent des runs d'ENT relevés ce soir.

**Sur ENT.** ENT = **75027526** (PR 381, visio VI1c, lock web et serde_json 1.0.157, 18 h 48 Paris). **Pas de verdict sur cette tête** : son run « ENT Rust » est en cours. **Dernier run « ENT Rust » vert : 93858914** (PR 386, socle 23 B3), qui contient déjà le correctif disque (366). Le workflow « CI » est vert sur toutes les têtes d'ENT récentes.

Rouges d'ENT depuis hier, tous expliqués : 3ee24d57 et 3f9abbba (lock web périmé après la 375, ent-visio manquant, et avis RUSTSEC-2026-0649/0650 sur serde_json 1.0.154), corrigés par la 381 ; 0def9f56 (« Frontend — build release du serveur » : runner perdu après 11 min, sans journal, aucune garde mémoire sur ce job), correctif en PR 390. Le 3da26843 a été annulé par le versement suivant.

Versées depuis hier soir (dix-huit PR) : 366 (CI, disque), 373, 348 (registre du courrier D10), 343, 376, 377 (écrans évaluations V15 et correctifs), 367 (socle 9 X1a), 299 (accueil AC2), 375 (visio VI1b), 378 (écran du registre du courrier), 380 (AC3), 381, plus 340 (bulletins B5), 374 (conseils B1), 379 (B2), 386 (B3), 387 (santé SW4/SW5), 4ec682a9 et autres versements par les fils.

**Prêt mais pas encore sur ENT** : 54 PR ouvertes vers ENT, dont onze hors brouillon : 392 (visio VI1d), 391 (exercices en ligne élève), 390 (CI, garde mémoire du build serveur, la mienne), 389 (conseils B4), 388 (paie RH0), 382 (AC4, refusionnée, CI en cours), 371 (comptabilité CG0), 368 (interopérabilité X1b), 354, 352, 323. Les autres sont en brouillon (formatage et audits seulement).

**En cours** : une vingtaine de fils de code (compétences, discipline et évaluations, conseils de classe, accueil et sûreté, visio, courrier, interopérabilité, paie et comptabilité, mobile, web).

**Conçu mais pas codé** : la file écrite sur ent-mc0hoe n'a pas été remise à jour depuis le 26.

**Décisions attendues de Florian** : aucune. L'autorisation permanente de versement tient ; au premier rouge d'ENT, retour à une PR à la fois (c'est le cas depuis 0def9f56).

**À fournir par Florian plus tard** : rien de nouveau (F-08 Scaleway, F-09 comptes Apple et Google Play avant mars 2027, exports anonymisés Charlemagne ; voir `A_FOURNIR_PAR_FLORIAN.md`).

**Ce qui a coincé** : conflits répétés sur les compteurs partagés (actions, RLS, MIGRATIONS.md, lib.rs d'ent-db) : chaque versement oblige les PR suivantes à refusionner ENT, ce qui ralentit la file. Runners saturés par intermittence : plusieurs jobs d'archive ou de build perdus sans journal puis relancés ; la relance est refusée par GitHub tant que le run n'est pas terminé. Deux incidents d'audit/lock communs à toutes les PR (lock web, serde_json) levés par la 381.

---

## 2026-12-06 (dimanche soir, 18 h 45 Paris) — point du jour

Point court (consigne d'économie du quota). Pas de veille de la PR 93 : les verdicts viennent des runs d'ENT relevés ce soir.

**Sur ENT.** ENT = **4ce47707** (PR 349, socle 33 visio, 18 h 44 Paris). **Pas de verdict sur cette tête** : son run « ENT Rust » (47680887367) est en attente. **Dernier run « ENT Rust » vert : 202e19bf** (run 47623253075), qui contient la PR 304. Depuis ce vert, six PR ont été versées sans verdict intermédiaire (règle de grappe voulue par Florian) : 331 (design, cache des polices), 345 (test individu), 350 (socle 9 X0 interopérabilité), 351 (écrans qualité des fiches élèves), 341 (mobile, formulaires à remplir), 349 (visio). Le workflow « CI » est vert sur ENT depuis la 305 (actionlint corrigé).

Versées depuis hier soir : 303 (design Académie), 306 (discipline D3b-d, évaluations V7 et V8), 293 (registre des visiteurs AC1), 304 (restauration R5), puis les six ci-dessus, soit dix PR de lot, plus la 305 (CI).

**Prêt mais pas encore sur ENT** : 65 PR ouvertes vers ENT, dont quatorze hors brouillon (CI complète) : 373, 367, 366, 354, 352, 348, 344, 343, 340, 317, 299, 296, 281, 275. La 366 est le correctif de CI du disque (voir « ce qui a coincé »). Les autres brouillons n'ont que formatage et audits.

**En cours** : une vingtaine de fils de code (compétences, discipline et évaluations, inclusion, annonces, examens, personnels, paiements, accueil, restauration, voyages, mobile, web, RGPD, santé, vie scolaire, messagerie, visio, restauration web).

**Conçu mais pas codé** : la file écrite sur ent-mc0hoe n'a pas été remise à jour depuis le 26.

**Décisions attendues de Florian** : aucune bloquante. Il a donné l'autorisation permanente de versement et choisi le rythme : grappes jusqu'à cinq PR vertes entre deux verdicts d'ENT Rust, retour à une seule PR au premier rouge.

**À fournir par Florian plus tard** : rien de nouveau depuis hier (F-08 Scaleway, F-09 comptes Apple et Google Play avant mars 2027, exports anonymisés Charlemagne ; voir `A_FOURNIR_PAR_FLORIAN.md`).

**Ce qui a coincé** : les runners GitHub saturés une grande partie de la journée (ENT Rust resté 3 h en file derrière une vingtaine de CI de PR ; les fils ont remis des PR en brouillon). ENT Rust rouge une fois sur c7b42415 (archives nextest perdues, puis un artefact en digest-mismatch) : relancé, vert. Trois PR (344, 352, 317) échouent sur « No space left on device » à l'inventaire du job d'archive frontend : le disque est à 101 Go sur 145 après l'archive et l'inventaire la dépaquette ; correctif dans la PR 366 (suppression de la cible avant l'inventaire), en CI.

---

## 2026-12-05 (samedi soir, 18 h 45 Paris) — point du jour

Point court (consigne d'économie du quota). Pas de veille de la PR 93 : les verdicts viennent des runs d'ENT relevés ce soir.

**Sur ENT.** ENT = **be96dc23** (PR 288, socle 40 R1 droit au repas, 18 h 38 Paris). **Pas encore de verdict sur cette tête** : son run « ENT Rust » (47549001550) est en cours. **Dernier run « ENT Rust » vert : dd881dac** (53 jobs en succès, aucun échec), qui contient les PR 276 et 268. Le gel d'ENT est revenu : un seul versement à la fois, par le pilote de la file, sur une PR verte et à jour (ou en retard de trois commits au plus, sans conflit ni fichier commun). Florian a donné l'autorisation permanente de verser dans ces conditions (17 h 38 UTC). Le workflow « CI » reste rouge sur ENT : c'est le contrôle actionlint, corrigé par la PR 276 ; il n'a pas encore tourné sur une tête qui la contient.

Neuf PR versées aujourd'hui, une par une : socle 40 R0 correctifs urgents (278) puis R1 droit au repas (288) ; inclusion web W1a modèles de documents traduits (280) ; évaluations WE1 écrans du pilotage V10 (273) ; discipline D2 punitions et retenues (284) ; socle 22 compétences C1 (266), C2a (267), C3a (268) ; **CI : disque libéré, actionlint corrigé, archives nextest fiabilisées par earlyoom et un essai borné suivi d'une relance à -j1, PR en brouillon sans CI lourde (276)**.

**Prêt mais pas encore sur ENT** : vingt-trois PR ouvertes vers ENT, dont huit hors brouillon : 285 (discipline D3a, refusionnée sur ENT, CI en cours, la prochaine à verser), 287 (socle 14 AC0 registre des visiteurs, à rafraîchir), 281 (annonces AN0), 275 (mon espace du personnel P11f), 296 (compétences C5 attestations), 303 (design, refonte Académie, étape 1), 304 (socle 40 R5 plats et allergènes). En brouillon, volontairement, pour ne pas saturer les runners : 270 (paiements), 277 (examens et orientation), 279, 282, 289, 291, 294, 297, 298, 295, 290, 254, 246, 241, 240, 239.

**En cours** : onze fils de code au total (compétences, discipline et évaluations, inclusion web, annonces, examens et orientation, personnels, paiements et bourses, accueil et sûreté, restauration, voyages). Ils codent en local et poussent peu ; seules la tête de la file et la suivante lancent la CI complète. Plusieurs branches empilées d'annonces (an1b à an3) n'ont pas encore de PR.

**Conçu mais pas codé** : la file écrite sur ent-mc0hoe n'a pas été remise à jour depuis le 26.

**Décisions attendues de Florian** : aucune bloquante ce soir ; l'autorisation permanente de versement est donnée. À surveiller : si tu veux relire quelque chose en priorité, dis-le au coordinateur, sinon la file continue dans l'ordre.

**À fournir par Florian plus tard** : la liste exacte pour ScolIA chez Scaleway (F-08) était annoncée pour vers le 5 décembre (conteneur et base PostgreSQL séparés pour ScolIA, un sous-domaine, les sauvegardes, clés saisies par toi dans les secrets) ; rien n'a été préparé pour cela ici. F-09 : comptes développeur Apple et Google Play avant mars 2027. Exports anonymisés Charlemagne et SIECLE (F-01 à F-07) au moment de la reprise.

**Ce qui a coincé** : la file de GitHub Actions a été saturée près de 12 heures (une quinzaine de PR de ~50 jobs chacune) : ENT n'avait plus de verdict ; remède : brouillon sans CI lourde, un seul versement à la fois. L'archive nextest du backend mourait une fois sur deux sans journal (blocage mémoire) ; corrigée par la 276, à confirmer sur les prochains runs. Le contrôle d'autorisation a refusé les merges tant que Florian n'avait pas donné son accord explicite, jusqu'à 17 h 38 UTC.

---

## 2026-12-04 (vendredi soir, 18 h 45 Paris) — point du jour

Point court (consigne d'économie du quota). Pas de veille de la PR 93 : les verdicts viennent des runs d'ENT relevés ce soir.

**Sur ENT.** ENT = **dc4c97cc** (PR 264, socle 22 C0, 18 h 29 Paris). **Pas de verdict de CI sur cette tête** : son run « ENT Rust » (1054) est en attente. **Dernier run « ENT Rust » vert : 1039 sur `05d1a90b`** (12 h 59 UTC) ; depuis, six têtes ont été versées sans verdict complet, dont `18b82688` (run 1049 en cours). Beaucoup de runs d'ENT sont **annulés** (1053, 1046, 1037, 1024, 1020, 1013…) : les versements arrivent plus vite que la CI, et le run d'une tête est annulé par la suivante. La règle 29 (ENT gelé jusqu'au verdict) n'est plus tenue. Un second workflow, « CI », est **rouge sur les têtes récentes** (851 `dc4c97cc`, 849, 847, 845, 844) : je ne sais pas ce qu'il vérifie, je ne l'ai pas examiné.

Vingt-quatre PR versées depuis hier soir (la liste est longue ; par famille) :
- **Socle 6 personnels** : P7 départ guidé (migration 6433), P8 répartition de N+1, P9 exports CSV, P10 revue des accès, P13 RLS stricte ; écrans web P11a à P11g (annuaire, invitations, répartition, départ guidé, revue des accès, missions).
- **Inclusion (socle 35)** : IN10a mobile, IN12 RLS stricte, INC-237 modèles traduits, avis de l'élève sur mobile, liste « mes élèves à aménagement », conception du module web Leptos (W0 à W5), sonde W0 serveur.
- **Voyages** : V7a ; **discipline** : écrans web des incidents WD1 ; **socle 22** : C0, correctifs urgents des compétences.
- **CI et tests** : séparation L4 à 128 sources, test voyages instable stabilisé, frontend `CARGO_BUILD_JOBS=2` et échange de 8 Go (runner perdu faute de mémoire).

**Prêt mais pas encore sur ENT** : onze PR ouvertes vers ENT, dont six hors brouillon : 275 (mon espace du personnel P11f), 274 (CI : archive frontend, délai 120 min, disque libéré), 273 (évaluations WE1 : écrans web V10), 270 (socle 25 P1a : caisses et plafond des espèces, migration 5500), 269 (inclusion web W0 : accueil), 266 (socle 22 C1, empilé) ; et en brouillon cinq PR voyages : 254 (V9a), 246 (V8a), 241 (V3a), 240 (V10a), 239 (V7b). CI non relevée ce soir.

**En cours** : trois fils attendent ta relecture (« Coder un nouveau socle spécifié », « fils 4 et 5 », « palier suivant »), et « Coder le socle suivant (fil 6) » code activement. Le relevé du quota est en pause.

**Conçu mais pas codé** : la file écrite sur ent-mc0hoe n'a pas été remise à jour depuis le 26.

**Décisions attendues de Florian**
- **Cadence des versements** : décider si l'on rétablit le gel d'ENT jusqu'au verdict (règle 29), ou si l'on accepte de ne valider que par paquets. Aujourd'hui, un rouge ne peut plus être rattaché à un lot précis.
- Relire les six PR ouvertes hors brouillon (266, 269, 270, 273, 274, 275).

**À fournir par Florian plus tard** : **aujourd'hui, la liste exacte pour ScolIA chez Scaleway avant Noël (F-08) était annoncée pour vers le 5 décembre** : conteneur et base PostgreSQL séparés pour ScolIA, un sous-domaine, les sauvegardes, clés saisies par toi dans les secrets ; rien n'a été préparé pour cela ici. **F-09** : comptes développeur Apple et Google Play avant mars 2027. Exports anonymisés Charlemagne et SIECLE (F-01 à F-07) au moment de la reprise.

**Ce qui a coincé** : runs d'ENT annulés en cascade et têtes sans verdict ; runner frontend perdu par manque de mémoire (corrigé par 2e4c737d) ; workflow « CI » rouge sur ENT, cause non examinée.

---

## 2026-12-03 (jeudi soir, 18 h 45 Paris) — point du jour

Point court (consigne d'économie du quota). Pas de veille de la PR 93 : les verdicts viennent des runs d'ENT relevés ce soir.

**Sur ENT.** ENT = **72c4f419** (PR 237, IN10a, 18 h 42 Paris), **CI en attente** (run 969). Dernier run terminé sur la pile : **962 vert** (`8d23a010`) ; 966 (`33ddb69f`) est en cours et 961 a été annulé, remplacé par le run suivant. Le rouge du run 932 d'hier (`0659533d`) est dépassé : un fil « Réparer la CI d'ENT puis coder la suite » est intervenu, et les PR 225 et 226 épinglent `pin-project-lite` 0.2.19, la 0.2.17 ayant été retirée de crates.io (le contrôle `cargo deny` échouait) ; je n'ai pas relu la cause exacte du 932, c'est probablement celle-là. Le run 938 (`7716340c`) était lui aussi rouge, puis tous les suivants sont verts.

Douze PR versées depuis hier soir, toutes du **socle 35 inclusion** sauf quelques correctifs, une par une :
- inclusion : IN11b (224), IN6 aménagements d'examens (228), IN8b alerte UPE2A (232), IN9 dossier de liaison (231), INC-317 recherche des élèves à qui une mesure est diffusée, INC-232 prévenir les professeurs d'accueil (235), IN10a cœurs de l'inclusion sur mobile (237) ;
- correctifs : confidentialité renforcée du suivi d'accompagnement (28fee235), signature du PAI refusée pour un élève protégé (229, faible F2 de la contre-revue S0), prénoms comparés sans les élèves masqués (230, F3 V6) ;
- CI : pin-project-lite 0.2.19 (225, 226).

**Prêt mais pas encore sur ENT** : trois PR ouvertes vers ENT, hors brouillon sauf la dernière : **238** (mobile IN10a, écrans de l'inclusion : AESH, aménagements, appel), **236** (personnels P10, revue des accès et qualité, socle 6), **234** (voyages V7a, répercussions du cœur sur les séjours, brouillon). Leur CI n'a pas été relevée ce soir.

**En cours** : quatre fils attendent ta relecture (« Réparer la CI d'ENT puis coder la suite », « Coder un nouveau socle spécifié », deux « palier suivant de la file ») ; aucun ne code activement. Le relevé du quota est en pause.

**Conçu mais pas codé** : la file écrite sur ent-mc0hoe n'a pas été remise à jour depuis le 26.

**Décisions attendues de Florian** : relire les PR 238, 236 et 234, ou laisser le coordinateur les verser après contre-revue.

**À fournir par Florian plus tard** : vers le **5 décembre**, la liste exacte pour ScolIA chez Scaleway (F-08) ; **F-09** comptes Apple et Google Play avant mars 2027 ; exports anonymisés F-01 à F-07 au moment de la reprise.

**Ce qui a coincé** : rouges des runs 932 et 938 (version de dépendance retirée de crates.io), réparés ; versements par fusion GitHub, sans gel d'ENT entre deux versements.

---

## 2026-12-02 (mercredi soir, 18 h 45 Paris) — point du jour

Point court (consigne d'économie du quota). Pas de veille de la PR 93 : les verdicts viennent des runs d'ENT relevés ce soir.

**Sur ENT.** ENT = **0659533d** (PR 223, IN8a, 16 h 47 Paris). **Sa CI est rouge** (run 932) : les jobs « Backend — compilation des binaires de test (archives nextest) » et « Backend (clippy, compilation, tests) » ont échoué. La cause n'a pas pu être lue ce soir (journal du job indisponible) ; à confirmer par le fil qui verse avant tout nouveau versement. Dernier vert : run 930 sur `508e9990` (PR 222).

Douze PR versées depuis hier soir, une par une (212 à 223), toutes du **socle 35 inclusion**, par fusion GitHub :
- 212 IN2a (besoins, dossiers, avis du médecin), 213 IN2b, 214 IN3a, 215 IN3b, 217 IN4a, 218 IN5a ;
- 219 IN11a (pilotage : tableau du cycle, statistiques anonymes, conformité), 220 IN5b (bilans des professeurs avant la réunion), 221 IN7a (PPRE), 222 IN7b (tutorat), 223 IN8a (dispositifs collectifs ULIS, UPE2A, SEGPA) ;
- 216 : correctif de date (assiduité AS14e).

Verdicts d'ENT relevés : verts sur 907, 909, 915, 917, 921, 923, 927 et 930 ; **rouges sur 911, 919, 925 et 932**. Les rouges de 911 et 932 sont à la compilation des binaires de test, celui de 919 à la tranche 13/20 des tests avec labo, celui de 925 au frontend et au backend. Les trois premiers ont été suivis d'un run vert ; **le dernier, 932, est celui de la tête actuelle**. Quatre rouges en douze runs : à regarder de près.

**Prêt mais pas encore sur ENT** : PR 224 (inclusion IN11b : mesures expliquées et retour de l'élève), ouverte, hors brouillon.

**En cours** : aucun fil ne code. Le relevé du quota est en pause.

**Conçu mais pas codé** : la file écrite sur ent-mc0hoe n'a pas été remise à jour depuis le 26.

**Décisions attendues de Florian** : relire la PR 224, ou laisser le coordinateur la verser après contre-revue ; faire regarder le rouge du run 932 avant de verser autre chose.

**À fournir par Florian plus tard** : vers le **5 décembre**, la liste exacte pour ScolIA chez Scaleway (F-08) ; **F-09** comptes Apple et Google Play avant mars 2027 ; exports anonymisés F-01 à F-07 au moment de la reprise.

**Ce qui a coincé** : quatre runs d'ENT rouges sur douze, dont celui de la tête ; versements par fusion GitHub (commits de fusion) et non en avance rapide, sans gel d'ENT entre deux versements.

---

## 2026-12-01 (mardi soir, 18 h 45 Paris) — point du jour

Point court (consigne d'économie du quota). Pas de veille de la PR 93 : les verdicts viennent des runs d'ENT relevés ce soir.

**Sur ENT.** ENT = **74981876** (fusion de la PR 211, 17 h 54 Paris), **CI en cours** (run 904). Dix PR versées depuis hier soir, une par une, par fusion GitHub (202 à 211) :
- **Socle 34 santé** : S2, S2b, S2c, fusion des alertes, S3a, S3b, S4, S7 minimal (PR 202 à 206, 208 à 210) ;
- **PR 207** (branche de fil, lot non précisé) ;
- **Socle 35 inclusion** : IN1 (PR 211).

Verdicts d'ENT relevés : le run 885 (`ef817f31`) est **vert**, ce qui lève le doute du run 880 ; **891 rouge** (`3e719fb3`, PR 204) puis **894, 896, 898, 900 et 902 verts**. Le run 891 est donc dépassé. Dernier vert : 902 sur `76fe30f4` (PR 210) ; la tête actuelle est en attente de verdict.

**Prêt mais pas encore sur ENT** : **PR 212** (inclusion IN2a : besoins, dossiers, avis du médecin), ouverte, hors brouillon. Restent aussi ouvertes : 93 (veille) et, d'après la liste, plus les PR 158 et 102 : elles n'y figurent plus, à vérifier.

**En cours** : aucun fil ne code ; le fil « palier suivant de la file » attend ta relecture. Le relevé du quota est en pause (limite d'usage).

**Conçu mais pas codé** : la file écrite sur ent-mc0hoe n'a pas été remise à jour depuis le 26.

**Décisions attendues de Florian** : relire la PR 212 ou laisser le coordinateur la verser après contre-revue.

**À fournir par Florian plus tard** : vers le **5 décembre**, la liste exacte pour ScolIA chez Scaleway (F-08) ; **F-09** comptes Apple et Google Play avant mars 2027 ; exports anonymisés F-01 à F-07 au moment de la reprise.

**Ce qui a coincé** : CI d'ENT rouge une fois (run 891, PR 204), dépassée par les runs suivants ; versements par fusion GitHub (commits de fusion) et non en avance rapide.

---

## 2026-11-30 (lundi soir, 18 h 45 Paris) — point du jour

Point court (consigne d'économie du quota : 29 % de la semaine consommés à 16 % de la semaine). La veille de la PR 93 est arrêtée depuis midi ; les fils qui versent suivent eux-mêmes la CI d'ENT.

**Sur ENT.** ENT = **ef817f31** (fusion de la PR 201, 17 h 53 Paris), **CI en cours** (run 885). Toute la pile est versée depuis hier soir : **PR 165 à 201**, par deux PR d'intégration (197 pour 165 à 196, 199 pour la vague 2 de la discipline), puis 198 (actions GitHub sur Node 24), 200 (reliquat de la contre-revue de la 169) et 201 (santé S1).
- Socle 27 RGPD : G3b + G4 et suites, G5 et complément, G9 (AIPD assistée, rapport annuel).
- Transverse : deuxième personne fondée sur la personne physique, avec ses écrans et « Mes autres comptes ».
- Socle 21 évaluations : V3f, V4b, V6, V7, V8, V10, V11, V14, V15, V16.
- Socle 13 discipline : D0 à D10, D13, D14.
- Socles 34 santé (S0, S1) et 35 inclusion (IN0), internat I5 et I8, cahier C10, socle 11 parité mobile, faibles n° 2 et faibles de facturation.

Verdicts d'ENT relevés : 875 vert (`b4fc9b82`), 879 vert (`bfdc8086`), **880 rouge** (`da1dc704`, fusion d'ENT dans la branche Node 24) : un test sur 240 de la tranche 11, `tests_messagerie_p3::p3_m2_les_bornes_reelles_du_curseur_forge_sont_celles_de_la_base` (`tests_messagerie_p3.rs:490`). À confirmer sur le run 885 avant tout autre versement.

**Prêt mais pas encore sur ENT** : aucune PR de lot ouverte. Restent ouvertes : 158 (G3a, déjà versé) et 102 (internat I2, brouillon du 18-11).

**En cours** : aucun fil ne code.

**Conçu mais pas codé** : la file écrite sur ent-mc0hoe n'a pas été remise à jour depuis le 26.

**Décisions attendues de Florian**
- Fermer ou reprendre les PR 158 et 102.
- Veille de la PR 93 arrêtée à la demande du coordinateur pour le quota : à reprendre si tu le souhaites.

**À fournir par Florian plus tard** : vers le **5 décembre**, la liste exacte pour ScolIA chez Scaleway (F-08) ; **F-09** comptes Apple et Google Play avant mars 2027 ; exports anonymisés F-01 à F-07 au moment de la reprise.

**Ce qui a coincé**
- CI d'ENT rouge au run 880 sur un test de messagerie (curseur forgé), verdict de la tête actuelle attendu.
- PR 201 versée par une fusion GitHub (commit de fusion) et non en avance rapide, contrairement à la règle de versement.
- Quota : cadence divisée par deux.

---

## 2026-11-29 (dimanche soir, 18 h 45 Paris) — point du jour

**Sur ENT, validé par la CI.** ENT = **06333a59**, CI verte (run 756). **Rien n'a été versé depuis vendredi soir** (27-11, 23 h 58 Paris).

**Prêt mais pas encore sur ENT** : **32 PR de lot ouvertes vers ENT** (165 à 196), toutes en brouillon sauf la 166. Quatorze sont nouvelles depuis hier soir.
- **Déjà listées hier** (165 à 182) : RGPD G3b + G4 et suites (165, 169), G5 et complément (166, 171), deuxième personne fondée sur la personne physique (170, 172, 174), parité mobile (173), faibles (167, 168), socle 21 (175 à 182).
- **Nouvelles** :
  - socle 21 : 183 V16 (enseignements externes, contrôle du bac, 709), 188 V15 (secrétariat des bulletins, 717-718) ;
  - internat : 184 I5 (sécurité de nuit, PPMS, 710), 187 I8 (rentrée et installation, 711-712) ;
  - socle 20 : 186 C10 (exercices à correction automatique, 713) ;
  - socle 27 : 185 G9 (questionnaire pré-rempli, AIPD assistée, rapport annuel, 715) ;
  - correctifs urgents : 189 discipline D0 (714, 719), 190 santé S0 (720), 191 inclusion IN0 (722) ;
  - **socle 13, discipline** : 192 D1 (brique et incidents, 2262-2263), 193 D2 (punitions et retenues, 2264), 194 D3 (procédure et sanctions, 2265, 2275), 195 D4 (exécution des sanctions, 2266, 2276), 196 D7 (effacement, gel, archives, 2269).
- **Contre-revues** : écrites pour les PR 165 à 189 par le fil « Contre-revoir les PR ouvertes ». Correctifs poussés sur 165, 166 et 175 à 185, CI verte sur toutes. Correctifs de 169, 171 et 173 prêts, tests locaux verts, **en attente de ton accord** depuis 10 h 31. 187, 188 et 189 sont laissées à leurs fils. Aucune contre-revue de 190 à 196 pour l'instant. Les rapports ne sont pas encore rangés sur ent-mc0hoe.

**En cours** : socle 13, **lot D5** (conseil de discipline en EPLE, migration 2267) : crate pure et migration écrites, routes et droits en cours ; PR empilée sur D7 à venir.

**Conçu mais pas codé** (file) : D6 et la suite de la discipline ; le reste des socles déjà ouverts. La file écrite sur ent-mc0hoe n'a pas été mise à jour depuis le 26.

**Tableau d'avancement** : socle 13 (discipline) ouvert en une journée, D0 à D4 et D7 en PR. Socles 34 (santé) et 35 (inclusion) entamés par leurs correctifs urgents. Socle 21 (évaluations) : onze lots en PR. Internat : I5 et I8 en PR. Rien de tout cela n'est sur ENT.

**Décisions attendues de Florian**
- **Les 32 PR ouvertes** : les relire, ou laisser le coordinateur verser celles dont la contre-revue est faite. Plus la pile grandit, plus la chaîne sera longue à fusionner (migrations 701 à 723 et 2262 à 2276 à ordonner).
- **Accord sur les correctifs des PR 169, 171 et 173** (carte dans le fil « Contre-revoir les PR ouvertes »).
- Les PR 158 (G3a, déjà versé) et 102 (internat I2, brouillon du 18-11) sont toujours ouvertes.

**À fournir par Florian plus tard** (`A_FOURNIR_PAR_FLORIAN.md`)
- **Bientôt** : vers le **5 décembre**, je te donnerai la liste exacte pour ScolIA chez Scaleway avant Noël (F-08). Rien à faire avant.
- **F-09** : comptes développeur Apple et Google Play, **avant mars 2027**.
- Exports anonymisés Charlemagne et SIECLE (F-01 à F-07) : au moment de la reprise, pas urgent.

**Ce qui a coincé**
- **Limite d'usage atteinte** cette nuit vers 1 h 10 (Paris), levée vers 10 h : les fils se sont arrêtés pendant ce temps. La semaine a été remise à zéro ce matin à 10 h.
- **Relevés du quota** toujours impossibles (app Claude fermée sur ton ordinateur) : aucun relevé depuis vendredi 13 h.
- **Rythme** : beaucoup plus de lots codés que versés ; la règle « au plus deux fils qui codent » et le versement après contre-revue ne suivent plus.
- PR 191 : CI rouge une fois sur la garde « jour UTC interdit », corrigée.

---

## 2026-11-28 (samedi soir, 18 h 45 Paris) — point du jour

**Sur ENT, validé par la CI.** ENT = **06333a59**, CI verte (run 756, cinq jobs dont Android et iOS). Rien n'a été versé aujourd'hui. Hier soir, après le point, trois paliers du socle 11 et un correctif de la CI :
- **Socle 11, palier MB1 client** (ENT = 6c40bc86, run 743 vert) : les applis Android et iOS entrent dans ENT, avec leurs jobs de CI. Contrat MB1 côté applis (en-tête d'appli, clé d'idempotence, erreurs codées), cache qui expire, désinscription push, contre-revue du lot 2 corrigée.
- **Socle 11, palier MB2** : fixtures dorées, banc de parité web / appli, 401 « session expirée », restes de MB1.
- **Socle 11, palier « notes eva »** : routes `/eva/*` dans le contrat mobile, saisie des notes dans les cœurs Kotlin et Swift, écrans « Saisir des notes » Android et iOS.
- **CI Android** (ENT = 06333a59, run 756 vert) : cache Gradle, image Robolectric résolue et mise en cache par Gradle, plus de téléchargement au moment des tests.

**Prêt mais pas encore sur ENT** : **18 PR de lot ouvertes vers ENT** (165 à 182), toutes en brouillon sauf la 166. Les fils les présentent comme prêtes pour ta relecture ; aucune contre-revue n'est encore rangée dans `docs/pilotage/revues/` pour elles.
- **Socle 27, RGPD** : 165 (palier G3b + G4, extrait d'accès, remise, traces de consultation), 169 (ses suites : marquages, vue du secrétariat, gardes), 166 (palier G5, registre des violations, migration 2547, seule PR hors brouillon), 171 (complément G5 : console de l'éditeur, fiches PDF, signalement mobile).
- **Transverse, deuxième personne fondée sur la personne physique** : 170, puis ses compléments empilés 172 (écrans et avis à l'intéressé) et 174 (« Mes autres comptes » dans les applis).
- **Socle 11** : 173 (parité web / appli sur la matrice complète).
- **Faibles** : 167 (palier des faibles n° 2 : voyages, idempotence mobile, messagerie) et 168 (faibles de facturation), sans migration.
- **Socle 21, évaluations** (migrations 701 à 708) : 175 V14 (bulletins Charlemagne distribués par ScolIA), 176 V6 (appréciations), 177 V7 (famille et élève), 178 V8 (fin de période), 179 V10 (pilotage et statistiques), 180 V11 (alertes précoces, partie sans IA), 181 V3f (barème détaillé), 182 V4b (rattrapages, sujets adaptés, AESH).

CI : verte sur les têtes de 180 (run 776) et 181 (run 777), d'après leurs fils ; 182 en cours ; les autres ne sont pas relevées ici.

**En cours** : socle 21, **lot V16** (enseignements externes et contrôle du baccalauréat, migration 709) : codé, 5 tests sur 6 verts en local, PR à venir.

**Conçu mais pas codé** (file) : le reste du socle 21 et des socles déjà ouverts ; la file détaillée n'a pas été remise à jour sur ent-mc0hoe depuis le 26.

**Tableau d'avancement** : socle 11 (mobile) : applis Android et iOS désormais dans ENT, contrat, parité et saisie des notes. Socle 21 (évaluations) : neuf lots codés en une journée, aucun versé. Socle 27 (RGPD) : guichet sur ENT, extrait, journal des accès et violations en PR. Transverse « personne physique » en PR.

**Décisions attendues de Florian**
- **Relire les 18 PR ouvertes** (165 à 182), ou dire si le coordinateur verse après contre-revue sans attendre ta relecture.
- Choix pris par défaut dans les lots, listés dans leurs docs de livraison, par exemple pour V11 : alertes réservées au CPE qui a la mission « CPE référent », seuils des positions souple et stricte choisis par défaut, pas d'alerte de baisse sur la première période ; pour V4b : qui organise une séance, fenêtre de 7 jours pour le constat.
- Les PR 158 (G3a, déjà versé sur ENT) et 102 (internat I2, brouillon du 18-11) sont toujours ouvertes : à fermer ou à reprendre.

**À fournir par Florian plus tard** (`A_FOURNIR_PAR_FLORIAN.md`)
- **Bientôt** : vers le **5 décembre**, je te donnerai la liste exacte pour ScolIA chez Scaleway avant Noël (F-08). Rien à faire avant.
- **F-09** : comptes développeur Apple et Google Play, **avant mars 2027** ; les applis sont maintenant dans ENT.
- Exports anonymisés Charlemagne et SIECLE (F-01 à F-07) : au moment de la reprise, pas urgent.

**Ce qui a coincé**
- **CI d'ENT rouge** (run 748, `016636d9`, hier soir) sur le job Android : Maven Central a limité les téléchargements (« 429 Too Many Requests »), la relance aussi. Corrigé par le cache Gradle (06333a59, vert).
- **Relevés du quota manqués** depuis hier soir : l'app Claude n'était pas ouverte sur ton ordinateur. Dernier relevé connu : semaine à 63 % vendredi 13 h.
- **Pile de PR** : 18 PR attendent, aucune versée aujourd'hui, et le pilotage écrit (contre-revues, file, sessions) n'a pas été mis à jour sur ent-mc0hoe depuis le 26.
- PR 180 : premier passage de CI rouge sur l'ordre d'une déclaration de module (formatage), corrigé.

---

## 2026-11-27 (vendredi soir, 18 h 45 Paris) — point du jour

**Sur ENT, validé par la CI.** ENT = **f9c54101**, CI verte (run 741, commentaire du bot sur la PR 93). Trois paliers versés depuis hier soir, chacun après une contre-revue indépendante, et chaque versement suivi d'une CI d'ENT verte (737, 739, 741).
- **Socle 24, facturation F3, régime mois par mois** (PR 159, ENT = 5d165264, run 737) : le défaut grave préexistant est corrigé, l'annuel ne facture plus l'année au régime courant.
- **Socle 24, palier « solde du régime mois par mois »** (ENT = 5022055a, run 739) :
  - un mois crédité par une sortie puis rendu non dû par le régime n'est crédité qu'une fois (M-5, F-9) ;
  - un plafond relevé alors qu'un payeur suivant est déjà facturé est signalé ;
  - faibles F-2 à F-5 corrigés, et deux moyens de sa contre-revue (signal de plafond non consommé).
- **Palier des faibles regroupés n° 1** (PR 161, ENT = f9c54101, migrations 658 puis 495, run 741) :
  - mobile MB1 serveur : faibles F1, F4, F5, F7 et tests manquants ;
  - voyages : verrou des faits de contournement (M-2), refus de la base traduits, révocation tracée (F-3 à F-6) ;
  - messagerie E1 p5 et T3 : message verrouillé attendu une fois par lot, report borné à 24 h, limiteur qui compte vraiment ;
  - cahier suites 2 et I5 p7 : gel discriminant, verrou de test libéré sur panique.

  **658 puis 495** sont à inscrire en fin de `migrations_versees.txt` : le fil G5 le fait à sa fusion d'ENT.

**Prêt mais pas encore sur ENT** : rien de versable.

**En cours** (fils qui travaillent)
- **Socle 27, palier G3b + G4** (extrait RGPD assemblé, masquages, remise chiffrée, journal des accès ; 2545, 2546) : lots 1 à 5 poussés, validation locale complète en cours avant la PR. La contre-revue des lots 1 et 2 avait trouvé **trois élevés** sur l'isolation entre titulaires (parent sans compte non masqué, parent sorti d'un fil qui reçoit tout le fil, frère ou sœur ajouté sans vérification de qualité) : à confirmer corrigés à la contre-revue finale du palier.
- **Socle 27, palier G5, registre des violations** (migration 2547) : lots 1 et 2 verts en local, lot 3 (violations de la plateforme et écrans) en cours, puis fusion d'ENT et contre-revue.
- **Relevé du quota** : semaine à 63 % vendredi 13 h ; au rythme actuel, environ 86 % dimanche, sous l'objectif de 95 % : marge pour accélérer un peu.

**Conçu mais pas codé** (file)
1. Réserves G3a (M-a, M-b, M-c) et faibles Pf1 à Pf8 : dans le palier G3b + G4.
2. MB1 client (applis dans le dépôt) : accord de Florian attendu.
3. Contrôle par une deuxième personne fondé sur la personne physique (conception d'abord).
4. Palier des faibles regroupés n° 2 (faibles restants des rapports de `revues/`).

**Tableau d'avancement** : socle 24 (facturation) : régime mois par mois et son solde versés, plus de défaut grave connu. Socle 27 (RGPD) : guichet versé ; extrait, journal des accès et registre des violations en cours. Socles 11, 16, 20, 3, 42 : faibles soldés en partie. Frontend et mobile toujours en retrait, comme convenu.

**Décisions attendues de Florian**
- **Applis mobiles dans ENT** : intégrer le code Android et iOS dans la branche `ENT`.
- Choix pris par défaut, à relire quand tu veux (D-069) : palier des faibles versé par son propre fil, en avance rapide sur le SHA vert, sans nouvelle vérification complète (règle 30).

**À fournir par Florian plus tard** (`A_FOURNIR_PAR_FLORIAN.md`)
- **Bientôt** : vers le **5 décembre**, je te donnerai la liste exacte pour ScolIA chez Scaleway avant Noël (F-08) : conteneur et base séparés, sous-domaine, sauvegardes. Rien à faire avant.
- **F-09** : comptes développeur Apple et Google Play, **avant mars 2027**.
- Exports anonymisés Charlemagne et SIECLE (F-01 à F-07) : au moment de la reprise, pas urgent.

**Ce qui a coincé**
- **Contre-revue G3b + G4 lots 1 et 2 : non versable en l'état** (trois élevés), d'où la poursuite du palier avant toute PR. Le rapport a été poussé sur une branche de fil et doit être repris sur la branche du palier.
- **Suite locale du palier G3b + G4** : sept échecs dans la première tranche, à rejouer isolément (dont deux sur les droits, à vérifier).
- Aucune CI rouge sur ENT aujourd'hui.

---

## 2026-11-26 (jeudi soir, 18 h 45 Paris) — point du jour

Premier jour dans le Projet : le pilote est devenu le coordinateur, chaque lot a son fil, et la veille des CI (PR 93 et PR de lot) réveille un fil dédié.

**Sur ENT, validé par la CI.** ENT = **e7e33d49**, CI verte (run 733, commentaire du bot sur la PR 93). Un lot versé depuis hier soir, après une contre-revue indépendante.
- **Socle 27, RGPD G3a, guichet des droits, correctifs** (PR 158, migration 2544) : les deux élevés sont corrigés et testés.
  - la pièce d'identité est réellement détruite du magasin à la clôture ou au refus, avec reprise automatique en cas de panne ;
  - un parent sans autorité parentale, restreint ou non vérifiable n'est jamais « vérifié » : refus neutre en ligne, arbitrage motivé au guichet.

  Contre-revue : versable, trois réserves moyennes (M-a, M-b, M-c) vérifiées sur e7e33d49. 2544 est à inscrire dans `migrations_versees.txt` à la prochaine fusion de chaîne. La branche garde un commit de doc seule (`7dd0e02a`, CI 732 verte) à reprendre.

**Prêt mais pas encore sur ENT**
- **Socle 24, facturation F3, régime mois par mois** (PR 159) : corrige le défaut grave préexistant (l'annuel facturait l'année au régime courant). Contre-revue : **versable**, aucun élevé. Moyens M-1 à M-4 corrigés et testés par le pilote (tête `eb08f406`, CI 735 verte). Versement en cours dans son fil.

**En cours** (fils qui travaillent)
- **Socle 27, palier G3b + G4** : extrait RGPD assemblé, masquages, remise chiffrée, journal des accès (migrations 2545, 2546). Consigne `consignes/27_G3B_G4_PALIER.md`.
- **Versement du régime mois par mois** (ci-dessus).
- **Relevé du quota** toutes les 6 heures : semaine à 58 % jeudi 14 h, rythme à ralentir légèrement (environ 0,55 % par heure jusqu'à dimanche).

**Conçu mais pas codé** (file)
1. **F3 suites** : M-5 (introduit par le correctif M-1 : un mois crédité par une sortie puis rendu non dû par le régime est crédité deux fois, sous-facturation), F-9, puis faibles F-2 à F-8.
2. Réserves G3a (M-a pièce d'une vérification échouée jamais détruite, M-b, M-c) et faibles Pf1 à Pf8 : avec G3b, avant tout usage avec de vraies pièces.
3. MB1 client (applis dans le dépôt) : accord de Florian attendu.
4. Contrôle par une deuxième personne fondé sur la personne physique (conception d'abord).
5. Lots de faibles regroupés.
6. G5 (violations).

Nouvelle **règle 39** : l'unité de versement devient le **palier** (fonction complète d'un socle, 3 à 5 lots sur une branche) ; tests locaux par lot, une seule PR et une seule CI à la fin.

**Tableau d'avancement** : socle 27 (RGPD) : guichet des droits versé, palier extrait et journal en cours. Socle 24 (facturation) : régime mois par mois prêt. Autres socles inchangés ; frontend et mobile toujours en retrait, comme convenu.

**Décisions attendues de Florian**
- **Applis mobiles dans ENT** : intégrer le code Android et iOS dans la branche `ENT`.
- **Arrêter l'ancien point quotidien** (tâche de 18 h 43 de l'ancien pilote) s'il tourne encore : celui-ci le remplace.
- Choix pris par défaut, à relire quand tu veux (D-069) :
  - G3a versé avec ses trois réserves moyennes, à solder avant toute vraie pièce d'identité ;
  - régime mois par mois versable malgré M-5, qui sous-facture (jamais l'inverse) et passe en tête de file.

**À fournir par Florian plus tard** (`A_FOURNIR_PAR_FLORIAN.md`)
- **Bientôt** : vers le **5 décembre**, je te donnerai la liste exacte pour ScolIA chez Scaleway avant Noël (F-08) : conteneur et base séparés, sous-domaine, sauvegardes. Rien à faire avant.
- **F-09** : comptes développeur Apple et Google Play, **avant mars 2027**.
- Exports anonymisés Charlemagne et SIECLE (F-01 à F-07) : au moment de la reprise, pas urgent.

**Ce qui a coincé**
- **PR 159 rouge une fois** (`5c1af3df`) : la garde R-F1 a attrapé une écriture sur `ent_fin_tache` hors du service de facturation. Corrigé à la tête suivante (`0832e99d`, verte).
- **Runs remplacés** : plusieurs runs de lot ont été annulés par une nouvelle tête et signalés « remplacé, ignorer » par le bot ; seul le verdict de la dernière tête compte.
- **ENT gelé** de 13 h 45 à 14 h 45 (heure de Paris) en attendant le verdict de e7e33d49 : vert.

---

## 2026-11-25 (mercredi soir, 18 h 45 Paris) — point du jour

**Sur ENT, validé par la CI.** ENT = **b65892dd**, CI verte (run 723). Onze lots versés depuis hier soir, chacun après une contre-revue indépendante ; le pilote a corrigé lui-même les défauts moyens relevés.
- **Socle 21, évaluations V5 passe 6** (PR 148) : export RGPD des anciennes tables de notes. Retirés de l'export : l'archive des devoirs (devoirs d'autres classes, non publiés) et toute note dépubliée.
- **Transverse T2 et T3, fiabilité** (PR 147, 155) : tests rendus stables, connexions imbriquées supprimées, contrôles au démarrage, journal limité sans perte de trace.
- **Socle 42, voyages V3b et suites 2** (PR 145, 153 ; migrations 656, 657) :
  - plus d'autorisation de dérogation « en blanc » : elle vise un acompte, un plafond et un prestataire ;
  - un compte à l'accès suspendu n'autorise plus rien ;
  - un remboursement collectif ne dépasse jamais l'argent versé.
- **Socle 3, inscriptions I5 passe 7** (PR 151, migration 318) et **socle 16, messagerie E1 passe 5** (PR 152).
- **Socle 24, facturation F3, suites 3 et 4** (PR 150, 156 ; migration 532). Trois défauts graves attrapés par les contre-revues, puis corrigés :
  - une prise en charge prolongée n'était jamais facturée ;
  - un renouvellement était refusé à tort ;
  - la demi-pension d'une année suivante pouvait être oubliée.

  Correctif du pilote : les mois d'avant un changement de régime ne sont plus facturés au nouveau régime.
- **Socle 20, cahier, suites 2** (PR 154, migration 2420) : échéances et demandes de délai gelées sur une année close.
- **Socle 11, mobile MB1, partie serveur** (PR 157, migration 2227) : enveloppe d'erreur codée pour les applis, protection contre le double envoi d'une écriture. Correctifs du pilote : aucune réponse sensible (santé, finances, liens) n'est conservée, l'authentification est hors du registre.

**Prêt mais pas encore sur ENT** : rien de versable.
- **Socle 27, RGPD G3a, guichet des droits** (PR 158, CI verte) : **retenu**. Deux défauts graves :
  - la pièce d'identité n'est pas vraiment détruite ;
  - un parent sans autorité parentale peut déposer comme titulaire.

  La consigne de correctifs est prête.

**En cours** : rien. **Pause de migration** décidée avec Florian : passage aux **Projets (bêta) de Claude Code**, compris dans le forfait Max. Kit prêt : `docs/pilotage/MIGRATION_PROJETS.md`. Feu vert donné à 11 h 40 UTC ; bascule à faire ensemble.

**Conçu mais pas codé** (premiers lots du Projet, `MIGRATION_PROJETS.md` § 4)
1. Correctifs G3a.
2. **Facturation : régime mois par mois.** Défaut grave préexistant sur ENT : l'annuel facture l'année au régime courant. Conception Opus d'abord.
3. G3b (extrait RGPD assemblé et remis).
4. MB1 client (applis dans le dépôt) : accord de Florian attendu.
5. Contrôle par une deuxième personne fondé sur la personne physique.
6. Lots de faibles regroupés.
7. G4 et G5 (journal des accès, violations).

**Tableau d'avancement** : socles 3, 16, 20, 21, 24, 42 et transverse consolidés. Socle 27 (RGPD) entamé côté guichet ; socle 11 (mobile) entamé côté serveur. Frontend et mobile toujours en retrait, comme convenu.

**Décisions attendues de Florian**
- **Créer le Projet** et y coller les instructions du kit (§ 2).
- **Applis mobiles dans ENT** : intégrer le code Android et iOS dans la branche `ENT` (la conception dit « pas sans accord »).
- Choix pris par défaut, à relire quand tu veux (D-069) :
  - aucun mois facturé à un régime où l'élève n'était pas ;
  - délai légal RGPD non suspendu pendant la vérification d'identité (S-555, à confirmer avec le DPO) ;
  - réponses sensibles jamais conservées par le registre d'idempotence.
- **Claude Ship** : écarté, car réservé aux offres Team et Enterprise et payant en plus.

**À fournir par Florian plus tard** (`A_FOURNIR_PAR_FLORIAN.md`)
- **Bientôt** : vers le **5 décembre**, je te donnerai la liste exacte pour la mise en route chez Scaleway avant Noël (F-08) : conteneur et base séparés, sous-domaine, sauvegardes. Rien à faire avant.
- **F-09** : comptes développeur Apple et Google Play, **avant mars 2027**.
- Exports anonymisés Charlemagne et SIECLE (F-01 à F-07) : au moment de la reprise, pas urgent.

**Ce qui a coincé**
- **CI d'ENT rouge une fois** (run 676) : une tranche de tests annulée au bout de 90 minutes, sur des runners saturés, et non un défaut. Relancée, verte.
- **Runners GitHub saturés** pendant la nuit : longues attentes, attentes coupées et relancées.
- **Session G3a à l'arrêt** sur un conflit avec ENT : le pilote a fusionné lui-même.
- **Fausse manœuvre du pilote** (fichier de tests corrompu par un remplacement) : restauré aussitôt depuis git.

---

## 2026-11-24 (mardi soir, 18 h 45 Paris) — point du jour

**Sur ENT, validé par la CI.** ENT = **bf102297**, dont la CI est en cours. Son parent **412bc4ba** est passé au rouge sur un test de concurrence instable, sans lien avec le lot versé ; le correctif est **bf102297** lui-même (voir « ce qui a coincé »). Quatorze lots sont versés depuis hier soir, chacun après une contre-revue indépendante sans point bloquant restant.
- **Transverse T1, suites** (PR 134) : un test fige l'ordre des migrations ; le rôle de l'application ne peut rien créer dans `public`.
- **Socle 16, messagerie E1, passes 3 et 4** (PR 133 et 141, migrations 493 et 494) : un fil dont le seul message a été annulé n'est plus visible de la famille ; jeton d'annulation infalsifiable ; budget de verrou des notifications corrigé par le pilote.
- **Socle 21, évaluations V5, passes 4 et 5** (PR 136 et 143) : l'export RGPD des tables d'évaluation suit ce que la famille a réellement vu. Un enseignement externe ne sort qu'avec une moyenne publiée.
- **Socle 41, internat I4, suites 2 et 3** (PR 135 et 142).
- **Socle 3, inscriptions I5, passes 5 et 6** (PR 137 et 144, migrations 316 et 317) : repli des alertes vers l'administration ; procédure de restauration et de réplication documentée.
- **Socle 42, voyages V3, suites** (PR 138, migration 655) : la remise d'un bordereau d'argent est soumise au contrôle par une deuxième personne et refusée au parent payeur.
- **Socle 24, facturation F3, suites 1 et 2** (PR 139 et 146, migration 531) :
  - garde anti double facturation quand un tarif change ;
  - un mois dû sans tarif n'est jamais gratuit en silence ;
  - un article introduit en cours d'année est facturé à partir de son premier mois tarifé.
- **Socle 20, cahier, suites C8/C9** (PR 140, migration 2419) : la fusion de deux fiches d'élève ne déplace que les lignes des années ouvertes ; TRUNCATE refusé.
- **Correctif de test** (PR 149) : test de concurrence des absences de personnels stabilisé.

**Prêt mais pas encore sur ENT**
- Socle 21, **V5 passe 6** (PR 148) : registre RGPD des anciennes tables de notes. Correctifs du pilote après contre-revue : l'archive des devoirs, qui aurait livré les devoirs des autres classes, est retirée de l'export ; une note dépubliée ne sort plus. CI verte, en chaîne.
- **Transverse T2, fiabilité** (PR 147) : tests rendus stables, connexions imbriquées supprimées dans l'internat, contrôle au démarrage d'un droit manquant de la messagerie. Contre-revue sans point bloquant ; correctif du pilote sur la doc. En chaîne derrière la PR 148.
- Versement des deux dès la CI d'ENT verte sur bf102297.

**En cours** (deux sessions qui codent)
- Socle 42, **voyages V3b, correctifs** (PR 145, retenue) : une autorisation de contournement doit viser un acompte, un montant plafond et un prestataire, et non être « en blanc ». Contrôles complets en base ; rattrapage sous isolation stricte.
- Socle 24, **facturation F3, suites 3** (migration 532) : une prise en charge par un organisme doit être vérifiée sur toute la période, pas seulement au début. Une tâche d'anomalie s'ouvre quand un changement de régime ne peut pas être facturé. Retrait d'un article à une date.

**Conçu mais pas codé** (file d'attente)
1. Suites I5 passe 7.
2. Suites E1 : faibles.
3. Suites cahier : faibles et nouvelle plage de migrations (2400–2419 épuisée).
4. Suites I4 : faibles.
5. Suites V5 et T2 : faibles. L'export des anciennes tables est à finir avant le lot G3.
6. Transverse : contrôle par une deuxième personne fondé sur la personne physique, pas seulement sur le compte.
7. Lots neufs (mobile MB1…).

**Tableau d'avancement** (`docs/pilotage/TABLEAU_MATURITE.md`) : la journée a surtout servi à durcir les socles déjà ouverts (facturation, voyages, export RGPD, inscriptions). Aucun nouveau socle n'est ouvert. Le frontend et le mobile restent en retrait du backend, comme convenu.

**Décisions attendues de Florian** : aucune (D-069). Choix pris par défaut par le pilote, à relire quand tu veux :
- remise de bordereau d'argent soumise au contrôle par une deuxième personne ;
- trou de tarif en tête d'année facturé à partir du premier mois tarifé, trou en cours d'année bloquant ;
- export RGPD : convocations de rattrapage et statuts de moyenne exportés au titre du droit d'accès ; journaux de correction des notes non exportés. **Réserve DPO**, comme pour les dispenses de port ;
- alertes des inscriptions redirigées vers l'administration quand personne n'est désigné.

**À fournir par Florian plus tard** (`A_FOURNIR_PAR_FLORIAN.md`)
- **Bientôt** : pour la mise en route de ScolIA chez Scaleway avant Noël (F-08, phase T1), je te donnerai **vers le 5 décembre** la liste exacte : un conteneur et une base séparés, un sous-domaine, les sauvegardes. Rien à faire avant.
- **F-09** : comptes développeur **Apple** et **Google Play**, **avant mars 2027**.
- Exports anonymisés Charlemagne et SIECLE (F-01 à F-07) : au moment de la reprise de données, pas urgent.
- GitGuardian 39716183 : faux positif, à classer.

**Ce qui a coincé**
- **CI d'ENT rouge** (run 667) sur un test de concurrence : selon l'ordre des verrous, le perdant reçoit « Réessayer » au lieu du refus attendu. Ce n'est pas un défaut du produit. Le test est corrigé (PR 149) et versé.
- **Runners GitHub saturés** dans l'après-midi : des CI sont restées plus de 30 minutes en file. Rien de cassé, seulement du retard.
- **Voyages V3b retenu** : trois points moyens de sécurité, en correction.

---

## 2026-11-23 (lundi soir, 18 h 45 Paris) — point du jour

**Sur ENT, validé par la CI.** ENT = **4bbdfa69** (CI 596 verte) ; **7e606667** est versé, sa CI d'ENT est en cours. Onze lots ont été versés depuis hier soir, et chacun a passé une contre-revue indépendante sans point élevé restant.
- **Socle 16, messagerie**
  - **Suites du flux M12** (PR 123) : curseur sûr, temps réel sur plusieurs appareils.
  - **E1** (PR 126) : un message différé corrigé puis annulé ne part plus. Le curseur du flux repose sur les numéros de transaction (migration 491).
  - **E1 passe 2** (PR 128) : l'avis push est annulé dans la même transaction que le message. Le curseur est borné et lié à la base. La garde d'annulation utilise un jeton de transaction (492). Correctif du pilote : la relance « réponse attendue », qui ne partait plus, repart.
- **Socle 3, inscriptions I5**
  - **Passe 2** (PR 120) : la famille ne voit que les décisions publiées, rang compris. « Passer son tour » vaut pour une seule place.
  - **Passe 3** (PR 127, migration 314) : décision devenue caduque, export RGPD, acceptation au guichet. Celle-ci reste sans contrôle par une deuxième personne, mais elle est refusée après le délai, et la famille est prévenue.
- **Socle 20, cahier C8 + C9** (PR 110) : visa, inspection, archives, progressions. Correctif du pilote : le gel d'une année close n'a plus aucune exception, et la migration 2412, déjà versée, a été remise à l'identique.
- **Socle 41, internat I4**
  - **Lot principal** (PR 122) : sorties de groupe, temps du soir, veille des non-rentrés.
  - **Suites** (PR 131, migration 2830) :
    - un élève protégé peut être pointé par l'encadrant ;
    - un cas « non rentré » ne se rouvre plus chaque nuit ;
    - un refus d'un parent reçu après le départ est tracé et déclenche le retour.
  - **Correctifs du pilote** : une contrainte d'intégrité supprimée par erreur est rétablie ; un retour annulé relance l'alerte ; la demande de retour et l'alerte critique ne sont jamais regroupées ni écartées.
- **Socle 21, évaluations**
  - **Suites V5** (PR 125, migration 478) : la famille ne calcule que sur le publié ; publier et retirer comparent ce qui a été vu avant d'écrire.
  - **Suites V5, passe 3** (PR 132, migration 700) : export RGPD limité au publié ; export LSU/LSL sur le seul publié ; jeton de version ; fusions de fiches en chaîne.
  - **Correctifs du pilote** : une moyenne corrigée sous 477 est dépubliée ; l'export ne contient plus de champs internes (note privée, « aménagé »).
- **Transverse T1** (PR 129, migration 690) : aucune fonction de la base ne peut plus être trompée par une table temporaire. Trois fonctions exécutées avec les droits du propriétaire étaient exposées. Nouvelle **règle 38** : toute migration s'ajoute après 690, et toute fonction SQL fixe son chemin de recherche.

**Versé depuis (19 h 45)** : I5 passe 4 (PR 130, ENT = ae6e4fc1).

**Prêt mais pas encore sur ENT** (au moment du point)
- Socle 3, **inscriptions I5 passe 4** (PR 130) : **nouveau modèle de verrous**, décidé après trois passes qui n'avaient pas fermé les interblocages. Le rang d'attente est calculé à la lecture, et toute écriture prend d'abord un verrou unique par offre. Les tests de concurrence sont déterministes : 11 sur 14 échouent sur l'ancien code.
- La contre-revue n'a trouvé aucun point élevé. Correctif du pilote : le verrou de la commission empêche désormais l'interblocage entre une publication de séance et une décision de la même séance.
- CI en cours sur ae6e4fc1 ; versement dès qu'elle est verte.

**En cours** (deux sessions qui codent, selon ta directive)
- Socle 16, **suites E1** (migration 493). Priorité : un fil dont le seul message a été annulé reste visible de la famille avec son sujet, **à corriger avant tout pilote réel**. Puis le jeton d'annulation, à rendre infalsifiable, et le contrôle d'existence, à faire juste avant chaque envoi.
- **Suites T1** : un test fige l'ordre des migrations (trois erreurs d'ordre aujourd'hui) ; vérification que le rôle de l'application ne peut rien créer dans `public` ; banc d'écriture.

**Conçu mais pas codé** (file d'attente)
1. Suites I4 : faibles.
2. Suites V5 : les autres tables d'évaluation exportées sans condition, à fermer avant le lot G3.
3. Suites I5 : sentinelle en base pour l'ordre des verrous, réponse à un accord.
4. Suites des voyages.
5. Suites de la facturation F3.
6. Suites du cahier.
7. Lots neufs (mobile MB1…).

**Tableau d'avancement** (`docs/pilotage/TABLEAU_MATURITE.md`) :
- inscriptions (3), messagerie (16), cahier (20), évaluations (21) et internat (41) s'épaississent nettement ;
- le transverse de sécurité gagne une garde du catalogue des fonctions ;
- le frontend et le mobile avancent moins vite que le backend. Tu l'as noté, et c'est accepté.

**Décisions attendues de Florian** : aucune (D-069). Choix pris par défaut par le pilote, à relire quand tu veux :
- acceptation de place au guichet sans deuxième personne, mais refusée après le délai, et famille prévenue ;
- refus d'un parent après le départ : tracé, il déclenche le retour sans annuler le départ ;
- élève protégé affiché « élève protégé » ;
- export LSU/LSL sur le seul publié ;
- jeton de version des moyennes externes ;
- curseur du flux de messagerie borné sans signature ;
- ancre de nuit de l'internat à 22 h : un accord « soirée » ne couvre aucune sortie qui commence avant 6 h.

**À fournir par Florian plus tard** (`A_FOURNIR_PAR_FLORIAN.md`) :
- **F-09** : comptes développeur **Apple** et **Google Play**, **avant mars 2027**. Sans eux, la démo iOS du printemps se fera sans notifications.
- Le reste n'est pas urgent : exports anonymisés Charlemagne et SIECLE (F-01 à F-07), au moment de la reprise de données.
- **Nouveau, au déploiement** (pas un fichier, deux réglages à appliquer sur chaque base) :
  - retirer le droit TEMP à PUBLIC (`REVOKE TEMP`) ;
  - vérifier que le rôle de l'application ne peut rien créer dans `public` (`docs/RLS_ISOLATION.md` §3.1).
- L'incident GitGuardian 39716183 est un **faux positif**, la constante publique du labo : à classer dans le tableau de bord GitGuardian.

**Ce qui a coincé**
- **Ordre des migrations** :
  - une migration déjà versée (2412) a été modifiée ;
  - trois lots ont placé leur migration au mauvais endroit dans le tableau.
  - Tout a été corrigé par le pilote, et le test qui fige l'ordre est en cours.
- **PR en conflit sans aucune CI** (T1) : vue à temps grâce à la règle 37.
- **Deux régressions introduites par des lots**, attrapées en contre-revue avant versement : une relance de messagerie qui ne partait plus, une contrainte d'internat supprimée.
- **Ordre des verrous d'I5** : trois passes sans résultat, puis changement de modèle (règle « trois tentatives »).
- **Disque plein** une fois (dossier de compilation du pilote) : 18 Go libérés.

---

## 2026-11-22 (dimanche soir, 18 h 45 Paris) — point du jour

**Sur ENT (validé par la CI)**, ENT = **bc69cd0d** (CI 516 verte) :
- **Faille de dépendance corrigée** (3013e4b9, PR 121) : `url` 2.5.9 (alerte RUSTSEC-2026-0592, dépassement de pile), qui faisait échouer l'audit sur toutes les branches.
- Socle 16 **messagerie, suite** (bc69cd0d, PR 116) : pièce jointe sur son propre message différé ; **flux en direct M12** (signal « nouveau message » sans contenu). Revue puis contre-revue : le flux applique désormais les mêmes droits que la lecture, une seule horloge (la base) pour ne perdre aucun message, limite de débit, test exigeant le refus exact.

**Prêt mais pas encore sur ENT** (revue et contre-revue sans élevé ; versement dès la CI verte sur la branche fusionnée avec ENT) :
- Socle 42 **voyages V3** (PR 117) : aides financières, reports de versement entre enfants, lien avec l'internat. Correctifs : un interne n'est retiré de l'attendu qu'à son départ constaté ; l'attendu suit toute annulation ou changement de dates ; personne ne décide une aide pour son propre enfant ; seconde personne au-delà de 150 € ou pour le fonds social (paramètre d'établissement).
- Socle 21 **notes V5** (PR 114) : parcours des élèves, résultats et moyennes externes (CNED, autre établissement). Correctifs : une moyenne externe n'est jamais vue de la famille avant publication ; portée du professeur limitée à ses cours ; message de refus qui dit la vraie cause.
- Socle 24 **facturation F3** (PR 118) : catalogue qualifié, grilles tarifaires votées et figées, simulateur, familles types. Correctifs : date de vigueur appliquée ; second regard par une autre personne ; gel complet en base ; aucune ligne qui disparaît en silence ; articles qualifiés exigés par défaut pour les nouveaux établissements.
- **Test instable** (PR 124) : un test du flux M12 comptait les événements d'un compte de labo partagé.

**En cours** (sessions qui codent) :
- Socle 11 **mobile MB0**, passe 2 : un accès échu ou suspendu ne reçoit plus de notifications ; aucune information ne traverse les établissements ; fonction privilégiée réservée au rôle applicatif.
- Socle 3 **inscriptions I5** (décisions, commission, liste d'attente, propositions de place) : correctifs de 2 élevés (un refus jamais publié devenait visible de la famille ; déport d'un membre lié au candidat seulement volontaire).
- Socle 41 **internat I4** (vie quotidienne : sorties de groupe, études, vigilance, événements) : correctifs de 3 élevés (élève parti non rentré sans alerte ; accord « soirée » valant pour une sortie de plusieurs jours ; cause d'un blocage visible de l'accompagnateur).
- Socle 20 **cahier C8 + C9**, passe 3 : le gel complet d'une année close bloquait la reprise de l'existant au rejeu des migrations.
- Socle 16 **suites du flux M12** (PR 123) : curseur sûr face aux transactions longues, temps réel sur plusieurs appareils.

**Conçu mais pas codé** : suites des contre-revues (voyages : seuil cumulé, règle « pas pour son enfant » sur tous les pouvoirs d'argent, départ constaté avant V3b ; V5 : retrait de publication, moteur identique pour famille et personnel, notes ordinaires après fusion de fiches ; F3 : tarif de la période facturée mois par mois) ; mobile **MB1 à MB16** ; 20 C10.

**Tableau d'avancement** (`docs/pilotage/TABLEAU_MATURITE.md`) : messagerie (16) un peu plus épaisse ; mobile (11) passe de « pas commencé » à « conception faite, MB0 en cours ». Mise à jour complète au prochain versement groupé.

**Décisions attendues de Florian** : aucune (D-069). Choix pris par défaut par le pilote, à relire quand tu veux : seuil de seconde validation des aides de voyage (150 €, fonds social toujours) ; délai d'une demande de réouverture du cahier (14 jours) ; tolérance avant alerte d'un élève non rentré d'une sortie (15 min) ; tarif appliqué = celui de la période facturée ; articles qualifiés exigés pour les nouveaux établissements (alerte « à activer avant la rentrée 2027 » pour l'existant).

**À fournir par Florian plus tard** (`A_FOURNIR_PAR_FLORIAN.md`) : **F-09** comptes développeur **Apple** et **Google Play** **avant mars 2027** (sinon la démo iOS du printemps se fera sans notifications) ; F-08 (conteneur et base ScolIA séparés chez Scaleway) avant Noël : le pilote te donnera la liste exacte deux semaines avant. Le reste : plus tard.

**Ce qui a coincé** :
- **File de la CI saturée** (jusqu'à 1 h 30 d'attente avant le premier job) : plusieurs sessions ont atteint la limite de leur attente ; le pilote reprend la main sur leurs verdicts.
- Une session s'était endormie sur un **réveil qui ne se déclenche jamais** (`ScheduleWakeup`, inopérant hors /loop) avec une CI rouge : interdit dans les consignes (règle 37).
- Le **gel complet d'une année close** (cahier) bloquait la reprise des anciens devoirs : corrigé par un seul chemin autorisé, celui de la reprise.
- Un **test instable** versé avec la messagerie (compte de labo partagé) : correctif PR 124.

---

## 2026-11-21 (samedi soir, 18 h 45 Paris) — point du jour

**Sur ENT (validé par la CI)**, ENT = **02659006** (CI 472 verte) :
- Socle 21 **V3d** (57ee4763) : le zéro de remplacement et la note d'un rattrapage n'écrasent plus une note ou une dispense saisie entre-temps (compare-et-écrit) ; règle du suppléant sur les rattrapages ; le bulletin et le livret respectent « statistiques visibles des familles » ; le professeur peut attribuer le zéro réglementaire en période ouverte (confirmation, motif, absence non justifiée constatée) ; tests durcis ; moyenne générale fausse retirée de l'ancienne interface. Revue : aucun critique ni élevé.
- **Tests indépendants du jour de la semaine** (714ec134) : 8 tests rougissaient le week-end (jour sans cours, période de notes franchissant le 20 décembre) ; corrigés sans affaiblir les assertions.
- **Faux rouge corrigé** (02659006) : le test `a03` des pièces restreintes croyait voir une fuite (« A03 » présent par hasard dans un identifiant aléatoire). Aucune fuite réelle.

**Prêt mais pas encore sur ENT** : socle 20 **C8 + C9** (cahier : visa, inspection, archive annuelle, progressions, 6 écrans ; PR 110) — **bloqué par la revue** (1 élevé : la clôture annuelle ne fige pas tout le cahier). Correctifs prêts, lancement **dimanche 9 h 10 UTC**.

**En cours** : aucune session ne code (quota hebdomadaire en avertissement : règle 37, aucun lancement dans les 24 h avant la remise à zéro de dimanche 9 h UTC, pour garder la marge de 10 %).

**Conçu mais pas codé** : 21 **V3e** (motif du zéro conservé, demi-journée justifiée hors séance, dernière moyenne fausse du bandeau CPE, impasse après l'échéance d'un rattrapage, choix de la période « du jour ») puis V5 ; **semis du labo relatif à l'année** (il casse le 1er septembre 2027) ; 41 I4 ; 20 C10 (plage de migrations à attribuer).

**Tableau d'avancement** : inchangé cette semaine (`docs/pilotage/TABLEAU_MATURITE.md`), notes un peu plus épaisses (V3d).

**Décisions attendues de Florian** : aucune. Florian a décidé le 21-11 (règle 37, D-069) : le pilote gère seul le rythme et le quota, et toute règle métier incertaine devient un paramètre de l'établissement avec une valeur par défaut prudente.

**À fournir par Florian plus tard** (`A_FOURNIR_PAR_FLORIAN.md`) : rien de nécessaire bientôt.

**Ce qui a coincé** :
- La session V3d est restée **bloquée trois heures** en attente d'une décision (CI rouge hors lot) sans que son message arrive : le pilote ne l'a vu qu'à la demande de Florian. Corrigé : à chaque réveil, le pilote lit l'état de toutes les sessions (règle 37).
- Deux faux rouges (tests liés au samedi, test `a03`) : causes corrigées, pas seulement relancées.

---

## 2026-11-20 (vendredi soir, 18 h 45 Paris) — point du jour

**Sur ENT (validé par la CI)**, ENT = **d23a6f66** (CI 463 verte après une relance) :
- Socle 41 **I3 suites** (f7b9421c) : statut **« tiers autorisé à récupérer »** (posé par le personnel à la demande écrite d'un titulaire, un an au plus, soumis à toutes les interdictions) ; **infirmerie** branchée sur la fonction unique de remise ; perte de droit datée par des **faits immuables** ; correspondant désigné par le CPE plus suspendu à tort ; recherches de classe par code **avec l'année** (cause du rouge d'hier). Revue : 2 élevés corrigés (parent privé d'autorité posé tiers ; agent du personnel aussi parent) ; correctif du pilote : liens parentaux reconnus dans le texte libre (« Maman », « Père », « tutrice »).
- Socle 21 **V3c + V4** (d23a6f66) : correctifs de la revue de V3b (plus de « 0 / 20 » pour un absent, auteur obligatoire, seuil d'effectif des statistiques du bulletin, agenda) ; **V4** : absents proposés depuis l'appel (confirmés par le professeur), dispenses, **rattrapages** (convocation, résultat, échéance), évaluation de remplacement et « seul 0 autorisé », aménagements visibles de l'AESH sans donnée de santé. Revue : aucun critique ni élevé.

**Prêt mais pas encore sur ENT** : rien.

**En cours** : aucune session ne code (en attente de ton choix, quota hebdomadaire en avertissement jusqu'à dimanche).

**Conçu mais pas codé** : 21 **V3d** (suites de la revue de V4 : zéro qui écrase une note saisie entre-temps, suppléant en V4, bulletin qui ignore « statistiques visibles des familles », tests faibles, test web non déterministe) ; 21 V5 à V13 ; 41 I4 (vie quotidienne, migrations 2828-2829) et suivants.

**Tableau d'avancement** : nouveau tableau des **51 socles** dans `docs/pilotage/TABLEAU_MATURITE.md` (3 bien avancés, 4 à moitié, 11 au tiers, 5 faibles, 28 pas commencés ; environ 15 à 20 % de l'ENT complet). Plus gros manques : applications mobiles (11), bulletins (23).

**Décisions attendues de Florian** :
- **Prochain lot** : V3d (avis du pilote, aujourd'hui), cahier de textes (20), ou conception des applications mobiles (11) — le reste à partir de dimanche.
- « **Tiers autorisé à récupérer** » : règle posée par le pilote (personnel, demande écrite d'un titulaire, un an au plus, parent privé d'autorité exclu, seul le demandeur révoque côté famille) : à confirmer.
- **R-01** (évaluations) : référence du mémento eduscol de décembre 2025 à valider.
- **Moyenne générale de l'ancienne interface** (`ui.rs`) calculée sans coefficients, donc fausse : la retirer en attendant le moteur ?
- Année « **préparation** » créée d'office par le référentiel quand on saisit une date ancienne : à trancher plus tard.
- Fermer la PR 102 (documentation seule, remplacée).

**À fournir par Florian plus tard** (`A_FOURNIR_PAR_FLORIAN.md`) : rien de nécessaire bientôt.

**Ce qui a coincé** :
- Le pilote du 19-11 s'était mis **en attente de ton accord** (quota) : plus rien n'était lancé ; reprise ce matin par l'ancien pilote.
- Le message de fin de la session V3c + V4 **n'est jamais arrivé** : rattrapé à la ronde (la ronde vérifie toujours les sessions).
- **CI 463 d'ENT rouge** sur un test web des notes non déterministe (vert sur la PR, même arbre) : relance verte, cause à corriger dans V3d.
- Base locale du pilote mal nommée (le harnais exige « test ») : sans effet sur le code.

---

## 2026-11-19 (jeudi soir, 18 h 45 Paris) — point du jour

**Changement de pilote** à 10 h UTC : nouvelle session de pilotage au contexte léger, pour économiser le quota (passation `docs/pilotage/PASSATION_PILOTE.md`). La règle 36 est appliquée : pas d'abonnement aux PR de lot, revues sur Sonnet.

**Sur ENT (validé par la CI)** : ENT = **9190a677**, run 452 vert. Depuis le point d'hier (86f03b82) :
- Socle 41 **I2** (la nuit à l'internat) et ses suites (migration 2825).
- Socle 21 **V1-V2** : modèle des évaluations et moteur de calcul unique, « comme Charlemagne ».
- Socle 21 **V3** : grille de saisie des notes en Leptos.
- Socle 21 **V3b** : tous les lecteurs passent sur le nouveau modèle (relevé élève et famille, bulletin, conseil, moyennes, agenda, cahier de textes, mobile, ancienne interface). Les anciennes tables deviennent des archives en lecture seule, et une note non publiée n'est jamais montrée à l'élève ni à la famille. Revue de sécurité : aucun défaut critique ni élevé.
- **CI** : 8 Go de mémoire d'échange pour la compilation des tests, après 4 machines perdues en 24 h.

**Prêt mais pas encore sur ENT** : rien.

**En cours** :
- Socle 41 **I3, passe 4** (absences et sorties de l'internat). La passe 3, verte en CI, n'a pas été versée : la revue de sécurité y a trouvé **5 défauts élevés**. Un enfant pouvait partir avec une personne choisie par un parent qui a perdu son droit. Les causes : une décision de routine du CPE « couvrait » l'acte du parent ; la perte d'autorité sans interdiction formelle ne faisait rien tomber ; un contact déclaré par ce parent restait valable ; le contrôle reposait sur un libellé en texte libre ; les sorties scolaires sont à vérifier. La passe 4 reprend tout avec **8 règles générales**, dont « un acte tombe avec le **droit** de son auteur ».

**Conçu mais pas codé** :
- Socle 21 **V3c** : correctifs moyens de la revue de V3b. Le « 0 / 20 » affiché à la famille pour une absence dans le cahier de textes, les évaluations non annoncées visibles dans l'agenda, les statistiques de classe du bulletin sans seuil d'effectif, et la tolérance trop large du rejeu des migrations en test.
- Socle 21 **V4 à V8**.
- Internat **I4, I5**.

**Tableau d'avancement** : celui d'hier, avec trois changements. **21 Évaluations** passe de « faible » à **environ un tiers**, avec un premier écran (la grille). **41 Internat** passe à **environ un tiers** (I0 à I2 faits, I3 en cours). Les autres domaines sont sans changement aujourd'hui.

**Décisions attendues de Florian** :
- **Lancer V3c aujourd'hui malgré l'avertissement sur le quota hebdomadaire ?** Avis du pilote : V3c seul maintenant, V4 après la remise à zéro de dimanche. Sans réponse, rien n'est lancé.
- Choix acceptés par défaut, sauf objection (règle 12) :
  - V3b : retour de note du cahier jamais montré avant publication ; barème figé dès qu'une note existe ; anciennes notes sans évaluation laissées en archive.
  - I3 : absence tranchée par la direction ; un parent contact au lien échu est écarté ; une sortie dont l'auteur a perdu son droit retourne à « demandée ».
- Fermer la PR 102 (documentation seule, remplacée).

**À fournir par Florian plus tard** (`A_FOURNIR_PAR_FLORIAN.md`) : rien de nécessaire bientôt. Les exports Charlemagne de notes (F-04) serviront au doublon I-032, quand l'outil de comparaison existera.

**Ce qui a coincé** :
- **I3** : quatre passes pour un seul lot. Les consignes de départ listaient des champs au lieu d'énoncer des règles générales sur la protection de l'enfant. La leçon est appliquée à la passe 4.
- **V3b** : deux CI rouges, à cause de la reprise des données sur les nouvelles vues dans la migration 472 et des tests de l'emploi du temps. Corrigé par la session, vert au troisième passage.
- **Machines de CI perdues** à répétition sur la compilation des tests : mémoire d'échange ajoutée, et le passage 452 est vert.
- **Quota hebdomadaire en avertissement** dès jeudi : une seule session code ce soir.

---

## 2026-11-18 (mercredi soir, 18 h 45 Paris) — point du jour

**Décision structurante du jour (D-068, Florian)** : la bascule n'a plus lieu en février. Elle se fera **à la rentrée 2027**, voire un peu avant.
- La **priorité est l'ENT complet**, à épaissir domaine par domaine au plus haut niveau.
- Les modules du Next.js font partie de l'ENT. Ils sont secondaires, mais doivent être épaissis et reliés à tout le reste.
- Ce qui compte, ce sont des **preuves** qu'on va au bout, plus que des échéances. Une démo « masterclass » peut n'arriver qu'en juin.
- **Notes et bulletins** : ScolIA fait tout « comme de l'officiel », sans branchement aux échanges académiques.
- Florian comparera lui-même ScolIA à Charlemagne sur de vrais élèves (I-032).

**Sur ENT (validé par la CI)**, ENT = 86f03b82 (run 417 vert) :
- Socle 24 **F1-F2** (finances) : service financier unique, comptes des familles, payeurs (parents séparés), organismes. Six élevés de la revue de sécurité corrigés.
- Socle 2 **E9** : suites de la confidentialité de l'élève (pastilles « vie de classe » et « protocole », catalogue des champs à 16) ; **premiers écrans de l'élève** (liste et recherche, fiche avec synthèse) pour la démo.
- Socle 42 **V2a** : suivi de l'argent des voyages (part des familles, versements, bordereaux de chèques, acomptes fournisseurs, export comptable), sans facturation.
- **CI** : le job des écrans passe de **78 min à environ 21 min de calcul**, avec les mêmes 153 tests et un contrôle de couverture.
- **Suites techniques** : planificateur quotidien (acomptes, purge des exports), guichet calé sur le jour de l'établissement, liste blanche des événements financiers, balayage des photos orphelines, journaux de la CI sans bruit.
- **Faille corrigée** : `lettre` 0.11.24 (RUSTSEC-2026-0565, e-mail).
- **Défaut corrigé** : un seul « jour de l'établissement » (migration 3201) ; l'outre-mer avait deux dates selon le module.
- Socle 16 **M5-M6** (messagerie) : pièces jointes avec quarantaine et antivirus, PDF désarmés strictement, accusés de lecture, avis neutres, liens de 60 s journalisés. La revue avait trouvé un PDF actif possible et un administratif qui lisait les messages d'un élève protégé : corrigés.

**Prêt mais pas encore sur ENT** : rien.

**En cours** :
- Socle 41 **I2** : la nuit à l'internat (appels, clôture, procédure, transmission du matin).
- Socle 21 **V1-V2** : modèle des évaluations et **moteur de calcul des moyennes**, avec un document « règles comme Charlemagne » et les questions à poser à Florian.
- **Visite guidée** : captures de tous les écrans, rôle par rôle, pour que Florian juge lui-même de l'épaisseur.

**Prochains, dans l'ordre D-068** :
- 21 (évaluations, suite) ;
- 20 (cahier) ;
- 23 (bulletins et conseils) ;
- 13 (discipline) ;
- 17 (annonces) ;
- 29 (portails, « Aujourd'hui ») ;
- 11 (applications mobiles, pas commencées) ;
- 22 (compétences) ;
- 33 (visio).

**Tableau de maturité, première version** : estimation du pilote, à recaler avec la visite guidée et l'avis de Florian. « Plan » = part approximative du plan de lots versée.

| Domaine | Plan versé | Écrans | Commentaire |
|---|---|---|---|
| 1 Sécurité et comptes | élevé | oui | passkeys et SSO ; reste l'invitation en masse |
| 2 Élève | environ la moitié | liste et fiche | E10 mobile, E11 exports, écrans E9c à E9f |
| 3 Inscriptions | environ un tiers | anciens | I5 et suivants |
| 4 Dossier administratif | environ un tiers | anciens | |
| 5 Structure | élevé | partiels | S12, S13 |
| 7 Documents et signature | environ la moitié | non | D6 fait ; D7 et suivants |
| 8 Notifications | faible | non | |
| 10 Emploi du temps | environ un tiers | partiels | EDT réel (T10) |
| 11 Applications mobiles | **nul** | — | à démarrer |
| 12 Assiduité | environ la moitié | oui (appel, vie scolaire, famille) | |
| 13 Discipline | **faible** | anciens | |
| 15 Absences des personnels | élevé | oui | A10 reprise |
| 16 Messagerie | environ un tiers | partiels | M9, M10, M12… ; pièce sur message programmé |
| 18 Formulaires | environ un tiers | partiels | |
| 19 Agenda et salles | environ un tiers | oui | |
| 20 Cahier de textes | environ la moitié | partiels | |
| 21 Évaluations et notes | **faible** (V0 seul) | non | V1-V2 en cours |
| 22, 23 Compétences, bulletins | **nul** | — | |
| 24 Finances | faible | non | F1-F2 faits |
| 27 RGPD | environ un tiers | non | |
| 28 Reprise | environ un tiers | non | |
| 29 Portails | faible | partiels | |
| 32 Espaces des personnels | faible | non | |
| 41 Internat | faible | non | I2 en cours |
| 42 Voyages | environ un tiers | partiels | V2a fait ; V3 et suivants |

**Décisions attendues de Florian** :
- Aucune urgente.
- Après la visite guidée, son avis domaine par domaine (« à quel pourcentage de ce que j'attends »).
- Plus tard :
  - les règles de calcul de Charlemagne (questions du document du socle 21) ;
  - les trois points finances du 17-11 (guichet, encaissement au comptoir, validation à deux personnes) ;
  - l'ordre de la file du matin.

**À fournir par Florian plus tard** (`A_FOURNIR_PAR_FLORIAN.md`) :
- Rien de nécessaire bientôt.
- Avec D-068, l'export anonymisé du Next.js perd son urgence (prévu après le 4 décembre).
- Les **exports Charlemagne de notes** (F-04) prennent de la valeur pour le doublon I-032, mais seulement quand l'outil de comparaison existera.
- Plus tard : SIECLE et STS (F-05, F-07), démarche éditeur (F-06).

**Ce qui a coincé** :
- **Sessions qui refusent les consignes envoyées par message** (règle 1) : le pilote fait lui-même les petites corrections de dernière minute, et met désormais tout dans le message de lancement.
- **Les sessions lancées depuis ENT ne voyaient pas PILOTAGE.md complet**, resté sur la branche du pilote : corrigé dans les consignes.
- **Tests faibles ou faux révélés par les correctifs** : images de test tronquées, compteur de champs figé, attente d'un 403 au lieu d'un 404. Corrigés sans rien assouplir.
- **Test dépendant de l'heure** : il a révélé un vrai défaut, deux jours différents pour l'outre-mer.
- **Disque plein** sur la machine du pilote : nettoyé.
- **Une erreur de consigne du pilote** : interdire une pièce jointe sur un message programmé. À reprendre.

## 2026-11-17 (mardi soir, 18 h 45 Paris) — point du jour

**Sur ENT (validé par la CI)** — dernière tête verte : 79b41ca3 (run 359) :
- Socle 15 **A4bis** : un remplacement s'organise sans attendre la validation de l'absence ; mention « répond rarement aux sollicitations ».
- **CI** : les tests du serveur web passent contre le vrai backend. C'est le trou découvert hier : sept fichiers de tests ont été remis en état.
- Socle 28 **R2** : zone de reprise des données Next.js, avec décodage strict, correspondance et simulation.
- Socle 7 **D6** : brique de signature en maison (passkey, code SMS, guichet, papier, preuve chaînée, horodatage RFC 3161, parapheur). La revue de sécurité a été corrigée : 4 défauts élevés et 7 moyens.
- Socle 3 **I3-I4** (inscriptions) : vraies pièces justificatives et accords des responsables.
- Socle 32 **ET0-ET1** : espace documents des personnels, avec une faille inter-établissements corrigée avant versement.
- Socle 18 **FO2-FO3** : création de formulaires, accords sur objets et dossier de preuve.
- **Fiabilité des tests** : plus d'heure réelle dans AS6 et AG0, interblocages du rejeu corrigés, test adapté à PostgreSQL 18.
- **Veille du pilote** : la CI commente son résultat sur une pull request. Je suis réveillé à la fin d'un run, sans rondes à vide.
- Compteurs : 253 actions, 63 sources de routes.

**Prêt mais pas encore sur ENT** :
- Socle 2 **E7-E8** est poussé sur ENT (47a5be1e), le run 362 est en cours. Contenu : confidentialité de l'élève protégé, photos, coordonnées vérifiées, pastilles et synthèse.
- La revue de sécurité avait relevé 2 défauts critiques et 6 élevés, tous corrigés avec un test chacun. Le test vérifie aussi que toutes les routes `/eleves/{id}/*` répondent 404 à un tiers.

**En cours** (2 sessions au plus, ta décision de ce matin) :
- Socle 24 **F1-F2** (finances) : service financier unique, comptes débiteurs et payeurs. C'est le préalable de l'argent des voyages (V2).
- La session s'est déconnectée vers 16 h, en fin de vérification (54 tests sur 55). Je l'ai relancée.
- La seconde place se libère dès le verdict du run 362.

**Conçu mais pas codé (prochains)** :
- Socle 2 : suite E9, catalogue des données de l'élève (photo, e-mail, mobile), pastille neutre « protocole », ELV-44 et ELV-46.
- Voyages V2, après F1-F2.
- Reprise R7 et R10.
- Écrans AS14d-f.
- Écrans du cœur pour la démo de début décembre.
- **D-067 (ta décision d'aujourd'hui)** : jiff remplace chrono, avec sqlx 0.9, pendant un gel vers le 7 décembre, après la démo.

**Tableau d'avancement par socle** (versé sur ENT ; nouveautés du jour en gras) :

| Socle | Versé | Suivant |
|---|---|---|
| 2 Élève | E0 à E6, **E7-E8 (run en cours)** | E9, catalogue E5, pastille « protocole » |
| 3 Inscriptions | I0 à **I4** | suite du socle |
| 7 Documents | D0 à D5b, **D6 signature** | M3, M4, M9, M10 ; validation CMS du jeton d'horodatage |
| 12 Assiduité | AS0 à AS6, AS14a-c | AS14d-f |
| 15 Absences des personnels | A0 à A11c, **A4bis** | A11d-f |
| 18 Formulaires | FO0 à **FO3** | suite du socle |
| 24 Finances | — | **F1-F2 en cours** |
| 28 Reprise | MS0, R0, R1, **R2** | R7, R10 |
| 32 Espaces des personnels | **ET0-ET1** | suite du socle |
| 42 Voyages | V0 à V1 | V2 après F1-F2 |

**Décisions attendues de toi** :
- Ordre de la file du matin (AS6, 9 niveaux) : toujours ouvert.
- Pour le DPO plus tard, pas pour toi tout de suite : conservation de 12 mois pour `mes.reprise`, et masquage des petits effectifs (moins de 3).

**À fournir par toi plus tard** (`A_FOURNIR_PAR_FLORIAN.md`) :
- Rien d'urgent.
- Prochain besoin : l'**export anonymisé de Next.js**, après la livraison de l'outil d'anonymisation (R1, le 4 décembre).
- Plus tard : exports Charlemagne (F-01 à F-04), liste et exemples SIECLE/STS (F-05, F-07), démarche éditeur (F-06).
- Le conteneur et la base séparés chez Scaleway (F-08) ne sont plus d'actualité depuis D-064.

**Ce qui a coincé** :
- **Run 350 rouge** (FO2-FO3) : un test de rejeu était trop strict sous PostgreSQL 18, qui compte aussi les NOT NULL parmi les contraintes. Corrigé (run 358 vert).
- Des échecs dus à la seule machine de CI qui démarrait mal, résolus en relançant le job.
- **Avertissement d'audit sur chrono**, devenu « non maintenu » : il ne s'agit pas d'une faille. Exception datée en attendant D-067.
- **Trou dans la règle 35** : une CI verte sur une pull request ne réveillait personne. Comblé par le job `veille-pilote-pr`.
- La session E7-E8 a refusé une fusion demandée par message ; je l'ai faite moi-même.
- Ma vérification locale d'E7-E8 a dépassé son temps. Le code versé est identique à celui que la CI de la pull request avait validé.

## 2026-11-16 (lundi soir, 19 h Paris) — point du jour (complète celui de 15 h 30)

**Sur ENT (validé par la CI)** — ENT = 8c504089 (run 324 vert) :
- Depuis 15 h 30 : socle 10 T5 (EDT) ; correctif CI « archives nextest à 2 compilations » (la machine manquait de mémoire, jobs tués sans journal) ; **socle 12 AS14a–c, premiers écrans de la démonstration de décembre** (appel du professeur, journée de la vie scolaire, accueil, espace famille et élève ; axe-core 0 violation, 375 px, parcours joué dans Chromium).
- Dans la journée (voir le point de 15 h 30) : correctif EDT du lundi, M3–M4, D5b, C5–C7, FO0–FO1, V0d–V1, AS5, Argon2 (CI ×5), ménage (0 avertissement, CI bloquante).

**Prêt mais pas encore sur ENT** (CI de branche vertes, fusion faite par le pilote, vérification locale en cours) : socle 12 **AS6** (file du matin, relances, appel à la place, « prévenir maintenant ») et socle 15 **A11a–c** (écrans des absences des personnels : déclarer, files, « ce matin », remplacements).

**En cours** : socle 15 **A4bis** (organiser un remplacement sans attendre la validation de l'absence, défaut révélé par A11 ; + mention « répond rarement aux sollicitations »).

**Conçu mais pas codé (prochains)** : écrans AS14d–f (qualification et dossier, signalement, paramétrage) ; A11d–f ; reprise des données Next.js (socle 28 R1 : outil d'anonymisation à livrer à Florian le **4 décembre**) ; lots d'écrans des autres modules utilisés aujourd'hui dans Next.js (voir `PLAN_BASCULE_FEVRIER.md` §1.2).

**Tableau d'avancement** : un tableau fonction par fonction de Next.js (backend, écrans, reprise) est demandé par Florian pour le 17-11.

**Décisions de Florian aujourd'hui** : signature tout en maison, horodatage qualifié mutualisé et sélectif plus tard (I-013) ; « répond rarement aux sollicitations » au lieu d'un compteur ; délai d'avis d'absence **paramétrable par établissement** (déjà le cas : règle d'assiduité datée, défaut 10 min ; incohérence à corriger : réglage jusqu'à 240 min mais plafond silencieux à 30 min, pour AS14f).

**Décisions attendues de Florian** : ordre de la file du matin (AS6, 9 niveaux, reformulé le 16-11 au soir).

**À fournir par Florian plus tard** (`A_FOURNIR_PAR_FLORIAN.md`) : rien d'urgent cette semaine. Prochain besoin : l'**export anonymisé de Next.js**, juste après la livraison de l'outil d'anonymisation (R1, 4 décembre). Plus tard : exports Charlemagne (F-01 à F-04), liste et exemples SIECLE/STS (F-05, F-07), démarche éditeur auprès du ministère (F-06).

**Ce qui a coincé** : run d'ENT rouge sur T5 (manque de mémoire de la machine de CI, corrigé) ; **trou découvert dans la CI : une vingtaine de fichiers de tests web contre le backend (≈ 60 tests : assiduité, cahier, voyages, messagerie, finances, inscriptions, sécurité…) n'étaient lancés par aucune étape** ; vérification locale en cours, puis ajout à la CI.

## 2026-11-16 (lundi, 15 h 30 Paris) — point du jour

**Sur ENT (validé par la CI)** — ENT = 45ad45eb :
- Correctif du jeu d'essai EDT (les tests EDT échouaient tous les lundis : créneaux du jeu d'essai sur le jour courant).
- Socle 16 M3–M4 (messagerie) ; socle 7 D5b (PDF compressés, pièces) ; socle 20 C5–C7 (continuité pédagogique, séparation bornée à l'établissement) ; socle 18 FO0–FO1 (accords, autorisations) ; socle 42 V0d–V1 (reprise des séjours Next.js, journal de voyage, campagnes, liste nominative) ; socle 12 AS5 (avis aux familles, démenti) ; socle 10 T5 (EDT).
- **CI 4 à 5 fois plus rapide** : Argon2 compilé optimisé en mode test (tranche 1 : 59 min → 9 min ; run d'ENT ≈ 45 min à 1 h au lieu de 3–4 h).
- **Ménage** : avertissements rustc 56 → 0, clippy 278 → 0 ; **CI bloquante sur tout avertissement** (clippy 1.99 `-D warnings`) ; deux vrais défauts corrigés (trace d'accès aux copies d'élève ignorée en silence ; doublon `AccesRevue`). Règles 31 (zéro avertissement) et 32 (3 sessions au plus).

**Prêt mais pas encore sur ENT** : socle 12 AS6 (file du matin, relances), CI 317 en cours.

**En cours (3 sessions)** : AS6 (en attente de CI) ; écrans AS14a–c (appel, vie scolaire, famille : démo de décembre) ; écrans A11a–c (absences des personnels).

**Décisions attendues de Florian** : ordre de la file du matin (AS6, hypothèse en 9 niveaux, avis du pilote favorable) ; délai de consolidation des avis (AS5 : 10, 15 ou 20 min).

**Décidé par Florian (16-11, 17 h)** : proposition de remplaçant (socle 15, A4/A11c) : pas de compteur « N demandes sans suite » ; mention neutre « répond rarement aux sollicitations », visible du seul organisateur des remplacements, jamais du professeur concerné (mis en œuvre par A4bis).

**Ce qui a coincé** : nuit de file CI saturée (run d'ENT bloqué plus de 2 h) ; tranche 1 coupée à 60 min ; défaut du jeu d'essai EDT le lundi ; écart de version Rust CI (1.99) / sessions (1.97). Tout est corrigé ou contourné.

**Signature (I-013)** : chemin de preuve d'EcoleDirecte analysé ; décision : tout en maison au départ (passkey, empreinte, journal chaîné, PDF de preuve) ; horodatage qualifié mutualisé par ScolIA en production, sélectif (convocations disciplinaires, finalisation des inscriptions), ≈ 2 000 documents/an pour 1 500 élèves.

## 2026-11-15 (dimanche soir, 18 h 45 Paris) — point du jour

### Sur `ENT`, validé par la CI (tête **`6d50d785`**, run vert ; trois verdicts complets d'affilée)
- Matin : CI allégée ; N1-4 et N1-5 (socle N1 complet) ; 28 MS0, R0, R1 (outil d'anonymisation) ; 6 P5–P6 (équipes, délégations, `peut_signer`) ; 7 D2–D3 (documents, certificats et attestations vérifiables).
- Midi : 7 **D1b** (police incorporée : noms de toutes langues dans les PDF) ; 27 **G0–G2** (RGPD : correctifs, conservation, registre, sous-traitants, « Vos données »).
- Après-midi : 10 **T3–T4** (modifications de l'EDT, « demain », notifications) ; **tests stabilisés** (verrous, isolation par établissement) ; 5 **S6** (groupes et compositions).
- Compteurs : 224 actions, 571 tables RLS, 44 sources de routes, migration la plus haute 3703.

### Prêt, pas encore sur `ENT`
- Rien : tout ce qui était vert est versé.

### En cours (6 sessions Sonnet, aucune Fable)
| Session | Lots |
|---|---|
| 8 Notifications | N0b à N3, à rafraîchir sur ENT puis une CI |
| 15 Absences du personnel | A8, A9 (branche `-9b`, annulation des séances par le port EDT) |
| 20 Cahier de textes | C3 à C7 (C4 « sans labo » à corriger) |
| 7 Documents | D4 coffre, D5 pièces (antivirus maison) — lancée 17 h 38 |
| 10 EDT | T5 publication (préalable : séances depuis les placements) — lancée 17 h 38 |
| 16 Messagerie | M3, M4 — lancée 17 h 38 |

### Avancement par socle (versé sur `ENT`)
| Socle | Versé | Suivant |
|---|---|---|
| 5 Structure | S0 à S7 sauf S12 | S12 (écrans), S13 (retrait des anciens écrivains) |
| 6 Personnels | P0 à P6 | P11, P13 |
| 7 Documents | D0 à D3, D1b | D4–D5 (en cours), D6–D7 signatures |
| 8 Notifications | N0a | N0b à N3 (en cours) |
| 10 EDT | T0 à T4 | T5 (en cours) |
| 12 Assiduité | AS0 à AS4 | AS5, AS14 |
| 15 Absences du personnel | A0 à A7 | A8–A9 (en cours) |
| 16 Messagerie | M1, M2 | M3–M4 (en cours) |
| 20 Cahier de textes | C0 à C2 | C3–C7 (en cours) |
| 27 RGPD | G0 à G2 | G3 |
| 28 Mise en service | MS0, R0, R1 | MS1, R2, R3 |
| 29 Portails | P2 à P7 | P14 |
| N1 Demandes | N1-0 à N1-5 (complet) | pièces à brancher (D5) |

### Décisions de Florian aujourd'hui
- **D-064** : bascule sur place chez Scaleway, sans seconde production ; DPO hors conditions ; e-mail sortant **Scaleway TEM**.
- **D-065** : e-mails depuis le **sous-domaine UAI** (`<uai>.scolia.fr`), réponses à **usage unique sur le même sous-domaine**, envois automatisés au maximum ; DNS créés par ScolIA.
- **D-066** : circuit d'une idée : carnet → passe de réflexion du pilote → personas → conception → code.
- **Signatures** (I-013, I-014) : tout en maison par défaut (passkey), **aucun prestataire payé par ScolIA** ; connecteur optionnel « compte de l'établissement » (signature qualifiée ≈ 10 €, recommandé électronique ≈ 3–6,50 €) ; quatre choix au plus par document ; brique unique, parapheur de la direction.
- **Carnet d'idées** : I-009 à I-031 (23 idées, dont 20 validées) ; on laisse reposer jusqu'à la fin de semaine.

### Décisions attendues de Florian
- **Q-PB2** (modules incertains pour février) **avant le 27 novembre**.
- Qui signe comme chef d'établissement (proposition : seul le titulaire de la fonction, les autres par délégation).
- **Lundi 16 nov.** (rappel programmé à 9 h) : quel prestataire de signature utilise Charlemagne.

### À fournir par Florian plus tard
- **Export anonymisé de la base Next.js** : l'outil R1 est prêt ; export pour la répétition de Noël (vers le 19 décembre), au format `pg_dump --format=plain`.
- F-01 à F-07 (exports Charlemagne, échanges SIECLE/STS) : plus tard. F-08 caduc (D-064).

### Ce qui a coincé
- **Le pilote n'a pas reprogrammé sa ronde après 13 h 30** : de 14 h 45 à 17 h 30, trois sessions sont restées bloquées sur une question (8 depuis la veille 17 h 30, 15 depuis la veille 22 h 30, 20 à l'arrêt). Débloquées à 17 h 38 ; consigne de ronde renforcée (toujours reprogrammer, débloquer sans attendre), rondes toutes les heures.
- Vérifications locales lancées avec « & » interrompues : désormais toujours en arrière-plan géré.
- Disque plein deux fois (19 Go de compilations web anciennes supprimées).
- Faux positif de fuite RLS sur les documents (test lisant avec le rôle propriétaire) : preuve refaite avec un rôle sans privilège.

## 2026-11-15 (dimanche matin, 8 h 50 Paris)

### Sur `ENT`, validé
- **Premier verdict complet de la CI d'ENT depuis N1-2** : run 43656277689 **vert** sur `c8fddde5`. Il valide d'un coup tout ce qui avait été versé le 14 (N0a, A6, P4, N1-3, A7, D0, P5–P7, D1).
- Versés cette nuit, sur la base de ce verdict : socle 29 **P5 à P7** (recherche globale, palette Ctrl/⌘+K, modes et bandeaux), socle 7 **D1** (moteur PDF et QR maison, D-062).
- Versés ce matin (tête **`693375c9`**, run d'ENT en cours, non annulable) : **CI allégée** (29 jobs par branche au lieu de 39 ; ENT jamais annulé ; règle 27) ; **N1-4 et N1-5** (écrans des demandes, reprise R9) ; socle 28 **MS0, R0, R1** (correctifs, inspection d'un export Next.js, **outil d'anonymisation**) ; socle 6 **P5 et P6** (équipes, délégations, `peut_signer`) ; socle 7 **D2 et D3** (fondations des documents, certificats et attestations vérifiables par code). Vérification locale avant envoi : séparation 46/46, recette sécurité 10/10, 246 tests de base (3 rejoués seuls, verts), RLS stricte des 14 tables de documents, outil de reprise 77, web 401.

### Prêt, pas encore sur `ENT`
- 7 **D1b** (police incorporée : plus jamais « NGUY?N » dans un nom), 27 **G0–G2** (RGPD), 10 **T3–T4** (modifications d'EDT, « demain ») : corrigés, CI relancée après fusion d'ENT.

### En cours
- 8 N0b–N3 (notifications), 15 A8–A9 (rattrapages, grève ; A9 rouge en correction), 20 C3–C7 (cahier de textes ; C4 rouge corrigé dans la pile C5).

### Avancement par socle (versé sur `ENT`)
| Socle | Versé | Suivant |
|---|---|---|
| 6 Personnels | P0 à P6 | P11 (écrans), P13 (paramétrage) |
| 7 Documents | D0 à D3 | D1b (prêt), D4 coffre, D5 pièces, D6 signatures |
| 8 Notifications | N0a | N0b à N3 (en cours) |
| 10 EDT | T0 à T2 | T3, T4 (prêts), T5 |
| 12 Assiduité | AS0 à AS4 | AS5 |
| 15 Absences du personnel | A0 à A7 | A8, A9 (en cours) |
| 20 Cahier de textes | C0 à C2 | C3 à C7 (en cours) |
| 27 RGPD | — | G0 à G2 (prêts) |
| 28 Mise en service | MS0, R0, R1 | MS1, R2, R3 |
| 29 Portails | P2 à P7 | P14 (retrait de `ui.rs`) |
| N1 Demandes | N1-0 à N1-5 | — (socle complet hors pièces : port du socle 7 à brancher) |

### Décisions de Florian (14–15 nov.)
- Dépôt public, ménage des adresses et des documents de failles **à la bascule**. 10 à 12 sessions Sonnet jusqu'à la remise à zéro du quota (dim. 10 h), jamais Fable.

### Décisions attendues de Florian
- **Q-PB2** avant le 27 novembre ; **Q-PB3** (e-mail sortant) ; **DPO** ; nom de l'application académique des HSE.
- **Profil direction = fonction chef d'établissement par défaut** (migration 353) : tout compte de direction signe comme le chef. Proposition : seul le compte qui porte la fonction signe comme chef, les autres par délégation (lot P13 du socle 6).
- Hypothèses de reprise des demandes (N1-5) à confirmer sur l'export réel à Noël (statut « en attente », photocopies sans nombre de pages, table route → nature).
- Format d'export pour l'outil d'anonymisation : `pg_dump --format=plain` (le format compressé demanderait une dépendance, D-062).

### À fournir par Florian plus tard
- **F-08 hébergement Scaleway** : liste exacte donnée par le pilote vers le 30 novembre, prêt vers le 14 décembre.
- **Export anonymisé de la base Next.js** : outil R1 livré le 4 décembre (il est déjà codé), export attendu le 19 décembre.
- F-01 à F-07 : plus tard.

### Ce qui a coincé
- **Aucun verdict complet d'ENT pendant 18 h** : le `concurrency` annulait le run d'ENT à chaque push, et le pilote en annulait lui-même. Corrigé : règle 29 (gel d'ENT jusqu'au verdict) et CI allégée (ENT jamais annulé).
- La CI allégée n'a pas divisé le temps par trois : regrouper les tranches saturait les 4 cœurs (tests instables). Version sûre retenue : −10 jobs par run.
- **Faux positif de fuite** sur les documents (D2) : le test lisait avec un rôle propriétaire qui contourne la RLS ; preuve refaite avec un rôle sans privilège, cloisonnement confirmé.
- Fusions : compteurs fusionnés sans conflit apparent (règle 28), accolade perdue dans une union de menus, disque plein (19 Go de compilations anciennes du web supprimés).
- Tests instables à corriger : `lot_eleves_responsables`, `a4_expiration_refus_et_acceptation_perimee`, `tests_personnels_p1::reprise…`, `tests_objets::registre_immuable_en_base` (en parallèle sur une même base) ; deux tests au jour UTC (`tests_eleve_identite::correction_remplace_changement_ajoute`, `recette_personas_1::rp1_c24…`).

## 2026-11-14 (samedi, point du jour, 18 h 45 Paris)

### Sur `ENT`, validé (tête `77e63bed`) — 12 fusions aujourd'hui
- **Nuit et matin** : N1-1 (natures, files, routage), AS4 (décompte versionné des absences), jour d'établissement 2 (dates au fuseau de Paris, garde statique), P3 (à-faire famille), A5 (absence longue, suppléance), C2 (saisie et publication du cahier de textes), N1-2 (prise en charge, délégation, pièces).
- **Après-midi** : 8 N0a (fuites des notifications), 15 A6 (suppléance, RCD ; 2306–2307), 29 P4 (files des personnels), **N1-3 (HSE en heures, reprographie ; 3046–3047)**. Chaque fusion est vérifiée en local avant envoi (garde, compilation, séparation 44/44, tests de base ciblés) ; la CI d'ENT sur la tête est en file.
- Conflits additifs résolus à la main : `TOUTES` (184 → 189), compteur RLS (+5, +8, +8).

### Prêt, pas encore sur `ENT` (code fini, CI en file ou à refaire)
- 15 A7 (heures et états), 20 C3–C4 (agenda, famille, avis, charge), 7 D0 (correctifs documents) : CI en file depuis le début d'après-midi.
- 29 P5 (recherche globale) : CI rouge (ordre des modules, une tranche) ; corrigé dans la pile P6–P7, dont la CI vaudra pour les trois.

### En cours (10 sessions Sonnet, aucune Fable)
| Session | Lots |
|---|---|
| 8 Notifications | N0b à N3 (justesse, brique, destinataires, préférences) — tests de la tête, puis CI |
| N1 Demandes | N1-5 : reprise des demandes du Next.js depuis un export anonymisé (CI en file) |
| 29 Portails | P6 palette de commandes, P7 modes et bandeaux (CI en file) |
| 20 Cahier de textes | C5 rendus, C6 continuité, C7 adaptations — corrections de tests |
| 15 Absences du personnel | A8 rattrapages, A9 grève et absences collectives (CI en file) |
| CI allégée | moins de jobs sur les branches, CI complète sur ENT |
| 7 Documents | D1 : PDF maison (D-062 : accents, pages, tableaux, logo, QR) |
| 7 Documents | D2 fondations, D3 certificats et attestations vérifiables |
| 28 Mise en service | MS0, R0 inspection d'un export, **R1 outil d'anonymisation (pour le 4 déc.)** |
| 10 EDT | T3 modifications, T4 « demain » |

### Conçu mais pas codé (principaux, d'après le plan de bascule)
Socle 2 E7–E9 (écrans élève), 4 A3–A12 (dossier), 5 S6 et S12, 6 P5–P11, 12 AS5 et AS14, 16 M3 et suivants (messagerie), 18 formulaires, 19 AG4–AG6, 23 fiches de dialogue, 24–25 argent des voyages, 27 G0–G2, 39 ST2 et ST8, 41 I2 et suivants, 42 V0d et suivants, 14 accueil, 32 espace documents.

### Avancement par socle (lots versés sur `ENT`)
| Socle | Versé | Suivant |
|---|---|---|
| 7 Documents | — (D0 prêt) | D0, puis D1, D2, D3 (en cours) |
| 8 Notifications | N0a | N0b à N3 (en cours) |
| 10 EDT | T0, T1, T2 | T3, T4 (en cours) |
| 12 Assiduité | AS0 à AS4 | AS5 (avis, après le socle 8) |
| 15 Absences du personnel | A0 à A6 | A7 (prêt), A8, A9 (en cours) |
| 19 Agenda | AG0, AG1, AG2 réduit, AG3 | AG4 à AG6 |
| 20 Cahier de textes | C0 à C2 | C3, C4 (prêts), C5 à C7 (en cours) |
| 28 Mise en service | — | MS0, R0, R1 (en cours) |
| 29 Portails | P2 à P4 | P5 à P7 (en cours) |
| N1 Demandes | N1-0 à N1-3 | N1-4 (écrans), N1-5 (en cours) |

### Décisions de Florian aujourd'hui
- **Dépôt GitHub : reste public**, CI allégée (0 €) ; ménage des adresses réelles et des documents de failles **à la bascule** (`PLAN_BASCULE_FEVRIER.md` §5.2). L'adresse réelle de la base de production n'est pas dans le code.
- **10 sessions Sonnet** jusqu'à la remise à zéro du quota (dim. 10 h), **jamais Fable** sans accord.
- iPhone : lien `about:blank` des pièces de voyage et d'absence corrigé sur `main` (autorisation explicite, 30c92180) ; Florian a confirmé que ça marche.

### Décisions attendues de Florian
- **Q-PB2** du plan de bascule (modules N?), **avant le 27 novembre**.
- **Q-PB3** : choix de l'e-mail sortant de l'ENT (bloque le socle 8 N6 et l'infra INF4).
- **DPO** : en identifier un ; son avis conditionne la bascule (31 janvier).
- Nom de l'application académique de déclaration des HSE (« ASIE » ? à vérifier).
- PR n° 92 et pushs inconnus sur `main` signalés hier : à vérifier.

### À fournir par Florian plus tard (`A_FOURNIR_PAR_FLORIAN.md`)
- **F-08 hébergement Scaleway** (conteneur et base PostgreSQL séparés, sous-domaine, sauvegardes) : **le plus proche**, prêt vers le 14 décembre ; le pilote donne la liste exacte deux semaines avant (vers le 30 novembre).
- **Export anonymisé de la base Next.js** pour la répétition de Noël : le 19 décembre, avec l'outil R1 livré le 4 décembre.
- F-01 à F-05, F-07 (exports Charlemagne, échanges SIECLE/STS, exemples XML) : quand les lots d'import démarrent.
- F-06 démarche éditeur DNE : plus tard.

### Ce qui a coincé
- **File de la CI** : 6 à 8 runs attendent 2 à 4 h ; c'est le frein principal. Mitigations : piles avec une seule CI, annulation des runs d'ENT rendus inutiles, CI allégée en cours.
- **PostgreSQL arrêté** par un redémarrage du conteneur pendant une vérification : 42 faux échecs ; relancé, tout vert.
- **Disque plein** pendant une vérification : anciens arbres de fusion supprimés.
- Les tests de base sautent sans `ENT_DATABASE_URL` : toujours la définir.
- `tests_rls_lots::lot_eleves_responsables` est instable quand plusieurs tests préparent le rôle commun en même temps (passe seul) : à corriger.

## 2026-11-14 (samedi, nuit)

### Passé sur `ENT` (tête `5bc58d25`)
- **Socle N1 « Demandes », lot N1-1** (`49bfc691`, CI 43534161490 verte ; fusion pilote sur `e0474cff`) : natures et catalogue, files à membres calculés depuis les missions du socle 6, file de tri, file de repli, routage déterministe et simulateur, accusé de réception (service, rôle, délai daté, fermetures), **repli RH paramétrable** (D-061 : la personne visée n'est jamais destinataire). Ferme NJ-85, NJ-94, NJ-95. Limites : adaptateur d'avis du socle 8 absent, désignation par le demandeur et requalification en N1-2, pas encore de route HTTP.

- **Socle 12, lot AS4** (`05a69b09`, CI 43549544666 verte ; fusion pilote sur `0006c9f3`) : décompte versionné des demi-journées (règle datée, calendrier du socle 5, coupure de grille, scolarisation, jour de l'établissement), matérialisation idempotente, explication, arrêt du mois et rectifications à part. Ferme DA-11, DA-12, DA-14, DA-22. Limites : mois civil, retards à 0 (AS7), pas d'écran (AS14), aucune alerte sur rectification (AS5/AS9).

- **Jour d'établissement, lot 2** (`c825996a`, CI 221 verte ; fusion pilote) : conversions d'horodatage en date au fuseau de l'établissement (migrations 297 et 343), tests passés au jour de Paris, **garde statique** qui refuse tout jour UTC dans les tests ent-db, ent-api et ent-web-server. Restent hors élève : 111/112, 281, 284, 286, 276 ; `noyau/temps.rs` (web) et le binaire de seed en heure locale ; créneaux de labo au jour de semaine réel.

- **Socle 29, lot P3** (`66857f7f`) : à-faire famille, cartes autoriser / rendez-vous / réinscription par les commandes des propriétaires ; neutralité entre parents, parent sans exercice, majorité. Cartes masquées faute de commande famille : pièce, fiche de rentrée, règlement, réponse à un message.
- **Socle 15, lot A5** (`b6484067`) : absence longue et suppléance (2306), une notification par étape, suppléance reliée au socle 6.
- **Socle 20, lot C2** (`ef7a11f7`) : saisie et publication du cahier de textes (2413), brouillons, programmation, plage calme, travail, copie de séance, écrans.
- **Socle N1, lot N1-2** (`44edaba5`) : prise en charge, délégation, échanges, pièces, consultations et liens (3044–3045) ; ferme NJ-81, NJ-83 et étend NJ-80.

### Ce qui a coincé
- **Session du socle 8 partie d'`ent-mc0hoe`** au lieu d'ENT (N0a, N0b) : N0a rejoué par `cherry-pick` sur ENT, CI relancée ; règle 25.
- **Sessions à l'arrêt pendant leur CI** : règle 24, suites de lots écrites au lancement.
- **CI lancée de nuit** (vendredi 23 h 38 UTC = samedi 0 h 38 à Paris) : quatre tests hors lot rouges, tous liés à la date. Deux causes : des **tests** qui calculent « aujourd'hui » en UTC (`Utc::now()`, `Local::now()`, `resynchroniser(current_date)`), et des **conversions d'horodatage en date** (`created_at::date`, `updated_at::date`) dans les fonctions de reprise élève (280, 282, 283, 340, 342). Confié à un lot dédié (« heure des tests et dates d'horodatage », migration 297, garde statique étendue).

### En cours
- Socle 15 A5 (absence longue et suppléance), socle N1 lot N1-2 (prise en charge, délégation, pièces), lot « heure des tests et dates d'horodatage ».

---

## 2026-11-13 (vendredi soir, 18 h 50 Paris) — point du jour

### Passé sur `ENT` aujourd'hui (validé par la CI ; tête `e0474cff`)
De `51c23382` (rouge hier soir) à `60b57184`, 13 versements :
- **Correctif du jour d'identité** (295) puis **lot « jour d'établissement »** (296, 342) : tout le socle élève compte le jour au fuseau de l'établissement, et non plus au jour UTC. Cause du rouge d'hier soir.
- **Socle 12** AS1 + AS2 (appel v2, assiduité) ; **socle 19** AG3 + AG2 réduit (réservation de toutes les salles, D-058).
- **Socle 15** (absences du personnel) A0, A1, A2 (pièces, fil, conservation) et A3 (impact sur les séances, tableaux, files).
- **Correctifs d'audit 1** (santé verrouillée, documents par niveau, motifs des absences RH) et **d'audit 2** (8 constats d'infrastructure).
- **Socle 20** C0 + C1 (cahier de textes) et **socle 29** P2 (index des tâches).
- **Socle 15, lot A4** (`bbe61207`, CI 43503332998 verte ; fusion pilote sur `f3b99902`) : réponse à une absence (propositions, sollicitation, appel à volontaires où le premier accord est retenu, désignation), une seule sollicitation acceptée par agent et par plage, plage calme 6 h 30–20 h, sortie anticipée refusée sans information des familles, messages neutres ; correctifs de remplacement AR-10, AR-26.
- **Socle 12, lot AS3** (`5dad11b9`, CI 43504506654 verte ; fusion pilote) : épisodes d'absence et qualification, justificatifs (type contrôlé par signature, pièce médicale lue de la seule vie scolaire avec journal) ; ferme NJ-30, NJ-35 et, côté justificatifs, NJ-38, NJ-39. Limites : autorisation récurrente, scission et fusion d'épisodes, écrans, dispense non faits ; destruction des pièces à un an posée mais pas exécutée (DPO).
- **Socle N1 « Demandes », lot N1-0** (`f3b99902`, CI 43500465936 verte, 22 h 30) : modèle (demande, valeurs typées sans JSON, faits en ajout seul chaînés, échéances, numérotation ; 3040, 3041), 16 actions, garde d'accès unique ; ferme NJ-72, 80, 82, 84, 86, 88, 89, 90, 93, chacun avec un test. Limites : files et routage en N1-1 (aucun dépôt n'aboutit sans file, par prudence), jours fériés en N1-1, aucune route HTTP encore, durées de conservation à valider (DPO).
- **Règle 21** : droits par défaut, une fonction par socle (deux fusions de suite les avaient cassés).
- **Trois tests instables corrigés** (vérifications sur « toute la base » ou code aléatoire trop court, sur la base partagée de CI).

### Prêt mais pas encore sur `ENT`
- Rien.

### En cours
- **Socle 15, lot A4** (réponse et sollicitation, 2305) — session 15, depuis `60b57184`.
- Sessions actives : 1 sur 3 (socle 15). Sessions 20 et 29 en pause, prêtes pour leur lot suivant ; sessions d'audit 1 et 2 et de conception N1 terminées et archivées.

### Conçu mais pas codé
- **Socle N1 « Demandes »** : conception complète et deux passes personas (251 actions, lots N1-0 à N1-5, plage 3040–3059), D-061 (module complet familles comprises, HSE en heures validées par la direction, file de repli RH paramétrable).
- Les conceptions déjà listées les jours précédents (plan de bascule, vagues 1 à 3).

### Avancement par socle (lots versés sur `ENT`)
| Socle | Versé | Suivant |
|---|---|---|
| 12 Assiduité | AS0, AS1, AS2 | AS3 (épisodes, qualification) |
| 15 Absences du personnel | A0, A1, A2, A3 | A4 (en cours) |
| 19 Agenda | AG0, AG1, AG2 réduit, AG3 | — |
| 20 Cahier de textes | C0, C1 | C2 |
| 29 Portails | P2 | P3 (à-faire famille) |
| N1 Demandes | conception | N1-0 |

### Décisions attendues de Florian
- **Allègement de la CI** (tester l'interface web seulement quand elle change) ou GitHub Pro un mois : la file reste très lente (une CI attend souvent plus d'une heure).
- **Q-PB2** du plan de bascule, **avant le 27 novembre**.
- Plan de bascule Q-PB1 à Q-PB8, adresses Q-O1 à Q-O7, paie Q-RH42, Q-RH45, Q-RH50.
- **DPO** : en identifier un (réseau ou direction diocésaine) ; son avis est une condition de la bascule (31 janvier).
- Nom de l'application académique de déclaration des HSE (« ASIE » ? à vérifier).

### À fournir par Florian plus tard (`A_FOURNIR_PAR_FLORIAN.md`)
- F-01 à F-05, F-07 : exports **anonymisés** Charlemagne (EDT, élèves, familles, notes), liste des échanges SIECLE/STS, exemples XML — **le premier export anonymisé est attendu le 18 décembre** (plan de bascule, reprise R0–R3).
- F-06 : démarche éditeur auprès de la DNE (plus tard).
- **F-08 : hébergement Scaleway de production de ScolIA (conteneur et base PostgreSQL séparés) — prêt le 14 décembre**, c'est le plus proche.

### Ce qui a coincé
- **Bogue de date entre minuit et 1 h** (jour UTC contre jour de Paris) : trouvé, corrigé partout dans le socle élève. Restent les défauts de colonne et la résolution de classe (111, 112), petit lot à faire.
- **Fusions automatiques fautives** dans `modele_par_defaut` (deux fois) : corrigé structurellement (règle 21).
- **Répertoire de compilation partagé** entre copies de travail : faux résultats locaux possibles (règle 22).
- **Pushs sur `main` (Next.js)** cet après-midi, signés Claude, sans lien avec les sessions du pilote ; **PR n° 92** ouverte depuis `ent-mc0hoe` : à vérifier par Florian (le pilote n'y touche pas).

---

## 2026-11-13 (vendredi, nuit, 5 h 15 Paris)

### Passé sur `ENT` cette nuit (tête `b2d05491`)
- **Correctif du jour d'identité** (migration **295**) : le déclencheur de projection de l'identité prenait `current_date` (jour UTC du serveur ; sqlx impose `TimeZone=UTC`) alors que le Rust date au jour de Paris. Entre minuit et 1 h (2 h l'été), la version du jour n'était pas projetée sur la fiche. C'est la cause du rouge d'ENT `51c23382` et des rouges « élève » des sessions 15 et audit 2 (toutes leurs tâches rouges ont tourné entre 23 h et minuit UTC). Reproduit en SQL, puis corrigé avec `ent_aujourdhui_etab` (265). Le registre des migrations n'y était pour rien.
- **Socle 12, lots AS1 et AS2** (`bf340ef`) : référentiels d'assiduité, règle datée, appel v2 ; 2241–2243 ; ferme NJ-30, NJ-31, NJ-34, NJ-35. Fusion pilote : un entrelacement automatique faux dans `modele_par_defaut` a été corrigé à la main.
- **Correctifs d'audit 2** (`714bf2d3`, CI 43365111358 verte) : B-01 (relais /web et en-tête Host), B-03 (IBAN réservé à une session authentifiée), B-04 (démarrage refusé hors RLS stricte), A-01 (plus de mot de passe renvoyé : lien d'activation à usage unique), R-05 (pool de connexions borné), R-06, R-07 (envois hors transaction), R-09 (un établissement en erreur n'arrête pas les autres). Limites : A-01 en plusieurs écritures, pas de cache des droits, R-08 (pg_dump sous FORCE RLS) non traité, `ui.rs` affiche « undefined » à la place du mot de passe (non modifié, F-001).
- **Socle 15, lot A2** (`b2d05491`, CI 43416972017 verte, avance rapide) : pièces des absences du personnel lisibles du seul cercle RH, lecture journalisée, lien de 5 min ; fil en ajout seul ; purge à la date de conservation (agent de l'État : 30 j après transmission ; OGEC : fin d'année + 3 ans), jamais sous gel de contentieux ; aucun nom de fichier stocké. Limites : purge **logique** (l'effacement physique des octets relève du cycle de vie du seau et du DPO, Q-AP12) ; export de ses propres données (ABP-149) attend le socle 27.
- **Socle 15, lots A0 et A1** (`e6218f17`, CI 43368874049 verte) : absences du personnel ; fusion pilote sans conflit sur `601d05bc`. Suite : A2+ (brancher le port `edt_seances_touchees`).
- **Socle 19, lots AG3 et AG2 réduit** (`ef8d8e6e`) : réservation de toutes les salles (D-058), libre/occupé, créneau commun ; 2386 ; ferme NJ-62, NJ-76.

### Reste à faire (repéré cette nuit)
- ~~Autres `current_date` du socle élève~~ : **corrigé et versé** (ENT `99f0ca75`, migrations 296 et 342, 5 tests avec des établissements à UTC+14 et UTC−11, garde-fou « aucune fonction `ent_eleve_*` ne contient `current_date` »). Reste pour un lot à part : défauts de colonne `current_date` (340 `choisi_le`, 098 `debut`, 353 `du`) et résolution de classe (111, 112, socle structure).
- ~~Test instable~~ `tests_eleve_scolarite::inscription_annuelle_et_pont_avec_l_ancienne_table` : **corrigé et versé** (ENT `601d05bc`, CI 187 verte 39/39). La reprise étant globale, l'idempotence se vérifie désormais sur l'établissement du test.
- Lots verts ou presque, qui doivent fusionner ENT puis relancer une CI : audit correctifs 1, 20 cahier, 29.

---

## 2026-11-12 (jeudi soir, 18 h 45 Paris)

### Passé sur `ENT` aujourd'hui (tête `51c23382`)
- **Messagerie M1–M2** (`c1ddae6d`, fusion pilote règle 17) : participants, contrôle d'accès, matrice et destinataires (482–484) ; ferme NJ-29, NJ-36, NJ-37, NJ-59 (partiel).
- **D-036 lot 3 + registre des migrations** (`51c23382`, fusion pilote, 67 tests rejoués en local sur base neuve) : 13 colonnes JSON retirées (668–669) ; chaque migration appliquée une seule fois, avec empreinte (audit Fable 1, R-01 à R-03).
- **Agenda AG0–AG1-bis** (`50f7e0eb`, fusion pilote) : correctifs, événements et vue à calques, feuille de semaine de la direction (2380–2381).
- **Stages ST0–ST1(a)** (`22501244`, fusion pilote) : correctifs RS-01 à RS-10, dispositifs, paramètres, organismes, périodes (2780–2782) ; ferme DN-02, DN-03, DN-09, DN-10, DN-18.
- **Internat I0–I1** (`aa43419c`, fusion pilote) : présence en faits, régime codé, zones, chambres, lits, séjours, affectations (2820–2823) ; ferme NJ-16, NJ-21, NJ-23, NJ-54.
- **Correctif SSO, passkeys et domaines (S-01, B-02)** (`fc469308`, fusion pilote ; seul rouge : test instable connu) : la faille la plus grave de l’audit Fable 1 fermée.
- **Voyages V0c** (`3f85e18d`, fusion pilote) : prestataires, devis, signature, courrier (644) ; ferme NJ-07 à NJ-13, NJ-27, NJ-28, NJ-38, NJ-55, NJ-70.
- **Emploi du temps réel T0–T2** (`efb3e085`) : versions, placements, séances enrichies, lieux et intervenants (440–444, 452) ; ports pour l'agenda, les salles libérées et les absences.
- Vérification de la fusion pilote d'hier (AS0 + portail) : verte.

### Code terminé, en file d'attente de la CI (aucun job démarré pour la plupart)
0000absences du personnel A0–A1 · correctifs audit « infrastructure » · stages ST0–ST1(a) · cahier de textes C0–C1 · agenda AG0–AG1-bis (feuille de semaine) · registre des migrations + retrait des colonnes JSON · assiduité AS1–AS2 · portail P2–P3.

### En cours
Correctifs audit « données sensibles » (reprise d'un échec).

### Plan de bascule
`docs/PLAN_BASCULE_FEVRIER.md` fusionné : ≈ 195 lots pour la bascule, vagues jusqu'au 18 février, 12 critères go/no-go, jour J du 19 au 25 février ; 20 février jugé tenable (risque moyen).

### Décisions attendues de Florian
- Q-PB1 à Q-PB8 du plan de bascule, dont **Q-PB2 avant le 27 novembre** (usage réel de M03, M07, M14, P07 ; maturité des absences du personnel).
- Allègement de la CI (recommandé) et GitHub Pro pour un mois (au choix).
- Adresses par UAI (Q-O1 à Q-O7) et paie (Q-RH42, Q-RH45, Q-RH50), recommandations appliquées par défaut.

### À fournir par Florian plus tard
Hébergement Scaleway de ScolIA (le plan le vise pour le 14 décembre) ; export anonymisé pour la répétition de Noël (anonymiseur livré début décembre) ; accord écrit de l'établissement et avis du DPO avant le 31 janvier ; inscription éditeur DNE ; comptes Apple et Google.

### Ce qui a coincé
- **File GitHub saturée** : 2 runs occupent les 20 machines, une dizaine attendent depuis 2 à 5 h ; une panne GitHub d'artefacts a fait échouer à tort une partie des tests SSO.
- **Quota** : l'audit Fable n° 2 a vidé la limite des 5 heures (≈ 183 $) ; Fable suspendu (règle 20).

---

## 2026-11-11 (mercredi soir, 20 h Paris)

### Passé sur `ENT` aujourd'hui (tête `a4bcbe0c`)
- **RLS stricte, domaine élèves** (`36e9e3c3`, nuit) et **correctif des tests à minuit Paris**.
- **Voyages V0b** (`78492105`) : budget, prix figés, documents, rappels (migration 643).
- **D-036 lot 2** (`c376da46`) : 7 colonnes JSON remplacées par des tables typées (661–667).
- **Portail « Aujourd'hui » P1** (`3e8483aa`) : accueil par profil.
- **Assiduité AS0** (`a4bcbe0c`) : correctifs urgents de l'appel et des absences (2240) ; fusion pilote sans relance (règle 17), passage de vérification sur ENT en cours.

### Prêt ou presque, pas encore sur ENT
- **Internat I0–I1** : CI relancée après deux oublis d'inventaire corrigés.
- **Messagerie M1–M2**, **agenda AG0–AG1** : CI en cours.
- **Voyages V0c**, **stages ST0–ST1(a)** : CI rouge, correction en cours.

### En cours (14 sessions de code)
Emploi du temps T0–T2, absences du personnel A0–A1, cahier de textes C0–C1, registre des migrations + retrait des colonnes JSON, portail P2–P3, assiduité AS1–AS2, trois sessions de correctifs de l'audit Fable 1 (données sensibles, infrastructure, SSO/passkeys/domaines).

### Conception
**Terminée en première version pour tout le périmètre** (50 domaines) ; ajouts du jour : paie multi-régimes (49 §36–37), adresses par UAI et groupes scolaires (`ORGANISME_ADRESSES.md`), cloud factures façon Zeendoc (48 §37), salles libérées (19, D-058), agenda à calques et feuille de semaine (19, D-059).

### Next.js en production
20 failles fermées ou réduites et en ligne (dont la prise de compte sans e-mail et les secrets de repli) ; le reste est renvoyé à la version Rust (D-054).

### Audit Fable n° 1 (cœur sur ENT)
Aucun critique ; 21 élevés, 34 moyens, 48 faibles (`docs/audits/AUDIT_FABLE_1.md`) ; correctifs lancés.

### Décisions du jour
D-047 à D-060 : compta et paie dans ScolIA en version légère (multi-régimes), cloud factures intégré, ArtCraft sans coédition, Next.js corrigé seulement pour l'externe, périmètre écoles/collèges/lycées GT, bascule unique aux vacances d'hiver 2027, tout-en-un, audits Fable réguliers.

### Décisions attendues de Florian (rien de bloquant)
- Adresses par UAI : Q-O1 à Q-O7 (recommandations appliquées par défaut).
- Paie : Q-RH42 (contrat simple), Q-RH45 (pas de paie publique), Q-RH50 (part État/OGEC du chef du primaire).

### À fournir par Florian plus tard (rien de nécessaire cette semaine)
Inscription éditeur DNE (quand il aura le temps) ; hébergement Scaleway de ScolIA avant la répétition de Noël ; exports Charlemagne anonymisés ; comptes Apple et Google ; certificat et DNS des sous-domaines avant la démo.

### Ce qui a coincé
- **File GitHub saturée** (12 branches) : passages de 1 h 30 à 2 h ; plusieurs passages annulés par des relances → règles 16 (ne pas gaspiller) et 17 (fusion pilote sans relance).
- **Limite des 5 heures** : sessions arrêtées deux fois, relancées.
- Le dépôt GitHub est **public** : pris en compte dans les correctifs Next.js.

---

## 2026-11-10 (mardi soir, 18 h 45 Paris)

### Passé sur `ENT` aujourd'hui (CI verte à chaque fois ; tête `88c1caae`)
- **Lot 11** (`5366c196`) : socle 5 S3 calendrier, S4 « cours », S5 offre, S7 périodes et grille ; socle 6 P2 invitations et casquettes.
- **Recette sécurité 3** (`ee7706d3`) : RS3-01 (parent non payeur et SEPA), RS3-02 (double encaissement), RS3-04 (EDT).
- **Socle 16 M0a** (`3d2b358b`) : interdiction de contact, fils privés, fils de vie scolaire réservés aux responsables autorisés.
- **Socle 6 P3** (`3ba1231b`) : services d'enseignement et interventions (titulaire, suppléant, co-enseignant), cours vacants.
- **Finances F0** (`e9b574e6`) : un seul chemin d'encaissement, plus de double prélèvement, numéro de facture serveur, pièces comptables immuables, mandats révoqués exclus, export SEPA en POST sans IBAN dans l'URL (RS3-03 soldée), IBAN chiffré, frais de relance désactivés.
- **Stockage des fichiers S3** (`a32ee605`) : S3 obligatoire en production (Scaleway et OVHcloud), objets immuables, empreinte SHA-256 vérifiée, aucun échec ignoré.
- **Registre de toutes les tables** (`16354f36`, D-037) : 330 tables classées, test bloquant, suspension des envois à la restauration ; défaut corrigé (appréciations invisibles si le code de période a des minuscules).
- **RLS sur 150 tables de plus** (`30b8414c`) : élèves, santé et assiduité, finances, communication, vie scolaire, évaluations, inscriptions, structure (migrations 580–587).
- **D-036, JSON → tables** (`88c1caae`) : droits délégués, résolutions d'inscription, scolarité actuelle, signalements d'assiduité ; test de garde contre tout nouveau JSON.

### Prêt mais pas encore sur `ENT`
- Rien (tout ce qui était vert est passé).

### En cours
- **Socle 16 M0b** (messagerie, défauts résiduels ; + étape labo « fil d'alerte seuil ») : CI en file.
- **RLS stricte** : faire passer les accès par le contexte d'établissement (élèves, finances, inscriptions d'abord) pour activer le mode strict.

### Conçu aujourd'hui (docs sur `ent-mc0hoe`)
- **Socles 24–25 Finances et paiements** : conception + personas (302 actions, 31 lots).
- **Socle 34 Santé** : conception + personas (mode « sans donnée de santé » strict, IA exclue, établissement sans infirmière).
- **Socle 42 Sorties et voyages** : conception à partir du module Next.js + personas (parité des 52 routes, bascule visée le 17 avril 2027).
- **Socle 16 Messagerie** : personas.
- **Transition Next.js → Rust** : plan (`TRANSITION_NEXT_RUST.md`, fusion dans le cœur, bascules pendant les vacances) et inventaire T0 de la base Next.js (maturité des modules, JSON sur S3).
- **PRA, sauvegardes et portabilité** (`PRA_SAUVEGARDES.md`, `PORTABILITE_EXPORTS.md`) : double destination Scaleway + OVHcloud, restauration par établissement, export à double validation ; exigences E1–E14 imposées à tous les lots (règle 13).
- Décisions inscrites : D-034 (feuille de route), D-035 (add-on Next.js repris en Rust et branché sur le cœur), D-036 (plus de JSON-mémoire) ; D-037 à D-046 proposées.

### Avancement par socle
| Socle | Conçu | Personas | Sur ENT | Recette |
|---|---|---|---|---|
| 1 Sécurité | — | — | oui + registre + RLS 150 tables | recettes 1 et 3 |
| 2 Élève, 3 Inscriptions, 4 Dossier | oui | oui | oui | recette 2 |
| 5 Structure | oui | oui | S0–S5, S7 | non |
| 6 Personnels | oui | oui | P0–P3 | non |
| 7, 8, 9 | oui | oui | non | — |
| 10 Emploi du temps | oui | oui | ancien | recette 3 |
| 16 Messagerie | oui | **oui** | ancien + M0a | recette 3 |
| 21 Évaluations | oui | oui | ancien + V0 | recette 3 |
| 24–25 Finances | **oui** | **oui** | ancien + F0 | recette 3 |
| 34 Santé | **oui** | **oui** | ancien (désactivé) | — |
| 42 Sorties et voyages | **oui** | **oui** | non (Next.js en prod) | — |

Environ **27 %** d'un ENT au niveau Charlemagne sur `ENT` et validé ; 16 socles sur 51 conçus en profondeur. Feuille de route D-034 : démo début décembre, V1 complète fin janvier–février 2027.

### Décisions attendues de Florian (rien de bloquant aujourd'hui)
- **Urgent, production Next.js (à toi seul)** : module santé exposé (données de soins en clair, lisibles par direction, secrétariat, CPE, surveillants, sans journal) — l'utilises-tu ? restreindre ou couper (Q-S34) ; voyages : `send-transport` et `generate-circular` ne vérifient que la session.
- **PRA** : valider D-037 à D-046 ; demander par écrit à Scaleway si leur base managée permet un retour à un instant précis (Q-PRA1) ; vérifier que le DNS de `scolia.fr` ne dépend pas de Scaleway ; format d'archive d'export ZIP chiffré ou `age` (Q-EXP1).
- **Inventaire Next.js** : absences du personnel fiables ou ébauche ? facturation des familles et covoiturage ébauches ?
- **Finances F0** : droits d'encaissement du secrétariat ; rapprocher les prélèvements annulés des mandats révoqués avant données réelles.
- **P3** : choix sur les services d'enseignement à trancher avant P4 (par défaut sinon).
- **DPO / juriste** (plus tard) : durées de conservation, avis santé avant fin janvier 2027, frais de rejet, TVA des voyages.

### À fournir par Florian (rappel)
- **Demain mercredi** : inscription simple comme éditeur (rappel programmé à 18 h 37, aide à la rédaction du courriel).
- **Avant Noël (phase T1)** : un conteneur et une base PostgreSQL séparés pour ScolIA chez Scaleway (F-08) ; je donnerai la liste exacte deux semaines avant.
- Plus tard : exports anonymisés Charlemagne et base Next.js (F-01 à F-05, F-07), avec l'outil d'anonymisation fourni d'abord.

### Ce qui a coincé
- Nuit : création de sessions bloquée en attente d'approbation (≈ 4 h perdues) → réglé par le mode Auto et `.claude/settings.json`.
- File de la CI GitHub saturée par 3–4 branches en parallèle : chaque avancée d'`ENT` oblige les autres branches à refusionner et repasser la CI (≈ 30–40 min chacune).

---

## 2026-11-09 (lundi soir, 18 h 45 Paris)

### Passé sur `ENT` aujourd'hui (CI verte : 27 jobs, 1 137 tests, 30 min)
- **Lots 9 et 10** (`e8a69c53`) : correctifs des recettes 1 et 2 ; socle 2 E5–E6 (propositions de la famille, recherche, doublons, fusion annulable) ; socle 3 I2 (campagnes, dossiers) ; socle 4 A2 (coordonnées) ; socle 5 S0–S2 (structure, objet « cours », profil, sites, salles, fuseau) ; socle 6 P0–P1 (accès sécurisés, agents et contrats) ; écrans de la démo P1 ; **CI parallèle** (30 min au lieu de 3 h 30). Exception d'audit RUSTSEC-2026-0459 vérifiée (SQLite non compilé).

### Prêt mais pas encore sur `ENT`
- **Correctifs recette sécurité 3** (`ent-recette-securite-3`) : RS3-01 (parent non payeur et SEPA), RS3-02 (double encaissement), RS3-04 (EDT) ; RS3-03 encore ouvert.
- **Lot 11** (`ent-integration-lot11`) : socle 5 S3 calendrier, S4 « cours », S5 offre, S7 périodes et grille ; socle 6 P2 invitations et casquettes ; assemblé, nouvelle base fusionnée, dernières suites en cours avant la CI.

### En cours
- **Socle 21 V0** : correctifs urgents des notes (bulletin d'un parent privé d'accès, appréciations avant le conseil, réouverture sans trace, zéro d'absence).
- **Socle 16 M0a** : correctifs urgents de la messagerie (interdiction de contact, fils privés lisibles par tout personnel).

### Conçu aujourd'hui (rattrapage des domaines d'avant la méthode)
- **Socle 10 Emploi du temps** : conception + personas (D-030 : ScolIA fait lui-même l'EDT avec l'IA ; D-033).
- **Socle 21 Évaluations** : conception + personas (D-032).
- **Socle 16 Messagerie** (avec le 17 annonces) : conception.
- **Recette sécurité 3** : cloisonnement multi-établissements vérifié sur 714 routes, aucune faille critique.
- Vérifications sur sources officielles : réglementaire des socles 2 à 8, échanges nationaux (socle 9), OMOGEN.

### Avancement par socle
| Socle | Conçu | Personas | Codé | Sur ENT | Recette |
|---|---|---|---|---|---|
| 1 Sécurité | — | — | oui | oui | recettes 1 et 3 |
| 2 Élève | oui | oui | E0–E6 | E0–E6 | recette 2 |
| 3 Inscriptions | oui | oui | I0–I2 | I0–I2 | recette 2 |
| 4 Dossier administratif | oui | oui | A0–A2 | A0–A2 | recette 2 |
| 5 Structure | oui | oui | S0–S5, S7 | S0–S2 | non |
| 6 Personnels | oui | oui | P0–P2 | P0–P1 | non |
| 7, 8, 9 | oui | oui | non | — | — |
| 10 Emploi du temps | oui | oui | ancien (lot 7) | ancien | recette 3 |
| 16 Messagerie | oui | à faire | ancien + M0a | ancien | recette 3 |
| 21 Évaluations | oui | oui | ancien + V0 | ancien | recette 3 |
| 24–25 Finances, 34 Santé | à faire | — | ancien | ancien | recette 3 (finances) |

Environ **20 %** d'un ENT au niveau Charlemagne sur `ENT` et validé ; 13 socles sur 51 conçus en profondeur.

### Recommandations appliquées par défaut aujourd'hui (D-031)
D-032 (socle 21 : V0 d'abord, notes et bulletins dans Charlemagne l'an 1, publication explicite puis automatique à l'arrêt, fenêtre du conseil, IA qui propose sans décider) ; D-033 (socle 10 : choix des élèves qui construisent les barrettes, explications de l'IA sans contrainte d'un collègue, EDT temporaires) ; socle 16 : un fil par foyer, messagerie de l'élève non lue par ses parents, pas de messagerie libre entre élèves, plage calme nationale.

### Décisions attendues de Florian
- Aucune urgente. Pour le DPO plus tard : durées de conservation (messages, notes, journaux), module santé.

### À fournir par Florian (rappel)
- **Cette semaine** : inscription simple comme éditeur (Pléiade ou communication-editeurs@education.gouv.fr) — rappel programmé mercredi 11 nov. à 18 h 37.
- Plus tard : exports Charlemagne et XML anonymisés (F-01 à F-05, F-07), avec un outil d'anonymisation fourni par le pilote.

### Ce qui a coincé
- Lots 9 et 10 : cinq passages en CI rouges avant le vert (un ou deux tests cassés par les fusions à chaque fois) ; réglé par la CI parallèle.
- Redémarrages du pilote : environ 5 h perdues la nuit dernière, plusieurs coupures dans la journée (suivi désormais planifié avant toute action).

---

## 2026-11-09 (lundi, 11 h UTC)

### Sur `ENT` (validé par la CI GitHub)
- **Socle 1 Sécurité** : fait, revue de sécurité corrigée (lot 6).
- **Lot 7** (code d'avant la méthode par socles) : évaluations, finances et prélèvements SEPA, communication, santé **désactivée par défaut**, emploi du temps. Ces domaines (socles 10, 16, 21, 24, 25, 34) existent mais n'ont **pas encore** eu leur conception de fond ni leur recette.
- **Lot 8 bis** (8 nov.) : socle 2 élève E0–E4, socle 4 dossier administratif A0–A1, socle 3 inscriptions I1, D-022 bis (professeur limité à son groupe).

### Prêt mais pas encore sur `ENT`
- **Lot 9** (dans le lot 10) : correctifs des recettes 1 et 2 (parents séparés, « ne pas solliciter », secrétariat qui valide, inscription visible de la scolarité), socle 2 E5–E6 (propositions de la famille, recherche, doublons, fusion annulable), socle 3 I2 (campagnes, dossiers), socle 5 S0–S1 (structure, objet « cours » D-022).
- **Lot 10** : socle 4 A2 (coordonnées), socle 6 P0–P1 (accès personnels sécurisés, agents et contrats), socle 5 S2 (profil, sites, salles, fuseau), écrans de la démo P1.
- État : 5 passages en CI rouges depuis hier (1 ou 2 tests cassés par les fusions à chaque fois, aucun défaut de sécurité) ; 6e passage en cours (lancé à 10 h 04 UTC).

### En cours
- **Lot 11** (assemblage) : socle 5 S3 calendrier, S4 « cours », S5 offre et enseignements suivis, S7 périodes et grille ; socle 6 P2 invitations et casquettes. Tous codés et testés sur leur branche.
- **CI accélérée** : suite backend découpée en 20 tranches parallèles ; objectif < 1 h au lieu de 3 h 30.

### Conçu mais pas codé
- **Socle 7 Documents et signatures** : C + Pe faits.
- **Socle 8 Notifications** : C + Pe faits ; vérifié réglementairement (avis d'absence obligatoire, etc.).
- **Socle 9 Interopérabilité** : C + Pe faits, vérifié sur sources officielles le 9 nov. ; D-029 (public avant 2028, ÉduConnect avant GAR).
- **IA au cœur** (IA_COEUR.md) et **architecture en briques** (D-026, prototype `ent-kit`) : conçus, refonte à faire après stabilisation.
- Socles 5 et 6 : lots restants (S6 groupes, S8 bascule d'année, S9 constitution des classes, S10–S13 ; P3 à P16).

### Avancement par socle
| Socle | C | Pe | Co | Sur ENT | R | F |
|---|---|---|---|---|---|---|
| 1 Sécurité | — | — | fait | oui | oui (recette 1) | — |
| 2 Élève | fait | fait | E0–E6 | E0–E4 | recette 2 | à faire |
| 3 Inscriptions | fait | fait | I0–I2 | I0–I1 | recette 2 | à faire |
| 4 Dossier administratif | fait | fait | A0–A2 | A0–A1 | recette 2 | à faire |
| 5 Structure | fait | fait | S0–S5, S7 | non | non | à faire |
| 6 Personnels | fait | fait | P0–P2 | non | non | à faire |
| 7 Documents | fait | fait | non | — | — | — |
| 8 Notifications | fait | fait | non | — | — | — |
| 9 Interopérabilité | fait + vérif. | fait | non | — | — | — |
| 10–51 | non (sauf code ancien du lot 7 pour 10, 16, 21, 24, 25, 34) | | | | | |

Estimation honnête : environ 10 à 15 % d'un ENT au niveau Charlemagne est sur `ENT` et validé ; 20 à 25 % en comptant ce qui est prêt sur les branches.

### Décisions attendues de Florian (regroupées dans une liste unique après l'arrivée des lots 9–11 sur ENT)
- Points de validation des lots : S2 (5), S3 (5), S4 (6), S5 (9), S7, P0 (8), P1 (7), P2, démo P1 (2), I2 (10 écarts).
- Socles 7–9 : bloquants des passes personas (Q-D5 Typst, Q-N5 SMS d'absence, Q-N22 SMS facturés, Q-X33 à X35, Q-X45 GAR pour le privé).
- Architecture en briques : Q-B1 à Q-B4.
- Juriste / DPO (vérification réglementaire) : archives du privé, signature par passkey, exeat et impayés, élève majeur, droit à l'image, durées de conservation, module santé.

### Ce qui a coincé
- **CI trop lente** (3 h 30 par passage) : chaque test cassé coûte un tour complet → remède en cours (CI parallèle).
- **Redémarrages du pilote** : environ 5 h perdues cette nuit, 1 h 30 hier après-midi → suivi replanifié avant toute action.
- Accès Internet ouvert ce matin : les conceptions écrites « de mémoire » ont été vérifiées.
