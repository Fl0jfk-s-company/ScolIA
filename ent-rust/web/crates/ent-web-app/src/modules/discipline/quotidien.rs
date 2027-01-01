//! Les gestes du quotidien de la discipline (socle 13, lots D1 et D2) : observations, exclusions de cours, objets
//! confisqués, contestations de punitions.
//!
//! | Écran | Adresse | Qui |
//! |---|---|---|
//! | Observations d'un élève | `/web/discipline/observations` | `discipline.observer` |
//! | Exclusions de cours du jour | `/web/discipline/exclusions` | vie scolaire ; le professeur rend son compte rendu |
//! | Objets confisqués | `/web/discipline/confiscations` | personnel |
//! | Contestations de punitions | `/web/discipline/contestations` | `discipline.gerer` |
//!
//! Le serveur décide de tout (droits, cloisonnement, contrôle des textes) ; l'écran affiche ses refus tels quels.

use chrono::{DateTime, Duration, NaiveDate, Utc};
use ent_types::discipline_d2::ExclusionVueDto;
use ent_web_api::discipline_quotidien::{
    ConfiscationDto, ContestationDto, NouvelleConfiscationBody, NouvelleObservationBody,
    ObservationDto,
};
use ent_web_ui::{
    Badge, Bouton, Case, ChampTexte, Confirmation, EnTetePage, EtatVide, Selection, Squelette,
    TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::moi_id;
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_heure_paris, date_longue};

fn libelle_objet(code: &str) -> &'static str {
    match code {
        "telephone" => "Téléphone",
        "ecouteurs" => "Écouteurs",
        "objet_dangereux" => "Objet dangereux",
        _ => "Autre objet",
    }
}

fn libelle_remise(code: &str) -> &'static str {
    match code {
        "famille" => "À la famille",
        _ => "À l'élève en fin de journée",
    }
}

/// Issue d'une contestation, dite de la même façon au personnel et à la famille.
pub(super) fn libelle_issue(code: &str) -> &'static str {
    match code {
        "annulee" => "punition annulée",
        "levee" => "punition levée",
        _ => "punition maintenue",
    }
}

/// L'auteur retire son observation dans les 24 heures ; ensuite, seul qui traite les incidents le peut (même règle
/// que le serveur, qui revérifie).
fn retirable(
    auteur: bool,
    traite: bool,
    cree_le: DateTime<Utc>,
    maintenant: DateTime<Utc>,
) -> bool {
    traite || (auteur && maintenant - cree_le <= Duration::hours(24))
}

fn options(valeurs: &[(&str, &str)]) -> Vec<(String, String)> {
    valeurs
        .iter()
        .map(|(v, l)| (v.to_string(), l.to_string()))
        .collect()
}

// ═══════════════════════════════════ Observations ═══════════════════════════════════

#[component]
pub fn PageObservations() -> impl IntoView {
    let choisi = RwSignal::new(None::<(Uuid, String)>);
    view! {
        <Title text="Observations"/>
        <EnTetePage
            surtitre="Vie scolaire".to_string()
            titre="Observations".to_string()
            sous_titre="Un mot sur un élève, positif ou non. Sans punition ; la famille le voit si vous le choisissez.".to_string()
        />
        <RechercheEleve
            id="obs-eleve"
            libelle="Élève"
            on_choisir=Callback::new(move |e| choisi.set(Some(e)))
        />
        {move || choisi.get().map(|(id, nom)| view! { <ObservationsEleve eleve=id nom=nom/> })}
    }
}

