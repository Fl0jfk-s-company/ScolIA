//! Pilotage des stages (socle 39, lot ST11) : tableau par classe et période (`/web/stages/pilotage`), organismes
//! connus et relance, journal de recherche de l'élève (`/web/stages/recherche[/:eleve]`).

use chrono::NaiveDate;
use ent_types::stages::FiltrePeriodesStage;
use ent_types::stages_pilotage::*;
use ent_web_ui::{
    Badge, Bouton, ChampTexte, EnTetePage, EtatVide, LienBouton, Selection, Squelette, TonEtat,
    Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use super::college::periodes_options;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;
use crate::noyau::temps::date_en_phrase;

fn choix(l: &[(&str, &str)]) -> Vec<(String, String)> {
    l.iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

fn rempli(s: String) -> Option<String> {
    Some(s.trim().to_string()).filter(|s| !s.is_empty())
}

// ───────────────────────── Tableau de pilotage ─────────────────────────

#[component]
pub fn PagePilotage() -> impl IntoView {
    let classe = RwSignal::new(String::new());
    let filtre = RwSignal::new(FiltrePilotageStages::default());
    let donnees = LocalResource::new(move || {
        let f = filtre.get();
        async move { session::client().stages_pilotage(&f).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let filtrer = move |_| {
        filtre.set(FiltrePilotageStages {
            periode_id: None,
            classe: rempli(classe.get_untracked()),
        });
    };
    let exporter = move |_| {
        let f = filtre.get_untracked();
        ecriture.lancer(async move {
            let octets = session::client().stages_pilotage_export(&f).await?;
            enregistrer_telechargement("stages-pilotage.csv", "text/csv", &octets)
                .map_err(ent_web_api::ApiError::Invalide)?;
            Ok("Tableau exporté.".to_string())
        });
    };
    view! {
        <Title text="Pilotage des stages"/>
        <EnTetePage
            surtitre="Stages".to_string()
            titre="Pilotage".to_string()
            sous_titre="Où en sont les élèves de chaque classe et de chaque période, et qui reste sans stage.".to_string()
        >
            <LienBouton href="/web/stages" variante=Variante::Secondaire>"Retour aux stages"</LienBouton>
        </EnTetePage>
        <RetourEcriture ecriture=ecriture/>
        <ChampTexte id="stg-pil-classe" libelle="Classe (vide : toutes)" valeur=classe/>
        <div class="stg-actions">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(filtrer)>"Afficher"</Bouton>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(exporter)>"Exporter (CSV)"</Bouton>
        </div>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement du tableau…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(t)) if t.lignes.is_empty() => view! {
                <EtatVide titre="Rien à suivre" message="Les périodes publiées et les dossiers de stage apparaîtront ici."/>
            }.into_any(),
            Some(Ok(t)) => view! { <Tableau t=t/> }.into_any(),
        }}
        <CoursTouches/>
        <Organismes/>
    }
}

#[component]
fn Tableau(t: PilotageStagesDto) -> impl IntoView {
    view! {
        <ul class="stg-liste">
            {t.lignes.into_iter().map(|l| {
                let titre = format!(
                    "{} · {}",
                    l.periode.clone().unwrap_or_else(|| "Sans période".to_string()),
                    l.classe.clone().unwrap_or_else(|| "Sans classe".to_string()),
                );
                let detail = format!(
                    "{} attendus, {} avec un lieu, {} signés, {} visités, {} évalués, {} attestations",
                    l.attendus, l.trouves, l.signes, l.visites_faites, l.evaluations, l.attestations,
                );
                view! {
                    <li class="stg-carte">
                        <strong>{titre}</strong>
                        <p>{detail}</p>
                        {(l.visites_en_retard > 0).then(|| view! {
                            <Badge libelle=format!("{} visites en retard", l.visites_en_retard) ton=TonEtat::Mal/>
                        })}
                        {(l.attestations_en_retard > 0).then(|| view! {
                            <Badge libelle=format!("{} attestations en retard", l.attestations_en_retard) ton=TonEtat::Mal/>
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
        <h2 class="stg-titre-section">"Élèves sans stage"</h2>
        {t.sans_stage.is_empty().then(|| view! { <p>"Tous les élèves attendus ont un lieu."</p> })}
        <ul class="stg-liste">
            {t.sans_stage.into_iter().map(|e| {
                let demarches = match e.derniere_demarche {
                    Some(d) => format!("{} démarches, la dernière le {}", e.demarches, date_en_phrase(d)),
                    None => "Aucune démarche notée".to_string(),
                };
                view! {
                    <li class="stg-carte">
                        <strong>{e.eleve.clone()}</strong>
                        {e.classe.clone().map(|c| format!(" · {c}"))}
                        {e.periode.clone().map(|p| format!(" · {p}"))}
                        <p class="texte-attenue">{demarches}</p>
                        {(!e.avec_referent).then(|| view! { <Badge libelle="Sans référent".to_string() ton=TonEtat::Mal/> })}
                        <a href=format!("/web/stages/recherche/{}", e.eleve_id)>"Journal de recherche"</a>
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

fn duree(minutes: u32) -> String {
    match minutes % 60 {
        0 => format!("{} h", minutes / 60),
        m => format!("{} h {m:02}", minutes / 60),
    }
}

#[component]
fn CoursTouches() -> impl IntoView {
    let periode = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let filtre = RwSignal::new(None::<FiltreImpactEdtStages>);
    let periodes = LocalResource::new(move || async move {
        session::client()
            .stages_periodes(&FiltrePeriodesStage::default())
            .await
    });
    let impact = LocalResource::new(move || {
        let f = filtre.get();
        async move {
            match f {
                Some(f) => session::client().stages_impact_edt(&f).await.map(Some),
                None => Ok(None),
            }
        }
    });
    let voir = move |_| {
        filtre.set(
            Uuid::parse_str(&periode.get_untracked())
                .ok()
                .map(|periode_id| FiltreImpactEdtStages {
                    periode_id,
                    du: du.get_untracked().parse().ok(),
                    au: au.get_untracked().parse().ok(),
                }),
        );
    };
    let lignes = |titre: &'static str, l: Vec<LigneImpactEdtDto>| {
        view! {
            <h3>{titre}</h3>
            <ul class="stg-liste">
                {l.into_iter().map(|x| view! {
                    <li class="stg-carte">
                        <strong>{x.libelle}</strong>
                        <p>{format!("{} cours, {}", x.seances, duree(x.minutes))}</p>
                    </li>
                }).collect_view()}
            </ul>
        }
    };
    view! {
        <h2 class="stg-titre-section">"Cours touchés par une période"</h2>
        {move || match periodes.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement des périodes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| periodes.refetch())/> }.into_any(),
            Some(Ok(l)) => view! {
                <Selection id="stg-edt-periode" libelle="Période".to_string() valeur=periode options=periodes_options(&l)/>
            }.into_any(),
        }}
        <ChampTexte id="stg-edt-du" libelle="Simuler à partir du (facultatif)" genre="date" valeur=du/>
        <ChampTexte id="stg-edt-au" libelle="Jusqu'au (facultatif)" genre="date" valeur=au/>
        <Bouton variante=Variante::Secondaire on_click=Callback::new(voir)>"Voir les cours touchés"</Bouton>
        {move || match impact.get() {
            None => view! { <Squelette lignes=2 libelle="Calcul…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| impact.refetch())/> }.into_any(),
            Some(Ok(None)) => ().into_any(),
            Some(Ok(Some(i))) if i.classes.is_empty() => view! {
                <p class="texte-attenue">"Aucun cours libéré sur ces dates : il faut qu'un cours ait tout son public en stage et que l'emploi du temps soit publié."</p>
            }.into_any(),
            Some(Ok(Some(i))) => view! {
                <p>{format!(
                    "Du {} au {} : {} cours libèreraient une salle.",
                    date_en_phrase(i.du),
                    date_en_phrase(i.au),
                    i.seances_avec_salle,
                )}</p>
                {(i.seances_effectif_reduit > 0).then(|| view! {
                    <p>{format!("{} cours gardent une partie de leurs élèves.", i.seances_effectif_reduit)}</p>
                })}
                {lignes("Par classe", i.classes)}
                {lignes("Par intervenant", i.intervenants)}
            }.into_any(),
        }}
    }
}

#[component]
fn Organismes() -> impl IntoView {
    let saisie = RwSignal::new(String::new());
    let code_postal = RwSignal::new(String::new());
    let liste = LocalResource::new(move || {
        let cp = code_postal.get();
        async move { session::client().stages_historique_organismes(&cp).await }
    });
    view! {
        <h2 class="stg-titre-section">"Organismes qui ont déjà accueilli"</h2>
        <ChampTexte id="stg-pil-cp" libelle="Début du code postal (proximité)" valeur=saisie/>
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| code_postal.set(saisie.get_untracked()))>"Chercher"</Bouton>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des organismes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun organisme."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="stg-liste">
                    {l.into_iter().map(|o| {
                        let lieu = [o.code_postal.clone(), o.commune.clone()].into_iter().flatten().collect::<Vec<_>>().join(" ");
                        let note = o.accueil_dixiemes.map(|n| format!(", accueil noté {},{} sur 4", n / 10, n % 10)).unwrap_or_default();
                        let relance = match (o.derniere_sollicitation, o.derniere_reponse.as_deref()) {
                            (Some(d), None) => Some(format!("Sollicité le {}, sans réponse", date_en_phrase(d))),
                            (Some(_), Some("oui")) => Some(match o.places {
                                Some(p) => format!("Accueillera encore ({p} places)"),
                                None => "Accueillera encore".to_string(),
                            }),
                            (Some(_), Some("non")) => Some("N'accueillera pas".to_string()),
                            (Some(_), Some(_)) => Some("Accueillera peut-être".to_string()),
                            (None, _) => None,
                        };
                        view! {
                            <li class="stg-carte">
                                <a href=format!("/web/stages/organismes/{}", o.organisme_id)>{o.organisme.clone()}</a>
                                {format!(" · {lieu}")}
                                <p>{format!("{} accueils, {} élèves{note}", o.accueils, o.eleves)}</p>
                                {relance.map(|r| view! { <p class="texte-attenue">{r}</p> })}
                                {(o.etat != "actif").then(|| view! { <Badge libelle="Non actif".to_string() ton=TonEtat::Mal/> })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

// ───────────────────────── Sollicitations, sur la fiche d'un organisme ─────────────────────────

#[component]
pub fn BlocSollicitations(organisme: Uuid, ecriture: Ecriture) -> impl IntoView {
    let contacts =
        LocalResource::new(
            move || async move { session::client().stages_contacts(organisme).await },
        );
    let historique = LocalResource::new(move || async move {
        session::client().stages_sollicitations(organisme).await
    });
    let contact = RwSignal::new(String::new());
    let message = RwSignal::new(String::new());
    let envoyer = move |_| {
        let Ok(contact_id) = Uuid::parse_str(&contact.get_untracked()) else {
            ecriture
                .erreur
                .set(Some("Choisissez le contact.".to_string()));
            return;
        };
        let b = SolliciterBody {
            contact_id,
            message: rempli(message.get_untracked()),
        };
        ecriture.lancer(async move {
            let parti = session::client().stages_solliciter(organisme, &b).await?;
            Ok(if parti {
                "Courriel envoyé.".to_string()
            } else {
                "Sollicitation notée, mais le courriel n'est pas parti : appelez le contact."
                    .to_string()
            })
        });
    };
    view! {
        <h2 class="stg-titre-section">"Accueillerez-vous encore ?"</h2>
        {move || contacts.get().map(|r| match r {
            Ok(l) => {
                let mut options = vec![(String::new(), "Choisir un contact".to_string())];
                options.extend(l.iter().filter(|c| c.actif && c.email.is_some()).map(|c| {
                    (c.id.to_string(), format!("{} {}", c.prenom, c.nom))
                }));
                view! {
                    <Selection id="stg-so-contact" libelle="Contact" valeur=contact options=options/>
                    <ZoneTexte id="stg-so-message" libelle="Mot ajouté au courriel (facultatif)" valeur=message/>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>"Envoyer la demande"</Bouton>
                }.into_any()
            }
            Err(e) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| contacts.refetch())/> }.into_any(),
        })}
        {move || historique.get().map(|r| match r {
            Ok(l) => view! {
                <ul class="stg-liste">
                    {l.into_iter().map(|s| view! { <Sollicitation s=s ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
            Err(e) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| historique.refetch())/> }.into_any(),
        })}
    }
}

#[component]
fn Sollicitation(s: SollicitationDto, ecriture: Ecriture) -> impl IntoView {
    let id = s.id;
    let reponse = RwSignal::new(s.reponse.clone().unwrap_or_else(|| "oui".to_string()));
    let places = RwSignal::new(s.places.map(|p| p.to_string()).unwrap_or_default());
    let repondre = move |_| {
        let b = ReponseSollicitationBody {
            reponse: reponse.get_untracked(),
            places: places.get_untracked().trim().parse().ok(),
            note: None,
        };
        ecriture.lancer(async move {
            session::client()
                .stages_repondre_sollicitation(id, &b)
                .await?;
            Ok("Réponse notée.".to_string())
        });
    };
    view! {
        <li class="stg-carte">
            <p>{format!("{} à {}", date_en_phrase(s.envoyee_le), s.contact)}</p>
            {(!s.courriel_envoye).then(|| view! { <Badge libelle="Courriel non parti".to_string() ton=TonEtat::Mal/> })}
            <Selection id=format!("stg-so-rep-{id}") libelle="Réponse" valeur=reponse
                options=choix(&[("oui", "Oui"), ("non", "Non"), ("peut_etre", "Peut-être")])/>
            <ChampTexte id=format!("stg-so-pl-{id}") libelle="Places" valeur=places genre="number"/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(repondre)>"Noter la réponse"</Bouton>
        </li>
    }
}

// ───────────────────────── Journal de recherche ─────────────────────────

fn libelle_resultat(r: &str) -> &'static str {
    match r {
        "entretien" => "Entretien",
        "acceptee" => "Acceptée",
        "refusee" => "Refusée",
        "sans_reponse" => "Sans réponse",
        _ => "En attente",
    }
}

fn resultats() -> Vec<(String, String)> {
    [
        "en_attente",
        "entretien",
        "acceptee",
        "refusee",
        "sans_reponse",
    ]
    .iter()
    .map(|r| (r.to_string(), libelle_resultat(r).to_string()))
    .collect()
}

/// L'élève connecté ou les enfants du responsable.
#[component]
pub fn PageRecherche() -> impl IntoView {
    let liste =
        LocalResource::new(|| async { session::client().stages_mes_eleves_recherche().await });
    view! {
        <Title text="Recherche de stage"/>
        <EnTetePage
            surtitre="Stages".to_string()
            titre="Mes démarches de recherche".to_string()
            sous_titre="Les entreprises contactées et leurs réponses, visibles de la famille et de l'équipe.".to_string()
        />
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun élève" message="Ce compte ne suit la recherche d'aucun élève."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="stg-liste">
                    {l.into_iter().map(|e| view! {
                        <li class="stg-carte"><a href=format!("/web/stages/recherche/{}", e.eleve_id)>{e.eleve}</a></li>
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
pub fn PageJournalRecherche() -> impl IntoView {
    let params = use_params_map();
    let eleve = move || {
        params
            .read()
            .get("eleve")
            .and_then(|s| Uuid::parse_str(&s).ok())
    };
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let journal = LocalResource::new(move || {
        let _ = version.get();
        let eleve = eleve();
        async move {
            match eleve {
                Some(e) => session::client()
                    .stages_journal_recherche(e)
                    .await
                    .map(|j| Some((e, j))),
                None => Ok(None),
            }
        }
    });
    view! {
        <Title text="Journal de recherche"/>
        <EnTetePage
            surtitre="Stages".to_string()
            titre="Journal de recherche".to_string()
            sous_titre="Entreprises contactées, moyen, réponse.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || match journal.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement du journal…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| journal.refetch())/> }.into_any(),
            Some(Ok(None)) => view! { <EtatVide titre="Élève introuvable" message="Ce lien ne désigne aucun élève."/> }.into_any(),
            Some(Ok(Some((e, j)))) => view! { <Journal eleve=e j=j ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Journal(eleve: Uuid, j: JournalRechercheDto, ecriture: Ecriture) -> impl IntoView {
    let peut = j.peut_noter;
    view! {
        {j.demarches.is_empty().then(|| view! { <p class="texte-attenue">"Aucune démarche notée."</p> })}
        <ul class="stg-liste">
            {j.demarches.into_iter().map(|d| view! { <Demarche eleve=eleve d=d peut=peut ecriture=ecriture/> }).collect_view()}
        </ul>
        {peut.then(|| view! { <NouvelleDemarche eleve=eleve ecriture=ecriture/> })}
    }
}

#[component]
fn Demarche(eleve: Uuid, d: DemarcheDto, peut: bool, ecriture: Ecriture) -> impl IntoView {
    let id = d.id;
    let resultat = RwSignal::new(d.resultat.clone());
    let changer = move |_| {
        let b = ResultatDemarcheBody {
            resultat: resultat.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client()
                .stages_resultat_demarche(eleve, id, &b)
                .await?;
            Ok("Réponse notée.".to_string())
        });
    };
    view! {
        <li class="stg-carte">
            <strong>{d.entreprise.clone()}</strong>
            {format!(" · {} · {}", date_en_phrase(d.contactee_le), libelle_resultat(&d.resultat))}
            {d.note.clone().map(|n| view! { <p>{n}</p> })}
            {peut.then(|| view! {
                <Selection id=format!("stg-de-res-{id}") libelle="Réponse" valeur=resultat options=resultats()/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(changer)>"Mettre à jour"</Bouton>
            })}
        </li>
    }
}

#[component]
fn NouvelleDemarche(eleve: Uuid, ecriture: Ecriture) -> impl IntoView {
    let entreprise = RwSignal::new(String::new());
    let jour = RwSignal::new(String::new());
    let moyen = RwSignal::new("courriel".to_string());
    let resultat = RwSignal::new("en_attente".to_string());
    let note = RwSignal::new(String::new());
    let noter = move |_| {
        let Ok(contactee_le) = NaiveDate::parse_from_str(&jour.get_untracked(), "%Y-%m-%d") else {
            ecriture
                .erreur
                .set(Some("Choisissez le jour de la démarche.".to_string()));
            return;
        };
        let b = NoterDemarcheBody {
            entreprise: entreprise.get_untracked(),
            contactee_le,
            moyen: moyen.get_untracked(),
            resultat: resultat.get_untracked(),
            note: rempli(note.get_untracked()),
        };
        ecriture.lancer(async move {
            session::client().stages_noter_demarche(eleve, &b).await?;
            Ok("Démarche notée.".to_string())
        });
    };
    view! {
        <h2 class="stg-titre-section">"Noter une démarche"</h2>
        <ChampTexte id="stg-de-ent" libelle="Entreprise contactée" valeur=entreprise/>
        <ChampTexte id="stg-de-jour" libelle="Jour" valeur=jour genre="date"/>
        <Selection id="stg-de-moyen" libelle="Moyen" valeur=moyen
            options=choix(&[("courriel", "Courriel"), ("telephone", "Téléphone"), ("visite", "Visite sur place"), ("courrier", "Courrier"), ("autre", "Autre")])/>
        <Selection id="stg-de-resultat" libelle="Réponse" valeur=resultat options=resultats()/>
        <ZoneTexte id="stg-de-note" libelle="Note" valeur=note/>
        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(noter)>"Noter"</Bouton>
    }
}
