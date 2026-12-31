//! Études et garderie (socle 43, PS2 et PS3) : tableau « hors cours ce soir » (`/web/periscolaire/ce-soir`), grille
//! hebdomadaire, présence exceptionnelle d'un soir et appel dans l'assiduité. Le serveur compose les listes et décide
//! des droits ; l'écran affiche et relie les actions.

use chrono::NaiveDate;
use ent_types::assiduite::PointerLigneBody;
use ent_types::periscolaire::{ActiviteDto, GrilleLigneDto, HorsCoursLigneDto};
use ent_web_ui::{
    AccesRefuse, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Squelette, Taille, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::{libelle_jour, libelle_nature};
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub(crate) fn libelle_situation(code: &str) -> &'static str {
    match code {
        "present" => "présent",
        "absent" => "absent à l'appel",
        "excuse" => "excusé",
        "remis" => "reparti avec une personne habilitée",
        "ne_reste_pas" => "ne reste pas ce soir",
        "parti_seul" => "parti seul",
        "parti_car" => "parti en car",
        "parti_internat" => "rentré à l'internat",
        "annulee" => "séance annulée",
        _ => "attendu, appel non fait",
    }
}

/// L'appel dans l'assiduité s'ouvre le jour même ou le lendemain (règle du serveur).
pub(crate) fn ouvrable_en_assiduite(seance: NaiveDate, aujourdhui: NaiveDate) -> bool {
    seance <= aujourdhui && (aujourdhui - seance).num_days() <= 1
}

/// Ceux qui sont encore sous la responsabilité de l'établissement ce soir.
pub(crate) fn encore_la(lignes: &[HorsCoursLigneDto]) -> usize {
    let mut v: Vec<Uuid> = lignes
        .iter()
        .filter(|l| matches!(l.situation.as_str(), "attendu" | "present"))
        .map(|l| l.eleve_id)
        .collect();
    v.sort_unstable();
    v.dedup();
    v.len()
}

#[component]
pub fn PageHorsCours() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Hors cours ce soir"/>
        <EnTetePage
            surtitre="Vie de l'établissement".to_string()
            titre="Hors cours ce soir".to_string()
            sous_titre="Qui est resté après les cours, dans quelle activité et avec quel adulte.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="Cette page est réservée au personnel de l'établissement."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Tableau/> <ReglageFin/> }.into_any(),
        }}
    }
}

/// Réglage de la fin d'activité : au-delà de ce délai, les élèves ni remis ni partis sont signalés.
#[component]
fn ReglageFin() -> impl IntoView {
    let moteur = use_droits_moteur();
    let reglage =
        LocalResource::new(|| async { session::client().periscolaire_reglage_fin().await });
    let delai = RwSignal::new(String::new());
    Effect::new(move |_| {
        if let Some(Ok(r)) = reglage.get() {
            delai.set(r.delai_non_recuperes_min.to_string());
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| reglage.refetch()));
    let enregistrer = move |(): ()| {
        let Ok(d) = delai.get_untracked().trim().parse::<i16>() else {
            return ecriture
                .erreur
                .set(Some("Indiquez un nombre de minutes.".to_string()));
        };
        ecriture.lancer(async move {
            session::client()
                .periscolaire_definir_reglage_fin(d)
                .await?;
            Ok("Réglage enregistré.".to_string())
        });
    };
    view! {
        {move || moteur.get().a("periscolaire.gerer").then(|| view! {
            <details>
                <summary>"Signalement des élèves non récupérés"</summary>
                <RetourEcriture ecriture=ecriture/>
                <ChampTexte id="per-delai" libelle="Minutes après la fin de l'activité" valeur=delai genre="number"/>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>"Enregistrer"</Bouton>
            </details>
        })}
    }
}

#[component]
fn Tableau() -> impl IntoView {
    let donnees =
        LocalResource::new(|| async { session::client().periscolaire_hors_cours().await });
    view! {
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| donnees.refetch())>"Actualiser"</Bouton>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement du tableau du soir…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(d)) if d.lignes.is_empty() => view! {
                <EtatVide titre="Personne après les cours" message="Aucune séance ne compte d'élève aujourd'hui (les séances se génèrent depuis l'activité)."/>
            }.into_any(),
            Some(Ok(d)) => view! {
                <p role="status">{format!("{} élève(s) encore attendu(s) ou présent(s) le {}.", encore_la(&d.lignes), d.jour.format("%d/%m/%Y"))}</p>
                <table class="ui-tableau">
                    <caption>"Élèves attendus après les cours"</caption>
                    <thead>
                        <tr>
                            <th scope="col">"Élève"</th>
                            <th scope="col">"Activité"</th>
                            <th scope="col">"Horaire"</th>
                            <th scope="col">"Adulte"</th>
                            <th scope="col">"Situation"</th>
                        </tr>
                    </thead>
                    <tbody>
                        {d.lignes.into_iter().map(|l| view! {
                            <tr>
                                <th scope="row">{l.eleve_libelle}</th>
                                <td>{format!("{} ({}){}", l.activite_libelle, libelle_nature(&l.nature), if l.ponctuel { " · exceptionnel" } else { "" })}</td>
                                <td>{format!("{} à {}", l.heure_debut.format("%H:%M"), l.heure_fin.format("%H:%M"))}</td>
                                <td>{l.encadrant.unwrap_or_else(|| "Non désigné".to_string())}</td>
                                <td>{libelle_situation(&l.situation)}{l.annonce.clone().map(|a| view! { <br/><strong>{a}</strong> })}</td>
                            </tr>
                        }).collect_view()}
                    </tbody>
                </table>
            }.into_any(),
        }}
    }
}

