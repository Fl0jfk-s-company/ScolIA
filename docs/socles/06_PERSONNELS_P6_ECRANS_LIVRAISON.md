# Socle 6 — lot P6, écran des pouvoirs de signature (livraison)

Écran `/web/personnels/signature` (module `ent-web-app/src/modules/personnels_signature/`, client `ent-web-api/src/personnels_delegations.rs`, types `ent-types::personnels_delegations`, auxquels les corps de requête gagnent `Serialize`). Routes d'`ent-api` inchangées.

## Ce qui est fait
- « Mes pouvoirs de signature » : habilitations, délégations reçues et intérim en vigueur, en phrases lisibles (natures, période, formule, origine).
- « Déléguer ma signature » : personne, natures de documents, fin obligatoire, motif, formule. Le serveur refuse de déléguer ce que l'on ne signe pas soi-même.
- Pour `delegations.gerer` ou `signature.habiliter` : liste des délégations de l'établissement (état, délégant, délégataire, période) et révocation avec confirmation.
- Pour `signature.habiliter` (chef d'établissement) : habilitations (liste, retrait, habiliter, permanente ou datée) et organisation de l'intérim de direction avec le rappel de ce qu'il ne donne jamais.
- Entrée de menu « Pouvoirs de signature » pour `delegations.gerer` ou `signature.habiliter` ; les autres membres du personnel y accèdent par l'adresse (une entrée pour tous changerait les listes de navigation de tous les profils).

## Non fait
- Délégation de mission (`POST /personnels/delegations/mission`) : demande un sélecteur de mission détenue.
- Natures de documents saisies sous forme de codes : le catalogue du socle 7 n'a pas encore de route de lecture.
- Pas de test contre le backend ni navigateur (clavier, 375 px, axe-core).
