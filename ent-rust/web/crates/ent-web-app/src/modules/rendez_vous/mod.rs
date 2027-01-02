//! Rendez-vous et rencontres parents-professeurs (D21, AGD-02/03).
//!
//! - `/web/rencontres` : l'organisateur (`rencontres.gerer`) crée une rencontre, propose des
//!   créneaux par enseignant, l'ouvre aux familles (qui sont prévenues) et suit le planning ;
//! - `/web/rendez-vous` : la famille réserve ou annule un créneau pour un de ses enfants ;
//!   l'enseignant voit ses rendez-vous.
//!
//! Aucune règle métier ici : le serveur contrôle le lien, la classe, l'unicité et la concurrence.

pub mod modele;

use ent_types::communication::{EnseignantCreneauxDto, LignePlanningDto, RencontreDto};
use ent_web_ui::{
    Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, LienBouton, Selection, Squelette,
    Taille, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_longue};
use modele::{
    composer_creneaux, composer_plage, composer_rencontre, grouper_par_enseignant, jour_de,
    libelle_etat_creneau, libelle_statut_rencontre, peut_cloturer, peut_ouvrir, plage, qui,
    resume_rencontre, ton_statut_rencontre,
};

// ---------------------------------------------------------------------------
// Organisateur
// ---------------------------------------------------------------------------

/// Des créneaux ne se proposent pas dans le passé (jour saisi au format AAAA-MM-JJ).
fn jour_a_venir(jour: &str) -> Result<(), String> {
    match jour.trim().parse::<chrono::NaiveDate>() {
        Ok(j) if j < aujourdhui() => Err("Ce jour est déjà passé.".to_string()),
        _ => Ok(()),
    }
}

#[component]
pub fn PageRencontres() -> impl IntoView {
    let rencontres = LocalResource::new(|| async { session::client().rencontres().await });
    let classes = LocalResource::new(|| async { session::client().classes(aujourdhui()).await });
    let choisie = RwSignal::new(None::<RencontreDto>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| rencontres.refetch()));
    // Mémo : une relecture de la liste ne recrée pas le formulaire en cours de saisie.
    let organise = Memo::new(move |_| matches!(rencontres.get(), Some(Ok(_))));
    view! {
        <Title text="Rencontres parents-professeurs"/>
        <EnTetePage
            surtitre="Agenda".to_string()
            titre="Rencontres parents-professeurs".to_string()
            sous_titre="Proposez des créneaux par enseignant, ouvrez la prise de rendez-vous aux familles de la classe.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        // Sans le droit d'organiser (lecture refusée), pas de formulaire de création.
        {move || organise.get().then(|| view! {
            <FormulaireRencontre classes=classes ecriture=ecriture/>
        })}
        <section class="ra-section" aria-labelledby="renc-liste">
            <h2 id="renc-liste" class="vs-section-titre">"Rencontres"</h2>
            {move || match rencontres.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des rencontres…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| rencontres.refetch())/>
                }
                .into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Aucune rencontre" message="Créez une rencontre pour une classe."/>
                }
                .into_any(),
                Some(Ok(l)) => view! { <ListeRencontres rencontres=l choisie=choisie ecriture=ecriture/> }.into_any(),
            }}
        </section>
        {move || choisie.get().map(|r| view! {
            <DetailRencontre rencontre=r recharger=Callback::new(move |_| rencontres.refetch())/>
        })}
    }
}

