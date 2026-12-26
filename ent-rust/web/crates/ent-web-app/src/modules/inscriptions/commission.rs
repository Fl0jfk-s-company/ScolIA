//! Commissions d'admission et liste d'attente (`/web/inscriptions/commissions`).
//!
//! Par campagne : les conditions de confirmation exigées, les séances de commission (ordre du jour,
//! examen dossier par dossier, publication, clôture avec procès-verbal) et la liste d'attente de
//! chaque offre. Le serveur garde les règles : places, rang, déports, droits.

use ent_web_api::types_inscriptions::CampagneDto;
use ent_web_api::types_inscriptions_decisions::{
    CommissionBody, CommissionClotureBody, CommissionDossiersBody, CommissionDto,
    ConditionsCampagneBody, ListeAttenteDto, PublierBody,
};
use ent_web_ui::{
    Alerte, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette, Taille,
    Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele_commission::{
    libelle_statut_commission, phrase_places, saisie_commission, CODES_CONDITIONS,
};
use super::Instruction;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{date_heure_paris, paris_vers_utc};

#[component]
pub fn PageCommissions() -> impl IntoView {
    let campagnes =
        LocalResource::new(|| async { session::client().campagnes_inscription().await });
    view! {
        <Title text="Commissions et liste d'attente"/>
        <EnTetePage
            surtitre="Inscriptions".to_string()
            titre="Commissions et liste d'attente".to_string()
            sous_titre="Choisissez une campagne : conditions de confirmation, séances de commission, liste d'attente par offre.".to_string()
        />
        {move || match campagnes.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des campagnes…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| campagnes.refetch())/>
            }.into_any(),
            Some(Ok(l)) => view! { <Campagnes campagnes=l.into_iter().filter(|c| c.nature == "admission").collect()/> }.into_any(),
        }}
    }
}

#[component]
fn Campagnes(campagnes: Vec<CampagneDto>) -> impl IntoView {
    if campagnes.is_empty() {
        return view! { <EtatVide titre="Aucune campagne d'admission" message="Créez d'abord une campagne depuis l'écran des inscriptions."/> }.into_any();
    }
    let choix = RwSignal::new(campagnes[0].id.to_string());
    let options = campagnes
        .iter()
        .map(|c| {
            (
                c.id.to_string(),
                format!("{} ({})", c.libelle, c.annee_cible),
            )
        })
        .collect::<Vec<_>>();
    let campagnes = StoredValue::new(campagnes);
    view! {
        <Selection id="com-campagne" libelle="Campagne" valeur=choix options=options/>
        {move || {
            let choisie = choix.get();
            campagnes
                .with_value(|l| l.iter().find(|c| c.id.to_string() == choisie).cloned())
                .map(|c| view! { <UneCampagne campagne=c/> })
        }}
    }
    .into_any()
}

#[component]
fn UneCampagne(campagne: CampagneDto) -> impl IntoView {
    let id = campagne.id;
    let offres = campagne.offres.clone();
    view! {
        <Conditions campagne=id/>
        <Commissions campagne=id/>
        <section class="pile" aria-labelledby="com-attente">
            <h2 id="com-attente">"Liste d'attente"</h2>
            {offres.is_empty().then(|| view! { <p>"Aucune offre : les offres naissent des niveaux de la campagne à son ouverture."</p> })}
            {offres.into_iter().map(|o| view! { <Offre id=o.id libelle=o.libelle_public/> }).collect_view()}
        </section>
    }
}

