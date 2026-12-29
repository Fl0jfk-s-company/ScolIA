# Obligations légales oubliées (2026-12-28)

Source des manques : audit « Ce qui manque à un ENT complet » (2026-12-26). Questionnaire annuel sur les violences, faits
graves au rectorat et registre des accidents sont **déjà codés** (migrations 7010, 6991). Restaient deux obligations.

## 1. Contrôle d'honorabilité (migration 7930)
Loi relative à la protection des enfants, adoptée définitivement le 17 décembre 2026. Au 28 décembre : pas de
promulgation trouvée (saisine du Conseil constitutionnel : rien trouvé non plus). Texte de la commission mixte
paritaire ([Sénat, n° 234](https://www.senat.fr/petite-loi-ameli/2026-2027/234.html), lu en partie) : contrôle avant le
début de l'activité puis au moins une fois par an (attestation), bénévoles compris ; application secteur par secteur à
la parution du décret en Conseil d'État, au plus tard le 1er septembre 2028 ; 2 ans de prison et 30 000 € pour
l'employeur qui ne s'en assure pas. [Dossier législatif](https://www.senat.fr/dossier-legislatif/pjl25-911.html).
À revoir à la promulgation et au décret (liste des activités, attestation).

- Le personnel à compte est suivi d'office tant que son accès n'est pas fermé ; les autres adultes sont saisis (nom, prénom, qualité).
- Seuls statut, origine (attestation ou rectorat), date et échéance ; lecture journalisée ; droit `personnels.confidentiel.gerer`.
- Automatique : l'échéance (date + durée réglée) ; nul ne valide son propre contrôle.
- Réglable : durée de validité (1 à 12 mois, défaut 12), alerte avant échéance (défaut 45 jours).
- **N'empêche rien** tant que la loi n'est pas en application. La garde de nuit de l'internat, déjà réglable, lit aussi ces
  vérifications (planification et liste). Une échéance plus longue saisie à l'internat est ramenée ici à la durée réglée. Bloquer un accompagnateur de sortie ou un intervenant : à décider à la parution des décrets.

## 2. Listes des élèves aux mairies (migration 7931 ; socle 3, I9, resté absent)
Art. R131-3, tel que reproduit dans la [circulaire au Bulletin officiel](https://education.gouv.fr/pid285/bulletin_officiel.html?cid_bo=115074)
(2017 ; Légifrance n'a pas pu être ouvert, donc version en vigueur non vérifiée) : les chefs d'établissements publics et
privés déclarent au maire, dans les huit jours de la rentrée, les enfants fréquentant leur établissement ; l'état des
mutations est fourni à la fin de chaque mois. Le texte reproduit ne fixe pas les colonnes de la déclaration.

- Enfants de la rentrée de l'année de leurs 3 ans à 16 ans révolus, par commune de résidence (domiciliation prioritaire ;
  en alternance, les deux communes).
- Adresse protégée ou dossier confidentiel : jamais dans une liste, même quand la direction la prépare, compté « à traiter à part ».
- La résidence déclarée de l'élève passe avant son foyer.
- Manques signalés (sans commune, sans date de naissance). CSV par commune, date d'envoi notée ; l'ENT n'envoie rien.
- Droit `eleves.exporter` sur l'établissement ; chaque liste affichée laisse une trace au journal.
- L'année des 3 ans se compte depuis la rentrée de l'établissement (août à La Réunion et à Mayotte).

## 3. Compte de résultat à la direction des finances publiques (migration 7932)
Art. R442-18 : les établissements sous contrat d'association transmettent le compte de résultat dans les trois mois de la
clôture ; [note de service au Bulletin officiel](https://www.education.gouv.fr/bo/2025/Hebdo23/MENF2511949N) (lue) : pas
de modèle imposé, l'organisme gestionnaire est responsable, le secteur sous contrat doit être distingué (R442-19).
L'ENT affiche l'échéance par exercice et garde la date et la référence de l'envoi ; le détail par secteur vient de la
comptabilité analytique existante.

## 4. Registre public d'accessibilité (migration 7933)
Code de la construction et de l'habitation, art. R164-6 ; [arrêté du 19 avril 2017](https://www.drome.gouv.fr/contenu/telechargement/10292/82408/file/arrete_du_19_avril_2017_fixant_le_contenu_et_les_modalites_de_diffusion_et_de_mise_a_jour_du_registre_public_d_accessibilite___legifrance.pdf)
(copie préfectorale lue, résumée ; version en vigueur non vérifiée) : consultable au point d'accueil ; les prestations fournies
(art. R164-6, 1°), neuf pièces ou
informations pour tout établissement recevant du public, plus l'attestation annuelle de formation à l'accueil en
catégories 1 à 4.

- Un registre par site et par catégorie ; chaque rubrique : à compléter, fournie ou sans objet ; historique conservé.
- PDF à mettre à l'accueil. Les pièces elles-mêmes ne sont pas déposées dans l'ENT (on les joint au classeur).
- Droits `batiment.lire` / `batiment.gerer`. L'ENT ne dit jamais « conforme ».

## 5. Profession des responsables (migration 7934)
Sert à l'indice de position sociale. **Aucun texte trouvé qui impose à l'établissement de la collecter** : elle est
facultative et ne bloque rien. Codes : ceux des fiches de renseignements scolaires
([exemple académique](https://pierre-de-la-ramee-saint-quentin.ac-amiens.fr/IMG/pdf/codes_professions_representants_legaux.pdf)),
sans les codes 83, 84 et 86.

- Liste des responsables légaux, les incomplets d'abord, recherche, saisie ligne à ligne (`personnes.gerer`).
- Export CSV tracé (`personnes.gerer` et `eleves.exporter`), dossiers confidentiels exclus.

## 6. Constat d'effectifs figé (migration 7935)
Justificatif des forfaits des collectivités ([circulaire forfait communal](https://www.education.gouv.fr/bo/12/Hebdo11/MENF1203453C.htm) :
élèves domiciliés dans la commune ; elle ne fixe ni date de constat ni pièces). Ce n'est pas une obligation de forme.

- Figé à une date passée ou du jour, en ajout seul ; par commune et par niveau, liste nominative en CSV.
- Résidence : mêmes règles que les listes aux mairies ; deux communes en alternance : « à répartir », non comptées ;
  apprentis exclus ; adresses protégées et dossiers confidentiels comptés à part, jamais nommés.
- Les noms ne sont pas figés (lus au dossier). Le montant du forfait n'est pas calculé. Droit `eleves.exporter`.

## Non couvert
Modèle OGEC de présentation par secteur (format à obtenir) ; dépôt des pièces du registre d'accessibilité ; saisie de
la profession par les familles depuis leur portail.
