//! **Registre de sécurité** (`/web/surete/registre`, socle 14, AC5) : rappels d'exercice, actions à mener, alertes et
//! comptes rendus, imprimables. Les droits et les états sont décidés par le serveur.

use chrono::{DateTime, Local, NaiveDate, Utc};
use ent_types::accueil_securite::*;
use ent_web_ui::{Bouton, ChampTexte, Confirmation, EnTetePage, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::{libelle, ALERTES};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn jour(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

fn instant(d: DateTime<Utc>) -> String {
    d.with_timezone(&Local)
        .format("%d/%m/%Y à %H:%M")
        .to_string()
}

fn titre_alerte(kind: &str, exercice: bool) -> String {
    let nature = libelle(&ALERTES, kind);
    if exercice {
        format!("{nature} (exercice)")
    } else {
        format!("{nature} (alerte réelle)")
    }
}

fn texte_rappel(r: &RappelExerciceDto) -> String {
    let limite = r.a_faire_avant.map(jour).unwrap_or_default();
    match r.etat.as_str() {
        "jamais" => "À faire : aucun exercice enregistré.".to_string(),
        "en_retard" => format!("À faire : en retard depuis le {limite}."),
        "bientot" => format!("À faire avant le {limite}."),
        "a_jour" => format!("À jour jusqu'au {limite}."),
        _ => "Pas de rappel.".to_string(),
    }
}

#[cfg(feature = "hydrate")]
fn imprimer() {
    if let Some(w) = web_sys::window() {
        let _ = w.print();
    }
}

#[cfg(not(feature = "hydrate"))]
fn imprimer() {}

#[component]
pub fn PageRegistreSecurite() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let ouvert = RwSignal::new(None::<Uuid>);
    let registre = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().registre_securite().await }
    });
    view! {
        <Title text="Registre de sécurité"/>
        <EnTetePage
            surtitre="Sûreté".to_string()
            titre="Registre de sécurité".to_string()
            sous_titre="Exercices à faire, actions à mener et comptes rendus.".to_string()
        />
        <p class="fin-rangee fiche-urgence__actions">
            <a href="/web/surete">"Retour à la mise en sûreté"</a>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| imprimer())>"Imprimer"</Bouton>
        </p>
        <RetourEcriture ecriture=ecriture/>
        <Bilan/>
        {move || ouvert.get().map(|a| view! { <CompteRendu alerte=a ouvert=ouvert version=version/> })}
        {move || match registre.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement du registre…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| registre.refetch())/> }.into_any(),
            Some(Ok(r)) => view! { <Contenu r=r ecriture=ecriture ouvert=ouvert/> }.into_any(),
        }}
    }
}

/// Bilan des douze derniers mois (ACS-315), pour la direction.
#[component]
fn Bilan() -> impl IntoView {
    let moteur = crate::noyau::coquille::use_droits_moteur();
    let direction = Memo::new(move |_| moteur.get().a("accueil.securite.valider"));
    let bilan = LocalResource::new(move || {
        let voir = direction.get();
        async move {
            if !voir {
                return Vec::new();
            }
            let j = crate::noyau::temps::aujourdhui();
            session::client()
                .pilotage_accueil(j - chrono::Duration::days(365), j)
                .await
                .unwrap_or_default()
        }
    });
    view! {
        {move || bilan.get().filter(|l| !l.is_empty()).map(|l| view! {
            <section aria-labelledby="reg-bilan">
                <h2 id="reg-bilan" class="vs-section-titre">"Bilan des douze derniers mois"</h2>
                <ul>
                    {l.into_iter().map(|x| view! { <li>{format!("{} : {}", x.libelle, x.nombre)}</li> }).collect_view()}
                </ul>
            </section>
        })}
    }
}