#[component]
fn ObservationsEleve(eleve: Uuid, nom: String) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().discipline_observations_eleve(eleve).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let sens = RwSignal::new("positive".to_string());
    let texte = RwSignal::new(String::new());
    // Proposition de départ (la même que le serveur) : une observation positive se montre, une négative non.
    let visible = RwSignal::new(true);
    Effect::new(move |_| visible.set(sens.get() == "positive"));
    let envoyer = move |_| {
        let t = texte.get_untracked().trim().to_string();
        if t.is_empty() {
            ecriture.erreur.set(Some("Écrivez l'observation.".into()));
            return;
        }
        let corps = NouvelleObservationBody {
            eleves: vec![eleve],
            sens: sens.get_untracked(),
            texte: t,
            visible_famille: Some(visible.get_untracked()),
        };
        ecriture.lancer(async move {
            session::client()
                .discipline_observer(&corps)
                .await
                .map(|_| {
                    texte.set(String::new());
                    "Observation enregistrée.".to_string()
                })
        });
    };
    view! {
        <h2 class="dis-titre-section">{nom}</h2>
        <RetourEcriture ecriture=ecriture/>
        <Selection id="obs-sens" libelle="Sens" valeur=sens
            options=options(&[("positive", "Positive"), ("negative", "Négative")])/>
        <ZoneTexte id="obs-texte" libelle="Observation" valeur=texte requis=true/>
        <Case id="obs-famille" libelle="Visible par la famille" coche=visible/>
        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>"Enregistrer l'observation"</Bouton>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des observations…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune observation" message="Rien n'a encore été noté sur cet élève."/>
            }.into_any(),
            Some(Ok(l)) => view! { <ListeObservations lignes=l ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn ListeObservations(lignes: Vec<ObservationDto>, ecriture: Ecriture) -> impl IntoView {
    let moi = moi_id();
    let moteur = use_droits_moteur();
    view! {
        <ul class="dis-personnes">
            {lignes.into_iter().map(|o| {
                let id = o.id;
                let positive = o.sens == "positive";
                let retiree = o.etat == "retiree";
                let (auteur, cree_le) = (o.auteur_user_id, o.cree_le);
                let montrer = move || {
                    let traite = moteur.with(|m| m.a_etablissement("discipline.incidents.traiter"));
                    !retiree && retirable(auteur.is_some() && auteur == moi.get(), traite, cree_le, Utc::now())
                };
                view! {
                    <li class="dis-personne">
                        <Badge
                            libelle=if positive { "Positive" } else { "Négative" }
                            ton=if positive { TonEtat::Ok } else { TonEtat::Avertissement }/>
                        <p>{o.texte.clone()}</p>
                        <p class="texte-attenue">{format!(
                            "{}{}{}",
                            date_heure_paris(o.cree_le),
                            if o.visible_famille { " · visible par la famille" } else { " · réservée au personnel" },
                            if retiree { " · retirée" } else { "" },
                        )}</p>
                        {move || montrer().then(|| view! {
                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                ecriture.lancer(async move {
                                    session::client().discipline_retirer_observation(id).await
                                        .map(|_| "Observation retirée.".to_string())
                                });
                            })>"Retirer"</Bouton>
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

// ═══════════════════════════════════ Exclusions de cours ═══════════════════════════════════

#[component]
pub fn PageExclusions() -> impl IntoView {
    let jour = RwSignal::new(aujourdhui().format("%Y-%m-%d").to_string());
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        let j = NaiveDate::parse_from_str(&jour.get(), "%Y-%m-%d").unwrap_or_else(|_| aujourdhui());
        async move { session::client().discipline_exclusions(j).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <Title text="Exclusions de cours"/>
        <EnTetePage
            surtitre="Vie scolaire".to_string()
            titre="Exclusions de cours".to_string()
            sous_titre="Qui a été exclu, s'il est arrivé à la vie scolaire, et le compte rendu du professeur.".to_string()
        />
        <ChampTexte id="exc-jour" libelle="Jour" valeur=jour genre="date"/>
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des exclusions…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune exclusion" message="Aucun élève n'a été exclu de cours ce jour-là."/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="dis-personnes">
                    {l.into_iter().map(|x| view! { <LigneExclusion x=x ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn LigneExclusion(x: ExclusionVueDto, ecriture: Ecriture) -> impl IntoView {
    let id = x.punition_id;
    let texte = RwSignal::new(String::new());
    let arrive = x.arrivee_le;
    let rendu = x.rapport_rendu;
    // Affichage seulement : la vie scolaire confirme l'arrivée, le professeur qui a exclu rend le compte rendu.
    let moi = moi_id();
    let moteur = use_droits_moteur();
    let accueille = move || {
        moteur.with(|m| {
            m.a_etablissement("discipline.retenues.gerer")
                || m.a_etablissement("localisation.poser")
        })
    };
    let exclu_par = x.exclu_par;
    let est_auteur = move || moi.get() == Some(exclu_par);
    let titre = match &x.classe {
        Some(c) => format!("{} · {c}", x.eleve_nom),
        None => x.eleve_nom.clone(),
    };
    view! {
        <li class="dis-personne" aria-label=titre.clone()>
            <h2 class="dis-titre-section">{titre.clone()}</h2>
            <p>{format!("Exclu le {}", date_heure_paris(x.exclu_le))}</p>
            {x.travail.clone().map(|t| view! { <p>{format!("Travail à faire : {t}")}</p> })}
            {match arrive {
                Some(a) => view! { <Badge libelle=format!("Arrivé le {}", date_heure_paris(a)) ton=TonEtat::Ok/> }.into_any(),
                None => view! {
                    <Badge libelle="Arrivée non confirmée" ton=TonEtat::Avertissement/>
                    {move || accueille().then(|| view! {
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().discipline_confirmer_arrivee(id).await
                                    .map(|_| "Arrivée confirmée.".to_string())
                            });
                        })>"Confirmer l'arrivée"</Bouton>
                    })}
                }.into_any(),
            }}
            {if rendu {
                view! { <p class="texte-attenue">"Compte rendu reçu."</p> }.into_any()
            } else {
                view! {
                    <Show when=est_auteur fallback=|| view! { <p class="texte-attenue">"Compte rendu du professeur attendu."</p> }>
                    <ZoneTexte id=format!("exc-rapport-{id}") libelle="Compte rendu du professeur" valeur=texte/>
                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let t = texte.get_untracked().trim().to_string();
                        if t.is_empty() {
                            ecriture.erreur.set(Some("Écrivez le compte rendu.".into()));
                            return;
                        }
                        ecriture.lancer(async move {
                            session::client().discipline_rapport_exclusion(id, &t).await.map(|a| {
                                if a.is_empty() {
                                    "Compte rendu enregistré.".to_string()
                                } else {
                                    "Compte rendu enregistré. Relisez-le : il contient une information de santé ou un mot blessant.".to_string()
                                }
                            })
                        });
                    })>"Envoyer le compte rendu"</Bouton>
                    </Show>
                }.into_any()
            }}
        </li>
    }
}

// ═══════════════════════════════════ Objets confisqués ═══════════════════════════════════

#[component]
pub fn PageConfiscations() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().discipline_confiscations().await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let objet = RwSignal::new("telephone".to_string());
    let remise = RwSignal::new("eleve_fin_journee".to_string());
    let description = RwSignal::new(String::new());
    let enregistrer = move |_| {
        let Some((id, _)) = eleve.get_untracked() else {
            ecriture.erreur.set(Some("Choisissez l'élève.".into()));
            return;
        };
        let d = description.get_untracked().trim().to_string();
        if d.is_empty() && matches!(objet.get_untracked().as_str(), "autre" | "objet_dangereux") {
            ecriture.erreur.set(Some("Décrivez l'objet.".into()));
            return;
        }
        let corps = NouvelleConfiscationBody {
            eleve_id: id,
            objet: objet.get_untracked(),
            description: (!d.is_empty()).then_some(d),
            remise_prevue: remise.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client()
                .discipline_confisquer(&corps)
                .await
                .map(|_| {
                    description.set(String::new());
                    eleve.set(None);
                    "Objet enregistré.".to_string()
                })
        });
    };
    view! {
        <Title text="Objets confisqués"/>
        <EnTetePage
            surtitre="Vie scolaire".to_string()
            titre="Objets confisqués".to_string()
            sous_titre="Ce qui est gardé, pour qui, et ce qui a été rendu.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <section aria-labelledby="conf-nouveau">
            <h2 id="conf-nouveau" class="dis-titre-section">"Enregistrer un objet"</h2>
            <RechercheEleve id="conf-eleve" libelle="Élève" on_choisir=Callback::new(move |e| eleve.set(Some(e)))/>
            {move || eleve.get().map(|(_, n)| view! { <p>{format!("Élève choisi : {n}")}</p> })}
            <Selection id="conf-objet" libelle="Objet" valeur=objet options=options(&[
                ("telephone", "Téléphone"), ("ecouteurs", "Écouteurs"),
                ("objet_dangereux", "Objet dangereux"), ("autre", "Autre objet"),
            ])/>
            <ChampTexte id="conf-desc" libelle="Description (obligatoire pour un autre objet ou un objet dangereux)" valeur=description/>
            <Selection id="conf-remise" libelle="Sera rendu" valeur=remise options=options(&[
                ("eleve_fin_journee", "À l'élève en fin de journée"), ("famille", "À la famille"),
            ])/>
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>"Enregistrer"</Bouton>
        </section>
        <section aria-labelledby="conf-liste">
            <h2 id="conf-liste" class="dis-titre-section">"Objets non rendus"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des objets…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Aucun objet" message="Tous les objets confisqués ont été rendus."/>
                }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="dis-personnes">
                        {l.into_iter().map(|c| view! { <LigneObjet c=c ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn LigneObjet(c: ConfiscationDto, ecriture: Ecriture) -> impl IntoView {
    let id = c.id;
    let rendre = move |a: &'static str| {
        ecriture.lancer(async move {
            session::client()
                .discipline_rendre_objet(id, a)
                .await
                .map(|_| "Objet rendu.".to_string())
        });
    };
    view! {
        <li class="dis-personne" aria-label=c.eleve_nom.clone()>
            <strong>{format!("{} · {}", c.eleve_nom, libelle_objet(&c.objet))}</strong>
            {c.description.clone().map(|d| view! { <p>{d}</p> })}
            <p class="texte-attenue">{format!(
                "Gardé le {} · à rendre : {}",
                date_heure_paris(c.confisque_le),
                libelle_remise(&c.remise_prevue),
            )}</p>
            // La remise est tracée : on note à qui l'objet a vraiment été rendu, pas ce qui était prévu.
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                on_click=Callback::new(move |_| rendre("eleve_fin_journee"))>"Rendu à l'élève"</Bouton>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                on_click=Callback::new(move |_| rendre("famille"))>"Rendu à la famille"</Bouton>
        </li>
    }
}

// ═══════════════════════════════════ Contestations ═══════════════════════════════════

#[component]
pub fn PageContestations() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().discipline_contestations().await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <Title text="Contestations"/>
        <EnTetePage
            surtitre="Vie scolaire".to_string()
            titre="Contestations de punitions".to_string()
            sous_titre="Les familles peuvent contester ; chaque réponse est motivée et datée.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des contestations…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune contestation" message="Aucune contestation n'attend de réponse."/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="dis-personnes">
                    {l.into_iter().map(|c| view! { <CarteContestation c=c ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn CarteContestation(c: ContestationDto, ecriture: Ecriture) -> impl IntoView {
    let id = c.id;
    let issue = RwSignal::new("maintenue".to_string());
    let reponse = RwSignal::new(String::new());
    let confirmer = RwSignal::new(false);
    let titre = match &c.classe {
        Some(classe) => format!("{} · {classe} · punition {}", c.eleve_nom, c.numero),
        None => format!("{} · punition {}", c.eleve_nom, c.numero),
    };
    let demander = move |_| {
        if reponse.with_untracked(|t| t.trim().is_empty()) {
            ecriture
                .erreur
                .set(Some("La réponse doit être motivée.".into()));
            return;
        }
        ecriture.erreur.set(None);
        confirmer.set(true);
    };
    let envoyer = move |_| {
        let (i, t) = (
            issue.get_untracked(),
            reponse.get_untracked().trim().to_string(),
        );
        ecriture.lancer(async move {
            session::client()
                .discipline_repondre_contestation(id, &i, &t)
                .await
                .map(|_| "Réponse envoyée.".to_string())
        });
    };
    view! {
        <li class="dis-personne" aria-label=titre.clone()>
            <h2 class="dis-titre-section">{titre.clone()}</h2>
            <p>{c.texte.clone()}</p>
            <p class="texte-attenue">{format!(
                "Reçue le {} · réponse attendue avant le {}",
                date_heure_paris(c.recue_le),
                date_longue(c.echeance),
            )}</p>
            <Selection id=format!("cont-issue-{id}") libelle="Décision" valeur=issue options=options(&[
                ("maintenue", "Punition maintenue"), ("annulee", "Punition annulée"), ("levee", "Punition levée"),
            ])/>
            <ZoneTexte id=format!("cont-rep-{id}") libelle="Réponse à la famille" valeur=reponse requis=true/>
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(demander)>"Répondre"</Bouton>
            {move || {
                let decision = libelle_issue(&issue.get());
                view! {
                    <Confirmation
                        ouvert=confirmer
                        id=format!("cont-conf-{id}")
                        titre="Envoyer cette réponse ?"
                        message=format!("Décision : {decision}. La famille reçoit la réponse ; elle ne se modifie plus.")
                        libelle_confirmer="Envoyer la réponse"
                        on_confirmer=Callback::new(envoyer)
                    />
                }
            }}
        </li>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn observation_retiree_par_son_auteur_pendant_un_jour_puis_par_la_vie_scolaire() {
        let t = DateTime::from_timestamp(1_800_000_000, 0).expect("date");
        assert!(retirable(true, false, t, t + Duration::hours(23)));
        assert!(!retirable(true, false, t, t + Duration::hours(25)));
        assert!(!retirable(false, false, t, t));
        assert!(retirable(false, true, t, t + Duration::days(30)));
    }

    #[test]
    fn issue_de_la_contestation_en_clair() {
        assert_eq!(libelle_issue("levee"), "punition levée");
        assert_eq!(libelle_issue("annulee"), "punition annulée");
        assert_eq!(libelle_issue("maintenue"), "punition maintenue");
    }
}
