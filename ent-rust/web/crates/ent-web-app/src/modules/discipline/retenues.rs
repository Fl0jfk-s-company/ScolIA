//! Retenues (socle 13, lot D2) : planning des séances, liste du surveillant et pointage.
//!
//! | Écran | Adresse | Qui |
//! |---|---|---|
//! | Planning des séances de retenue | `/web/discipline/retenues` | `discipline.retenues.gerer` |
//! | Une séance : liste du surveillant, pointage, clôture, annulation | `/web/discipline/retenues/:id` | gestion ; le surveillant pointe sa séance |
//!
//! Règles d'écran : la liste du surveillant n'a **ni motif ni donneur** (R-DS5) et l'écran n'en ajoute pas ;
//! la présence n'est **jamais** « présent » par défaut (un oubli ne doit pas valider une punition) ; seules les
//! lignes choisies et modifiées partent ; l'annulation d'une séance prévient les familles en une fois, l'écran le dit
//! avant de confirmer.

use ent_types::discipline_d2::{ListeRetenueDto, SeanceRetenueDto};
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, Confirmation, Dialogue, EnTetePage, EtatVide,
    LienBouton, Niveau, Selection, Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use super::creation_retenues::CreationRetenues;
use super::modele_d2::{
    choix_initial, fenetre_planning, fenetre_valide, libelle_etat_seance, libelle_presence,
    libelle_seance, lien_seance, motif_recevable, places, pointage_ouvert, pointages,
    sans_presence, seances_proposables, ChoixLigne, PRESENCES,
};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

fn ton_seance(etat: &str) -> TonEtat {
    match etat {
        "tenue" => TonEtat::Ok,
        "planifiee" => TonEtat::Info,
        _ => TonEtat::Neutre,
    }
}

#[component]
pub fn PagePlanningRetenues() -> impl IntoView {
    let moteur = crate::noyau::coquille::use_droits_moteur();
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let fenetre = RwSignal::new(None::<(chrono::NaiveDate, chrono::NaiveDate)>);
    let erreur = RwSignal::new(None::<String>);
    // Les dates du jour sont posées après l'hydratation, jamais dans le HTML du serveur.
    Effect::new(move |_| {
        if du.get_untracked().is_empty() {
            let (d, a) = fenetre_planning(aujourdhui());
            du.set(d.to_string());
            au.set(a.to_string());
            fenetre.set(Some((d, a)));
        }
    });
    let afficher = move |_| match fenetre_valide(&du.get(), &au.get()) {
        Ok(f) => {
            erreur.set(None);
            fenetre.set(Some(f));
        }
        Err(m) => erreur.set(Some(m.to_string())),
    };
    let planning = LocalResource::new(move || {
        let f = fenetre.get();
        async move {
            match f {
                Some((d, a)) => session::client()
                    .discipline_planning_retenues(d, a)
                    .await
                    .map(Some),
                None => Ok(None),
            }
        }
    });
    view! {
        <Title text="Séances de retenue"/>
        <EnTetePage
            surtitre="Vie scolaire".to_string()
            titre="Séances de retenue".to_string()
            sous_titre="Les séances prévues, leur remplissage et leur état.".to_string()
        >
            <LienBouton href="/web/discipline/punitions/a-suivre" variante=Variante::Secondaire>"Punitions à suivre"</LienBouton>
        </EnTetePage>
        <div class="dis-ligne">
            <ChampTexte id="ret-du".to_string() libelle="Du".to_string() valeur=du genre="date"/>
            <ChampTexte id="ret-au".to_string() libelle="Au".to_string() valeur=au genre="date"
                erreur=Signal::derive(move || erreur.get())/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(afficher)>"Afficher"</Bouton>
        </div>
        {move || match planning.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des séances…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| planning.refetch())/>
            }.into_any(),
            Some(Ok(None)) => ().into_any(),
            Some(Ok(Some(l))) if l.is_empty() => view! {
                <EtatVide titre="Aucune séance" message="Aucune séance de retenue sur cette période."/>
            }.into_any(),
            Some(Ok(Some(l))) => view! { <TableSeances lignes=l/> }.into_any(),
        }}
        {move || moteur.get().a("discipline.retenues.gerer").then(|| view! {
            <CreationRetenues apres=Callback::new(move |_| planning.refetch())/>
        })}
    }
}