/// Grille hebdomadaire d'une étude ou d'une garderie.
#[component]
pub fn Grille(
    activite: ActiviteDto,
    gerer: bool,
    version: RwSignal<u32>,
    ecriture: Ecriture,
) -> impl IntoView {
    let aid = activite.id;
    let jours = StoredValue::new(activite.jours.clone());
    let donnees = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().periscolaire_grille(aid).await }
    });
    view! {
        <section class="per-section" aria-labelledby="per-grille">
            <h3 id="per-grille" class="vs-section-titre">"Grille de la semaine"</h3>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de la grille…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun inscrit"/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="per-liste">
                        {l.into_iter().map(|g| view! { <LigneGrille g=g jours=jours.get_value() gerer=gerer ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn LigneGrille(
    g: GrilleLigneDto,
    jours: Vec<i16>,
    gerer: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = g.inscription_id;
    let nom = g.eleve_libelle.clone();
    let n2 = nom.clone();
    let coches: Vec<(i16, RwSignal<bool>)> = jours
        .iter()
        .map(|j| (*j, RwSignal::new(g.jours.contains(j))))
        .collect();
    let envoi = coches.clone();
    view! {
        <li class="per-ligne">
            <fieldset class="ui-champ">
                <legend class="ui-champ__libelle">{nom}</legend>
                {gerer.then(|| view! {
                    <div class="per-jours">
                        {coches.iter().map(|(j, c)| view! {
                            <Case id=format!("per-grille-{id}-{j}") libelle=libelle_jour(*j) coche=*c/>
                        }).collect_view()}
                    </div>
                    <Bouton
                        variante=Variante::Secondaire
                        taille=Taille::Compacte
                        en_cours=ecriture.en_cours
                        libelle_accessible=format!("Enregistrer les jours de {n2}")
                        on_click=Callback::new(move |_| {
                            let j: Vec<i16> = envoi.iter().filter(|(_, c)| c.get_untracked()).map(|(j, _)| *j).collect();
                            ecriture.lancer(async move {
                                session::client().periscolaire_poser_grille(id, &j).await?;
                                Ok("Grille enregistrée.".to_string())
                            });
                        })
                    >
                        "Enregistrer"
                    </Bouton>
                })}
                {(!gerer).then(|| view! { <p>{super::modele::libelle_jours(&g.jours)}</p> })}
            </fieldset>
        </li>
    }
}

/// Exception d'une séance à venir : un élève de plus, un élève en moins, ou retour à la grille.
#[component]
pub fn Exception(seance: Uuid, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let choix = RwSignal::new(None::<(Uuid, String)>);
    let envoyer = move |sens: Option<&'static str>| {
        let Some((eleve, nom)) = choix.get_untracked() else {
            return;
        };
        ecriture.lancer(async move {
            session::client()
                .periscolaire_ponctuel(seance, eleve, sens)
                .await?;
            Ok(format!(
                "{nom} : {}.",
                match sens {
                    Some("present") => "attendu exceptionnellement",
                    Some(_) => "ne reste pas",
                    None => "retour à la grille",
                }
            ))
        });
    };
    view! {
        <div class="per-exception">
            <Bouton
                variante=Variante::Discret
                taille=Taille::Compacte
                libelle_accessible="Signaler une exception pour cette séance"
                on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))
            >
                "Exception du jour"
            </Bouton>
            {move || ouvert.get().then(|| view! {
                <RechercheEleve
                    id=format!("per-exception-{seance}")
                    libelle="Élève concerné"
                    action="Choisir"
                    on_choisir=Callback::new(move |c| choix.set(Some(c)))
                />
                {move || choix.get().map(|(_, nom)| view! {
                    <p>{format!("Élève choisi : {nom}")}</p>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| envoyer(Some("present")))>"Reste ce soir"</Bouton>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| envoyer(Some("absent")))>"Ne reste pas"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| envoyer(None))>"Revenir à la grille"</Bouton>
                })}
            })}
        </div>
    }
}

