//! Réunions de l'inclusion (socle 35, IN5) : `/web/inclusion/reunions` (gestion) : planifier, convoquer, tenir,
//! écrire le compte rendu, diffuser le relevé codé, demander des bilans ; `/web/inclusion/mes-bilans` (professeur).
//! Le compte rendu reste interne ; la famille ne voit que le relevé codé une fois diffusé. Le serveur juge.

use chrono::{NaiveDate, NaiveTime};
use ent_web_api::inclusion_reunions::{QuiConvoquer, Reunion};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, Niveau, Selection, Squelette, TonEtat,
    Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::choix_agent::ChoixAgent;
use super::reunions_modele::{
    date_facultative, date_requise, heure_facultative, libelle_decision, libelle_nature,
    libelle_qualite, libelle_statut, options_decisions, options_motifs_annulation, options_natures,
    options_qualites_personnel,
};
use crate::modules::orientation::choix::ChoixEleve;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{date_heure_paris, date_longue};

/// Ajoute à la confirmation l'avertissement de préavis, sans rien bloquer.
fn avec_preavis(message: &str, court: Option<i32>) -> String {
    match court {
        Some(j) => {
            format!("{message} Attention : le délai de convocation de {j} jours n'est pas tenu.")
        }
        None => message.to_string(),
    }
}

#[component]
pub fn PageReunions() -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    view! {
        <Title text="Réunions de l'inclusion"/>
        <EnTetePage
            surtitre="Inclusion".to_string()
            titre="Réunions".to_string()
            sous_titre="Équipes éducatives et équipes de suivi : convocations, tenue, compte rendu et bilans.".to_string()
        />
        <ChoixEleve id="inc-reu-eleve".to_string() choisi=eleve/>
        {move || eleve.get().map(|(e, _)| view! { <ReunionsEleve eleve=e/> })}
    }
}

#[component]
fn ReunionsEleve(eleve: Uuid) -> impl IntoView {
    let liste =
        LocalResource::new(
            move || async move { session::client().inclusion_reunions(eleve).await },
        );
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    // Gardé ici : la liste est rechargée après l'enregistrement, ce qui recrée chaque réunion.
    let avertissement = RwSignal::new(false);
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || avertissement.get().then(|| view! {
            <Alerte niveau=Niveau::Avertissement titre="Le compte rendu ressemble à un diagnostic : décrivez des observations, pas un trouble."/>
        })}
        <Planifier eleve=eleve ecriture=ecriture/>
        <h2 class="vs-section-titre">"Réunions de l'élève"</h2>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune réunion."</p> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|r| view! { <UneReunion r=r ecriture=ecriture avertissement=avertissement/> }).collect_view().into_any(),
        }}
    }
}

#[component]
fn Planifier(eleve: Uuid, ecriture: Ecriture) -> impl IntoView {
    let nature = RwSignal::new("ess".to_string());
    let jour = RwSignal::new(String::new());
    let heure = RwSignal::new(String::new());
    let lieu = RwSignal::new(String::new());
    let planifier = move |(): ()| {
        let saisie = date_requise(&jour.get_untracked())
            .and_then(|j| heure_facultative(&heure.get_untracked()).map(|h| (j, h)));
        let (j, h) = match saisie {
            Ok(v) => v,
            Err(m) => {
                ecriture.erreur.set(Some(m.to_string()));
                return;
            }
        };
        let n = nature.get_untracked();
        let l = Some(lieu.get_untracked().trim().to_string()).filter(|l| !l.is_empty());
        ecriture.lancer(async move {
            let court = session::client()
                .inclusion_reunion_planifier(eleve, &n, j, h, l.as_deref())
                .await?;
            Ok(avec_preavis(
                "Réunion planifiée. Convoquez maintenant les participants.",
                court,
            ))
        });
    };
    view! {
        <details>
            <summary>"Planifier une réunion"</summary>
            <Selection id="inc-reu-nature" libelle="Nature" valeur=nature options=options_natures()/>
            <ChampTexte id="inc-reu-jour" libelle="Jour" genre="date" valeur=jour requis=true/>
            <ChampTexte id="inc-reu-heure" libelle="Heure (facultative)" genre="time" valeur=heure/>
            <ChampTexte id="inc-reu-lieu" libelle="Lieu (facultatif)" valeur=lieu/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(planifier)>"Planifier"</Bouton>
            </div>
        </details>
    }
}