#[component]
fn TableSeances(lignes: Vec<SeanceRetenueDto>) -> impl IntoView {
    view! {
        <table class="ui-tableau dis-tableau">
            <caption class="ui-sr">"Séances de retenue : date, lieu, places, état"</caption>
            <thead>
                <tr>
                    <th scope="col">"Séance"</th>
                    <th scope="col">"Places"</th>
                    <th scope="col">"État"</th>
                </tr>
            </thead>
            <tbody>
                {lignes.into_iter().map(|s| view! {
                    <tr>
                        <th scope="row"><a href=lien_seance(s.id)>{libelle_seance(&s)}</a></th>
                        <td>{places(&s)}</td>
                        <td><Badge libelle=libelle_etat_seance(&s.etat).to_string() ton=ton_seance(&s.etat)/></td>
                    </tr>
                }).collect_view()}
            </tbody>
        </table>
    }
}

#[component]
pub fn PageSeanceRetenue() -> impl IntoView {
    let params = use_params_map();
    let id = move || {
        params
            .read()
            .get("id")
            .and_then(|s| Uuid::parse_str(&s).ok())
    };
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move {
            match id() {
                Some(i) => session::client().discipline_liste_retenue(i).await,
                None => Err(ApiError::Introuvable("identifiant invalide".into())),
            }
        }
    });
    view! {
        <Title text="Séance de retenue"/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement de la séance…"/> }.into_any(),
            Some(Err(ApiError::Introuvable(_))) => view! {
                <EtatVide titre="Séance introuvable" message="Elle n'existe pas, ou vous n'y avez pas accès.">
                    <LienBouton href="/web/discipline/retenues" variante=Variante::Secondaire>"Retour au planning"</LienBouton>
                </EtatVide>
            }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
            }.into_any(),
            Some(Ok(l)) => view! { <FicheSeance l=l version=version/> }.into_any(),
        }}
    }
}

#[component]
fn FicheSeance(l: ListeRetenueDto, version: RwSignal<u32>) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let seance = l.seance.clone();
    let id = seance.id;
    let ouverte = seance.etat == "planifiee";
    let pointable = ouverte && pointage_ouvert(seance.debut, chrono::Utc::now());
    let choix = RwSignal::new(
        l.lignes
            .iter()
            .map(choix_initial)
            .collect::<Vec<ChoixLigne>>(),
    );
    let lignes = StoredValue::new(l.lignes.clone());
    let confirmer_clore = RwSignal::new(false);
    let annulation = RwSignal::new(false);

    let pointer = move |_| {
        let a_envoyer = lignes.with_value(|l| pointages(l, &choix.get()));
        if a_envoyer.is_empty() {
            ecriture.erreur.set(Some(
                "Aucun changement à enregistrer : choisissez une présence.".into(),
            ));
            return;
        }
        ecriture.lancer(async move {
            session::client()
                .discipline_pointer_retenue(id, &a_envoyer)
                .await
                .map(|_| format!("{} présence(s) enregistrée(s).", a_envoyer.len()))
        });
    };
    let clore = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client()
                .discipline_clore_seance(id)
                .await
                .map(|_| "Séance close.".to_string())
        });
    });
    let manquantes = move || sans_presence(&choix.get());

    view! {
        <EnTetePage
            surtitre="Séance de retenue".to_string()
            titre=libelle_seance(&seance)
            sous_titre=format!("{} · {}", places(&seance), libelle_etat_seance(&seance.etat))
        >
            <LienBouton href="/web/discipline/retenues" variante=Variante::Secondaire>"Planning"</LienBouton>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                #[cfg(feature = "hydrate")]
                if let Some(w) = web_sys::window() {
                    let _ = w.print();
                }
            })>"Imprimer la liste"</Bouton>
        </EnTetePage>
        <RetourEcriture ecriture=ecriture/>
        <Alerte niveau=Niveau::Info titre="Liste du surveillant".to_string()>
            <p>"Seuls le nom, la classe, le travail et la durée figurent ici : jamais le motif ni la personne qui a puni."</p>
        </Alerte>
        {if l.lignes.is_empty() {
            view! { <EtatVide titre="Aucun élève" message="Personne n'est encore affecté à cette séance."/> }.into_any()
        } else {
            view! {
                <ul class="dis-personnes" aria-label="Élèves de la séance">
                    {l.lignes.into_iter().enumerate().map(|(i, ligne)| view! {
                        <LignePointage i=i ligne=ligne choix=choix modifiable=pointable/>
                    }).collect_view()}
                </ul>
            }.into_any()
        }}
        {(ouverte && !pointable).then(|| view! {
            <p class="texte-attenue" role="status">"Le pointage ouvre quinze minutes avant le début de la séance."</p>
            <div class="dis-actions">
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| annulation.set(true))>"Annuler la séance"</Bouton>
            </div>
            <AnnulerSeance id=id ouvert=annulation ecriture=ecriture/>
        })}
        {pointable.then(|| view! {
            <p class="texte-attenue" role="status">
                {move || {
                    let n = manquantes();
                    if n == 0 { "Tous les élèves ont une présence.".to_string() } else { format!("{n} élève(s) sans présence choisie.") }
                }}
            </p>
            <div class="dis-actions">
                <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                    on_click=Callback::new(pointer)>"Enregistrer les présences"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| confirmer_clore.set(true))>"Clore la séance"</Bouton>
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| annulation.set(true))>"Annuler la séance"</Bouton>
            </div>
            <Confirmation ouvert=confirmer_clore id="ret-clore".to_string() titre="Clore la séance ?".to_string()
                message="Une séance close ne se pointe plus. Les élèves sans présence choisie restent à traiter : vérifiez la liste avant.".to_string()
                libelle_confirmer="Clore".to_string() on_confirmer=clore/>
            <AnnulerSeance id=id ouvert=annulation ecriture=ecriture/>
        })}
    }
}

