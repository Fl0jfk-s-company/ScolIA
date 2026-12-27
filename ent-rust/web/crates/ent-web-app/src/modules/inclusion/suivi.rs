//! Inclusion (socle 35, socle 34 S12) : réunions d'équipe et comptes rendus (`/web/inclusion/reunions`), accompagnants
//! (`/web/inclusion/accompagnants`) et reprise de l'ancien suivi (`/web/inclusion/reprise`). Le serveur juge les droits
//! et les étapes ; chaque lecture nominative est tracée par lui : rien n'est préchargé ni rafraîchi tout seul.

use ent_web_api::{
    AccompagnementInclusion, AgentProposable, ApercuReprise, CandidatsInclusion, PlageInclusion,
    ReunionInclusion,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use serde_json::json;
use uuid::Uuid;

use super::suivi_modele::{
    convoque, heure_saisie, libelle_decision, libelle_jour, libelle_kind_ancien, libelle_nature,
    libelle_qualite, libelle_statut, libelle_type, minutes, MOTIFS_ANNULATION, MOTIFS_FIN, NATURES,
    QUALITES_AGENT, TYPES,
};
use crate::modules::orientation::choix::ChoixEleve;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{date_complete, date_heure_paris};

fn options(liste: &[(&str, &str)]) -> Vec<(String, String)> {
    liste
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

fn options_agents(agents: &[AgentProposable]) -> Vec<(String, String)> {
    std::iter::once((String::new(), "— choisir —".to_string()))
        .chain(agents.iter().map(|a| (a.id.to_string(), a.nom.clone())))
        .collect()
}

fn vide_en_nul(s: String) -> Option<String> {
    Some(s).filter(|x| !x.trim().is_empty())
}

// ───────────── Réunions ─────────────

#[component]
pub fn PageReunionsInclusion() -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    view! {
        <Title text="Réunions d'équipe"/>
        <EnTetePage
            surtitre="Inclusion".to_string()
            titre="Réunions d'équipe".to_string()
            sous_titre="Équipe éducative, suivi de la scolarisation : convocations, relevé de décisions, compte rendu.".to_string()
        />
        <ChoixEleve id="reu-eleve".to_string() choisi=eleve/>
        {move || eleve.get().map(|(id, _)| view! { <ReunionsEleve eleve=id/> })}
    }
}

#[component]
fn ReunionsEleve(eleve: Uuid) -> impl IntoView {
    let donnees = LocalResource::new(move || async move {
        let c = session::client();
        let r = c.inclusion_reunions(eleve).await?;
        let k = c.inclusion_candidats(Some(eleve)).await?;
        // Catalogue indisponible : la réunion reste gérable, sans les décisions sur les mesures.
        let mesures: Vec<(String, String)> = c
            .catalogue_sante()
            .await
            .map(|x| {
                x.amenagements
                    .into_iter()
                    .map(|a| (a.code, a.libelle))
                    .collect()
            })
            .unwrap_or_default();
        Ok::<_, ent_web_api::ApiError>((r, k, mesures))
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| donnees.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Planifier eleve=eleve ecriture=ecriture/>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des réunions…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok((l, _, _))) if l.is_empty() => view! { <EtatVide titre="Aucune réunion" message="Aucune réunion pour cet élève."/> }.into_any(),
            Some(Ok((l, k, mesures))) => l.into_iter().map(|r| view! {
                <Reunion r=r candidats=k.clone() mesures=mesures.clone() ecriture=ecriture/>
            }).collect_view().into_any(),
        }}
    }
}

