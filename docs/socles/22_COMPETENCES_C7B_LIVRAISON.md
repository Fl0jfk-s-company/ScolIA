# Socle 22 — lot C7b « éléments adaptés d'un dispositif » : livraison

**Date :** 2026-12-12 — **PR vers `ENT`** (non empilée, après C7a).
**Niveau :** *implémenté + testé en local* ; **CI : voir la PR** ; non validé par Florian ; non prêt pilote. Migration **2452**.
Conception : `22_COMPETENCES.md` §12.3 ; CMP-110, CMP-136, CMP-258.

## 1. Ce qui est fait
- **Créer un élément adapté** (`POST /competences/elements/{id}/adaptation`) : par le **coordonnateur d'un dispositif ouvert** (ULIS, SEGPA, UPE2A) ou par la gestion des référentiels, **dans un brouillon seulement**. L'élément adapté reprend la composante, le parent, l'ordre, les niveaux et l'échelle propre de l'élément ordinaire, et son libellé famille à défaut de précision : le mot « adapté » n'est jamais imprimé à un tiers. Le rattachement est `cmp_element_adapte_de` ; il suit les deux éléments dans le brouillon suivant.
- **Positionner (CMP-136)** : le coordonnateur d'un dispositif ouvert positionne les élèves **en cours** de son dispositif, **seulement sur des éléments adaptés** ; jamais sur un élément ordinaire (sauf droit habituel), jamais un élève hors de son dispositif.
- Un élément adapté ne s'adapte pas lui-même ; un code déjà pris est refusé.

## 2. Tests
`tests_competences_c7b.rs` : refus d'un personnel sans dispositif ; création par le coordonnateur ; composante et libellé famille hérités ; refus sur version publiée ; positionnement autorisé seulement sur l'élément adapté et l'élève du dispositif ; copie du lien dans le brouillon suivant.

## 3. Reste (hors de ce lot)
**Co-rédaction du coordonnateur au bilan de fin de cycle (R-C24, CC-42)** : dépend du lot C4 (bilan de fin de cycle), non codé ; à reprendre avec lui (`cmp_bilan_coredacteur`, migration réservée 2455 : 2453 est prise par les projets (C3c)). Aménagements lus du socle 35, écrans web et mobile.