#[component]
fn FormulaireRencontre(
    classes: LocalResource<Result<Vec<ent_web_api::ClasseApi>, ent_web_api::ApiError>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let titre = RwSignal::new(String::new());
    let classe = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let en_visio = RwSignal::new(false);
    view! {
        <form
            class="ra-section"
            on:submit=move |ev| {
                ev.prevent_default();
                match composer_rencontre(&titre.get_untracked(), &classe.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(mut body) => {
                        body.en_visio = en_visio.get_untracked();
                        erreur.set(None);
                        ecriture.lancer(async move {
                            session::client().creer_rencontre(&body).await?;
                            Ok("Rencontre créée.".to_string())
                        });
                    }
                }
            }
        >
            <h2 class="vs-section-titre">"Nouvelle rencontre"</h2>
            <ChampTexte id="renc-titre" libelle="Titre" valeur=titre requis=true/>
            {move || match classes.get() {
                Some(Ok(l)) => {
                    let mut options = vec![(String::new(), "— Choisir une classe —".to_string())];
                    options.extend(l.into_iter().map(|c| (c.id.to_string(), c.libelle)));
                    view! { <Selection id="renc-classe" libelle="Classe" valeur=classe options=options/> }.into_any()
                }
                _ => view! { <Squelette lignes=1 libelle="Chargement des classes…"/> }.into_any(),
            }}
            {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
            <Case id="renc-visio" libelle="Rendez-vous en visio" coche=en_visio/>
            <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>
                "Créer la rencontre"
            </Bouton>
        </form>
    }
}

#[component]
fn ListeRencontres(
    rencontres: Vec<RencontreDto>,
    choisie: RwSignal<Option<RencontreDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    view! {
        <ul class="jvs-liste">
            {rencontres.into_iter().map(|r| {
                let id = r.id;
                let (ouvrir, clore) = (peut_ouvrir(&r), peut_cloturer(&r));
                let courante = r.clone();
                view! {
                    <li class="jvs-ligne">
                        <div>
                            <strong>{format!("{} — {}", r.titre, r.classe_libelle)}</strong>
                            <span class="texte-attenue">{format!(" · {}", resume_rencontre(&r))}</span>
                        </div>
                        <Badge libelle=libelle_statut_rencontre(&r.statut) ton=ton_statut_rencontre(&r.statut)/>
                        <div class="ra-actions">
                            <Bouton
                                variante=Variante::Secondaire
                                taille=Taille::Compacte
                                libelle_accessible=format!("Gérer les créneaux de {}", r.titre)
                                on_click=Callback::new(move |_| choisie.set(Some(courante.clone())))
                            >
                                "Créneaux"
                            </Bouton>
                            {ouvrir.then(|| view! {
                                <Bouton
                                    variante=Variante::Primaire
                                    taille=Taille::Compacte
                                    en_cours=ecriture.en_cours
                                    libelle_accessible=format!("Ouvrir {} aux familles", r.titre)
                                    on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().ouvrir_rencontre(id).await?;
                                            Ok("Rencontre ouverte : les familles sont prévenues.".to_string())
                                        });
                                    })
                                >
                                    "Ouvrir aux familles"
                                </Bouton>
                            })}
                            {clore.then(|| view! {
                                <Bouton
                                    variante=Variante::Discret
                                    taille=Taille::Compacte
                                    en_cours=ecriture.en_cours
                                    libelle_accessible=format!("Clore {}", r.titre)
                                    on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().cloturer_rencontre(id).await?;
                                            Ok("Rencontre close.".to_string())
                                        });
                                    })
                                >
                                    "Clore"
                                </Bouton>
                            })}
                        </div>
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