#[component]
fn LignePointage(
    i: usize,
    ligne: ent_types::discipline_d2::LigneListeRetenueDto,
    choix: RwSignal<Vec<ChoixLigne>>,
    modifiable: bool,
) -> impl IntoView {
    let presence = RwSignal::new(ligne.presence.clone().unwrap_or_default());
    let rendu = RwSignal::new(ligne.travail_rendu.unwrap_or(false));
    Effect::new(move |_| {
        let (p, r) = (presence.get(), rendu.get());
        choix.update(|c| {
            if let Some(x) = c.get_mut(i) {
                if x.presence != p || x.travail_rendu != r {
                    x.presence = p;
                    x.travail_rendu = r;
                }
            }
        });
    });
    let options: Vec<(String, String)> =
        std::iter::once((String::new(), "Présence à choisir…".to_string()))
            .chain(
                PRESENCES
                    .iter()
                    .map(|(c, l)| (c.to_string(), l.to_string())),
            )
            .collect();
    let id = ligne.punition_id;
    view! {
        <li class="dis-personne">
            <p>
                <strong>{ligne.eleve_nom.clone()}</strong>
                {ligne.classe.clone().map(|c| format!(" — {c}"))}
            </p>
            {ligne.travail.clone().map(|t| view! { <p class="dis-texte">"Travail : "{t}</p> })}
            {ligne.duree_minutes.map(|d| view! { <p class="texte-attenue">{format!("{d} minutes")}</p> })}
            {if modifiable {
                view! {
                    <Selection id=format!("ret-presence-{id}") libelle=format!("Présence de {}", ligne.eleve_nom) valeur=presence options=options/>
                    <Case id=format!("ret-rendu-{id}") libelle="Travail rendu".to_string() coche=rendu/>
                }.into_any()
            } else {
                view! {
                    <p>{ligne.presence.as_deref().map_or("Présence non pointée".to_string(), libelle_presence)}</p>
                }.into_any()
            }}
        </li>
    }
}

#[component]
fn AnnulerSeance(id: Uuid, ouvert: RwSignal<bool>, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let report = RwSignal::new(String::new());
    let autres = LocalResource::new(|| async {
        let (du, au) = fenetre_planning(aujourdhui());
        session::client().discipline_planning_retenues(du, au).await
    });
    let confirmer = move |_| match motif_recevable(&motif.get()) {
        Ok(m) => {
            let vers = Uuid::parse_str(&report.get()).ok();
            ouvert.set(false);
            ecriture.lancer(async move {
                session::client()
                    .discipline_annuler_seance(id, &m, vers)
                    .await
                    .map(|b| {
                        format!(
                            "Séance annulée : {} élève(s) reporté(s), {} à replanifier.",
                            b.reportees.len(),
                            b.a_replanifier.len()
                        )
                    })
            });
        }
        Err(m) => ecriture.erreur.set(Some(m.to_string())),
    };
    view! {
        <Dialogue ouvert=ouvert titre="Annuler la séance".to_string() id="ret-annuler".to_string()>
            <p>"Les familles des élèves affectés sont prévenues en une fois."</p>
            <ZoneTexte id="ret-annuler-motif".to_string() libelle="Motif".to_string() valeur=motif requis=true/>
            {move || autres.get().and_then(Result::ok).map(|l| {
                let options: Vec<(String, String)> = std::iter::once((String::new(), "Ne pas reporter (à replanifier)".to_string()))
                    .chain(seances_proposables(&l).into_iter().filter(|s| s.id != id).map(|s| (s.id.to_string(), format!("{} — {}", libelle_seance(&s), places(&s)))))
                    .collect();
                view! { <Selection id="ret-report".to_string() libelle="Reporter les élèves sur".to_string() valeur=report options=options/> }
            })}
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Danger on_click=Callback::new(confirmer)>"Annuler la séance"</Bouton>
            </div>
        </Dialogue>
    }
}
