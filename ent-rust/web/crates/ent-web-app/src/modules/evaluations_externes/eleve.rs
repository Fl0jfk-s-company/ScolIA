//! **Ce qui vient d'ailleurs, élève par élève** (socle 21, lot V5) : résultats d'un autre établissement, du CNED ou de
//! l'étranger, enseignements suivis hors de l'établissement et leurs moyennes, parcours dans une période.
//!
//! | Écran | Adresse | Qui |
//! |---|---|---|
//! | Résultats et enseignements venus d'ailleurs | `/web/evaluations/externes/eleve` | personnel ; le serveur décide de chaque geste |
//!
//! Un résultat naît **non compté** et **non publié** : compter (dans la moyenne d'un cours, avec motif) puis publier à la
//! famille sont deux gestes distincts. Aucun identifiant n'est affiché.

use ent_types::evaluations::PeriodeNotesDto;
use ent_types::evaluations_v5::{
    EnseignementExterneDto, MoyenneExterneDto, ParcoursPeriodeDto, PoserMoyenneStatutBody,
    PublierMoyenneExterneBody, ResultatExterneDto, RetirerExterneBody, RetirerMoyenneExterneBody,
    VueMoyenneExterne, ORGANISMES_EXTERNES, ORIGINES_EXTERNES,
};
use ent_types::structure_cours::CoursDto;
use ent_web_api::{ApiError, MatiereCatalogue};
use ent_web_ui::{
    Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, TonEtat, Variante,
    ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele_eleve::*;
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE: &str = "/web/evaluations/externes/eleve";

#[derive(Clone)]
struct Referentiel {
    matieres: Vec<MatiereCatalogue>,
    cours: Vec<CoursDto>,
    periodes: Vec<PeriodeNotesDto>,
}

#[component]
pub fn PageExternesEleve() -> impl IntoView {
    let choisi = RwSignal::new(None::<(Uuid, String)>);
    view! {
        <Title text="Venu d'ailleurs"/>
        <EnTetePage
            surtitre="Évaluations".to_string()
            titre="Résultats et enseignements venus d'ailleurs".to_string()
            sous_titre="Autre établissement, CNED, étranger, conservatoire, sport-études.".to_string()
        />
        <p><a href="/web/evaluations/externes">"Moyennes attendues des organismes"</a></p>
        <RechercheEleve
            id="evx-eleve"
            libelle="Élève"
            on_choisir=Callback::new(move |v| choisi.set(Some(v)))
        />
        {move || match choisi.get() {
            None => view! { <EtatVide titre="Choisissez un élève" message="Recherchez l'élève dont des résultats viennent d'ailleurs."/> }.into_any(),
            Some((id, nom)) => view! { <Fiche eleve=id nom=nom/> }.into_any(),
        }}
    }
}

#[component]
fn Fiche(eleve: Uuid, nom: String) -> impl IntoView {
    let referentiel = LocalResource::new(|| async {
        let c = session::client();
        let matieres = c.matieres_catalogue().await?;
        // La liste des cours peut être refusée à certains rôles : compter dans un cours est alors indisponible.
        let cours = c
            .cours_structure(None, false, false)
            .await
            .unwrap_or_default();
        let periodes = c.periodes_notes().await?;
        Ok::<_, ApiError>(Referentiel {
            matieres,
            cours,
            periodes,
        })
    });
    view! {
        <h2>{nom}</h2>
        {move || match referentiel.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| referentiel.refetch())/> }.into_any(),
            Some(Ok(r)) => {
                let r = StoredValue::new(r);
                view! {
                    <Resultats eleve=eleve referentiel=r/>
                    <Enseignements eleve=eleve referentiel=r/>
                    <Parcours eleve=eleve referentiel=r/>
                }.into_any()
            }
        }}
    }
}

// ───────────────────────────── Parcours ──────────────────────────────

