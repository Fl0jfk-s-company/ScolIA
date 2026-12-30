//! E4 — les gestes de scolarité de la fiche : entrée et réintégration, site, options,
//! mobilité, modalités particulières, capacité (élève majeur protégé ou mineur émancipé).
//!
//! Un seul dialogue, dont le formulaire dépend du geste choisi. Le serveur décide de tout (droits,
//! dates autorisées, pièce obligatoire) : son refus est affiché tel quel. Le régime se change dans
//! « Gérer l'élève ». Chaque situation en cours
//! n'est envoyée qu'à qui peut agir dessus.

use chrono::NaiveDate;
use ent_types::scolarite::{
    ChangerOptionsBody, ChangerRegimeSiteBody, DeclarerCapaciteBody, EnregistrerModaliteBody,
    EtablissementBody, OuvrirMobiliteBody, OuvrirScolarisationBody, ReintegrerBody,
    SituationsScolariteDto,
};
use ent_web_ui::{Alerte, Bouton, ChampTexte, Dialogue, Niveau, Selection, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_complete};

const MOTIFS_ENTREE: [(&str, &str); 4] = [
    ("premiere_inscription", "Première inscription"),
    ("changement_etablissement", "Vient d'un autre établissement"),
    ("passage_interne", "Passage interne"),
    ("reprise", "Reprise"),
];
const MOBILITES: [(&str, &str); 4] = [
    ("etranger", "Séjour à l'étranger"),
    ("soins", "Soins"),
    ("cned", "CNED"),
    ("autre", "Autre"),
];
const MODALITES: [(&str, &str); 6] = [
    ("temps_partiel", "Temps partiel"),
    ("double_inscription_cned", "Double inscription CNED"),
    ("scolarisation_partagee", "Scolarisation partagée"),
    ("upe2a", "UPE2A"),
    ("ulis", "ULIS"),
    ("autre", "Autre"),
];
const CAPACITES: [(&str, &str); 5] = [
    ("emancipation", "Émancipation"),
    ("tutelle", "Tutelle"),
    ("curatelle", "Curatelle"),
    ("sauvegarde_justice", "Sauvegarde de justice"),
    ("habilitation_familiale", "Habilitation familiale"),
];

fn libelle(table: &[(&str, &str)], code: &str) -> String {
    table
        .iter()
        .find(|(c, _)| *c == code)
        .map_or_else(|| code.to_string(), |(_, l)| (*l).to_string())
}

fn choix(vide: &str, table: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut v = vec![(String::new(), vide.to_string())];
    v.extend(table.iter().map(|(c, l)| (c.to_string(), l.to_string())));
    v
}

#[derive(Clone, Copy, PartialEq)]
enum Geste {
    Entree,
    Reintegration,
    Site,
    Options,
    Mobilite,
    Modalite,
    Capacite,
    Retour(Uuid),
    FinModalite(Uuid),
    Levee(Uuid),
}

impl Geste {
    fn titre(self) -> &'static str {
        match self {
            Geste::Entree => "Ouvrir une scolarisation",
            Geste::Reintegration => "Réintégrer l'élève",
            Geste::Site => "Changer de site",
            Geste::Options => "Changer les options",
            Geste::Mobilite => "Déclarer un départ temporaire",
            Geste::Modalite => "Enregistrer une modalité particulière",
            Geste::Capacite => "Déclarer une émancipation ou une protection",
            Geste::Retour(_) => "Constater le retour",
            Geste::FinModalite(_) => "Terminer la modalité",
            Geste::Levee(_) => "Lever la mesure",
        }
    }
}