#[component]
fn Planifier(eleve: Uuid, ecriture: Ecriture) -> impl IntoView {
    let nature = RwSignal::new("ess".to_string());
    let (jour, heure, lieu) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let planifier = move |_| {
        let j = jour.get_untracked();
        if j.is_empty() {
            ecriture.erreur.set(Some("Indiquez la date.".to_string()));
            return;
        }
        let corps = json!({
            "eleve_id": eleve,
            "nature": nature.get_untracked(),
            "jour": j,
            "heure": heure_saisie(&heure.get_untracked()),
            "lieu": vide_en_nul(lieu.get_untracked()),
            "dossier_id": null,
        });
        ecriture.lancer(async move {
            session::client().inclusion_reunion_planifier(corps).await?;
            Ok("Réunion planifiée.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Planifier une réunion"</summary>
            <Selection id="reu-nature" libelle="Nature" valeur=nature options=options(&NATURES)/>
            <ChampTexte id="reu-jour" libelle="Date" valeur=jour genre="date" requis=true/>
            <ChampTexte id="reu-heure" libelle="Heure (facultative)" valeur=heure genre="time"/>
            <ChampTexte id="reu-lieu" libelle="Lieu (facultatif)" valeur=lieu/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(planifier)>"Planifier"</Bouton>
            </div>
        </details>
    }
}

#[component]
fn Reunion(
    r: ReunionInclusion,
    candidats: CandidatsInclusion,
    mesures: Vec<(String, String)>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = r.id;
    let planifiee = r.statut == "planifiee";
    let tenue = r.statut == "tenue";
    let titre = format!(
        "{} du {}",
        libelle_nature(&r.nature),
        libelle_jour(r.jour, r.heure)
    );
    let ton = if tenue { TonEtat::Ok } else { TonEtat::Info };
    let statut = libelle_statut(&r.statut);
    let diffuse = r
        .diffuse_le
        .map(|d| format!("Relevé diffusé le {}.", date_heure_paris(d)));
    let decisions: Vec<String> = r
        .decisions
        .iter()
        .map(|d| libelle_decision(&d.decision, d.mesure_libelle.as_deref()))
        .collect();
    let convoques = r.convoques.clone();
    view! {
        <section class="fgc-section">
            <h2 class="vs-section-titre">{titre}</h2>
            <Badge libelle=statut ton=ton/>
            {r.lieu.clone().map(|l| view! { <p class="texte-attenue">{format!("Lieu : {l}")}</p> })}
            <h3 class="vs-sous-titre">"Convoqués"</h3>
            <ul class="jvs-liste">
                {convoques.iter().map(|c| {
                    let participant = c.id;
                    let presence = c.present.map(|p| if p { " · présent" } else { " · absent" });
                    let nom = c.libelle.clone().unwrap_or_default();
                    let libelle = format!("{} {nom}", libelle_qualite(&c.qualite));
                    let retirer = format!("Retirer la convocation : {libelle}");
                    view! {
                        <li class="jvs-ligne">
                            <span>{libelle}{presence}</span>
                            {planifiee.then(|| view! {
                                <Bouton variante=Variante::Discret libelle_accessible=retirer en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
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
            {(!decisions.is_empty()).then(|| view! {
                <h3 class="vs-sous-titre">"Relevé de décisions"</h3>
                <ul>{decisions.into_iter().map(|d| view! { <li>{d}</li> }).collect_view()}</ul>
            })}
            {diffuse.clone().map(|d| view! { <p class="texte-attenue">{d}</p> })}
            {planifiee.then(|| view! {
                <Convoquer id=id candidats=candidats.clone() ecriture=ecriture/>
                <Reporter id=id ecriture=ecriture/>
                <Tenir id=id convoques=r.convoques.clone() mesures=mesures.clone() ecriture=ecriture/>
            })}
            {tenue.then(|| view! {
                <CompteRendu id=id ecriture=ecriture/>
                {diffuse.is_none().then(|| view! {
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().inclusion_reunion_diffuser(id).await?;
                                Ok("Relevé diffusé aux convoqués (sans le compte rendu).".to_string())
                            });
                        })>"Diffuser le relevé de décisions"</Bouton>
                    </div>
                })}
            })}
        </section>
    }
}

#[component]
fn Convoquer(id: Uuid, candidats: CandidatsInclusion, ecriture: Ecriture) -> impl IntoView {
    let qui = RwSignal::new(String::new());
    let qualite = RwSignal::new("professeur".to_string());
    let externe = RwSignal::new(String::new());
    let mut liste = vec![(String::new(), "— choisir —".to_string())];
    liste.extend(
        candidats
            .famille
            .iter()
            .map(|f| (format!("f:{}", f.user_id), format!("Famille : {}", f.nom))),
    );
    if let Some(e) = candidats.eleve_user_id {
        liste.push((format!("e:{e}"), "L'élève".to_string()));
    }
    liste.extend(
        candidats
            .agents
            .iter()
            .map(|a| (format!("a:{}", a.id), a.nom.clone())),
    );
    let envoyer = move |_| {
        let Some(corps) = convoque(
            &qui.get_untracked(),
            &qualite.get_untracked(),
            &externe.get_untracked(),
        ) else {
            ecriture.erreur.set(Some(
                "Choisissez une personne ou saisissez le nom d'un intervenant extérieur."
                    .to_string(),
            ));
            return;
        };
        ecriture.lancer(async move {
            session::client()
                .inclusion_reunion_geste(id, "convoques", corps)
                .await?;
            Ok("Personne convoquée.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Convoquer"</summary>
            <Selection id=format!("conv-qui-{id}") libelle="Personne" valeur=qui options=liste/>
            <ChampTexte id=format!("conv-ext-{id}") libelle="Ou intervenant extérieur sans compte (nom)" valeur=externe/>
            <Selection id=format!("conv-q-{id}") libelle="Qualité (personnel ou extérieur)" valeur=qualite options=options(&QUALITES_AGENT)/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>"Convoquer"</Bouton>
            </div>
        </details>
    }
}

#[component]
fn Reporter(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let (jour, heure) = (RwSignal::new(String::new()), RwSignal::new(String::new()));
    let motif = RwSignal::new("indisponibilite".to_string());
    let reporter = move |_| {
        let j = jour.get_untracked();
        if j.is_empty() {
            ecriture
                .erreur
                .set(Some("Indiquez la nouvelle date.".to_string()));
            return;
        }
        let corps = json!({ "jour": j, "heure": heure_saisie(&heure.get_untracked()) });
        ecriture.lancer(async move {
            session::client()
                .inclusion_reunion_geste(id, "report", corps)
                .await?;
            Ok("Réunion reportée.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Reporter ou annuler"</summary>
            <ChampTexte id=format!("rep-j-{id}") libelle="Nouvelle date" valeur=jour genre="date"/>
            <ChampTexte id=format!("rep-h-{id}") libelle="Heure (facultative)" valeur=heure genre="time"/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(reporter)>"Reporter"</Bouton>
            </div>
            <Selection id=format!("ann-{id}") libelle="Motif d'annulation" valeur=motif options=options(&MOTIFS_ANNULATION)/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let m = motif.get_untracked();
                    ecriture.lancer(async move {
                        session::client().inclusion_reunion_annuler(id, &m).await?;
                        Ok("Réunion annulée.".to_string())
                    });
                })>"Annuler la réunion"</Bouton>
            </div>
        </details>
    }
}

/// La réunion est tenue : présences et relevé de décisions codé. Définitif.
#[component]
fn Tenir(
    id: Uuid,
    convoques: Vec<ent_web_api::ConvoqueInclusion>,
    mesures: Vec<(String, String)>,
    ecriture: Ecriture,
) -> impl IntoView {
    let presences: Vec<(Uuid, String, RwSignal<bool>)> = convoques
        .iter()
        .map(|c| {
            let nom = c.libelle.clone().unwrap_or_default();
            (
                c.id,
                format!("Présent : {} {nom}", libelle_qualite(&c.qualite)),
                RwSignal::new(true),
            )
        })
        .collect();
    let mut choix: Vec<(&'static str, Option<String>, String, RwSignal<bool>)> = Vec::new();
    for d in ["demande_mdph", "orientation", "autre"] {
        choix.push((d, None, libelle_decision(d, None), RwSignal::new(false)));
    }
    for d in ["mesure_ajoutee", "mesure_retiree"] {
        for (code, libelle) in &mesures {
            choix.push((
                d,
                Some(code.clone()),
                libelle_decision(d, Some(libelle)),
                RwSignal::new(false),
            ));
        }
    }
    let presences_vue = presences
        .iter()
        .map(|(p, l, v)| view! { <Case id=format!("pres-{p}") libelle=l.clone() coche=*v/> })
        .collect_view();
    let choix_vue = choix
        .iter()
        .enumerate()
        .map(|(i, (_, _, l, v))| view! { <Case id=format!("dec-{id}-{i}") libelle=l.clone() coche=*v/> })
        .collect_view();
    let presences = StoredValue::new(presences);
    let choix = StoredValue::new(choix);
    let tenir = move |_| {
        let p: Vec<_> = presences.with_value(|l| {
            l.iter()
                .map(|(i, _, v)| json!({ "participant_id": i, "present": v.get_untracked() }))
                .collect()
        });
        let d: Vec<_> = choix.with_value(|l| {
            l.iter()
                .filter(|x| x.3.get_untracked())
                .map(|x| json!({ "decision": x.0, "mesure_code": x.1 }))
                .collect()
        });
        let corps = json!({ "presences": p, "decisions": d });
        ecriture.lancer(async move {
            session::client()
                .inclusion_reunion_geste(id, "tenue", corps)
                .await?;
            Ok("Réunion enregistrée comme tenue.".to_string())
        });
    };
    view! {
        <details>
            <summary>"La réunion a eu lieu : présences et décisions"</summary>
            {presences_vue}
            {choix_vue}
            <p class="texte-attenue">"Une fois enregistrées, les présences et les décisions ne changent plus."</p>
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(tenir)>"Enregistrer la tenue"</Bouton>
            </div>
        </details>
    }
}

/// Compte rendu : lu à la demande (chaque lecture est tracée), complété par ajout.
#[component]
fn CompteRendu(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let texte = RwSignal::new(String::new());
    view! {
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>"Compte rendu (confidentiel)"</Bouton>
        {move || ouvert.get().then(|| {
            let lus = LocalResource::new(move || async move { session::client().inclusion_comptes_rendus(id).await });
            view! {
                {move || match lus.get() {
                    None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lus.refetch())/> }.into_any(),
                    Some(Ok(l)) => l.into_iter().map(|c| view! {
                        <p class="texte-attenue">{date_heure_paris(c.le)}</p>
                        <div class="inc-texte">{c.texte}</div>
                    }).collect_view().into_any(),
                }}
                <ZoneTexte id=format!("cr-{id}") libelle="Ajouter au compte rendu (4000 caractères au plus)" valeur=texte/>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let t = texte.get_untracked();
                        if t.trim().is_empty() {
                            ecriture.erreur.set(Some("Le texte est vide.".to_string()));
                            return;
                        }
                        ecriture.lancer(async move {
                            session::client()
                                .inclusion_reunion_geste(id, "comptes-rendus", json!({ "texte": t }))
                                .await?;
                            Ok("Compte rendu enregistré.".to_string())
                        });
                    })>"Enregistrer"</Bouton>
                </div>
            }
        })}
    }
}

// ───────────── Accompagnants ─────────────

#[component]
pub fn PageAccompagnantsInclusion() -> impl IntoView {
    let liste =
        LocalResource::new(|| async { session::client().inclusion_accompagnements().await });
    let candidats =
        LocalResource::new(|| async { session::client().inclusion_candidats(None).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <Title text="Accompagnants"/>
        <EnTetePage
            surtitre="Inclusion".to_string()
            titre="Accompagnants (AESH)".to_string()
            sous_titre="Qui accompagne quel élève, combien d'heures, et à quels moments de la semaine.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || match candidats.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| candidats.refetch())/> }.into_any(),
            Some(Ok(k)) => view! { <Affecter agents=k.agents ecriture=ecriture/> }.into_any(),
        }}
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des accompagnements…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun accompagnement en cours" message="Aucun accompagnant n'est affecté."/> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|a| view! { <Accompagnement a=a ecriture=ecriture/> }).collect_view().into_any(),
        }}
    }
}

#[component]
fn Affecter(agents: Vec<AgentProposable>, ecriture: Ecriture) -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let agent = RwSignal::new(String::new());
    let genre = RwSignal::new("individuelle".to_string());
    let (heures, du) = (RwSignal::new(String::new()), RwSignal::new(String::new()));
    let affecter = move |_| {
        let (Some((e, _)), Ok(g)) = (eleve.get_untracked(), agent.get_untracked().parse::<Uuid>())
        else {
            ecriture
                .erreur
                .set(Some("Choisissez un élève et un accompagnant.".to_string()));
            return;
        };
        let Some(m) = minutes(&heures.get_untracked()) else {
            ecriture.erreur.set(Some(
                "Indiquez les heures par semaine (0 à 60).".to_string(),
            ));
            return;
        };
        let corps = json!({
            "eleve_id": e,
            "agent_id": g,
            "type_accompagnement": genre.get_untracked(),
            "minutes_notifiees": m,
            "du": vide_en_nul(du.get_untracked()),
        });
        ecriture.lancer(async move {
            session::client()
                .inclusion_accompagnement_affecter(corps)
                .await?;
            Ok("Accompagnant affecté.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Affecter un accompagnant"</summary>
            <ChoixEleve id="acp-eleve".to_string() choisi=eleve/>
            <Selection id="acp-agent" libelle="Accompagnant (personnel avec compte)" valeur=agent options=options_agents(&agents)/>
            <Selection id="acp-type" libelle="Type d'accompagnement" valeur=genre options=options(&TYPES)/>
            <ChampTexte id="acp-heures" libelle="Heures notifiées par semaine" valeur=heures inputmode="decimal"/>
            <ChampTexte id="acp-du" libelle="Début (aujourd'hui par défaut)" valeur=du genre="date"/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(affecter)>"Affecter"</Bouton>
            </div>
        </details>
    }
}

fn corps_plages(plages: &[PlageInclusion]) -> serde_json::Value {
    let l: Vec<_> = plages
        .iter()
        .map(|p| json!({ "nature": p.nature, "jour_semaine": p.jour_semaine, "debut": p.debut, "fin": p.fin }))
        .collect();
    json!({ "plages": l })
}

#[component]
fn Accompagnement(a: AccompagnementInclusion, ecriture: Ecriture) -> impl IntoView {
    let id = a.id;
    let titre = format!("{} {}", a.prenom, a.nom);
    let resume = format!(
        "{} · {} · {} min notifiées par semaine · depuis le {}",
        a.agent_nom,
        libelle_type(&a.type_accompagnement),
        a.minutes_notifiees,
        date_complete(a.du)
    );
    let plages = StoredValue::new(a.plages.clone());
    let lignes = a
        .plages
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let texte = super::suivi_modele::phrase_plage(&p.nature, p.jour_semaine, p.debut, p.fin);
            let retirer = format!("Retirer la plage : {texte}");
            view! {
                <li class="jvs-ligne">
                    <span>{texte}</span>
                    <Bouton variante=Variante::Discret libelle_accessible=retirer en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let mut l = plages.get_value();
                        l.remove(i);
                        let corps = corps_plages(&l);
                        ecriture.lancer(async move {
                            session::client().inclusion_accompagnement_geste(id, "plages", corps).await?;
                            Ok("Plage retirée.".to_string())
                        });
                    })>"Retirer"</Bouton>
                </li>
            }
        })
        .collect_view();
    let jour = RwSignal::new("1".to_string());
    let nature = RwSignal::new("cours".to_string());
    let (debut, fin) = (RwSignal::new(String::new()), RwSignal::new(String::new()));
    let ajouter = move |_| {
        let Some(p) = super::suivi_modele::plage(
            &nature.get_untracked(),
            &jour.get_untracked(),
            &debut.get_untracked(),
            &fin.get_untracked(),
        ) else {
            ecriture.erreur.set(Some(
                "Indiquez le début et la fin, la fin après le début.".to_string(),
            ));
            return;
        };
        let mut l = plages.get_value();
        l.push(p);
        let corps = corps_plages(&l);
        ecriture.lancer(async move {
            session::client()
                .inclusion_accompagnement_geste(id, "plages", corps)
                .await?;
            Ok("Plage ajoutée.".to_string())
        });
    };
    let motif = RwSignal::new("fin_notification".to_string());
    view! {
        <section class="fgc-section">
            <h2 class="vs-section-titre">{titre}</h2>
            <p>{resume}</p>
            <ul class="jvs-liste">{lignes}</ul>
            <details>
                <summary>"Ajouter une plage"</summary>
                <Selection id=format!("pl-j-{id}") libelle="Jour" valeur=jour options=options(&super::suivi_modele::JOURS)/>
                <Selection id=format!("pl-n-{id}") libelle="Moment" valeur=nature options=options(&super::suivi_modele::NATURES_PLAGE)/>
                <ChampTexte id=format!("pl-d-{id}") libelle="Début" valeur=debut genre="time"/>
                <ChampTexte id=format!("pl-f-{id}") libelle="Fin" valeur=fin genre="time"/>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(ajouter)>"Ajouter"</Bouton>
                </div>
            </details>
            <details>
                <summary>"Terminer l'accompagnement"</summary>
                <Selection id=format!("fin-{id}") libelle="Motif" valeur=motif options=options(&MOTIFS_FIN)/>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let m = motif.get_untracked();
                        ecriture.lancer(async move {
                            session::client().inclusion_accompagnement_geste(id, "fin", json!({ "motif": m })).await?;
                            Ok("Accompagnement terminé.".to_string())
                        });
                    })>"Terminer"</Bouton>
                </div>
            </details>
        </section>
    }
}