/// Ce que l'élève a suivi dans une période (arrivée, départ, classes, options, évaluations concernées).
#[component]
fn Parcours(eleve: Uuid, referentiel: StoredValue<Referentiel>) -> impl IntoView {
    let choisie = RwSignal::new(String::new());
    let parcours = LocalResource::new(move || {
        let periode = Uuid::parse_str(&choisie.get()).ok();
        async move {
            match periode {
                None => None,
                Some(p) => Some(session::client().eva5_parcours(eleve, p).await),
            }
        }
    });
    let options = referentiel.with_value(|x| options_periodes(&x.periodes));
    let ecriture = Ecriture::nouveau(Callback::new(move |_| parcours.refetch()));
    view! {
        <section class="classe-section" aria-labelledby="evx-parcours">
            <h3 id="evx-parcours">"Parcours dans une période"</h3>
            <Selection id="evx-parcours-periode".to_string() libelle="Période".to_string() valeur=choisie options=options/>
            {move || parcours.get().flatten().map(|p| match p {
                Err(e) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| parcours.refetch())/> }.into_any(),
                Ok(p) => {
                    let cours = p.enseignements.iter().map(|x| {
                        let statut = p.statuts.iter().find(|s| s.cours_id == x.cours_id).map(|s| s.statut.clone()).unwrap_or_default();
                        (x.cours_id, x.matiere_libelle.clone(), statut)
                    }).collect::<Vec<_>>();
                    let periode = p.periode_id;
                    view! {
                        {vue_parcours(p)}
                        <h4>"Moyennes en attente ou non significatives"</h4>
                        <ul class="eve-liste">
                            {cours.into_iter().map(|(cours_id, matiere, statut)| view! {
                                <li><StatutMoyenne eleve=eleve periode=periode cours_id=cours_id matiere=matiere statut=statut ecriture=ecriture/></li>
                            }).collect_view()}
                        </ul>
                        <RetourEcriture ecriture=ecriture/>
                    }.into_any()
                }
            })}
        </section>
    }
}

/// EVA-170 et EVA-171 : le serveur dit qui peut.
#[component]
fn StatutMoyenne(
    eleve: Uuid,
    periode: Uuid,
    cours_id: Uuid,
    matiere: String,
    statut: String,
    ecriture: Ecriture,
) -> impl IntoView {
    let choix = RwSignal::new(statut);
    let options = [
        ("", "Calculée"),
        ("en_attente", "En attente"),
        ("non_significative", "Non significative (direction)"),
    ]
    .iter()
    .map(|(a, b)| (a.to_string(), b.to_string()))
    .collect::<Vec<_>>();
    let envoyer = move |_| {
        let v = choix.get_untracked();
        let body = PoserMoyenneStatutBody {
            cours_id,
            periode_id: periode,
            statut: (!v.is_empty()).then_some(v),
        };
        ecriture.lancer(async move {
            session::client()
                .eva5_moyenne_statut(eleve, &body)
                .await
                .map(|()| "Enregistré.".to_string())
        });
    };
    view! {
        <Selection id=format!("evx-statut-{cours_id}") libelle=matiere valeur=choix options=options/>
        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>"Enregistrer"</Bouton>
    }
}