/// Ouvre l'appel de la séance dans l'assiduité (étude, accompagnement) et le fait sur place : on coche les absents.
#[component]
pub fn AppelAssiduite(seance: Uuid, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    view! {
        <div class="per-assiduite">
            <Bouton
                variante=Variante::Secondaire
                taille=Taille::Compacte
                libelle_accessible="Faire l'appel d'assiduité de cette séance"
                on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))
            >
                "Appel d'assiduité"
            </Bouton>
            {move || ouvert.get().then(|| view! { <FeuilleAssiduite seance=seance ecriture=ecriture/> })}
        </div>
    }
}

#[component]
fn FeuilleAssiduite(seance: Uuid, ecriture: Ecriture) -> impl IntoView {
    let donnees = LocalResource::new(move || async move {
        let c = session::client();
        let o = c.periscolaire_appel_assiduite(seance).await?;
        c.appel_v2(o.appel_id).await
    });
    view! {
        {move || match donnees.get() {
            None => view! { <Squelette lignes=3 libelle="Ouverture de l'appel…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(a)) if a.etat != "en_cours" => view! {
                <p role="status">{format!("Appel fait : {} présent(s), {} absent(s). Les corrections passent par l'assiduité.", a.recapitulatif.presents, a.recapitulatif.absents)}</p>
            }.into_any(),
            Some(Ok(a)) => {
                let appel_id = a.id;
                // (élève, absent au chargement, case « absent »)
                let lignes: Vec<(Uuid, bool, String, RwSignal<bool>)> = a.lignes.iter().map(|l| {
                    let absent = l.etat == "absent";
                    (l.eleve_id, absent, l.eleve_label.clone().unwrap_or_else(|| "Élève".to_string()), RwSignal::new(absent))
                }).collect();
                let envoi = lignes.clone();
                let valider = move |_| {
                    let changes: Vec<(Uuid, &'static str)> = envoi.iter()
                        .filter(|(_, avant, _, c)| *avant != c.get_untracked())
                        .map(|(e, _, _, c)| (*e, if c.get_untracked() { "absent" } else { "present" }))
                        .collect();
                    ecriture.lancer(async move {
                        let c = session::client();
                        for (eleve_id, etat) in changes {
                            c.pointer_ligne(appel_id, &PointerLigneBody { eleve_id, etat: etat.into(), minutes: None, lieu_code: None }).await?;
                        }
                        c.valider_appel_v2(appel_id, true).await?;
                        Ok("Appel d'assiduité fait.".to_string())
                    });
                };
                view! {
                    <p>"Cochez les absents."</p>
                    <ul class="ui-liste">
                        {lignes.into_iter().map(|(e, _, nom, c)| view! {
                            <li class="ui-liste__element">
                                <Case id=format!("per-assid-{e}") libelle=nom coche=c/>
                            </li>
                        }).collect_view()}
                    </ul>
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(valider)>"Appel fait"</Bouton>
                }.into_any()
            }
        }}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveTime;

    #[test]
    fn l_appel_d_assiduite_s_ouvre_le_jour_meme_ou_le_lendemain() {
        let j = |d| NaiveDate::from_ymd_opt(2027, 1, d).unwrap();
        assert!(ouvrable_en_assiduite(j(12), j(12)));
        assert!(ouvrable_en_assiduite(j(11), j(12)));
        assert!(!ouvrable_en_assiduite(j(10), j(12)));
        assert!(!ouvrable_en_assiduite(j(13), j(12)));
    }

    #[test]
    fn un_eleve_parti_ou_absent_n_est_plus_compte() {
        let l = |e: u128, s: &str| HorsCoursLigneDto {
            annonce: None,
            eleve_id: Uuid::from_u128(e),
            eleve_libelle: String::new(),
            seance_id: Uuid::nil(),
            activite_libelle: String::new(),
            nature: "etude".into(),
            heure_debut: NaiveTime::MIN,
            heure_fin: NaiveTime::MIN,
            encadrant: None,
            ponctuel: false,
            situation: s.into(),
        };
        assert_eq!(
            encore_la(&[
                l(1, "present"),
                l(1, "attendu"),
                l(2, "remis"),
                l(3, "ne_reste_pas")
            ]),
            1
        );
    }
}