#[component]
pub(super) fn SituationsEleve(
    eleve: Uuid,
    statut: String,
    recharger: Callback<()>,
) -> impl IntoView {
    let droits = use_droits_moteur();
    let peut_gerer = Memo::new(move |_| droits.with(|d| d.a("eleves.scolarite.gerer")));
    let peut_capacite = Memo::new(move |_| droits.with(|d| d.a("eleves.identite.modifier")));
    let situations =
        LocalResource::new(
            move || async move { session::client().situations_scolarite(eleve).await },
        );
    let geste = RwSignal::new(None::<Geste>);
    let ouvert = RwSignal::new(false);
    let fini = Callback::new(move |_| {
        ouvert.set(false);
        situations.refetch();
        recharger.run(());
    });
    let ecriture = Ecriture::nouveau(fini);
    let ouvrir = move |g: Geste| {
        geste.set(Some(g));
        ouvert.set(true);
    };
    let bouton = move |g: Geste| {
        view! {
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvrir(g))>
                {g.titre()}
            </Bouton>
        }
    };
    let scolarise = statut == "scolarise" || statut == "a_venir";
    let sorti = statut == "sorti" || statut == "archive";
    view! {
        {move || match situations.get() {
            Some(Err(e)) => view! { <Alerte niveau=Niveau::Erreur titre=e.message_utilisateur()/> }.into_any(),
            Some(Ok(s)) => view! { <EnCours s=s ouvrir=Callback::new(ouvrir)/> }.into_any(),
            None => ().into_any(),
        }}
        <Show when=move || peut_gerer.get()>
            <div class="fiche-actions">
                {(!scolarise).then(|| bouton(Geste::Entree))}
                {sorti.then(|| bouton(Geste::Reintegration))}
                {bouton(Geste::Site)}
                {bouton(Geste::Options)}
                {bouton(Geste::Mobilite)}
                {bouton(Geste::Modalite)}
            </div>
        </Show>
        <Show when=move || peut_capacite.get()>
            <div class="fiche-actions">{bouton(Geste::Capacite)}</div>
        </Show>
        {move || {
            geste
                .get()
                .map(|g| {
                    view! {
                        <Dialogue ouvert=ouvert titre=g.titre() id="fiche-geste-scolarite">
                            <Formulaire
                                eleve=eleve
                                geste=g
                                situations=situations.get().and_then(Result::ok).unwrap_or_default()
                                ouvert=ouvert
                                ecriture=ecriture
                            />
                        </Dialogue>
                    }
                })
        }}
    }
}

/// Ce qui est en cours, avec le bouton qui le referme.
#[component]
fn EnCours(s: SituationsScolariteDto, ouvrir: Callback<Geste>) -> impl IntoView {
    let ligne = move |texte: String, g: Option<Geste>| {
        view! {
            <li>
                <span>{texte}</span>
                {g.map(|g| view! {
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvrir.run(g))>
                        {g.titre()}
                    </Bouton>
                })}
            </li>
        }
    };
    let mut lignes = Vec::new();
    for c in s.capacites.unwrap_or_default() {
        lignes.push(ligne(
            format!(
                "{} depuis le {}",
                libelle(&CAPACITES, &c.nature),
                date_complete(c.du)
            ),
            Some(Geste::Levee(c.id)),
        ));
    }
    for m in s.mobilites.unwrap_or_default() {
        let retour = m
            .retour_prevu
            .map(|d| format!(", retour prévu le {}", date_complete(d)))
            .unwrap_or_default();
        lignes.push(ligne(
            format!(
                "{} depuis le {}{retour}",
                libelle(&MOBILITES, &m.type_),
                date_complete(m.du)
            ),
            Some(Geste::Retour(m.id)),
        ));
    }
    for m in s.modalites.unwrap_or_default() {
        let fin =
            m.au.map(|d| format!(" jusqu'au {}", date_complete(d)))
                .unwrap_or_default();
        lignes.push(ligne(
            format!(
                "{} depuis le {}{fin}",
                libelle(&MODALITES, &m.code),
                date_complete(m.du)
            ),
            m.au.is_none().then_some(Geste::FinModalite(m.id)),
        ));
    }
    let options: Vec<String> = s
        .options
        .iter()
        .filter(|o| o.inscrit)
        .map(|o| o.libelle.clone())
        .collect();
    if !options.is_empty() {
        lignes.push(ligne(
            format!("Groupes et options : {}", options.join(", ")),
            None,
        ));
    }
    (!lignes.is_empty()).then(|| {
        view! {
            <h3>"En cours"</h3>
            <ul class="fiche-identifiants">{lignes}</ul>
        }
    })
}

