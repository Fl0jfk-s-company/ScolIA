# Socle 24 : « Mes factures » sur mobile (famille), livraison

**Source** : MB8c de `LOTS_MOBILE_ET_ECRANS_A_CONCEVOIR.md` (factures en lecture). Aucun changement serveur : la route `GET /finances/famille` existe (foyers dont la personne est payeuse) ; l'écran web aussi.

## Livré
- Android (`FacturesFamille.kt`, écran `ecrans/FacturesFamille.kt`) et iOS (`FacturesFamille.swift` Core et UI) : module « Mes factures » (ordre 215, profil famille) : phrase de solde (reste à payer, crédit ou compte à jour), prochaines échéances non payées (5 au plus, par date, avec état et prélèvement), factures et avoirs hors brouillon, mandats avec IBAN masqué.
- Tests : `FacturesFamilleTest.kt` et `FacturesFamilleTests.swift` (formatage des montants, libellés, tri, filtrage des brouillons, lecture du compte, module réservé à la famille).

## Règles
Lecture seule, aucun cache hors ligne (données financières), un parent séparé ne voit que les foyers dont il est payeur (jugé par le serveur). Le paiement et le choix du mode de règlement restent sur le web.

## Non vérifié ici
Pas de Gradle ni de Xcode en session : la CI Android et iOS rejoue les tests.
