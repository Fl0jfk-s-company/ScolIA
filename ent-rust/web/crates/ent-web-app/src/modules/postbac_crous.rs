//! `/web/postbac/crous` : étudiants boursiers, dispenses d'assiduité, procédure contradictoire et liste CROUS signée puis figée
//! (socle 51, lot PBA5). Le serveur juge les droits (`postbac.crous`, `postbac.crous.signer`) et toutes les règles (aucun signalement
//! pour une absence de moins d'un mois, aucun pendant une dispense, liste figée après signature) ; l'écran déclare. Un boursier est
//! déclaré sans échelon.

use ent_web_api::cahier_types::FichierDepotBody;
use ent_web_api::{
    depot_fichier, lien_justificatif_crous, DemandeSuivieApi, FiltreListeEleves, ListeCrousApi,
};
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, TonEtat,
    Variante,
};
use leptos::html::Input;
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::apprentissage_suivi::date_saisie;
use crate::modules::cahier::fichiers::{lire_fichier_choisi, Lecture};
use crate::modules::postbac_crous_suivi::SuiviBoursiers;
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

pub const ADRESSE_POSTBAC_CROUS: &str = "/web/postbac/crous";

const NATURES: [&str; 5] = [
    "defaut_assiduite",
    "abandon",
    "reorientation",
    "alternance",
    "absence_examen",
];
const MOTIFS: [&str; 4] = [
    "stage_etranger",
    "situation_particuliere",
    "amenagement_decide",
    "autre",
];

/// Libellé de la nature d'une ligne de la liste.
pub fn libelle_nature(code: &str) -> &'static str {
    match code {
        "defaut_assiduite" => "Défaut d'assiduité",
        "abandon" => "Abandon",
        "reorientation" => "Réorientation",
        "alternance" => "Passage en alternance",
        _ => "Absence à un examen",
    }
}

/// Libellé du motif d'une dispense d'assiduité.
pub fn libelle_motif(code: &str) -> &'static str {
    match code {
        "stage_etranger" => "Stage à l'étranger",
        "situation_particuliere" => "Situation particulière",
        "amenagement_decide" => "Aménagement décidé",
        _ => "Autre",
    }
}

/// Libellé de l'issue de la procédure contradictoire.
pub fn libelle_issue(code: &str) -> &'static str {
    match code {
        "justifie" => "Absence justifiée",
        "non_justifie" => "Non justifié",
        _ => "Sans réponse dans le délai",
    }
}

/// État d'une liste : modifiable, signée (figée) ou transmise.
pub fn etat_liste(signee: bool, transmise: bool) -> &'static str {
    match (signee, transmise) {
        (_, true) => "Transmise au CROUS",
        (true, false) => "Signée, figée",
        _ => "En préparation",
    }
}

fn options(codes: &[&str], f: fn(&str) -> &'static str) -> Vec<(String, String)> {
    codes
        .iter()
        .map(|c| ((*c).to_string(), f(c).to_string()))
        .collect()
}

/// Issues proposées pour une demande en cours, selon les mêmes règles que le serveur.
pub fn issues_possibles(repondue: bool, echue: bool) -> Vec<&'static str> {
    let mut l = vec!["justifie"];
    if repondue || echue {
        l.push("non_justifie");
    }
    if echue && !repondue {
        l.push("sans_reponse");
    }
    l
}

/// Demandes qu'une ligne « défaut d'assiduité » de cet étudiant peut citer : conclues en sa défaveur.
pub fn demandes_citables(demandes: &[DemandeSuivieApi], eleve: &str) -> Vec<(String, String)> {
    std::iter::once((String::new(), "Aucune".to_string()))
        .chain(
            demandes
                .iter()
                .filter(|d| {
                    d.eleve_id.to_string() == eleve
                        && matches!(d.issue.as_deref(), Some("non_justifie" | "sans_reponse"))
                })
                .map(|d| {
                    (
                        d.id.to_string(),
                        format!("Échéance du {}", d.echeance.format("%d/%m/%Y")),
                    )
                }),
        )
        .collect()
}

type Demandes = LocalResource<Result<Vec<DemandeSuivieApi>, ent_web_api::ApiError>>;

#[component]
pub fn PagePostbacCrous() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Étudiants boursiers"/>
        <EnTetePage
            surtitre="Post-bac".to_string()
            titre="Étudiants boursiers et liste CROUS".to_string()
            sous_titre="Boursiers, dispenses d'assiduité, procédure contradictoire et liste signée par la direction.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! { <Annee/> }.into_any(),
        }}
    }
}