fn lire_date(s: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").map_err(|_| "Indiquez une date.".to_string())
}

fn date_facultative(s: &str) -> Result<Option<NaiveDate>, String> {
    if s.trim().is_empty() {
        Ok(None)
    } else {
        lire_date(s).map(Some)
    }
}

/// La demande prête à partir : chaque variante correspond à une route.
enum Demande {
    Entree(OuvrirScolarisationBody),
    Reintegration(ReintegrerBody),
    Site(ChangerRegimeSiteBody),
    Options(ChangerOptionsBody),
    Mobilite(OuvrirMobiliteBody),
    Modalite(EnregistrerModaliteBody),
    Capacite(DeclarerCapaciteBody),
    Retour(Uuid, NaiveDate),
    FinModalite(Uuid, NaiveDate),
    Levee(Uuid, NaiveDate),
}

struct Saisie {
    date: String,
    fin: String,
    code: String,
    texte: String,
    piece: String,
    groupe: String,
}

fn preparer(
    geste: Geste,
    s: &Saisie,
    annee: Option<Uuid>,
    inscrit: bool,
) -> Result<Demande, String> {
    let date = lire_date(&s.date)?;
    let requis = |v: &str, quoi: &str| {
        let v = v.trim();
        if v.is_empty() {
            Err(format!("Choisissez {quoi}."))
        } else {
            Ok(v.to_string())
        }
    };
    let origine = EtablissementBody {
        libelle: (!s.texte.trim().is_empty()).then(|| s.texte.trim().to_string()),
        ..Default::default()
    };
    Ok(match geste {
        Geste::Entree => Demande::Entree(OuvrirScolarisationBody {
            date_entree: date,
            motif: requis(&s.code, "le motif d'entrée")?,
            origine,
        }),
        Geste::Reintegration => Demande::Reintegration(ReintegrerBody {
            date_entree: date,
            origine,
        }),
        Geste::Site => Demande::Site(ChangerRegimeSiteBody {
            valeur: requis(&s.code, "le site")?,
            date_effet: date,
            derogation: None,
        }),
        Geste::Options => {
            let groupe =
                Uuid::parse_str(&s.groupe).map_err(|_| "Choisissez le groupe.".to_string())?;
            let annee_id = annee.ok_or("Aucune année en cours.")?;
            let (ajouter, retirer) = if inscrit {
                (Vec::new(), vec![groupe])
            } else {
                (vec![groupe], Vec::new())
            };
            Demande::Options(ChangerOptionsBody {
                annee_id,
                ajouter,
                retirer,
                date_effet: date,
            })
        }
        Geste::Mobilite => Demande::Mobilite(OuvrirMobiliteBody {
            type_: requis(&s.code, "le motif du départ")?,
            du: date,
            retour_prevu: date_facultative(&s.fin)?,
        }),
        Geste::Modalite => Demande::Modalite(EnregistrerModaliteBody {
            code: requis(&s.code, "la modalité")?,
            du: date,
            au: date_facultative(&s.fin)?,
            piece_document_id: Uuid::parse_str(&s.piece).ok(),
        }),
        Geste::Capacite => Demande::Capacite(DeclarerCapaciteBody {
            nature: requis(&s.code, "la mesure")?,
            du: date,
            piece_document_id: Uuid::parse_str(&s.piece)
                .map_err(|_| "La pièce justificative est obligatoire.".to_string())?,
            motif: (!s.texte.trim().is_empty()).then(|| s.texte.trim().to_string()),
        }),
        Geste::Retour(id) => Demande::Retour(id, date),
        Geste::FinModalite(id) => Demande::FinModalite(id, date),
        Geste::Levee(id) => Demande::Levee(id, date),
    })
}