// ───────────── Reprise de l'ancien suivi ─────────────

#[component]
pub fn PageRepriseInclusion() -> impl IntoView {
    let apercu =
        LocalResource::new(|| async { session::client().inclusion_reprise_apercu().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| apercu.refetch()));
    view! {
        <Title text="Reprise de l'ancien suivi"/>
        <EnTetePage
            surtitre="Inclusion".to_string()
            titre="Reprise de l'ancien suivi d'accompagnement".to_string()
            sous_titre="Vérifiez la liste, puis confirmez. Rien n'est effacé : les anciennes données restent consultables.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || match apercu.get() {
            None => view! { <Squelette lignes=6 libelle="Préparation de l'aperçu…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| apercu.refetch())/> }.into_any(),
            Some(Ok(a)) if a.dispositifs.is_empty() && a.aesh.is_empty() && a.reunions.is_empty() => view! {
                <EtatVide titre="Rien à reprendre" message="Tout ce qui pouvait l'être a été repris."/>
                <NonCouverts n=a.non_couverts/>
            }.into_any(),
            Some(Ok(a)) => view! { <Apercu a=a ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn NonCouverts(n: i64) -> impl IntoView {
    (n > 0).then(|| view! {
        <Alerte
            niveau=Niveau::Avertissement
            titre=format!("{n} dispositif(s) actif(s) non repris (ULIS, autre, GEVA-Sco, PAI) : ils restent dans l'ancien suivi.")
        />
    })
}

#[component]
fn Apercu(a: ApercuReprise, ecriture: Ecriture) -> impl IntoView {
    let dossiers = RwSignal::new(false);
    let reunions = RwSignal::new(false);
    let empreinte = a.empreinte.clone();
    let (nb_d, nb_r) = (a.dispositifs.len(), a.reunions.len());
    let mut choix = Vec::new();
    let lignes_aesh = a
        .aesh
        .iter()
        .map(|x| {
            let id = x.id;
            let agent = RwSignal::new(x.agent_propose.map(|g| g.to_string()).unwrap_or_default());
            let genre = RwSignal::new("individuelle".to_string());
            let heures = RwSignal::new(x.heures_hebdo.map(|h| h.to_string()).unwrap_or_default());
            choix.push((id, agent, genre, heures));
            let fin_prevue = x.date_fin.map(|d| format!("Fin prévue le {} : à terminer à cette date, la reprise ne l'arrête pas seule.", d.format("%d/%m/%Y")));
            view! {
                <fieldset>
                    <legend>{format!("{} {} : « {} »", x.prenom, x.nom, x.aesh_nom)}</legend>
                    {fin_prevue.map(|t| view! { <p>{t}</p> })}
                    <Selection id=format!("rp-a-{id}") libelle="Accompagnant correspondant (laisser vide pour ne pas reprendre)" valeur=agent options=options_agents(&a.agents)/>
                    <Selection id=format!("rp-t-{id}") libelle="Type" valeur=genre options=options(&TYPES)/>
                    <ChampTexte id=format!("rp-h-{id}") libelle="Heures par semaine" valeur=heures inputmode="decimal"/>
                </fieldset>
            }
        })
        .collect_view();
    let choix = StoredValue::new(choix);
    let appliquer = move |_| {
        let mut aesh = Vec::new();
        for (id, agent, genre, heures) in choix.get_value() {
            let Ok(g) = agent.get_untracked().parse::<Uuid>() else {
                continue;
            };
            let h = heures.get_untracked();
            let m = if h.trim().is_empty() {
                Some(0)
            } else {
                minutes(&h)
            };
            let Some(m) = m else {
                ecriture.erreur.set(Some(
                    "Heures par semaine : un nombre de 0 à 60.".to_string(),
                ));
                return;
            };
            aesh.push(json!({
                "affectation_id": id,
                "agent_id": g,
                "type_accompagnement": genre.get_untracked(),
                "minutes_notifiees": m,
            }));
        }
        if aesh.is_empty() && !dossiers.get_untracked() && !reunions.get_untracked() {
            ecriture.erreur.set(Some(
                "Cochez ou choisissez ce que vous reprenez.".to_string(),
            ));
            return;
        }
        let corps = json!({
            "empreinte": empreinte.clone(),
            "dossiers": dossiers.get_untracked(),
            "reunions": reunions.get_untracked(),
            "aesh": aesh,
        });
        ecriture.lancer(async move {
            let f = session::client().inclusion_reprise_appliquer(corps).await?;
            Ok(format!(
                "Reprise faite : {} dispositif(s), {} accompagnement(s), {} réunion(s).",
                f.dossiers, f.aesh, f.reunions
            ))
        });
    };
    view! {
        <NonCouverts n=a.non_couverts/>
        <h2 class="vs-section-titre">{format!("Dispositifs ({nb_d})")}</h2>
        <ul>
            {a.dispositifs.iter().map(|d| {
                let revision = d.date_revision.map(|r| format!(", révision le {}", date_complete(r))).unwrap_or_default();
                let lien = if d.dossier_existant { " (relié au dossier déjà ouvert)" } else { " (dossier en préparation)" };
                view! { <li>{format!("{} {} : {}{revision}{lien}", d.prenom, d.nom, libelle_kind_ancien(&d.kind))}</li> }
            }).collect_view()}
        </ul>
        <Case id="rp-dossiers" libelle="Reprendre ces dispositifs" coche=dossiers/>
        <h2 class="vs-section-titre">{format!("Réunions et comptes rendus ({nb_r})")}</h2>
        <ul>
            {a.reunions.iter().map(|r| view! {
                <li>{format!("{} {} : {} ({})", r.prenom, r.nom, date_complete(r.date_reunion), libelle_statut(&r.statut))}</li>
            }).collect_view()}
        </ul>
        <Case id="rp-reunions" libelle="Reprendre ces réunions" coche=reunions/>
        <h2 class="vs-section-titre">"Accompagnants"</h2>
        {lignes_aesh}
        <div class="fgc-actions">
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(appliquer)>"Confirmer la reprise"</Bouton>
        </div>
    }
}