fn jj(d: chrono::NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

fn vue_parcours(p: ParcoursPeriodeDto) -> impl IntoView {
    let classe = p.classe_rattachement_code.clone();
    view! {
        <ul class="eve-liste">
            {classe.map(|c| view! { <li>{format!("Classe de rattachement pour le bulletin : {c}")}</li> })}
            {p.arrive_le.map(|d| view! { <li>{format!("Arrivé le {}", jj(d))}</li> })}
            {p.parti_le.map(|d| view! { <li>{format!("Sorti de l'établissement le {}", jj(d))}</li> })}
            {p.segments.into_iter().map(|x| view! {
                <li>{format!("Classe {} du {}{}", x.classe_code, jj(x.du), x.au.map(|a| format!(" au {}", jj(a))).unwrap_or_default())}</li>
            }).collect_view()}
        </ul>
        <h4>"Enseignements suivis"</h4>
        <ul class="eve-liste">
            {p.enseignements.into_iter().map(|x| {
                let abandon = x.abandonne_le.map(|d| format!(", abandonné le {}", jj(d))).unwrap_or_default();
                let classe = x.classe_code.map(|c| format!(" ({c})")).unwrap_or_default();
                view! { <li>{format!("{}{classe} depuis le {}{abandon}", x.matiere_libelle, jj(x.du))}</li> }
            }).collect_view()}
        </ul>
        <h4>"Évaluations de la période"</h4>
        <ul class="eve-liste">
            {p.evaluations.into_iter().map(|x| {
                let place = if !x.concerne {
                    "non concerné"
                } else {
                    match x.statut.as_deref() {
                        None => "sans résultat saisi",
                        Some("note") => "noté",
                        Some("absent") => "absent",
                        Some("dispense") => "dispensé",
                        Some(_) => "autre situation",
                    }
                };
                view! { <li>{format!("{} · {} · {} : {place}", jj(x.date_eval), x.matiere_libelle, x.titre)}</li> }
            }).collect_view()}
        </ul>
    }
}

// ───────────────────────────── Résultats ─────────────────────────────

#[component]
fn Resultats(eleve: Uuid, referentiel: StoredValue<Referentiel>) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        version.track();
        async move { session::client().eva5_externes(eleve).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <section class="classe-section" aria-labelledby="evx-resultats">
            <h3 id="evx-resultats">"Résultats"</h3>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des résultats…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p>"Aucun résultat venu d'ailleurs."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="eve-liste">
                        {l.into_iter().map(|r| view! { <li><Resultat r=r referentiel=referentiel ecriture=ecriture/></li> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <RetourEcriture ecriture=ecriture/>
            <Declarer eleve=eleve referentiel=referentiel ecriture=ecriture/>
        </section>
    }
}

#[component]
fn Resultat(
    r: ResultatExterneDto,
    referentiel: StoredValue<Referentiel>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = r.id;
    let (etat, ton) = etat_resultat(&r);
    let cours = StoredValue::new(referentiel.with_value(|x| options_cours(&x.cours, r.matiere_id)));
    let cours_choisi = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let compter =
        move |_| match corps_compter(&cours_choisi.get_untracked(), &motif.get_untracked()) {
            Err(m) => erreur.set(Some(m)),
            Ok(b) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client().eva5_compter_externe(id, &b).await?;
                    Ok("Le résultat compte désormais dans la moyenne.".to_string())
                });
            }
        };
    let publier = move |_| {
        ecriture.lancer(async move {
            session::client().eva5_publier_externe(id).await?;
            Ok("Publié à la famille.".to_string())
        });
    };
    let retirer = move |_| match motif_valide(&motif.get_untracked()) {
        Err(m) => erreur.set(Some(m)),
        Ok(m) => {
            erreur.set(None);
            ecriture.lancer(async move {
                session::client()
                    .eva5_retirer_externe(id, &RetirerExterneBody { motif: m })
                    .await?;
                Ok("Résultat retiré.".to_string())
            });
        }
    };
    view! {
        <p>
            <strong>{ligne_resultat(&r)}</strong>" "
            <Badge libelle=etat ton=ton/>
        </p>
        {(!r.retiree).then(|| view! {
            <details>
                <summary>"Agir sur ce résultat"</summary>
                {r.compte_dans_cours_id.is_none().then(|| view! {
                    <Selection id=format!("evx-cours-{id}") libelle="Compter dans la moyenne du cours".to_string() valeur=cours_choisi options=cours.get_value()/>
                })}
                <ChampTexte
                    id=format!("evx-motif-{id}")
                    libelle="Motif (pour compter ou retirer)".to_string()
                    valeur=motif
                    erreur=Signal::derive(move || erreur.get())
                />
                {r.compte_dans_cours_id.is_none().then(|| view! {
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(compter)>"Compter"</Bouton>
                })}
                {(!r.publiee).then(|| view! {
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(publier)>"Publier à la famille"</Bouton>
                })}
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(retirer)>"Retirer"</Bouton>
            </details>
        })}
    }
}