#[component]
fn UneReunion(r: Reunion, ecriture: Ecriture, avertissement: RwSignal<bool>) -> impl IntoView {
    let id = r.id;
    let planifiee = r.statut == "planifiee";
    let tenue = r.statut == "tenue";
    let ton = match r.statut.as_str() {
        "tenue" => TonEtat::Ok,
        "annulee" => TonEtat::Neutre,
        _ => TonEtat::Info,
    };
    let quand = format!(
        "{}{}{}",
        date_longue(r.jour),
        r.heure
            .map(|h: NaiveTime| format!(" à {}", h.format("%H:%M")))
            .unwrap_or_default(),
        r.lieu
            .as_deref()
            .map(|l| format!(", {l}"))
            .unwrap_or_default()
    );
    let decisions = r.decisions.clone();
    let convoques = r.convoques.clone();
    view! {
        <details>
            <summary>
                <strong>{libelle_nature(&r.nature)}</strong> " : " {quand} " "
                <Badge libelle=libelle_statut(&r.statut) ton=ton/>
            </summary>
            <p class="texte-attenue">{format!("{} {}", r.prenom, r.nom)}</p>
            <h3 class="vs-sous-titre">"Convoqués"</h3>
            {convoques.is_empty().then(|| view! { <p class="texte-attenue">"Personne n'est encore convoqué."</p> })}
            <ul class="ui-liste">
                {convoques.iter().map(|c| {
                    let participant = c.id;
                    let nom = c.libelle.clone().unwrap_or_default();
                    let perdu = c.droit_perdu;
                    let presence = c.present.map(|p| if p { " (présent)" } else { " (absent)" }).unwrap_or_default();
                    let accuse = match (c.accuse_convocation, c.accuse_releve) {
                        (_, true) => " · relevé reçu",
                        (true, false) => " · convocation reçue",
                        _ => "",
                    };
                    view! {
                        <li class="ui-liste__element">
                            <span class="ui-liste__principal">
                                {format!("{} {nom}{presence}{accuse} ", libelle_qualite(&c.qualite))}
                                {perdu.then(|| view! { <Badge libelle="N'a plus le droit : à retirer" ton=TonEtat::Avertissement/> })}
                            </span>
                            {planifiee.then(|| view! {
                                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        session::client().inclusion_reunion_deconvoquer(id, participant).await?;
                                        Ok("Convocation retirée.".to_string())
                                    });
                                })>"Retirer"</Bouton>
                            })}
                        </li>
                    }
                }).collect_view()}
            </ul>
            {planifiee.then(|| view! {
                <Convoquer id=id ecriture=ecriture/>
                <Tenir id=id convoques=convoques.clone() ecriture=ecriture/>
                <Deplacer id=id ecriture=ecriture/>
            })}
            {(!decisions.is_empty()).then(|| view! {
                <h3 class="vs-sous-titre">"Décisions"</h3>
                <ul>
                    {decisions.iter().map(|d| view! {
                        <li>{format!("{}{}", libelle_decision(&d.decision),
                            d.mesure_libelle.as_deref().map(|m| format!(" : {m}")).unwrap_or_default())}</li>
                    }).collect_view()}
                </ul>
            })}
            {tenue.then(|| view! {
                <ComptesRendus id=id ecriture=ecriture avertissement=avertissement/>
                {r.diffuse_le.map_or_else(
                    || view! {
                        <div class="fgc-actions">
                            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                ecriture.lancer(async move {
                                    session::client().inclusion_reunion_diffuser(id).await?;
                                    Ok("Relevé diffusé à toutes les personnes convoquées.".to_string())
                                });
                            })>"Diffuser le relevé à tous les convoqués"</Bouton>
                            <p class="texte-attenue">"Définitif : famille, élève et personnels convoqués pourront le lire."</p>
                        </div>
                    }.into_any(),
                    |d| view! { <p class="texte-attenue">{format!("Relevé diffusé le {}.", date_heure_paris(d))}</p> }.into_any(),
                )}
            })}
            <BilansDemandes id=id planifiee=planifiee ecriture=ecriture/>
        </details>
    }
}