async fn envoyer(eleve: Uuid, d: Demande) -> Result<String, ent_web_api::ApiError> {
    let c = session::client();
    let fait = match d {
        Demande::Entree(b) => {
            c.ouvrir_scolarisation(eleve, &b).await?;
            "Scolarisation ouverte."
        }
        Demande::Reintegration(b) => {
            c.reintegrer_eleve(eleve, &b).await?;
            "Élève réintégré."
        }
        Demande::Site(b) => {
            c.changer_site_eleve(eleve, &b).await?;
            "Site modifié."
        }
        Demande::Options(b) => {
            c.changer_options_eleve(eleve, &b).await?;
            "Options modifiées."
        }
        Demande::Mobilite(b) => {
            c.ouvrir_mobilite(eleve, &b).await?;
            "Départ temporaire enregistré."
        }
        Demande::Modalite(b) => {
            c.enregistrer_modalite(eleve, &b).await?;
            "Modalité enregistrée."
        }
        Demande::Capacite(b) => {
            c.declarer_capacite(eleve, &b).await?;
            "Mesure enregistrée."
        }
        Demande::Retour(id, au) => {
            c.fermer_mobilite(eleve, id, au).await?;
            "Retour enregistré."
        }
        Demande::FinModalite(id, au) => {
            c.terminer_modalite(eleve, id, au).await?;
            "Modalité terminée."
        }
        Demande::Levee(id, au) => {
            c.lever_capacite(eleve, id, au).await?;
            "Mesure levée."
        }
    };
    Ok(fait.to_string())
}