#[component]
fn Declarer(
    eleve: Uuid,
    referentiel: StoredValue<Referentiel>,
    ecriture: Ecriture,
) -> impl IntoView {
    let matiere = RwSignal::new(String::new());
    let origine = RwSignal::new(ORIGINES_EXTERNES[0].to_string());
    let libelle = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let note = RwSignal::new(String::new());
    let bareme = RwSignal::new("20".to_string());
    let coef = RwSignal::new("1".to_string());
    let erreur = RwSignal::new(None::<String>);
    let options_matieres = referentiel.with_value(|x| options_matieres(&x.matieres));
    let envoyer = move |_| {
        let saisie = SaisieResultat {
            matiere: matiere.get_untracked(),
            origine: origine.get_untracked(),
            libelle: libelle.get_untracked(),
            date: date.get_untracked(),
            note: note.get_untracked(),
            bareme: bareme.get_untracked(),
            coef: coef.get_untracked(),
        };
        match corps_resultat(eleve, &saisie) {
            Err(m) => erreur.set(Some(m)),
            Ok(b) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client().eva5_declarer_externe(&b).await?;
                    Ok(
                        "Résultat enregistré : il ne compte pas encore et n'est pas publié."
                            .to_string(),
                    )
                });
            }
        }
    };
    view! {
        <details>
            <summary>"Déclarer un résultat"</summary>
            <Selection id="evx-d-matiere".to_string() libelle="Matière".to_string() valeur=matiere options=options_matieres/>
            <Selection id="evx-d-origine".to_string() libelle="Origine".to_string() valeur=origine options=options_origines()/>
            <ChampTexte id="evx-d-libelle".to_string() libelle="Intitulé (facultatif)".to_string() valeur=libelle/>
            <ChampTexte id="evx-d-date".to_string() libelle="Date de l'évaluation".to_string() valeur=date genre="date"/>
            <ChampTexte id="evx-d-note".to_string() libelle="Note obtenue".to_string() valeur=note inputmode="decimal".to_string()/>
            <ChampTexte id="evx-d-bareme".to_string() libelle="Sur".to_string() valeur=bareme inputmode="decimal".to_string()/>
            <ChampTexte
                id="evx-d-coef".to_string()
                libelle="Coefficient".to_string()
                valeur=coef
                inputmode="decimal".to_string()
                erreur=Signal::derive(move || erreur.get())
            />
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>"Enregistrer"</Bouton>
        </details>
    }
}

// ───────────────────────────── Enseignements suivis ailleurs ─────────────────────────────

#[component]
fn Enseignements(eleve: Uuid, referentiel: StoredValue<Referentiel>) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        version.track();
        async move { session::client().eva5_enseignements(eleve).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <section class="classe-section" aria-labelledby="evx-enseignements">
            <h3 id="evx-enseignements">"Enseignements suivis ailleurs"</h3>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des enseignements…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p>"Aucun enseignement suivi ailleurs."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="eve-liste">
                        {l.into_iter().map(|e| view! { <li><Enseignement e=e referentiel=referentiel ecriture=ecriture/></li> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <RetourEcriture ecriture=ecriture/>
            <DeclarerEnseignement eleve=eleve referentiel=referentiel ecriture=ecriture/>
        </section>
    }
}

#[component]
fn Enseignement(
    e: EnseignementExterneDto,
    referentiel: StoredValue<Referentiel>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = e.id;
    let titre = referentiel.with_value(|x| titre_enseignement(&e, &x.matieres));
    let periodes = referentiel.with_value(|x| x.periodes.clone());
    let options = options_periodes(&periodes);
    let moyennes = e.moyennes.clone();
    let periode = RwSignal::new(String::new());
    let statut = RwSignal::new("moyenne".to_string());
    let note = RwSignal::new(String::new());
    let bareme = RwSignal::new("20".to_string());
    let appreciation = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let saisir = move |_| {
        let s = SaisieMoyenne {
            periode: periode.get_untracked(),
            statut: statut.get_untracked(),
            note: note.get_untracked(),
            bareme: bareme.get_untracked(),
            appreciation: appreciation.get_untracked(),
            motif: motif.get_untracked(),
        };
        match corps_moyenne(&s) {
            Err(m) => erreur.set(Some(m)),
            Ok(b) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client().eva5_saisir_moyenne(id, &b).await?;
                    Ok("Moyenne enregistrée.".to_string())
                });
            }
        }
    };
    view! {
        <p><strong>{titre}</strong></p>
        <ul>
            {moyennes.into_iter().map(|m| {
                let nom = nom_periode(&periodes, m.periode_id);
                view! { <li><Moyenne m=m periode=nom ecriture=ecriture/></li> }
            }).collect_view()}
        </ul>
        <details>
            <summary>"Saisir ou corriger une moyenne"</summary>
            <Selection id=format!("evx-m-periode-{id}") libelle="Période".to_string() valeur=periode options=options/>
            <Selection id=format!("evx-m-statut-{id}") libelle="Situation".to_string() valeur=statut options=options_statuts()/>
            <ChampTexte id=format!("evx-m-note-{id}") libelle="Moyenne".to_string() valeur=note inputmode="decimal".to_string()/>
            <ChampTexte id=format!("evx-m-bareme-{id}") libelle="Sur".to_string() valeur=bareme inputmode="decimal".to_string()/>
            <ZoneTexte id=format!("evx-m-appreciation-{id}") libelle="Appréciation transcrite (facultatif)".to_string() valeur=appreciation/>
            <ChampTexte
                id=format!("evx-m-motif-{id}")
                libelle="Motif (obligatoire pour corriger)".to_string()
                valeur=motif
                erreur=Signal::derive(move || erreur.get())
            />
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(saisir)>"Enregistrer la moyenne"</Bouton>
        </details>
    }
}