#[component]
fn Convoquer(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    // La liste des comptes n'est lue que si on la demande : chaque lecture est tracée.
    let comptes = LocalResource::new(move || {
        let o = ouvert.get();
        async move {
            if o {
                session::client()
                    .inclusion_reunion_convocables(id)
                    .await
                    .map(Some)
            } else {
                Ok(None)
            }
        }
    });
    let agent = RwSignal::new(None::<(Uuid, String)>);
    let qualite = RwSignal::new("professeur".to_string());
    let externe = RwSignal::new(String::new());
    let convoquer = move |q: String, qui: QuiConvoquer| {
        ecriture.lancer(async move {
            session::client()
                .inclusion_reunion_convoquer(id, &q, qui)
                .await?;
            Ok("Convocation ajoutée.".to_string())
        });
    };
    let convoquer_agent = move |(): ()| {
        let q = qualite.get_untracked();
        match agent.get_untracked() {
            Some((a, _)) => convoquer(q, QuiConvoquer::Agent(a)),
            None => {
                let n = externe.get_untracked().trim().to_string();
                if n.is_empty() {
                    ecriture.erreur.set(Some(
                        "Choisissez un membre du personnel ou nommez l'intervenant.".to_string(),
                    ));
                } else {
                    convoquer(q, QuiConvoquer::Externe(n));
                }
            }
        }
    };
    view! {
        <details>
            <summary>"Convoquer"</summary>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>"Famille et élève"</Bouton>
            {move || match comptes.get() {
                Some(Ok(Some(l))) if l.is_empty() => view! {
                    <p class="texte-attenue">"Aucun compte de responsable ou d'élève à convoquer."</p>
                }.into_any(),
                Some(Ok(Some(l))) => l.into_iter().map(|c| {
                    let (u, q) = (c.user_id, c.qualite.clone());
                    view! {
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| convoquer(q.clone(), QuiConvoquer::Compte(u)))>
                            {format!("Convoquer {} ({})", c.libelle, libelle_qualite(&c.qualite).to_lowercase())}
                        </Bouton>
                        " "
                    }
                }).collect_view().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| comptes.refetch())/> }.into_any(),
                _ => ().into_any(),
            }}
            <Selection id=format!("inc-qual-{id}") libelle="Qualité" valeur=qualite options=options_qualites_personnel()/>
            <ChoixAgent id=format!("inc-conv-{id}") choisi=agent/>
            <ChampTexte id=format!("inc-ext-{id}") libelle="Ou nom d'un intervenant extérieur" valeur=externe/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(convoquer_agent)>"Convoquer"</Bouton>
            </div>
        </details>
    }
}