#[component]
fn Contenu(
    r: RegistreSecuriteDto,
    ecriture: Ecriture,
    ouvert: RwSignal<Option<Uuid>>,
) -> impl IntoView {
    let peut = r.peut_valider;
    view! {
        <section aria-labelledby="reg-rappels">
            <h2 id="reg-rappels" class="vs-section-titre">"Exercices"</h2>
            <p>"Les périodicités par défaut sont une proposition ScolIA, pas une obligation réglementaire : vérifiez les vôtres. Aucun message n'est envoyé."</p>
            <ul>
                {r.rappels.into_iter().map(|x| view! { <Rappel r=x peut=peut ecriture=ecriture/> }).collect_view()}
            </ul>
        </section>
        <section aria-labelledby="reg-actions">
            <h2 id="reg-actions" class="vs-section-titre">"Actions à mener"</h2>
            {r.actions_ouvertes.is_empty().then(|| view! { <p>"Aucune action en attente."</p> })}
            <ul>
                {r.actions_ouvertes.into_iter().map(|a| {
                    let id = a.id;
                    view! {
                        <li>
                            {format!("{} — {}, pour le {}", a.libelle, a.responsable, jour(a.echeance))}
                            {a.en_retard.then(|| view! { <strong>" (en retard)"</strong> })}
                            " "
                            <span class="fiche-urgence__actions">
                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        session::client().action_securite_faite(id).await?;
                                        Ok("Action marquée faite.".to_string())
                                    })
                                })>"Faite"</Bouton>
                            </span>
                        </li>
                    }
                }).collect_view()}
            </ul>
        </section>
        <section aria-labelledby="reg-alertes">
            <h2 id="reg-alertes" class="vs-section-titre">"Alertes et exercices"</h2>
            {r.entrees.is_empty().then(|| view! { <p>"Aucune alerte enregistrée."</p> })}
            <table class="fin-tableau">
                <caption>"Alertes, exercices et comptes rendus"</caption>
                <thead><tr><th scope="col">"Date"</th><th scope="col">"Nature"</th><th scope="col">"Compte rendu"</th></tr></thead>
                <tbody>
                    {r.entrees.into_iter().map(|e| {
                        let id = e.alerte.id;
                        let close = e.alerte.levee_le.is_some();
                        let etat = match (e.valide_le, e.compte_rendu_redige, close) {
                            (Some(v), _, _) => format!("Validé le {}", instant(v)),
                            (None, true, _) => "Brouillon, à valider".to_string(),
                            (None, false, true) => "À rédiger".to_string(),
                            (None, false, false) => "Alerte en cours".to_string(),
                        };
                        view! {
                            <tr>
                                <td>{instant(e.alerte.declenchee_le)}</td>
                                <td>{titre_alerte(&e.alerte.kind, e.alerte.exercice)}</td>
                                <td>
                                    {etat}" "
                                    {close.then(|| view! {
                                        <span class="fiche-urgence__actions">
                                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(Some(id)))>"Ouvrir"</Bouton>
                                        </span>
                                    })}
                                </td>
                            </tr>
                        }
                    }).collect_view()}
                </tbody>
            </table>
        </section>
    }
}

#[component]
fn Rappel(r: RappelExerciceDto, peut: bool, ecriture: Ecriture) -> impl IntoView {
    let kind = r.kind.clone();
    let mois = RwSignal::new(r.frequence_mois.to_string());
    let a_faire = matches!(r.etat.as_str(), "jamais" | "en_retard" | "bientot");
    let dernier = r
        .dernier_exercice
        .map(|d| format!(" Dernier exercice : {}.", jour(d)))
        .unwrap_or_default();
    let defaut = if r.par_defaut {
        " Périodicité proposée par défaut."
    } else {
        ""
    };
    let frequence = if r.frequence_mois == 0 {
        "sans périodicité".to_string()
    } else {
        format!("tous les {} mois", r.frequence_mois)
    };
    let texte = format!(
        "{} ({frequence}) : {}{dernier}{defaut}",
        libelle(&ALERTES, &r.kind),
        texte_rappel(&r)
    );
    let enregistrer = move |_: ()| {
        let Ok(n) = mois.get_untracked().trim().parse::<i32>() else {
            ecriture.erreur.set(Some(
                "Indiquez un nombre de mois (0 : pas de rappel).".into(),
            ));
            return;
        };
        let kind = kind.clone();
        ecriture.lancer(async move {
            session::client()
                .regler_frequence_exercice(&kind, n)
                .await?;
            Ok("Périodicité enregistrée.".to_string())
        });
    };
    view! {
        <li>
            {if a_faire { view! { <strong>{texte}</strong> }.into_any() } else { view! { <span>{texte}</span> }.into_any() }}
            {peut.then(|| view! {
                <div class="fin-rangee fiche-urgence__actions">
                    <ChampTexte id=format!("reg-freq-{}", r.kind) libelle="Périodicité en mois (0 : aucune)" valeur=mois genre="number"/>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(enregistrer)>"Régler"</Bouton>
                </div>
            })}
        </li>
    }
}

