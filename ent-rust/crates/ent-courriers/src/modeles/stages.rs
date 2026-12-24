//! Stages, sorties et examens.
//! Références : code de l'éducation L124-1 à L124-20 et D124-4 (convention de stage), D331-1 à D331-15
//! (périodes en milieu professionnel et séquences d'observation), code du travail L4153-1 (mineurs).

use super::{opt, req, tab};
use crate::{Domaine, Forme, Modele};

const RELIRE_CONVENTION: Option<&str> = Some(
    "Comparer à la convention type en vigueur (ministère ou enseignement privé) : les mentions obligatoires dépendent du niveau (observation au collège, PFMP du lycée professionnel, stage du supérieur au sens de D124-4) ; mineurs de moins de 16 ans, travaux réglementés, horaires de nuit et assurance à vérifier.",
);

pub(super) const MODELES: &[Modele] = &[
    Modele {
        code: "convention_stage",
        titre: "Convention de stage",
        domaine: Domaine::Stages,
        forme: Forme::Contrat,
        objet: "",
        champs: &[
            req("etablissement", "Établissement"),
            req("chef", "Chef d'établissement"),
            req("entreprise", "Organisme d'accueil"),
            req("adresse_entreprise", "Adresse de l'organisme d'accueil"),
            req("representant", "Représentant de l'organisme"),
            req("tuteur", "Tuteur"),
            req("referent", "Enseignant référent"),
            req("eleve", "Élève"),
            req("naissance", "Date de naissance"),
            req("classe", "Classe ou formation"),
            req("nature", "Nature du stage"),
            req("debut", "Début"),
            req("fin", "Fin"),
            req("horaires", "Horaires et durée hebdomadaire"),
            req("objectifs", "Compétences à acquérir"),
            req("activites", "Activités confiées"),
            opt("siret", "SIRET"),
            opt("volume_horaire", "Volume horaire annuel de la formation"),
            opt("lieu", "Lieu du stage, si différent"),
            opt("gratification", "Gratification ou allocation"),
            opt("avantages", "Restauration, transport, hébergement"),
            opt("assurance_eleve", "Assurance de la famille"),
            opt("assurance_entreprise", "Assurance de l'organisme d'accueil"),
            opt("responsable", "Représentant légal de l'élève mineur"),
        ],
        tables: &[],
        corps: "Entre l'établissement d'enseignement {etablissement}, représenté par {chef}, et l'organisme d'accueil {entreprise}, représenté par {representant}.

= Organisme d'accueil : {entreprise}
= Adresse : {adresse_entreprise}
= SIRET : {siret}
= Lieu du stage : {lieu}
= Stagiaire : {eleve}
= Né(e) le : {naissance}
= Formation : {classe}
= Volume horaire de la formation : {volume_horaire}
= Représentant légal : {responsable}
= Tuteur dans l'organisme : {tuteur}
= Enseignant référent : {referent}

## Article 1 — Objet

La présente convention organise le stage suivant : {nature}. Il fait partie de la formation suivie par l'élève, qui reste sous statut scolaire pendant toute sa durée et ne peut être employé pour remplacer un salarié ou faire face à un surcroît d'activité.

## Article 2 — Dates et horaires

Le stage se déroule du {debut} au {fin}. Horaires et durée hebdomadaire de présence : {horaires}. Les règles applicables aux salariés en matière de durées maximales, de repos, de travail de nuit et de jours fériés s'appliquent au stagiaire ; les limites propres aux mineurs sont respectées.

## Article 3 — Compétences et activités

Compétences à acquérir ou à consolider : {objectifs}.

Activités confiées : {activites}.

L'élève mineur n'est affecté à aucun travail interdit aux jeunes de son âge.

## Article 4 — Encadrement

Le tuteur accueille et accompagne le stagiaire. L'enseignant référent suit le déroulement du stage et peut se rendre sur place après en avoir convenu avec l'organisme d'accueil.

## Article 5 — Gratification et avantages

?gratification {gratification}.
?!gratification Le stage ne donne lieu à aucune gratification versée par l'organisme d'accueil.

?avantages Avantages accordés : {avantages}.

## Article 6 — Protection sociale et responsabilité

Le stagiaire bénéficie de la législation sur les accidents du travail dans les conditions prévues pour les élèves et étudiants. Tout accident est déclaré sans délai à l'établissement.

= Assurance de l'organisme d'accueil : {assurance_entreprise}
= Assurance de la famille : {assurance_eleve}

## Article 7 — Discipline, absences, confidentialité

Le stagiaire respecte le règlement intérieur de l'organisme d'accueil et le secret des informations dont il a connaissance. Toute absence est signalée le jour même à l'organisme et à l'établissement. Les congés et autorisations d'absence sont ceux prévus par le calendrier scolaire ou accordés par le chef d'établissement après avis du tuteur. Les clauses du règlement intérieur de l'organisme applicables au stagiaire lui sont remises à son arrivée.

## Article 8 — Suspension, résiliation, bilan

En cas de manquement ou de difficulté grave, la convention peut être suspendue ou résiliée après échange entre le chef d'établissement et le responsable de l'organisme. Si le stage est interrompu pour un motif légitime, le chef d'établissement décide des conditions dans lesquelles il est validé ou reporté, au besoin par avenant. À l'issue du stage, l'organisme d'accueil remet une attestation de stage mentionnant sa durée effective ; l'établissement en fait le bilan avec l'élève.",
        signatures: &[
            "Chef d'établissement",
            "Organisme d'accueil",
            "L'élève",
            "Le représentant légal",
            "L'enseignant référent",
            "Le tuteur",
        ],
        mentions_obligatoires: &["{debut}", "{fin}", "{horaires}", "{objectifs}", "{activites}", "accidents du travail"],
        references: &["L124-1 et suivants", "D124-4", "D331-1 et suivants"],
        a_relire: RELIRE_CONVENTION,
    },
    Modele {
        code: "avenant_stage",
        titre: "Avenant à la convention de stage",
        domaine: Domaine::Stages,
        forme: Forme::Contrat,
        objet: "",
        champs: &[
            req("eleve", "Élève"),
            req("classe", "Classe ou formation"),
            req("entreprise", "Organisme d'accueil"),
            req("signee_le", "Date de la convention"),
            req("modifications", "Modifications"),
            req("effet", "Date d'effet"),
        ],
        tables: &[],
        corps: "Avenant à la convention de stage signée le {signee_le} pour {eleve} ({classe}) auprès de {entreprise}.

## Modifications

{modifications}

Ces modifications prennent effet le {effet}. Les autres dispositions de la convention restent inchangées.",
        signatures: &["Chef d'établissement", "Organisme d'accueil", "L'élève", "Le représentant légal"],
        mentions_obligatoires: &["{modifications}", "{effet}"],
        references: &[],
        a_relire: RELIRE_CONVENTION,
    },
    Modele {
        code: "attestation_fin_stage",
        titre: "Attestation de stage",
        domaine: Domaine::Stages,
        forme: Forme::Attestation,
        objet: "",
        champs: &[
            req("entreprise", "Organisme d'accueil"),
            req("eleve", "Stagiaire"),
            req("classe", "Classe ou formation"),
            req("etablissement", "Établissement"),
            req("debut", "Début"),
            req("fin", "Fin"),
            opt("duree", "Durée effective"),
            opt("activites", "Activités réalisées"),
            opt("gratification", "Montant total de la gratification"),
        ],
        tables: &[],
        corps: "L'organisme {entreprise} atteste que {eleve}, en {classe} à l'établissement {etablissement}, y a effectué un stage.

= Du : {debut}
= Au : {fin}
= Durée effective : {duree}
= Gratification versée : {gratification}

?activites ## Activités réalisées
?activites {activites}

Attestation remise au stagiaire à l'issue du stage.",
        signatures: &["Pour l'organisme d'accueil"],
        mentions_obligatoires: &["{debut}", "{fin}"],
        references: &["D124-9"],
        a_relire: Some("Attestation de stage du supérieur : modèle réglementaire (D124-9) à comparer."),
    },
    Modele {
        code: "circulaire_sortie",
        titre: "Information aux familles sur une sortie",
        domaine: Domaine::Stages,
        forme: Forme::Lettre,
        objet: "{intitule}",
        champs: &[
            req("intitule", "Sortie"),
            req("classe", "Classes concernées"),
            req("destination", "Destination"),
            req("depart", "Départ"),
            req("retour", "Retour"),
            req("responsable", "Responsable de la sortie"),
            opt("lieu_rdv", "Lieu de rendez-vous"),
            opt("transport", "Transport"),
            opt("cout", "Participation demandée"),
            opt("materiel", "À prévoir"),
            opt("obligatoire", "Sortie obligatoire"),
            opt("facultative", "Sortie facultative"),
            opt("reponse_avant", "Réponse attendue avant le"),
        ],
        tables: &[],
        corps: "Madame, Monsieur,

Nous organisons la sortie suivante pour les élèves de {classe}.

= Destination : {destination}
= Départ : {depart}
= Retour : {retour}
= Rendez-vous : {lieu_rdv}
= Transport : {transport}
= Responsable : {responsable}
= Participation demandée : {cout}
= À prévoir : {materiel}

?obligatoire Cette sortie a lieu sur le temps scolaire : elle est obligatoire.

?facultative Cette sortie est facultative. Les élèves qui n'y participent pas sont accueillis dans l'établissement aux horaires habituels. Une assurance responsabilité civile et individuelle accident est demandée.

?reponse_avant Merci de retourner l'autorisation avant le {reponse_avant}.",
        signatures: &["Chef d'établissement"],
        mentions_obligatoires: &["{depart}", "{retour}"],
        references: &["Circulaire du 16 juillet 2024 sur les sorties et voyages scolaires (à vérifier)"],
        a_relire: Some("Assurance obligatoire pour les sorties facultatives et règle de gratuité à vérifier selon le statut (public ou privé)."),
    },
    Modele {
        code: "autorisation_sortie",
        titre: "Autorisation parentale de sortie",
        domaine: Domaine::Stages,
        forme: Forme::Formulaire,
        objet: "",
        champs: &[
            req("intitule", "Sortie"),
            req("eleve", "Élève"),
            req("classe", "Classe"),
            req("depart", "Départ"),
            req("retour", "Retour"),
            opt("destination", "Destination"),
            opt("etranger", "Sortie à l'étranger"),
        ],
        tables: &[],
        corps: "= Sortie : {intitule}
= Destination : {destination}
= Départ : {depart}
= Retour : {retour}
= Élève : {eleve}
= Classe : {classe}

Je soussigné(e) ....................................., responsable légal de {eleve}, autorise mon enfant à participer à cette sortie.

[] J'autorise les responsables à faire donner les soins d'urgence nécessaires, y compris une hospitalisation.
[] Je certifie que mon enfant est assuré en responsabilité civile et en individuelle accident.
[] J'autorise mon enfant à rentrer seul au retour.

= Personne à prévenir en urgence : 
= Téléphone : 

?etranger Pour un voyage à l'étranger, un mineur qui voyage sans ses parents doit présenter une autorisation de sortie du territoire (formulaire officiel à remplir sur service-public.fr), la copie de la pièce d'identité du parent signataire et sa propre pièce d'identité.

Les informations de santé ne se notent pas ici : elles figurent dans la fiche d'urgence.",
        signatures: &["Date et signature du responsable légal"],
        mentions_obligatoires: &["{eleve}", "{depart}"],
        references: &["Autorisation de sortie du territoire : service-public.fr, fiche F1359"],
        a_relire: Some("Portée de l'autorisation de soins et attestation d'assurance."),
    },
    Modele {
        code: "ordre_mission_accompagnateur",
        titre: "Ordre de mission d'accompagnement",
        domaine: Domaine::Stages,
        forme: Forme::Lettre,
        objet: "Accompagnement : {intitule}",
        champs: &[
            req("accompagnateur", "Accompagnateur"),
            req("qualite", "Qualité"),
            req("intitule", "Sortie"),
            req("destination", "Destination"),
            req("depart", "Départ"),
            req("retour", "Retour"),
            req("responsable", "Responsable de la sortie"),
            opt("effectif", "Nombre d'élèves"),
            opt("transport", "Transport"),
            opt("frais", "Prise en charge des frais"),
        ],
        tables: &[],
        corps: "{accompagnateur}, {qualite}, est chargé d'accompagner la sortie suivante.

= Sortie : {intitule}
= Destination : {destination}
= Départ : {depart}
= Retour : {retour}
= Responsable de la sortie : {responsable}
= Nombre d'élèves : {effectif}
= Transport : {transport}
= Frais : {frais}

L'accompagnateur veille à la sécurité des élèves sous la direction du responsable de la sortie, signale immédiatement tout incident et respecte la confidentialité des informations qui lui sont communiquées.",
        signatures: &["Chef d'établissement", "L'accompagnateur"],
        mentions_obligatoires: &["{depart}", "{retour}"],
        references: &[],
        a_relire: None,
    },
    Modele {
        code: "convocation_examen_blanc",
        titre: "Convocation à un examen blanc",
        domaine: Domaine::Stages,
        forme: Forme::Convocation,
        objet: "{epreuves}",
        champs: &[
            req("eleve", "Candidat"),
            req("classe", "Classe"),
            req("epreuves", "Intitulé de la session"),
            opt("numero", "Numéro de candidat"),
            opt("amenagement", "Aménagement accordé"),
        ],
        tables: &[tab("epreuves", &["Date", "Horaire", "Épreuve", "Salle"])],
        corps: "= Candidat : {eleve}
= Classe : {classe}
= Numéro : {numero}
= Aménagement : {amenagement}

Vous êtes convoqué aux épreuves suivantes.

@table epreuves

Présentez-vous quinze minutes avant le début de chaque épreuve avec cette convocation et une pièce d'identité. Les téléphones et objets connectés sont éteints et rangés. Toute absence est à justifier auprès de la vie scolaire.",
        signatures: &["Chef d'établissement"],
        mentions_obligatoires: &["@table epreuves"],
        references: &[],
        a_relire: None,
    },
    Modele {
        code: "emargement_epreuve",
        titre: "Liste d'émargement d'une épreuve",
        domaine: Domaine::Stages,
        forme: Forme::Liste,
        objet: "",
        champs: &[
            req("epreuve", "Épreuve"),
            req("date", "Date"),
            req("horaire", "Horaire"),
            req("salle", "Salle"),
            opt("surveillants", "Surveillants"),
        ],
        tables: &[tab("candidats", &["N°", "Candidat", "Classe", "Aménagement", "Entrée", "Sortie"])],
        corps: "= Épreuve : {epreuve}
= Date : {date}
= Horaire : {horaire}
= Salle : {salle}
= Surveillants : {surveillants}

@table candidats

= Candidats présents : 
= Copies remises : 
= Incidents : ",
        signatures: &["Les surveillants"],
        mentions_obligatoires: &["@table candidats"],
        references: &[],
        a_relire: None,
    },
];