#[component]
fn Tenir(
    id: Uuid,
    convoques: Vec<ent_web_api::inclusion_reunions::ConvoqueReunion>,
    ecriture: Ecriture,
) -> impl IntoView {
    let presences: Vec<(Uuid, String, RwSignal<bool>)> = convoques
        .iter()
        .map(|c| {
            let nom = format!(
                "{} {}",
                libelle_qualite(&c.qualite),
                c.libelle.clone().unwrap_or_default()
            );
            (c.id, nom, RwSignal::new(true))
        })
        .collect();
    let catalogue = LocalResource::new(|| async { session::client().catalogue_sante().await });
    let decisions = RwSignal::new(Vec::<(String, Option<String>, String)>::new());
    let decision = RwSignal::new("mesure_ajoutee".to_string());
    let mesure = RwSignal::new(String::new());
    let lues = presences.clone();
    let ajouter = move |(): ()| {
        let d = decision.get_untracked();
        let (code, libelle) = if d.starts_with("mesure_") {
            let c = mesure.get_untracked();
            if c.is_empty() {
                ecriture
                    .erreur
                    .set(Some("Choisissez la mesure.".to_string()));
                return;
            }
            let l = catalogue
                .get_untracked()
                .and_then(Result::ok)
                .and_then(|cat| cat.amenagements.into_iter().find(|a| a.code == c))
                .map(|a| a.libelle)
                .unwrap_or_else(|| c.clone());
            (Some(c), format!("{} : {l}", libelle_decision(&d)))
        } else {
            (None, libelle_decision(&d).to_string())
        };
        ecriture.erreur.set(None);
        decisions.update(|l| {
            if !l.iter().any(|x| x.0 == d && x.1 == code) {
                l.push((d, code, libelle));
            }
        });
    };
    let tenir = move |(): ()| {
        let p: Vec<(Uuid, bool)> = lues.iter().map(|x| (x.0, x.2.get_untracked())).collect();
        let d: Vec<(String, Option<String>)> = decisions
            .get_untracked()
            .into_iter()
            .map(|x| (x.0, x.1))
            .collect();
        ecriture.lancer(async move {
            session::client()
                .inclusion_reunion_tenir(id, &p, &d)
                .await?;
            Ok("Réunion déclarée tenue.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Déclarer tenue"</summary>
            <fieldset class="ui-champ">
                <legend class="ui-champ__libelle">"Présents"</legend>
                {presences.into_iter().map(|(p, nom, present)| view! {
                    <Case id=format!("inc-pres-{p}") libelle=nom coche=present/>
                }).collect_view()}
            </fieldset>
            <Selection id=format!("inc-dec-{id}") libelle="Décision" valeur=decision options=options_decisions()/>
            {move || catalogue.get().and_then(Result::ok).map(|c| {
                let mut o = vec![(String::new(), "Choisir une mesure".to_string())];
                o.extend(c.amenagements.into_iter().map(|a| (a.code, a.libelle)));
                view! { <Selection id=format!("inc-mes-{id}") libelle="Mesure (si ajoutée ou retirée)" valeur=mesure options=o/> }
            })}
            <Bouton variante=Variante::Secondaire on_click=Callback::new(ajouter)>"Ajouter la décision"</Bouton>
            <ul>
                {move || decisions.get().into_iter().map(|x| view! { <li>{x.2}</li> }).collect_view()}
            </ul>
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(tenir)>"Enregistrer la tenue"</Bouton>
            </div>
        </details>
    }
}

#[component]
fn Deplacer(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let jour = RwSignal::new(String::new());
    let heure = RwSignal::new(String::new());
    let motif = RwSignal::new("indisponibilite".to_string());
    let reporter = move |(): ()| {
        let saisie = date_requise(&jour.get_untracked())
            .and_then(|j| heure_facultative(&heure.get_untracked()).map(|h| (j, h)));
        match saisie {
            Ok((j, h)) => ecriture.lancer(async move {
                let court = session::client()
                    .inclusion_reunion_reporter(id, j, h)
                    .await?;
                Ok(avec_preavis("Réunion reportée.", court))
            }),
            Err(m) => ecriture.erreur.set(Some(m.to_string())),
        }
    };
    let annuler = move |(): ()| {
        let m = motif.get_untracked();
        ecriture.lancer(async move {
            session::client().inclusion_reunion_annuler(id, &m).await?;
            Ok("Réunion annulée.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Reporter ou annuler"</summary>
            <ChampTexte id=format!("inc-rep-jour-{id}") libelle="Nouveau jour" genre="date" valeur=jour/>
            <ChampTexte id=format!("inc-rep-heure-{id}") libelle="Nouvelle heure (facultative)" genre="time" valeur=heure/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(reporter)>"Reporter"</Bouton>
            <Selection id=format!("inc-ann-{id}") libelle="Motif d'annulation" valeur=motif options=options_motifs_annulation()/>
            <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(annuler)>"Annuler la réunion"</Bouton>
        </details>
    }
}

#[component]
fn ComptesRendus(id: Uuid, ecriture: Ecriture, avertissement: RwSignal<bool>) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let liste = LocalResource::new(move || {
        let o = ouvert.get();
        async move {
            if o {
                session::client()
                    .inclusion_comptes_rendus(id)
                    .await
                    .map(Some)
            } else {
                Ok(None)
            }
        }
    });
    let texte = RwSignal::new(String::new());
    let ajouter = move |(): ()| {
        let t = texte.get_untracked().trim().to_string();
        if t.is_empty() {
            ecriture
                .erreur
                .set(Some("Le compte rendu est vide.".to_string()));
            return;
        }
        ecriture.lancer(async move {
            let r = session::client()
                .inclusion_compte_rendu_ajouter(id, &t)
                .await?;
            avertissement.set(r.avertissement);
            texte.set(String::new());
            Ok("Compte rendu enregistré.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Compte rendu (interne)"</summary>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>"Lire les comptes rendus"</Bouton>
            {move || match liste.get() {
                Some(Ok(Some(l))) if l.is_empty() => view! { <p class="texte-attenue">"Aucun compte rendu."</p> }.into_any(),
                Some(Ok(Some(l))) => l.into_iter().map(|c| view! {
                    <p class="texte-attenue">{date_heure_paris(c.le)}</p>
                    <p class="msg__corps">{c.texte}</p>
                }).collect_view().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                _ => ().into_any(),
            }}
            <ZoneTexte id=format!("inc-cr-{id}") libelle="Ajouter un compte rendu" valeur=texte/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(ajouter)>"Enregistrer"</Bouton>
            </div>
        </details>
    }
}

#[component]
fn BilansDemandes(id: Uuid, planifiee: bool, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let bilans = LocalResource::new(move || {
        let o = ouvert.get();
        async move {
            if o {
                session::client().inclusion_bilans(id).await.map(Some)
            } else {
                Ok(None)
            }
        }
    });
    let limite = RwSignal::new(String::new());
    let demander = move |(): ()| match date_facultative(&limite.get_untracked()) {
        Ok(l) => ecriture.lancer(async move {
            session::client().inclusion_bilans_demander(id, l).await?;
            Ok("Bilans demandés aux professeurs.".to_string())
        }),
        Err(m) => ecriture.erreur.set(Some(m.to_string())),
    };
    view! {
        <details>
            <summary>"Bilans des professeurs"</summary>
            {planifiee.then(|| view! {
                <ChampTexte id=format!("inc-lim-{id}") libelle="À rendre pour le (facultatif)" genre="date" valeur=limite/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(demander)>"Demander les bilans"</Bouton>
            })}
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>"Lire les bilans"</Bouton>
            {move || match bilans.get() {
                Some(Ok(Some(b))) => view! {
                    <p class="texte-attenue">
                        {match b.demande {
                            Some(d) => format!("Bilans demandés{}.", d.limite.map(|l: NaiveDate| format!(" pour le {}", date_longue(l))).unwrap_or_default()),
                            None => "Aucune demande envoyée.".to_string(),
                        }}
                    </p>
                    {b.bilans.is_empty().then(|| view! { <p class="texte-attenue">"Aucun bilan reçu."</p> })}
                    {b.bilans.into_iter().map(|x| view! {
                        <p><strong>{x.matiere}</strong></p>
                        <p class="msg__corps">{x.texte}</p>
                    }).collect_view()}
                }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| bilans.refetch())/> }.into_any(),
                _ => ().into_any(),
            }}
        </details>
    }
}

/// Professeur : les bilans qu'on attend de moi.
#[component]
pub fn PageMesBilans() -> impl IntoView {
    let liste =
        LocalResource::new(|| async { session::client().inclusion_bilans_a_rediger().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <Title text="Mes bilans à rédiger"/>
        <EnTetePage
            surtitre="Inclusion".to_string()
            titre="Mes bilans à rédiger".to_string()
            sous_titre="Ce que vous observez en classe, avant la réunion. Sans nom de trouble ni de diagnostic.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun bilan n'est attendu."</p> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|b| {
                let id = b.reunion_id;
                let matiere = RwSignal::new(String::new());
                let texte = RwSignal::new(String::new());
                let saisir = move |(): ()| {
                    let (m, t) = (matiere.get_untracked().trim().to_string(), texte.get_untracked().trim().to_string());
                    if m.is_empty() || t.is_empty() {
                        ecriture.erreur.set(Some("Indiquez la matière et le bilan.".to_string()));
                        return;
                    }
                    ecriture.lancer(async move {
                        session::client().inclusion_bilan_saisir(id, &m, &t).await?;
                        Ok("Bilan envoyé.".to_string())
                    });
                };
                view! {
                    <details>
                        <summary>
                            <strong>{format!("{} {}", b.prenom, b.nom)}</strong>
                            {format!(" : réunion du {}{}", date_longue(b.jour),
                                b.limite.map(|l| format!(", à rendre pour le {}", date_longue(l))).unwrap_or_default())}
                        </summary>
                        {(!b.deja_rediges.is_empty()).then(|| view! {
                            <p class="texte-attenue">{format!("Déjà envoyé : {}.", b.deja_rediges.join(", "))}</p>
                        })}
                        <ChampTexte id=format!("inc-mat-{id}") libelle="Matière" valeur=matiere/>
                        <ZoneTexte id=format!("inc-bil-{id}") libelle="Bilan" valeur=texte/>
                        <div class="fgc-actions">
                            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(saisir)>"Envoyer"</Bouton>
                        </div>
                    </details>
                }
            }).collect_view().into_any(),
        }}
    }
}