#[component]
fn Moyenne(m: MoyenneExterneDto, periode: String, ecriture: Ecriture) -> impl IntoView {
    let id = m.id;
    let vue = VueMoyenneExterne { version: m.version };
    let publiee = m.publiee;
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let publier = {
        let vue = vue.clone();
        move |_| {
            let b = PublierMoyenneExterneBody { vue: vue.clone() };
            ecriture.lancer(async move {
                session::client().eva5_publier_moyenne(id, &b).await?;
                Ok("Moyenne publiée à la famille.".to_string())
            });
        }
    };
    let retirer = move |_| match motif_valide(&motif.get_untracked()) {
        Err(e) => erreur.set(Some(e)),
        Ok(m) => {
            erreur.set(None);
            let b = RetirerMoyenneExterneBody {
                motif: m,
                vue: vue.clone(),
            };
            ecriture.lancer(async move {
                session::client()
                    .eva5_retirer_publication_moyenne(id, &b)
                    .await?;
                Ok("Publication retirée.".to_string())
            });
        }
    };
    view! {
        <span>{ligne_moyenne(&m, &periode)}" "</span>
        {if publiee {
            view! {
                <Badge libelle="Publiée".to_string() ton=TonEtat::Ok/>
                <ChampTexte id=format!("evx-r-{id}") libelle="Motif de retrait".to_string() valeur=motif erreur=Signal::derive(move || erreur.get())/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(retirer)>"Retirer la publication"</Bouton>
            }.into_any()
        } else {
            view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(publier)>"Publier à la famille"</Bouton>
            }.into_any()
        }}
    }
}

#[component]
fn DeclarerEnseignement(
    eleve: Uuid,
    referentiel: StoredValue<Referentiel>,
    ecriture: Ecriture,
) -> impl IntoView {
    let matiere = RwSignal::new(String::new());
    let organisme = RwSignal::new(ORGANISMES_EXTERNES[0].to_string());
    let libelle = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let referent = RwSignal::new(String::new());
    let compte = RwSignal::new(true);
    let erreur = RwSignal::new(None::<String>);
    let options_matieres = referentiel.with_value(|x| options_matieres(&x.matieres));
    let envoyer = move |_| {
        let s = SaisieEnseignement {
            matiere: matiere.get_untracked(),
            organisme: organisme.get_untracked(),
            libelle: libelle.get_untracked(),
            du: du.get_untracked(),
            au: au.get_untracked(),
            referent: referent.get_untracked(),
            compte: compte.get_untracked(),
        };
        match corps_enseignement(eleve, &s) {
            Err(m) => erreur.set(Some(m)),
            Ok(b) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client().eva5_declarer_enseignement(&b).await?;
                    Ok("Enseignement déclaré.".to_string())
                });
            }
        }
    };
    view! {
        <details>
            <summary>"Déclarer un enseignement suivi ailleurs"</summary>
            <Selection id="evx-e-matiere".to_string() libelle="Matière".to_string() valeur=matiere options=options_matieres/>
            <Selection id="evx-e-organisme".to_string() libelle="Organisme".to_string() valeur=organisme options=options_organismes()/>
            <ChampTexte id="evx-e-libelle".to_string() libelle="Nom de l'organisme (facultatif)".to_string() valeur=libelle/>
            <ChampTexte id="evx-e-du".to_string() libelle="Du".to_string() valeur=du genre="date"/>
            <ChampTexte id="evx-e-au".to_string() libelle="Au (facultatif)".to_string() valeur=au genre="date"/>
            <ChampTexte
                id="evx-e-referent".to_string()
                libelle="Référent à l'organisme (facultatif)".to_string()
                valeur=referent
                erreur=Signal::derive(move || erreur.get())
            />
            <Case id="evx-e-compte" libelle="Sa moyenne compte dans la moyenne générale" coche=compte/>
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>"Déclarer"</Bouton>
        </details>
    }
}