/// Tout l'écran travaille sur l'année scolaire courante.
#[component]
fn Annee() -> impl IntoView {
    let annee = LocalResource::new(|| async { session::client().postbac_crous_annee().await });
    view! {
        {move || match annee.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annee.refetch())/> }.into_any(),
            Some(Ok(a)) => match a.id {
                None => view! { <EtatVide titre="Aucune année courante" message="Ouvrez l'année scolaire avant de gérer les boursiers."/> }.into_any(),
                Some(id) => view! {
                    <p>"Année scolaire "{a.libelle.unwrap_or_default()}</p>
                    <Sections annee=id/>
                }.into_any(),
            },
        }}
    }
}

#[component]
fn Sections(annee: Uuid) -> impl IntoView {
    let demandes: Demandes =
        LocalResource::new(
            move || async move { session::client().postbac_justificatifs(annee).await },
        );
    view! {
        <SuiviBoursiers annee=annee/>
        <Boursiers annee=annee/>
        <Justificatif annee=annee demandes=demandes/>
        <Liste annee=annee demandes=demandes/>
    }
}

/// Recherche d'un étudiant par son nom ; un choix ne survit pas à une nouvelle recherche.
#[component]
fn ChoixEtudiant(#[prop(into)] id: String, valeur: RwSignal<String>) -> impl IntoView {
    let recherche = RwSignal::new(String::new());
    let candidats = LocalResource::new(move || {
        let q = recherche.get();
        async move {
            if q.trim().chars().count() < 2 {
                return Ok(Vec::new());
            }
            let f = FiltreListeEleves {
                q,
                limite: 10,
                ..Default::default()
            };
            session::client().eleves_liste(&f).await.map(|r| r.eleves)
        }
    });
    Effect::new(move |_| {
        recherche.track();
        valeur.set(String::new());
    });
    let id_choix = format!("{id}-choix");
    view! {
        <ChampTexte id=format!("{id}-q") libelle="Rechercher l'étudiant" valeur=recherche aide="Au moins deux lettres du nom ou du prénom."/>
        {move || match candidats.get() {
            Some(Ok(l)) if !l.is_empty() => {
                let options = std::iter::once((String::new(), "Choisir un étudiant".to_string()))
                    .chain(l.into_iter().map(|e| (e.id.to_string(), format!("{} {} {}", e.nom, e.prenom, e.classe.unwrap_or_default()))))
                    .collect();
                view! { <Selection id=id_choix.clone() libelle="Étudiant" valeur=valeur options=options requis=true/> }.into_any()
            }
            Some(Err(e)) => view! { <p class="fgc-erreur" role="alert">{e.to_string()}</p> }.into_any(),
            _ => ().into_any(),
        }}
    }
}

fn etudiant_choisi(valeur: &str) -> Result<Uuid, String> {
    valeur
        .parse()
        .map_err(|_| "Choisissez l'étudiant.".to_string())
}