#[component]
fn Formulaire(
    eleve: Uuid,
    geste: Geste,
    situations: SituationsScolariteDto,
    ouvert: RwSignal<bool>,
    ecriture: Ecriture,
) -> impl IntoView {
    let champ = || RwSignal::new(String::new());
    let (date, fin, code) = (champ(), champ(), champ());
    let (texte, piece, groupe) = (champ(), champ(), champ());
    let erreur = RwSignal::new(None::<String>);
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    Effect::new(move |_| {
        if date.get_untracked().is_empty() {
            date.set(aujourdhui().format("%Y-%m-%d").to_string());
        }
    });
    let pieces = matches!(geste, Geste::Capacite | Geste::Modalite).then(|| {
        LocalResource::new(move || async move { session::client().pieces_eleve(eleve).await })
    });
    let sites = (geste == Geste::Site)
        .then(|| LocalResource::new(|| async { session::client().sites().await }));
    let annee = situations.annee_id;
    let options = situations.options.clone();
    let inscrits: Vec<String> = options
        .iter()
        .filter(|o| o.inscrit)
        .map(|o| o.id.to_string())
        .collect();
    let valider = move || {
        let saisie = Saisie {
            date: date.get_untracked(),
            fin: fin.get_untracked(),
            code: code.get_untracked(),
            texte: texte.get_untracked(),
            piece: piece.get_untracked(),
            groupe: groupe.get_untracked(),
        };
        let inscrit = inscrits.contains(&saisie.groupe);
        match preparer(geste, &saisie, annee, inscrit) {
            Err(m) => erreur.set(Some(m)),
            Ok(d) => {
                erreur.set(None);
                ecriture.lancer(async move { envoyer(eleve, d).await });
            }
        }
    };
    let selection = move |libelle: &'static str,
                          options: Vec<(String, String)>,
                          valeur: RwSignal<String>| {
        view! {
            <Selection id="fiche-geste-choix" libelle=libelle valeur=valeur options=options requis=true desactive=occupe/>
        }
    };
    let libelle_date = match geste {
        Geste::Entree | Geste::Reintegration => "Date d'entrée",
        Geste::Retour(_) => "Date du retour",
        Geste::FinModalite(_) | Geste::Levee(_) => "Date de fin",
        Geste::Mobilite | Geste::Modalite | Geste::Capacite => "À partir du",
        Geste::Site | Geste::Options => "Date d'effet",
    };
    view! {
        <form
            class="qualite-formulaire"
            on:submit=move |ev| {
                ev.prevent_default();
                valider();
            }
        >
            {(geste == Geste::Entree).then(|| selection("Motif d'entrée", choix("Choisir", &MOTIFS_ENTREE), code))}
            {matches!(geste, Geste::Entree | Geste::Reintegration).then(|| view! {
                <ChampTexte id="fiche-geste-origine" libelle="Établissement d'origine (facultatif)" valeur=texte desactive=occupe/>
            })}
            {sites.map(|sites| view! {
                {move || match sites.get() {
                    None => ().into_any(),
                    Some(Ok(l)) if !l.is_empty() => {
                        let mut o = vec![(String::new(), "Choisir".to_string())];
                        o.extend(l.into_iter().filter(|s| s.actif).map(|s| (s.code, s.libelle)));
                        selection("Nouveau site", o, code).into_any()
                    }
                    // Sans le droit de lire les sites, ou sans site déclaré : saisie libre.
                    _ => view! { <ChampTexte id="fiche-geste-site" libelle="Nouveau site" valeur=code requis=true desactive=occupe/> }.into_any(),
                }}
            })}
            {(geste == Geste::Options).then(|| {
                let mut o = vec![(String::new(), "Choisir".to_string())];
                o.extend(options.iter().map(|x| {
                    let action = if x.inscrit { "retirer" } else { "ajouter" };
                    (x.id.to_string(), format!("{} ({action})", x.libelle))
                }));
                selection("Groupe ou option", o, groupe)
            })}
            {(geste == Geste::Mobilite).then(|| selection("Motif du départ", choix("Choisir", &MOBILITES), code))}
            {(geste == Geste::Modalite).then(|| selection("Modalité", choix("Choisir", &MODALITES), code))}
            {(geste == Geste::Capacite).then(|| selection("Mesure", choix("Choisir", &CAPACITES), code))}
            <ChampTexte id="fiche-geste-date" libelle=libelle_date genre="date" valeur=date requis=true desactive=occupe/>
            {(geste == Geste::Mobilite).then(|| view! {
                <ChampTexte id="fiche-geste-fin" libelle="Retour prévu (facultatif)" genre="date" valeur=fin desactive=occupe/>
            })}
            {(geste == Geste::Modalite).then(|| view! {
                <ChampTexte id="fiche-geste-fin" libelle="Jusqu'au (facultatif)" genre="date" valeur=fin desactive=occupe/>
            })}
            {(geste == Geste::Capacite).then(|| view! {
                <ChampTexte id="fiche-geste-motif" libelle="Précision (facultative)" valeur=texte desactive=occupe/>
            })}
            {pieces.map(|pieces| view! {
                {move || match pieces.get() {
                    None => ().into_any(),
                    Some(Err(e)) => view! { <Alerte niveau=Niveau::Erreur titre=e.message_utilisateur()/> }.into_any(),
                    Some(Ok(l)) => {
                        let mut o = vec![(String::new(), "Choisir une pièce du dossier".to_string())];
                        o.extend(
                            l.into_iter()
                                .filter(|p| matches!(p.tiroir.as_str(), "administratif" | "famille") && p.confidentialite != "sante")
                                .map(|p| (p.id.to_string(), p.titre)),
                        );
                        view! { <Selection id="fiche-geste-piece" libelle="Pièce justificative" valeur=piece options=o desactive=occupe/> }.into_any()
                    }
                }}
            })}
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton soumettre=true en_cours=occupe>"Enregistrer"</Bouton>
            </div>
        </form>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saisie() -> Saisie {
        Saisie {
            date: "2026-09-01".into(),
            fin: String::new(),
            code: String::new(),
            texte: String::new(),
            piece: String::new(),
            groupe: String::new(),
        }
    }

    #[test]
    fn une_capacite_sans_piece_est_refusee() {
        let s = Saisie {
            code: "emancipation".into(),
            ..saisie()
        };
        assert!(preparer(Geste::Capacite, &s, None, false).is_err());
    }

    #[test]
    fn un_groupe_deja_suivi_est_retire_les_autres_ajoutes() {
        let id = Uuid::from_u128(7);
        let s = Saisie {
            groupe: id.to_string(),
            ..saisie()
        };
        let annee = Some(Uuid::from_u128(1));
        match preparer(Geste::Options, &s, annee, true) {
            Ok(Demande::Options(b)) => assert_eq!((b.ajouter.len(), b.retirer), (0, vec![id])),
            _ => panic!("demande d'options attendue"),
        }
        match preparer(Geste::Options, &s, annee, false) {
            Ok(Demande::Options(b)) => assert_eq!(b.ajouter, vec![id]),
            _ => panic!("demande d'options attendue"),
        }
    }
}