#[component]
fn DetailRencontre(rencontre: RencontreDto, recharger: Callback<()>) -> impl IntoView {
    let (id, classe_id) = (rencontre.id, rencontre.classe_id);
    let planning =
        LocalResource::new(move || async move { session::client().planning_rencontre(id).await });
    let enseignants = LocalResource::new(move || async move {
        session::client().enseignants_de_classe(classe_id).await
    });
    let enseignant = RwSignal::new(String::new());
    let jour = RwSignal::new(String::new());
    let heure = RwSignal::new("17:00".to_string());
    let duree = RwSignal::new("10".to_string());
    let nombre = RwSignal::new("6".to_string());
    let erreur = RwSignal::new(None::<String>);
    let ecriture_creneaux = Ecriture::nouveau(Callback::new(move |_| {
        planning.refetch();
        recharger.run(());
    }));
    let fin_soiree = RwSignal::new("20:00".to_string());
    let erreur_plage = RwSignal::new(None::<String>);
    let generer = move |_| match jour_a_venir(&jour.get_untracked()).and_then(|()| {
        composer_plage(
            &jour.get_untracked(),
            &heure.get_untracked(),
            &fin_soiree.get_untracked(),
            &duree.get_untracked(),
        )
    }) {
        Err(m) => erreur_plage.set(Some(m)),
        Ok(body) => {
            erreur_plage.set(None);
            ecriture_creneaux.lancer(async move {
                let n = session::client().generer_creneaux_classe(id, &body).await?;
                Ok(format!(
                    "{n} créneaux proposés. Relisez, puis ouvrez aux familles."
                ))
            });
        }
    };
    view! {
        <section class="ra-section" aria-labelledby="renc-detail">
            <h2 id="renc-detail" class="vs-section-titre">{format!("Créneaux — {}", rencontre.titre)}</h2>
            <RetourEcriture ecriture=ecriture_creneaux/>
            <form
                on:submit=move |ev| {
                    ev.prevent_default();
                    match jour_a_venir(&jour.get_untracked()).and_then(|()| {
                        composer_creneaux(
                            &enseignant.get_untracked(),
                            &jour.get_untracked(),
                            &heure.get_untracked(),
                            &duree.get_untracked(),
                            &nombre.get_untracked(),
                        )
                    }) {
                        Err(m) => erreur.set(Some(m)),
                        Ok(body) => {
                            erreur.set(None);
                            ecriture_creneaux.lancer(async move {
                                session::client().ajouter_creneaux(id, &body).await?;
                                Ok("Créneaux ajoutés.".to_string())
                            });
                        }
                    }
                }
            >
                {move || match enseignants.get() {
                    Some(Ok(l)) => {
                        let mut options = vec![(String::new(), "— Choisir un enseignant —".to_string())];
                        options.extend(l.into_iter().map(|e| (e.user_id.to_string(), format!("{} ({})", e.nom, e.matieres))));
                        view! { <Selection id="cren-prof" libelle="Enseignant" valeur=enseignant options=options/> }.into_any()
                    }
                    _ => view! { <Squelette lignes=1 libelle="Chargement des enseignants…"/> }.into_any(),
                }}
                <ChampTexte id="cren-jour" libelle="Jour" valeur=jour genre="date" requis=true/>
                <ChampTexte id="cren-heure" libelle="Première heure (heure de Paris)" valeur=heure genre="time" requis=true/>
                <ChampTexte id="cren-duree" libelle="Durée d'un créneau (minutes)" valeur=duree genre="number" inputmode="numeric"/>
                <ChampTexte id="cren-nombre" libelle="Nombre de créneaux" valeur=nombre genre="number" inputmode="numeric"/>
                {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture_creneaux.en_cours>
                    "Ajouter les créneaux"
                </Bouton>
            </form>
            <h3>"Ou toute la classe d'un coup"</h3>
            <p class="texte-attenue">"Jour, première heure et durée ci-dessus. Les cours, absences et créneaux déjà posés de chaque enseignant sont évités."</p>
            <ChampTexte id="cren-fin" libelle="Fin de la soirée" valeur=fin_soiree genre="time"/>
            {move || erreur_plage.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
            <Bouton variante=Variante::Secondaire en_cours=ecriture_creneaux.en_cours on_click=Callback::new(generer)>
                "Proposer les créneaux de tous les enseignants"
            </Bouton>
            {move || match planning.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement du planning…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| planning.refetch())/>
                }
                .into_any(),
                Some(Ok(l)) => view! { <PlanningGroupe lignes=l/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn PlanningGroupe(
    lignes: Vec<LignePlanningDto>,
    /// Lien vers la salle : seulement pour les créneaux de l'enseignant connecté.
    #[prop(optional)]
    visio: bool,
    /// Gestes de l'enseignant sur ses propres créneaux (bloquer, présence, annuler).
    #[prop(optional)]
    gestes: Option<Ecriture>,
) -> impl IntoView {
    if lignes.is_empty() {
        return view! { <EtatVide titre="Aucun créneau" message="Ajoutez des créneaux pour un enseignant."/> }.into_any();
    }
    view! {
        {grouper_par_enseignant(&lignes).into_iter().map(|(nom, l)| view! {
            <h3>{nom}</h3>
            <ul class="jvs-liste">
                {l.into_iter().map(move |c| view! {
                    <li class="jvs-ligne">
                        <span>{format!("{} {}", date_longue(jour_de(c.debut)), plage(c.debut, c.fin))}</span>
                        <span class="texte-attenue">{qui(&c)}</span>
                        {(visio && c.statut == "reserve").then(|| view! {
                            <LienBouton href=format!("/web/visio/rdv/{}", c.creneau_id) taille=Taille::Compacte variante=Variante::Secondaire>
                                "Visio"
                            </LienBouton>
                        })}
                        {gestes.map(|e| view! { <GestesCreneau creneau=c.creneau_id statut=c.statut.clone() passe=c.debut <= chrono::Utc::now() ecriture=e/> })}
                    </li>
                }).collect_view()}
            </ul>
        }).collect_view()}
    }
    .into_any()
}

/// Ce que l'enseignant fait de son créneau : le bloquer s'il est libre ; s'il est réservé, dire si la famille est
/// venue (une fois l'heure passée) ou l'annuler avec un motif.
#[component]
fn GestesCreneau(creneau: Uuid, statut: String, passe: bool, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let bloquer = move |b: bool| {
        ecriture.lancer(async move {
            session::client().bloquer_creneau(creneau, b).await?;
            Ok(if b {
                "Créneau bloqué."
            } else {
                "Créneau rouvert."
            }
            .to_string())
        });
    };
    let presence = move |p: &'static str| {
        ecriture.lancer(async move {
            session::client().presence_rendez_vous(creneau, p).await?;
            Ok("Présence enregistrée.".to_string())
        });
    };
    let annuler = move |_: ()| {
        let m = motif.get_untracked().trim().to_string();
        ecriture.lancer(async move {
            session::client().annuler_rendez_vous(creneau, &m).await?;
            Ok("Rendez-vous annulé, la famille est prévenue.".to_string())
        });
    };
    let bouton = |libelle: &'static str, action: Callback<()>| {
        view! {
            <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours on_click=action>
                {libelle}
            </Bouton>
        }
    };
    match statut.as_str() {
        "libre" if !passe => bouton("Bloquer", Callback::new(move |_| bloquer(true))).into_any(),
        "bloque" => bouton("Débloquer", Callback::new(move |_| bloquer(false))).into_any(),
        "reserve" => view! {
            {passe.then(|| view! {
                {bouton("Venu", Callback::new(move |_| presence("honore")))}
                {bouton("Pas venu", Callback::new(move |_| presence("non_venu")))}
            })}
            <details>
                <summary>"Annuler ce rendez-vous"</summary>
                <ChampTexte id=format!("rdv-motif-{creneau}") libelle="Motif" valeur=motif/>
                <Bouton variante=Variante::Danger taille=Taille::Compacte en_cours=ecriture.en_cours on_click=Callback::new(annuler)>
                    "Annuler le rendez-vous"
                </Bouton>
            </details>
        }
        .into_any(),
        _ => ().into_any(),
    }
}

// ---------------------------------------------------------------------------
// Famille et enseignants
// ---------------------------------------------------------------------------

#[component]
pub fn PageRendezVous() -> impl IntoView {
    let rencontres = LocalResource::new(|| async { session::client().rencontres_famille().await });
    let mes = LocalResource::new(|| async { session::client().mes_creneaux_rencontre().await });
    let choix = RwSignal::new(None::<(Uuid, Uuid, String)>);
    let gestes = Ecriture::nouveau(Callback::new(move |_| mes.refetch()));
    view! {
        <Title text="Rendez-vous"/>
        <EnTetePage
            surtitre="Agenda".to_string()
            titre="Rendez-vous avec les enseignants".to_string()
            sous_titre="Réservez un créneau pour votre enfant lors des rencontres parents-professeurs.".to_string()
        />
        <section class="ra-section" aria-labelledby="rdv-rencontres">
            <h2 id="rdv-rencontres" class="vs-section-titre">"Rencontres ouvertes"</h2>
            {move || match rencontres.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des rencontres…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| rencontres.refetch())/>
                }
                .into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Aucune rencontre ouverte" message="Vous serez prévenu dès qu'une rencontre est ouverte pour la classe de votre enfant."/>
                }
                .into_any(),
                Some(Ok(l)) => view! {
                    <ul class="jvs-liste">
                        {l.into_iter().map(|r| {
                            let (rid, eid) = (r.rencontre_id, r.eleve_id);
                            let intitule = format!("{} — {}", r.titre, r.eleve_prenom);
                            let pour = intitule.clone();
                            view! {
                                <li class="jvs-ligne">
                                    <span>{format!("{} · classe {} · {}", r.titre, r.classe_libelle, r.eleve_prenom)}</span>
                                    <Bouton
                                        variante=Variante::Primaire
                                        taille=Taille::Compacte
                                        libelle_accessible=format!("Choisir un créneau : {pour}")
                                        on_click=Callback::new(move |_| choix.set(Some((rid, eid, intitule.clone()))))
                                    >
                                        "Choisir un créneau"
                                    </Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }
                .into_any(),
            }}
        </section>
        {move || choix.get().map(|(r, e, t)| view! { <CreneauxFamille rencontre=r eleve=e titre=t/> })}
        {move || match mes.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <section class="ra-section" aria-labelledby="rdv-mes">
                    <h2 id="rdv-mes" class="vs-section-titre">"Mes rendez-vous (enseignant)"</h2>
                    <RetourEcriture ecriture=gestes/>
                    <PlanningGroupe lignes=l visio=true gestes=gestes/>
                </section>
            }
            .into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
fn CreneauxFamille(rencontre: Uuid, eleve: Uuid, titre: String) -> impl IntoView {
    let creneaux = LocalResource::new(move || async move {
        session::client().creneaux_famille(rencontre, eleve).await
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| creneaux.refetch()));
    view! {
        <section class="ra-section" aria-labelledby="rdv-creneaux">
            <h2 id="rdv-creneaux" class="vs-section-titre">{format!("Créneaux — {titre}")}</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match creneaux.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des créneaux…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| creneaux.refetch())/>
                }
                .into_any(),
                Some(Ok(l)) => view! { <ListeEnseignants enseignants=l eleve=eleve ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ListeEnseignants(
    enseignants: Vec<EnseignantCreneauxDto>,
    eleve: Uuid,
    ecriture: Ecriture,
) -> impl IntoView {
    view! {
        {enseignants.into_iter().map(|e| view! {
            <h3>{format!("{} · {}", e.nom, e.matieres)}</h3>
            {if e.creneaux.is_empty() {
                view! { <p class="texte-attenue">"Aucun créneau proposé."</p> }.into_any()
            } else {
                view! {
                    <ul class="jvs-liste">
                        {e.creneaux.into_iter().map(|c| {
                            let id = c.id;
                            let etat = libelle_etat_creneau(&c);
                            let quand = format!("{} {}", date_longue(jour_de(c.debut)), plage(c.debut, c.fin));
                            let (libre, mien) = (c.etat == "libre", c.etat == "reserve_par_moi");
                            let a1 = format!("Réserver le créneau {quand} avec {}", e.nom);
                            let a2 = format!("Annuler le rendez-vous {quand} avec {}", e.nom);
                            view! {
                                <li class="jvs-ligne">
                                    <span>{quand}</span>
                                    <Badge libelle=etat ton=if mien { TonEtat::Ok } else if libre { TonEtat::Info } else { TonEtat::Neutre }/>
                                    {libre.then(|| view! {
                                        <Bouton variante=Variante::Primaire taille=Taille::Compacte
                                            en_cours=ecriture.en_cours libelle_accessible=a1
                                            on_click=Callback::new(move |_| {
                                                ecriture.lancer(async move {
                                                    session::client().reserver_creneau(id, eleve).await?;
                                                    Ok("Rendez-vous réservé.".to_string())
                                                });
                                            })>
                                            "Réserver"
                                        </Bouton>
                                    })}
                                    {mien.then(|| view! {
                                        <LienBouton href=format!("/web/visio/rdv/{id}") taille=Taille::Compacte variante=Variante::Secondaire>
                                            "Visio"
                                        </LienBouton>
                                        <Bouton variante=Variante::Secondaire taille=Taille::Compacte
                                            en_cours=ecriture.en_cours libelle_accessible=a2
                                            on_click=Callback::new(move |_| {
                                                ecriture.lancer(async move {
                                                    session::client().annuler_reservation(id).await?;
                                                    Ok("Rendez-vous annulé.".to_string())
                                                });
                                            })>
                                            "Annuler"
                                        </Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }
                .into_any()
            }}
        }).collect_view()}
    }
}