#[component]
fn Boursiers(annee: Uuid) -> impl IntoView {
    let eleve = RwSignal::new(String::new());
    let du = RwSignal::new(aujourdhui().to_string());
    let au = RwSignal::new(aujourdhui().to_string());
    let motif = RwSignal::new("situation_particuliere".to_string());
    let erreur = RwSignal::new(None::<String>);
    let ecr = Ecriture::nouveau(Callback::new(|_| {}));
    let boursier = move |declarer: bool| {
        let e = match etudiant_choisi(&eleve.get_untracked()) {
            Ok(e) => e,
            Err(m) => return erreur.set(Some(m)),
        };
        erreur.set(None);
        ecr.lancer(async move {
            session::client()
                .postbac_boursier(e, annee, declarer)
                .await?;
            Ok(if declarer {
                "Étudiant déclaré boursier."
            } else {
                "Déclaration retirée."
            }
            .to_string())
        });
    };
    let dispense = move |_| {
        let e = match etudiant_choisi(&eleve.get_untracked()) {
            Ok(e) => e,
            Err(m) => return erreur.set(Some(m)),
        };
        let (d, f) = match (
            date_saisie(&du.get_untracked()),
            date_saisie(&au.get_untracked()),
        ) {
            (Ok(d), Ok(f)) => (d, f),
            (Err(m), _) | (_, Err(m)) => return erreur.set(Some(m)),
        };
        erreur.set(None);
        let m = motif.get_untracked();
        ecr.lancer(async move {
            session::client().postbac_dispense(e, d, f, &m).await?;
            Ok("Dispense d'assiduité enregistrée (direction).".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="pc-bours">
            <h2 id="pc-bours" class="vs-section-titre">"Boursiers et dispenses"</h2>
            <p>"L'échelon de bourse n'est jamais enregistré. Une dispense est posée par la direction."</p>
            <div class="fgc-formulaire">
                <ChoixEtudiant id="pc-eleve" valeur=eleve/>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecr.en_cours on_click=Callback::new(move |_| boursier(true))>"Déclarer boursier"</Bouton>
                    <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(move |_| boursier(false))>"Retirer la déclaration"</Bouton>
                </div>
                <ChampTexte id="pc-du".to_string() libelle="Dispense du" valeur=du aide="AAAA-MM-JJ"/>
                <ChampTexte id="pc-au".to_string() libelle="au (inclus)" valeur=au aide="AAAA-MM-JJ"/>
                <Selection id="pc-motif".to_string() libelle="Motif de la dispense" valeur=motif options=options(&MOTIFS, libelle_motif)/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(dispense)>"Enregistrer la dispense"</Bouton>
                </div>
            </div>
        </section>
    }
}

#[component]
fn Justificatif(annee: Uuid, demandes: Demandes) -> impl IntoView {
    let eleve = RwSignal::new(String::new());
    let delai = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ecr = Ecriture::nouveau(Callback::new(move |_| demandes.refetch()));
    let demander = move |_| {
        let e = match etudiant_choisi(&eleve.get_untracked()) {
            Ok(e) => e,
            Err(m) => return erreur.set(Some(m)),
        };
        let saisi = delai.get_untracked();
        let j = match saisi.trim() {
            "" => None,
            t => match t.parse::<i64>() {
                Ok(j) => Some(j),
                Err(_) => {
                    return erreur.set(Some("Délai attendu en jours (nombre entier).".to_string()))
                }
            },
        };
        erreur.set(None);
        ecr.lancer(async move {
            let d = session::client()
                .postbac_justificatif_demander(e, annee, j)
                .await?;
            Ok(format!(
                "Justificatif demandé ; échéance le {}.",
                d.echeance.format("%d/%m/%Y")
            ))
        });
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="pc-just">
            <h2 id="pc-just" class="vs-section-titre">"Procédure contradictoire"</h2>
            <p>"Un défaut d'assiduité n'est signalé qu'après une demande de justificatif datée, conclue en défaveur de l'étudiant."</p>
            <div class="fgc-formulaire">
                <ChoixEtudiant id="pj-eleve" valeur=eleve/>
                <ChampTexte id="pj-delai".to_string() libelle="Délai de réponse (jours)" valeur=delai aide="Vide : le délai réglé par l'établissement."/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions"><Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(demander)>"Demander un justificatif"</Bouton></div>
            </div>
            {move || match demandes.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des demandes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| demandes.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune demande" message="Les demandes de justificatif apparaîtront ici."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>
                        {l.into_iter().map(|d| view! { <UneDemande demande=d ecriture=ecr/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

/// Champ de fichier : lit la pièce choisie et la remet à l'appelant (le serveur contrôle le type réel et la taille).
#[component]
pub(crate) fn DepotPiece(
    #[prop(into)] id: String,
    libelle: &'static str,
    envoyer: Callback<FichierDepotBody>,
) -> impl IntoView {
    let champ: NodeRef<Input> = NodeRef::new();
    let erreur = RwSignal::new(None::<String>);
    let choisir = move |_| {
        let Some(input) = champ.get_untracked() else {
            return;
        };
        leptos::task::spawn_local(async move {
            match lire_fichier_choisi(&input).await {
                Lecture::Fichier(f) => {
                    erreur.set(None);
                    envoyer.run(depot_fichier(&f.nom, &f.mime, &f.octets));
                }
                Lecture::Refuse(m) => erreur.set(Some(m)),
                Lecture::Aucun => {}
            }
        });
    };
    let pour = id.clone();
    view! {
        <div class="ui-champ">
            <label for=pour>{libelle}</label>
            <input id=id class="ui-champ__controle" type="file" accept="application/pdf,image/png,image/jpeg" node_ref=champ on:change=choisir/>
            {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
        </div>
    }
}

#[component]
fn UneDemande(demande: DemandeSuivieApi, ecriture: Ecriture) -> impl IntoView {
    let id = demande.id;
    let etat = match &demande.issue {
        Some(i) => libelle_issue(i),
        None if demande.repondue => "Réponse reçue, à conclure",
        None if demande.echue => "Sans réponse, délai dépassé",
        None => "En attente de réponse",
    };
    let ouverte = demande.issue.is_none();
    let issues = issues_possibles(demande.repondue, demande.echue);
    view! {
        <li>
            {format!("{} {}, réponse attendue le {} ", demande.nom, demande.prenom, demande.echeance.format("%d/%m/%Y"))}
            <Badge libelle=etat ton=TonEtat::Neutre/>
            {demande.reponse_texte.map(|t| view! { <p>"Réponse de l'étudiant : "{t}</p> })}
            {demande.piece.then(|| view! { <p><a href=lien_justificatif_crous(id) download="">"Télécharger la pièce jointe"</a></p> })}
            {(ouverte && !demande.piece).then(|| view! {
                <DepotPiece id=format!("pj-{id}") libelle="Joindre la pièce reçue" envoyer=Callback::new(move |f: FichierDepotBody| {
                    ecriture.lancer(async move {
                        session::client().postbac_justificatif_piece(id, f).await?;
                        Ok("Pièce jointe. Il reste à conclure.".to_string())
                    });
                })/>
            })}
            {ouverte.then(|| view! {
                <div class="fgc-actions">
                    {(!demande.repondue).then(|| view! {
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().postbac_justificatif_reponse(id).await?;
                                Ok("Réponse notée. Il reste à conclure.".to_string())
                            });
                        })>"Réponse reçue"</Bouton>
                    })}
                    {issues.into_iter().map(|i| view! {
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().postbac_justificatif_conclure(id, i).await?;
                                Ok(format!("Procédure conclue : {}.", libelle_issue(i)))
                            });
                        })>{libelle_issue(i)}</Bouton>
                    }).collect_view()}
                </div>
            })}
        </li>
    }
}

#[component]
fn Liste(annee: Uuid, demandes: Demandes) -> impl IntoView {
    let courante = RwSignal::new(None::<Uuid>);
    let erreur = RwSignal::new(None::<String>);
    let liste = LocalResource::new(move || async move {
        match courante.get() {
            None => Ok(None),
            Some(l) => session::client().postbac_liste(l).await.map(Some),
        }
    });
    let listes =
        LocalResource::new(move || async move { session::client().postbac_listes(annee).await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| {
        liste.refetch();
        listes.refetch();
    }));
    let preparer = move |_| {
        erreur.set(None);
        leptos::task::spawn_local(async move {
            match session::client().postbac_liste_preparer(annee).await {
                Ok(l) => {
                    courante.set(Some(l));
                    listes.refetch();
                }
                Err(e) => erreur.set(Some(e.to_string())),
            }
        });
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="pc-liste">
            <h2 id="pc-liste" class="vs-section-titre">"Liste CROUS"</h2>
            {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
            <div class="fgc-actions"><Bouton variante=Variante::Secondaire on_click=Callback::new(preparer)>"Préparer ou rouvrir la liste"</Bouton></div>
            {move || match listes.get() {
                Some(Ok(l)) if !l.is_empty() => view! {
                    <h3>"Listes de l'année"</h3>
                    <ul>
                        {l.into_iter().map(|x| {
                            let id = x.id;
                            view! {
                                <li>
                                    {format!("Préparée le {}, {} ligne(s) : {} ", x.preparee_le.format("%d/%m/%Y"), x.lignes, etat_liste(x.signee, x.transmise))}
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| courante.set(Some(id)))>"Ouvrir"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
                Some(Err(e)) => view! { <p class="fgc-erreur" role="alert">{e.to_string()}</p> }.into_any(),
                _ => ().into_any(),
            }}
            {move || match (courante.get(), liste.get()) {
                (None, _) | (_, Some(Ok(None))) => view! { <EtatVide titre="Aucune liste ouverte" message="Préparez la liste de l'année pour y ajouter des lignes."/> }.into_any(),
                (_, None) => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                (_, Some(Err(e))) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                (Some(id), Some(Ok(Some(l)))) => view! { <UneListe id=id liste=l ecriture=ecr demandes=demandes/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn UneListe(
    id: Uuid,
    liste: ListeCrousApi,
    ecriture: Ecriture,
    demandes: Demandes,
) -> impl IntoView {
    let figee = liste.signee;
    let (signee, transmise) = (liste.signee, liste.transmise);
    let nombre = liste.lignes.len();
    view! {
        <article class="carte pile">
            <p><Badge libelle=etat_liste(signee, transmise) ton=TonEtat::Neutre/>" — "{nombre}" ligne(s)."</p>
            {if liste.lignes.is_empty() {
                view! { <EtatVide titre="Liste vide" message="Aucun signalement pour l'instant."/> }.into_any()
            } else {
                view! {
                    <ul>
                        {liste
                            .lignes
                            .into_iter()
                            .map(|x| {
                                let lid = x.id;
                                view! {
                                    <li>
                                        {format!("{} {} — {}, fait du {}", x.nom, x.prenom, libelle_nature(&x.nature), x.date_fait.format("%d/%m/%Y"))}
                                        <p>{etat_information(x.informe_le, x.repondre_avant, x.delai_ecoule)}</p>
                                        {x.observation.clone().map(|t| view! { <p>"Observations de l'étudiant : "{t}</p> })}
                                        {(!figee && x.informe_le.is_none()).then(|| view! { <Informer ligne=lid ecriture=ecriture/> })}
                                        {(!figee).then(|| view! {
                                            " "
                                            <Bouton
                                                variante=Variante::Secondaire
                                                en_cours=ecriture.en_cours
                                                on_click=Callback::new(move |_| {
                                                    ecriture.lancer(async move {
                                                        session::client().postbac_liste_retirer(lid).await?;
                                                        Ok("Ligne retirée.".to_string())
                                                    });
                                                })
                                            >"Retirer"</Bouton>
                                        })}
                                    </li>
                                }
                            })
                            .collect_view()}
                    </ul>
                }
                .into_any()
            }}
            {(!figee).then(|| view! { <FormLigne liste=id ecriture=ecriture demandes=demandes/> })}
            {(!signee).then(|| view! {
                <EtapeConfirmee liste=id ecriture=ecriture transmettre=false nombre=nombre/>
            })}
            {(signee && !transmise).then(|| view! {
                <EtapeConfirmee liste=id ecriture=ecriture transmettre=true nombre=nombre/>
            })}
        </article>
    }
}

/// Où en est l'information préalable d'une ligne (R-PBA42).
pub fn etat_information(
    informe: Option<chrono::NaiveDate>,
    avant: Option<chrono::NaiveDate>,
    ecoule: bool,
) -> String {
    match (informe, avant) {
        (Some(i), Some(a)) if !ecoule => format!(
            "Informé le {}, observations attendues jusqu'au {}.",
            i.format("%d/%m/%Y"),
            a.format("%d/%m/%Y")
        ),
        (Some(i), _) => format!("Informé le {}, délai écoulé.", i.format("%d/%m/%Y")),
        _ => "Pas encore informé : la liste ne peut pas être signée.".to_string(),
    }
}

/// Information préalable de l'étudiant porté sur la liste.
#[component]
fn Informer(ligne: Uuid, ecriture: Ecriture) -> impl IntoView {
    let informer = move |canal: &'static str| {
        ecriture.lancer(async move {
            session::client()
                .postbac_liste_informer(ligne, canal)
                .await?;
            Ok("Étudiant informé.".to_string())
        });
    };
    view! {
        <div class="fgc-actions">
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| informer("application"))>"Informer dans l'ENT"</Bouton>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| informer("courrier"))>"Informé par courrier"</Bouton>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| informer("main_propre"))>"Informé en main propre"</Bouton>
        </div>
    }
}

/// Signature ou transmission : définitives, donc en deux temps.
#[component]
fn EtapeConfirmee(
    liste: Uuid,
    ecriture: Ecriture,
    transmettre: bool,
    nombre: usize,
) -> impl IntoView {
    let demandee = RwSignal::new(false);
    let preuve = RwSignal::new(None::<FichierDepotBody>);
    let (action, avertissement, fait) = if transmettre {
        (
            "Constater la transmission",
            format!("Confirmer que la liste de {nombre} ligne(s) a été transmise au CROUS ? Ce constat est définitif."),
            "Transmission constatée.",
        )
    } else {
        (
            "Signer la liste (direction)",
            format!("Signer la liste de {nombre} ligne(s) ? Elle sera figée : aucune ligne ne pourra être ajoutée ni retirée."),
            "Liste signée et figée par la direction.",
        )
    };
    view! {
        {move || if demandee.get() {
            view! {
                <p role="alert">{avertissement.clone()}</p>
                {transmettre.then(|| view! {
                    <DepotPiece id=format!("preuve-{liste}") libelle="Preuve d'envoi (facultative)" envoyer=Callback::new(move |f: FichierDepotBody| preuve.set(Some(f)))/>
                })}
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            match preuve.get_untracked() {
                                Some(f) if transmettre => session::client().postbac_liste_transmettre_avec_piece(liste, f).await?,
                                _ => session::client().postbac_liste_etape(liste, transmettre).await?,
                            }
                            Ok(fait.to_string())
                        });
                    })>"Confirmer"</Bouton>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| demandee.set(false))>"Annuler"</Bouton>
                </div>
            }.into_any()
        } else {
            view! {
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| demandee.set(true))>{action}</Bouton>
                </div>
            }.into_any()
        }}
    }
}

#[component]
fn FormLigne(liste: Uuid, ecriture: Ecriture, demandes: Demandes) -> impl IntoView {
    let eleve = RwSignal::new(String::new());
    let nature = RwSignal::new("defaut_assiduite".to_string());
    let jour = RwSignal::new(aujourdhui().to_string());
    let demande = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    Effect::new(move |_| {
        eleve.track();
        nature.track();
        demande.set(String::new());
    });
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let e = match etudiant_choisi(&eleve.get_untracked()) {
            Ok(e) => e,
            Err(m) => return erreur.set(Some(m)),
        };
        let d = match date_saisie(&jour.get_untracked()) {
            Ok(d) => d,
            Err(m) => return erreur.set(Some(m)),
        };
        let dem = demande.get_untracked().parse::<Uuid>().ok();
        erreur.set(None);
        let n = nature.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .postbac_liste_ajouter(liste, e, &n, d, dem)
                .await?;
            Ok("Ligne ajoutée à la liste.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Ajouter une ligne"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChoixEtudiant id=format!("pl-e-{liste}") valeur=eleve/>
                <Selection id=format!("pl-n-{liste}") libelle="Nature" valeur=nature options=options(&NATURES, libelle_nature)/>
                <ChampTexte id=format!("pl-j-{liste}") libelle="Date du fait" valeur=jour aide="AAAA-MM-JJ" requis=true/>
                {move || (nature.get() == "defaut_assiduite").then(|| {
                    let l = demandes.get().and_then(Result::ok).unwrap_or_default();
                    let options = demandes_citables(&l, &eleve.get());
                    view! { <Selection id=format!("pl-d-{liste}") libelle="Demande de justificatif conclue" valeur=demande options=options/> }
                })}
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions"><Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Ajouter"</Bouton></div>
            </form>
        </details>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn libelles_de_la_liste() {
        assert_eq!(libelle_nature("defaut_assiduite"), "Défaut d'assiduité");
        assert_eq!(libelle_motif("stage_etranger"), "Stage à l'étranger");
        assert_eq!(libelle_issue("sans_reponse"), "Sans réponse dans le délai");
        for n in NATURES {
            assert!(!libelle_nature(n).is_empty());
        }
    }

    #[test]
    fn issues_selon_la_reponse_et_le_delai() {
        assert_eq!(issues_possibles(false, false), ["justifie"]);
        assert_eq!(issues_possibles(true, true), ["justifie", "non_justifie"]);
        assert_eq!(
            issues_possibles(false, true),
            ["justifie", "non_justifie", "sans_reponse"]
        );
    }

    #[test]
    fn information_prealable() {
        let d = chrono::NaiveDate::from_ymd_opt(2026, 11, 2);
        assert!(etat_information(None, None, false).starts_with("Pas encore"));
        assert!(etat_information(d, d, false).contains("jusqu'au"));
        assert!(etat_information(d, d, true).ends_with("délai écoulé."));
    }

    #[test]
    fn etat_de_la_liste() {
        assert_eq!(etat_liste(false, false), "En préparation");
        assert_eq!(etat_liste(true, false), "Signée, figée");
        assert_eq!(etat_liste(true, true), "Transmise au CROUS");
    }
}