#[component]
fn Conditions(campagne: Uuid) -> impl IntoView {
    let actuelles = LocalResource::new(move || async move {
        session::client()
            .inscription_conditions_campagne(campagne)
            .await
    });
    view! {
        <section class="pile carte" aria-labelledby="com-conditions">
            <h2 id="com-conditions">"Conditions de confirmation"</h2>
            <p>"Ce qu'il faut remplir pour qu'une admission devienne définitive, en plus des accords et des pièces obligatoires."</p>
            {move || match actuelles.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des conditions…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| actuelles.refetch())/>
                }.into_any(),
                Some(Ok(codes)) => view! { <CasesConditions campagne=campagne codes=codes/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn CasesConditions(campagne: Uuid, codes: Vec<String>) -> impl IntoView {
    let cases: Vec<(&'static str, &'static str, RwSignal<bool>)> = CODES_CONDITIONS
        .iter()
        .map(|(c, l)| (*c, *l, RwSignal::new(codes.iter().any(|x| x == c))))
        .collect();
    let saisie = StoredValue::new(cases.clone());
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let enregistrer = move |_| {
        let b = ConditionsCampagneBody {
            codes: saisie.with_value(|c| {
                c.iter()
                    .filter(|(_, _, s)| s.get_untracked())
                    .map(|(code, _, _)| code.to_string())
                    .collect()
            }),
        };
        ecriture.lancer(async move {
            session::client()
                .inscription_definir_conditions_campagne(campagne, &b)
                .await
                .map(|_| "Conditions enregistrées.".to_string())
        });
    };
    view! {
        {cases.into_iter().map(|(code, libelle, s)| view! { <Case id=format!("com-cond-{code}") libelle=libelle coche=s/> }).collect_view()}
        <RetourEcriture ecriture=ecriture/>
        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>"Enregistrer les conditions"</Bouton>
    }
}

#[component]
fn Commissions(campagne: Uuid) -> impl IntoView {
    let liste = LocalResource::new(move || async move {
        session::client()
            .inscription_commissions(Some(campagne), None)
            .await
    });
    let ouverte = RwSignal::new(None::<Uuid>);
    let intitule = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let heure = RwSignal::new("14:00".to_string());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let creer = move |_| {
        let (intitule, seance_le) = match saisie_commission(
            &intitule.get_untracked(),
            &date.get_untracked(),
            &heure.get_untracked(),
            paris_vers_utc,
        ) {
            Ok(s) => s,
            Err(m) => return ecriture.erreur.set(Some(m)),
        };
        let b = CommissionBody {
            campagne_id: campagne,
            intitule,
            seance_le,
            ..Default::default()
        };
        ecriture.lancer(async move {
            session::client()
                .inscription_creer_commission(&b)
                .await
                .map(|_| "Commission créée.".to_string())
        });
    };
    view! {
        <section class="pile" aria-labelledby="com-seances">
            <h2 id="com-seances">"Séances de commission"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des séances…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
                }.into_any(),
                Some(Ok(l)) => view! {
                    {l.is_empty().then(|| view! { <p>"Aucune séance pour l'instant."</p> })}
                    <ul class="pile">
                        {l.into_iter().map(|c| {
                            let cid = c.id;
                            view! {
                                <li class="pile carte">
                                    <p><strong>{c.intitule.clone()}</strong>{format!(" — {} — {} dossier(s), {}", date_heure_paris(c.seance_le), c.dossiers.len(), libelle_statut_commission(&c.statut))}</p>
                                    <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=Callback::new(move |_| ouverte.update(|o| *o = if *o == Some(cid) { None } else { Some(cid) }))>
                                        {move || if ouverte.get() == Some(cid) { "Refermer" } else { "Ouvrir la séance" }}
                                    </Bouton>
                                    <Show when=move || ouverte.get() == Some(cid)>
                                        <Seance id=cid campagne=campagne/>
                                    </Show>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <details>
                <summary>"Prévoir une nouvelle séance"</summary>
                <div class="pile">
                    <ChampTexte id="com-intitule" libelle="Intitulé (par exemple « Admissions en 6e »)" valeur=intitule/>
                    <ChampTexte id="com-date" libelle="Date" valeur=date genre="date"/>
                    <ChampTexte id="com-heure" libelle="Heure (Paris)" valeur=heure/>
                    <RetourEcriture ecriture=ecriture/>
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(creer)>"Créer la séance"</Bouton>
                </div>
            </details>
        </section>
    }
}

#[component]
fn Seance(id: Uuid, campagne: Uuid) -> impl IntoView {
    let seance =
        LocalResource::new(
            move || async move { session::client().inscription_commission(id).await },
        );
    view! {
        {move || match seance.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de la séance…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| seance.refetch())/>
            }.into_any(),
            Some(Ok(c)) => view! { <DetailSeance seance=c campagne=campagne recharger=Callback::new(move |_| seance.refetch())/> }.into_any(),
        }}
    }
}

#[component]
fn DetailSeance(seance: CommissionDto, campagne: Uuid, recharger: Callback<()>) -> impl IntoView {
    let id = seance.id;
    let close = seance.statut == "cloturee";
    let examine = RwSignal::new(None::<Uuid>);
    let ajout = RwSignal::new(String::new());
    let pv = RwSignal::new(seance.pv_texte.clone().unwrap_or_default());
    let plage_calme = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(recharger);
    let deja: Vec<Uuid> = seance.dossiers.iter().map(|d| d.dossier_id).collect();
    let deja = StoredValue::new(deja);
    let dossiers = LocalResource::new(move || async move {
        session::client().dossiers_inscription(Some(campagne)).await
    });
    let ajouter = move |_| {
        let Ok(d) = Uuid::parse_str(&ajout.get_untracked()) else {
            return ecriture
                .erreur
                .set(Some("Choisissez le dossier à ajouter.".into()));
        };
        let b = CommissionDossiersBody {
            ajouter: vec![d],
            retirer: vec![],
        };
        ecriture.lancer(async move {
            session::client()
                .inscription_commission_dossiers(id, &b)
                .await
                .map(|_| "Dossier ajouté à l'ordre du jour.".to_string())
        });
    };
    let publier = move |_| {
        let b = PublierBody {
            publier_le: None,
            confirmer_plage_calme: plage_calme.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client()
                .inscription_commission_publier(id, &b)
                .await
                .map(|p| {
                    format!(
                        "{} décision(s) publiée(s), {} famille(s) prévenue(s).",
                        p.publiees, p.familles_prevenues
                    )
                })
        });
    };
    let cloturer = move |_| {
        let t = pv.get_untracked();
        let b = CommissionClotureBody {
            pv_texte: (!t.trim().is_empty()).then_some(t),
        };
        ecriture.lancer(async move {
            session::client()
                .inscription_commission_cloturer(id, &b)
                .await
                .map(|_| "Séance close.".to_string())
        });
    };
    view! {
        <ul class="liste" aria-label="Places par offre">
            {seance.places.iter().map(|p| view! { <li>{format!("{} : {}", p.libelle, phrase_places(p.capacite, p.disponibles, p.liste_attente))}</li> }).collect_view()}
        </ul>
        <table class="tableau"><caption class="ui-sr">"Ordre du jour"</caption>
            <thead><tr><th scope="col">"Dossier"</th><th scope="col">"Élève"</th><th scope="col">"Niveau"</th><th scope="col">"Avis"</th><th scope="col">"Décision"</th><th scope="col">"Actions"</th></tr></thead>
            <tbody>
                {seance.dossiers.iter().map(|d| {
                    let did = d.dossier_id;
                    let retirer = move |_| {
                        let b = CommissionDossiersBody { ajouter: vec![], retirer: vec![did] };
                        ecriture.lancer(async move {
                            session::client()
                                .inscription_commission_dossiers(id, &b)
                                .await
                                .map(|_| "Dossier retiré de l'ordre du jour.".to_string())
                        });
                    };
                    view! {
                        <tr>
                            <th scope="row">{d.reference.clone()}</th>
                            <td>{format!("{} {}", d.eleve_prenom, d.eleve_nom)}</td>
                            <td>{d.niveau_demande.clone().unwrap_or_default()}</td>
                            <td>{d.nb_avis}</td>
                            <td>{d.derniere_decision.as_deref().map(super::modele_decisions::libelle_sens).unwrap_or("À décider")}</td>
                            <td>
                                <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=Callback::new(move |_| examine.set(Some(did)))>"Examiner"</Bouton>
                                {(!close).then(|| view! { <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=Callback::new(retirer)>"Retirer"</Bouton> })}
                            </td>
                        </tr>
                    }
                }).collect_view()}
            </tbody>
        </table>
        {move || examine.get().map(|d| view! { <Instruction id=d apres=recharger/> })}
        {(!close).then(|| view! {
            <div class="pile">
                {move || match dossiers.get() {
                    Some(Ok(l)) => {
                        let mut options = vec![(String::new(), "Choisir un dossier".to_string())];
                        options.extend(l.into_iter()
                            .filter(|x| !deja.with_value(|d| d.contains(&x.id)))
                            .map(|x| (x.id.to_string(), format!("{} — {} {}", x.reference, x.eleve_prenom, x.eleve_nom))));
                        view! { <Selection id="com-ajout" libelle="Ajouter un dossier à l'ordre du jour" valeur=ajout options=options/> }.into_any()
                    }
                    Some(Err(e)) => view! { <Alerte niveau=Niveau::Erreur titre=e.message_utilisateur()/> }.into_any(),
                    None => view! { <Squelette lignes=1 libelle="Chargement des dossiers…"/> }.into_any(),
                }}
                <Bouton variante=Variante::Secondaire on_click=Callback::new(ajouter)>"Ajouter"</Bouton>
                <Case id="com-plage-calme" libelle="Envoyer même pendant la plage de tranquillité" coche=plage_calme/>
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(publier)>"Publier les décisions de la séance"</Bouton>
                <ZoneTexte id="com-pv" libelle="Procès-verbal" valeur=pv/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(cloturer)>"Clore la séance"</Bouton>
            </div>
        })}
        <RetourEcriture ecriture=ecriture/>
    }
}

#[component]
fn Offre(id: Uuid, libelle: String) -> impl IntoView {
    let ouverte = RwSignal::new(false);
    view! {
        <div class="pile carte">
            <p><strong>{libelle}</strong></p>
            <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=Callback::new(move |_| ouverte.update(|o| *o = !*o))>
                {move || if ouverte.get() { "Masquer la liste" } else { "Voir la liste d'attente" }}
            </Bouton>
            <Show when=move || ouverte.get()>
                <Attente offre=id/>
            </Show>
        </div>
    }
}

#[component]
fn Attente(offre: Uuid) -> impl IntoView {
    let liste = RwSignal::new(None::<ListeAttenteDto>);
    let lecture = LocalResource::new(move || async move {
        session::client().inscription_liste_attente(offre).await
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        lecture.refetch();
    }));
    let designer = move |_| {
        ecriture.lancer(async move {
            session::client()
                .inscription_designer_suivants(offre)
                .await
                .map(|l| {
                    liste.set(Some(l));
                    "Les suivants sont désignés : envoyez-leur la proposition depuis « Places proposées ».".to_string()
                })
        });
    };
    view! {
        {move || match lecture.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement de la liste…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lecture.refetch())/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <p>{phrase_places(l.capacite, l.disponibles, l.lignes.len() as i64)}</p>
                <ol class="liste">
                    {l.lignes.into_iter().map(|x| view! {
                        <li>{format!("{}. {} {} ({}){}", x.position, x.eleve_prenom, x.eleve_nom, x.reference,
                            x.proposition_statut.map(|s| format!(", proposition {s}")).unwrap_or_default())}</li>
                    }).collect_view()}
                </ol>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(designer)>"Désigner les suivants pour les places libres"</Bouton>
                <RetourEcriture ecriture=ecriture/>
            }.into_any(),
        }}
    }
}