#[component]
fn CompteRendu(
    alerte: Uuid,
    ouvert: RwSignal<Option<Uuid>>,
    version: RwSignal<u32>,
) -> impl IntoView {
    let relecture = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        relecture.update(|v| *v += 1);
        version.update(|v| *v += 1);
    }));
    let cr = LocalResource::new(move || {
        let _ = relecture.get();
        async move {
            let c = session::client().compte_rendu_securite(alerte).await?;
            let peut = session::client().registre_securite().await?.peut_valider;
            Ok::<_, ent_web_api::ApiError>((c, peut))
        }
    });
    view! {
        <section aria-labelledby="reg-cr">
            <h2 id="reg-cr" class="vs-section-titre">"Compte rendu"</h2>
            <p class="fiche-urgence__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(None))>"Fermer le compte rendu"</Bouton>
            </p>
            <RetourEcriture ecriture=ecriture/>
            {move || match cr.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement du compte rendu…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| cr.refetch())/> }.into_any(),
                Some(Ok((c, peut))) => view! { <Fiche c=c peut=peut ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Fiche(c: CompteRenduDto, peut: bool, ecriture: Ecriture) -> impl IntoView {
    let alerte = c.alerte.id;
    let enregistre = c.id.is_some();
    let entete = format!(
        "{}, le {}. {} élève(s) en classe, {} interne(s), {} visiteur(s), {} à l'abri, {} manquant(s).",
        titre_alerte(&c.alerte.kind, c.alerte.exercice),
        instant(c.alerte.declenchee_le),
        c.eleves_en_classe,
        c.internes,
        c.visiteurs,
        c.en_securite,
        c.manquants
    );
    if let Some(valide_le) = c.valide_le {
        let signature = format!(
            "Rédigé par {}. Validé par {} le {}.",
            c.redige_par_nom.unwrap_or_else(|| "—".into()),
            c.valide_par_nom.unwrap_or_else(|| "—".into()),
            instant(valide_le)
        );
        return view! {
            <article class="fiche-urgence">
                <p>{entete}</p>
                <p>{c.duree_minutes.map(|d| format!("Durée : {d} minute(s)."))}</p>
                <h3>"Observations"</h3>
                <p class="voy-circulaire">{c.observations}</p>
                <h3>"Actions d'amélioration"</h3>
                <ul>
                    {c.actions.into_iter().map(|a| view! {
                        <li>
                            {format!("{} — {}, pour le {}", a.libelle, a.responsable, jour(a.echeance))}
                            {a.faite_le.map(|f| format!(" (faite le {})", instant(f)))}
                        </li>
                    }).collect_view()}
                </ul>
                <p>{signature}</p>
                <p>"Signature de la direction :"</p>
            </article>
        }
        .into_any();
    }

    let observations = RwSignal::new(c.observations);
    let duree = RwSignal::new(c.duree_minutes.map(|d| d.to_string()).unwrap_or_default());
    let actions = RwSignal::new(
        c.actions
            .into_iter()
            .map(|a| ActionSaisieDto {
                libelle: a.libelle,
                responsable: a.responsable,
                echeance: a.echeance,
            })
            .collect::<Vec<_>>(),
    );
    let libelle_action = RwSignal::new(String::new());
    let responsable = RwSignal::new(String::new());
    let echeance = RwSignal::new(String::new());
    let ajouter = Callback::new(move |_| {
        let l = libelle_action.get_untracked().trim().to_string();
        let r = responsable.get_untracked().trim().to_string();
        let d = NaiveDate::parse_from_str(&echeance.get_untracked(), "%Y-%m-%d");
        match d {
            Ok(d) if !l.is_empty() && !r.is_empty() => {
                actions.update(|v| {
                    v.push(ActionSaisieDto {
                        libelle: l,
                        responsable: r,
                        echeance: d,
                    })
                });
                libelle_action.set(String::new());
                responsable.set(String::new());
                echeance.set(String::new());
                ecriture.erreur.set(None);
            }
            _ => ecriture.erreur.set(Some(
                "Une action a un libellé, un responsable et une échéance.".into(),
            )),
        }
    });
    let saisie = move || -> Result<CompteRenduSaisieDto, String> {
        let d = duree.get_untracked();
        let duree_minutes = match d.trim() {
            "" => None,
            t => Some(
                t.parse::<i32>()
                    .map_err(|_| "La durée est un nombre de minutes.".to_string())?,
            ),
        };
        Ok(CompteRenduSaisieDto {
            observations: observations.get_untracked(),
            duree_minutes,
            actions: actions.get_untracked(),
        })
    };
    let enregistrer = Callback::new(move |_| match saisie() {
        Ok(b) => ecriture.lancer(async move {
            session::client()
                .enregistrer_compte_rendu_securite(alerte, &b)
                .await?;
            Ok("Compte rendu enregistré.".to_string())
        }),
        Err(e) => ecriture.erreur.set(Some(e)),
    });
    let confirmer = RwSignal::new(false);
    // La validation enregistre d'abord ce qui est à l'écran : on ne fige jamais une version périmée.
    let valider = Callback::new(move |_| match saisie() {
        Ok(b) => ecriture.lancer(async move {
            let client = session::client();
            client.enregistrer_compte_rendu_securite(alerte, &b).await?;
            client.valider_compte_rendu_securite(alerte).await?;
            Ok("Compte rendu validé.".to_string())
        }),
        Err(e) => ecriture.erreur.set(Some(e)),
    });
    view! {
        <p>{entete}</p>
        {(!enregistre).then(|| view! { <p>"Brouillon pré-rempli, pas encore enregistré."</p> })}
        <ChampTexte id="cr-duree" libelle="Durée en minutes" valeur=duree genre="number"/>
        <ZoneTexte id="cr-observations" libelle="Observations" valeur=observations/>
        <h3>"Actions d'amélioration"</h3>
        <ul>
            {move || actions.get().into_iter().enumerate().map(|(i, a)| view! {
                <li>
                    {format!("{} — {}, pour le {} ", a.libelle, a.responsable, jour(a.echeance))}
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                        actions.update(|v| { if i < v.len() { v.remove(i); } })
                    })>"Retirer"</Bouton>
                </li>
            }).collect_view()}
        </ul>
        <div class="fin-rangee">
            <ChampTexte id="cr-action" libelle="Action" valeur=libelle_action/>
            <ChampTexte id="cr-responsable" libelle="Responsable" valeur=responsable/>
            <ChampTexte id="cr-echeance" libelle="Échéance" valeur=echeance genre="date"/>
            <Bouton variante=Variante::Secondaire on_click=ajouter>"Ajouter l'action"</Bouton>
        </div>
        <div class="dis-actions">
            <Bouton variante=Variante::Primaire on_click=enregistrer>"Enregistrer le brouillon"</Bouton>
            {peut.then(|| view! {
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| confirmer.set(true))>"Valider et signer"</Bouton>
            })}
        </div>
        <Confirmation ouvert=confirmer id="cr-valider" titre="Valider le compte rendu ?"
            message="Une fois validé, il ne pourra plus être modifié." libelle_confirmer="Valider" on_confirmer=valider/>
    }
    .into_any()
}
