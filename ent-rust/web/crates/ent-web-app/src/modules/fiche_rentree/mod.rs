//! Fiche de rentrée (socle 4, lot A8) : la famille confirme chaque année, section par section, ce que
//! l'établissement sait déjà d'elle (« rien n'a changé » ou une correction), pour tous ses enfants ; le
//! secrétariat ouvre la campagne, lit les fiches reçues, saisit les corrections et traite.
//! Routes : `GET /fiche-rentree/mes-fiches`, `PUT …/mes-fiches/{id}/sections/{section}`, `POST …/envoyer`,
//! `GET/POST /fiche-rentree/campagnes`, `GET …/campagnes/{id}/fiches`, `GET …/fiches/{id}`, `POST …/traiter`.
//! Le serveur décide de tout (droits, états, cloisonnement) ; l'écran n'affiche que ce qu'il reçoit.

pub mod modele;
#[cfg(all(test, feature = "ssr"))]
mod tests;

use std::collections::HashMap;

use ent_types::fiche_rentree::{
    CampagneFicheDto, CampagneFicheSaisieDto, FicheRentreeDto, LigneFileFicheDto,
    ReponseSectionDto, SectionFicheDto,
};
use ent_web_ui::{
    Alerte, Bouton, Case, ChampTexte, Confirmation, EnTetePage, EtatVide, GroupeChoix, Niveau,
    Squelette, Taille, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_complete;
use modele::{
    choix_initial, libelle_enfants, libelle_etat, libelle_etat_secretariat, libelle_section,
    modifiable, peut_envoyer, reponse_a_envoyer, resume_restant, saisie_non_enregistree,
    sections_proposees, validation_ouverture,
};

// ---------------------------------------------------------------------------------------------
// Famille
// ---------------------------------------------------------------------------------------------

/// Saisie d'une section. Signaux comptés (`Arc`) : ils survivent à la carte qui les affiche.
#[derive(Clone)]
struct Saisie {
    choix: ArcRwSignal<String>,
    remarque: ArcRwSignal<String>,
}

/// Saisies en cours, gardées par la page (clé : fiche et section). Enregistrer une section recharge la liste et
/// recrée les cartes : ce que la famille a écrit ailleurs sans l'enregistrer doit rester.
#[derive(Clone, Copy)]
struct Brouillons(StoredValue<HashMap<(Uuid, String), (SectionFicheDto, Saisie)>>);

impl Brouillons {
    fn nouveau() -> Self {
        Self(StoredValue::new(HashMap::new()))
    }

    /// Saisie de la section : celle en cours si la famille y a touché, sinon la réponse connue du serveur.
    fn saisie(&self, fiche: Uuid, section: &SectionFicheDto) -> Saisie {
        let cle = (fiche, section.section.clone());
        let gardee = self
            .0
            .with_value(|b| b.get(&cle).cloned())
            .filter(|(connue, s)| {
                saisie_non_enregistree(
                    connue,
                    &s.choix.get_untracked(),
                    &s.remarque.get_untracked(),
                )
            });
        let saisie = gardee.map(|(_, s)| s).unwrap_or_else(|| Saisie {
            choix: ArcRwSignal::new(choix_initial(section).to_string()),
            remarque: ArcRwSignal::new(section.remarque.clone().unwrap_or_default()),
        });
        self.0.update_value(|b| {
            b.insert(cle, (section.clone(), saisie.clone()));
        });
        saisie
    }
}

#[component]
pub fn PageFicheRentree() -> impl IntoView {
    let brouillons = Brouillons::nouveau();
    let fiches = LocalResource::new(|| async { session::client().mes_fiches_rentree().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| fiches.refetch()));
    view! {
        <Title text="Fiche de rentrée"/>
        <EnTetePage
            titre="Fiche de rentrée".to_string()
            sous_titre="Vérifiez ce que l'établissement sait de vous. Si rien n'a changé, un geste suffit.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <RentreeProchaine/>
        {move || match fiches.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de votre fiche…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fiches.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune fiche de rentrée à remplir"
                    message="L'établissement n'a pas ouvert de campagne pour vous."/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <div>
                    {l.into_iter().map(|f| view! { <CarteFiche fiche=f brouillons=brouillons ecriture=ecriture/> }).collect_view()}
                </div>
            }.into_any(),
        }}
    }
}

/// STR-96 : date et heure de la prochaine rentrée, quand l'établissement les a publiées.
#[component]
fn RentreeProchaine() -> impl IntoView {
    let infos = LocalResource::new(|| async {
        session::client()
            .rentree_des_miens()
            .await
            .unwrap_or_default()
    });
    move || {
        infos.get().filter(|l| !l.is_empty()).map(|l| {
            view! {
                <section class="ra-section" aria-labelledby="fr-rentree">
                    <h2 id="fr-rentree" class="vs-section-titre">"La prochaine rentrée"</h2>
                    <ul>
                        {l.into_iter().map(|i| {
                            let heure = i.heure.map(|h| format!(" à {}", h.format("%H:%M"))).unwrap_or_default();
                            view! {
                                <li>
                                    <strong>{i.eleve_prenom}</strong>
                                    {format!(" ({}) : {}{heure}", i.annee_libelle, date_complete(i.date_rentree))}
                                    {i.message.map(|m| view! { <p>{m}</p> })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                </section>
            }
        })
    }
}

#[component]
fn CarteFiche(fiche: FicheRentreeDto, brouillons: Brouillons, ecriture: Ecriture) -> impl IntoView {
    let id = fiche.id;
    let editable = modifiable(&fiche);
    let enfants = libelle_enfants(&fiche.enfants);
    let titre = format!("Rentrée {}", fiche.annee_scolaire);
    let etat = libelle_etat(&fiche.etat);
    let resume = resume_restant(&fiche);
    let envoyable = peut_envoyer(&fiche);
    let message = fiche.message.clone();
    let sections: Vec<(SectionFicheDto, Saisie)> = fiche
        .sections
        .iter()
        .map(|s| (s.clone(), brouillons.saisie(id, s)))
        .collect();
    // Envoyer clôt la réponse : jamais tant qu'une saisie affichée n'est pas enregistrée.
    let suivies = sections.clone();
    let a_enregistrer = Memo::new(move |_| {
        suivies
            .iter()
            .filter(|(s, v)| saisie_non_enregistree(s, &v.choix.get(), &v.remarque.get()))
            .count()
            > 0
    });
    view! {
        <section class="ui-carte" aria-labelledby=format!("fiche-{id}")>
            <h2 id=format!("fiche-{id}")>{titre}</h2>
            <p>{format!("Pour : {enfants}. État : {etat}.")}</p>
            {message.map(|m| view! { <p class="ui-aide">{m}</p> })}
            <ul class="ui-liste">
                {sections.into_iter().map(|(s, saisie)| view! {
                    <li class="ui-liste__element">
                        <SectionFiche fiche_id=id section=s saisie=saisie modifiable=editable ecriture=ecriture/>
                    </li>
                }).collect_view()}
            </ul>
            {editable.then(|| view! {
                <p>{resume}</p>
                <Show when=move || a_enregistrer.get()>
                    <p role="status">"Une réponse n'est pas encore enregistrée : enregistrez-la avant d'envoyer la fiche."</p>
                </Show>
                <Bouton variante=Variante::Primaire
                    desactive=Signal::derive(move || !envoyable || a_enregistrer.get() || ecriture.en_cours.get())
                    on_click=Callback::new(move |_| envoyer(ecriture, id))>
                    "Envoyer la fiche"
                </Bouton>
            })}
        </section>
    }
}

fn envoyer(ecriture: Ecriture, fiche: Uuid) {
    ecriture.lancer(async move {
        session::client()
            .envoyer_fiche_rentree(fiche)
            .await
            .map(|_| "Fiche envoyée à l'établissement. Merci.".to_string())
    });
}

#[component]
fn SectionFiche(
    fiche_id: Uuid,
    section: SectionFicheDto,
    saisie: Saisie,
    modifiable: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let code = section.section.clone();
    let libelle = libelle_section(&code);
    if !modifiable {
        let resume = match section.etat.as_str() {
            "inchange" => "Rien n'a changé".to_string(),
            "modifie" => format!(
                "Ça a changé : {}",
                section.remarque.clone().unwrap_or_default()
            ),
            _ => "Sans réponse".to_string(),
        };
        return view! {
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{libelle}</span>
                <span class="ui-liste__detail">{resume}</span>
            </div>
        }
        .into_any();
    }
    let choix = RwSignal::from(saisie.choix);
    let remarque = RwSignal::from(saisie.remarque);
    let erreur = RwSignal::new(None::<String>);
    let nom = format!("choix-{fiche_id}-{code}");
    let id_remarque = format!("remarque-{fiche_id}-{code}");
    let code_envoi = code.clone();
    let enregistrer = Callback::new(move |_| {
        match reponse_a_envoyer(&choix.get_untracked(), &remarque.get_untracked()) {
            Err(m) => erreur.set(Some(m.to_string())),
            Ok((etat, texte)) => {
                erreur.set(None);
                let code = code_envoi.clone();
                ecriture.lancer(async move {
                    let reponse = ReponseSectionDto {
                        etat: etat.to_string(),
                        remarque: texte,
                    };
                    session::client()
                        .repondre_section_fiche(fiche_id, &code, &reponse)
                        .await
                        .map(|_| "Réponse enregistrée.".to_string())
                });
            }
        }
    });
    view! {
        <div class="ui-liste__principal">
            <GroupeChoix nom=nom legende=libelle.to_string() valeur=choix
                options=vec![
                    ("inchange".to_string(), "Rien n'a changé".to_string()),
                    ("modifie".to_string(), "Ça a changé".to_string()),
                ]
                desactive=Signal::derive(move || ecriture.en_cours.get())/>
            <Show when=move || choix.get() == "modifie">
                <ZoneTexte id=id_remarque.clone() libelle="Qu'est-ce qui a changé ?".to_string()
                    valeur=remarque
                    aide="Le secrétariat met votre dossier à jour. N'écrivez ni mot de passe ni donnée de santé."
                    erreur=Signal::derive(move || erreur.get())/>
            </Show>
            <Show when=move || choix.get() != "modifie" && erreur.get().is_some()>
                <p role="alert">{move || erreur.get().unwrap_or_default()}</p>
            </Show>
            <Bouton variante=Variante::Secondaire taille=Taille::Compacte
                desactive=Signal::derive(move || ecriture.en_cours.get())
                libelle_accessible=format!("Enregistrer la réponse : {libelle}")
                on_click=enregistrer>
                "Enregistrer"
            </Bouton>
        </div>
    }
    .into_any()
}

// ---------------------------------------------------------------------------------------------
// Secrétariat
// ---------------------------------------------------------------------------------------------

#[component]
pub fn PageFichesRentreeSecretariat() -> impl IntoView {
    let campagnes =
        LocalResource::new(|| async { session::client().campagnes_fiche_rentree().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| campagnes.refetch()));
    let choisie = RwSignal::new(None::<Uuid>);
    view! {
        <Title text="Fiche de rentrée — secrétariat"/>
        <EnTetePage
            titre="Fiche de rentrée".to_string()
            sous_titre="Ouvrez la campagne, suivez les réponses des familles et traitez les fiches reçues.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <OuvertureCampagne ecriture=ecriture/>
        {move || match campagnes.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des campagnes…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| campagnes.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune campagne"
                    message="Ouvrez une campagne : chaque titulaire recevra une fiche pour tous ses enfants."/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="ui-liste">
                    {l.into_iter().map(|c| view! { <LigneCampagne campagne=c choisie=choisie ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
        {move || choisie.get().map(|c| view! { <FileFiches campagne=c recharger_campagnes=Callback::new(move |_| campagnes.refetch())/> })}
    }
}

#[component]
fn OuvertureCampagne(ecriture: Ecriture) -> impl IntoView {
    let annee = RwSignal::new(String::new());
    let message = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let cases: Vec<(&'static str, &'static str, RwSignal<bool>)> = sections_proposees()
        .into_iter()
        .map(|(c, l)| {
            (
                c,
                l,
                RwSignal::new(matches!(
                    c,
                    "coordonnees" | "adresse" | "urgence" | "remise"
                )),
            )
        })
        .collect();
    let pour_envoi = cases.clone();
    let ouvrir = Callback::new(move |_| {
        let cochees: Vec<&str> = pour_envoi
            .iter()
            .filter(|(_, _, s)| s.get_untracked())
            .map(|(c, _, _)| *c)
            .collect();
        if let Err(m) = validation_ouverture(&annee.get_untracked(), &cochees) {
            erreur.set(Some(m.to_string()));
            return;
        }
        erreur.set(None);
        let saisie = CampagneFicheSaisieDto {
            annee_scolaire: annee.get_untracked().trim().to_string(),
            sections: cochees.iter().map(|c| c.to_string()).collect(),
            message: Some(message.get_untracked()).filter(|m| !m.trim().is_empty()),
            cloture_prevue_le: None,
        };
        ecriture.lancer(async move {
            session::client()
                .ouvrir_campagne_fiche_rentree(&saisie)
                .await
                .map(|c| {
                    format!(
                        "Campagne {} ouverte : {} fiches créées.",
                        c.annee_scolaire, c.nb_a_faire
                    )
                })
        });
    });
    view! {
        <section class="ui-carte" aria-labelledby="ouvrir-campagne">
            <h2 id="ouvrir-campagne">"Ouvrir une campagne"</h2>
            <ChampTexte id="fiche-annee" libelle="Année scolaire" valeur=annee requis=true
                aide="Par exemple 2026-2027. Une seule campagne ouverte par année."/>
            <fieldset class="ui-champ">
                <legend class="ui-champ__libelle">"Sections demandées aux familles"</legend>
                {cases.into_iter().map(|(c, l, s)| view! {
                    <Case id=format!("section-{c}") libelle=l.to_string() coche=s/>
                }).collect_view()}
            </fieldset>
            <ZoneTexte id="fiche-message".to_string() libelle="Message aux familles (facultatif)".to_string() valeur=message/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Primaire
                desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=ouvrir>
                "Ouvrir la campagne"
            </Bouton>
        </section>
    }
}

#[component]
fn LigneCampagne(
    campagne: CampagneFicheDto,
    choisie: RwSignal<Option<Uuid>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = campagne.id;
    let ouverte = campagne.statut == "ouverte";
    let titre = format!(
        "Rentrée {}{}",
        campagne.annee_scolaire,
        if ouverte { "" } else { " (close)" }
    );
    let detail = format!(
        "{} pas commencées, {} en cours, {} reçues à traiter, {} traitées, {} dispensées",
        campagne.nb_a_faire,
        campagne.nb_en_cours,
        campagne.nb_envoyees,
        campagne.nb_traitees,
        campagne.nb_dispensees
    );
    let confirmer = RwSignal::new(false);
    let question = format!("Clore la campagne {} ?", campagne.annee_scolaire);
    let sans_envoi = campagne.nb_a_faire + campagne.nb_en_cours;
    let effets = format!(
        "La clôture est définitive : les familles ne pourront plus répondre et leurs tâches seront fermées. Fiches pas encore envoyées : {sans_envoi}. Les fiches reçues restent à traiter."
    );
    let clore = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client()
                .clore_campagne_fiche_rentree(id)
                .await
                .map(|_| "Campagne close : les tâches des familles sont fermées.".to_string())
        });
    });
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{titre}</span>
                <span class="ui-liste__detail">{detail}</span>
            </div>
            <Bouton variante=Variante::Secondaire taille=Taille::Compacte
                on_click=Callback::new(move |_| choisie.set(Some(id)))>
                "Voir les fiches"
            </Bouton>
            {ouverte.then(|| view! {
                <Bouton variante=Variante::Secondaire taille=Taille::Compacte
                    desactive=Signal::derive(move || ecriture.en_cours.get())
                    on_click=Callback::new(move |_| confirmer.set(true))>
                    "Clore la campagne"
                </Bouton>
                <Confirmation ouvert=confirmer id=format!("clore-{id}") titre=question message=effets
                    libelle_confirmer="Clore définitivement" danger=true on_confirmer=clore/>
            })}
        </li>
    }
}

#[component]
fn FileFiches(campagne: Uuid, recharger_campagnes: Callback<()>) -> impl IntoView {
    let etat = RwSignal::new("envoyee".to_string());
    let file = LocalResource::new(move || {
        let e = etat.get();
        async move {
            session::client()
                .file_fiches_rentree(campagne, Some(&e))
                .await
        }
    });
    let detail = RwSignal::new(None::<Uuid>);
    let local = Ecriture::nouveau(Callback::new(move |_| {
        file.refetch();
        recharger_campagnes.run(());
    }));
    view! {
        <section class="ui-carte" aria-labelledby="file-fiches">
            <h2 id="file-fiches">"Fiches de la campagne"</h2>
            <GroupeChoix nom="etat-file".to_string() legende="Afficher".to_string() valeur=etat
                options=vec![
                    ("envoyee".to_string(), libelle_etat_secretariat("envoyee").to_string()),
                    ("en_cours".to_string(), libelle_etat_secretariat("en_cours").to_string()),
                    ("a_faire".to_string(), libelle_etat_secretariat("a_faire").to_string()),
                    ("traitee".to_string(), libelle_etat_secretariat("traitee").to_string()),
                    ("dispensee".to_string(), libelle_etat_secretariat("dispensee").to_string()),
                ]/>
            <RetourEcriture ecriture=local/>
            {move || match file.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des fiches…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| file.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune fiche dans cet état"/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|f| view! { <LigneFiche ligne=f detail=detail ecriture=local/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {move || detail.get().map(|f| view! { <DetailFiche fiche=f/> })}
        </section>
    }
}

#[component]
fn LigneFiche(
    ligne: LigneFileFicheDto,
    detail: RwSignal<Option<Uuid>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = ligne.fiche_id;
    let nom = match &ligne.prenom {
        Some(p) => format!("{} {}", p, ligne.nom),
        None => ligne.nom.clone(),
    };
    let resume = format!(
        "{} · {} enfant(s) · {} section(s) modifiée(s)",
        libelle_etat_secretariat(&ligne.etat),
        ligne.nb_enfants,
        ligne.nb_sections_modifiees
    );
    let a_traiter = ligne.etat == "envoyee";
    let dispensable = !matches!(ligne.etat.as_str(), "traitee" | "dispensee");
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{nom}</span>
                <span class="ui-liste__detail">{resume}</span>
            </div>
            <Bouton variante=Variante::Secondaire taille=Taille::Compacte
                on_click=Callback::new(move |_| detail.set(Some(id)))>
                "Ouvrir"
            </Bouton>
            {a_traiter.then(|| view! {
                <Bouton variante=Variante::Primaire taille=Taille::Compacte
                    desactive=Signal::derive(move || ecriture.en_cours.get())
                    on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().traiter_fiche_rentree(id).await.map(|()| "Fiche traitée.".to_string())
                        });
                    })>
                    "Marquer traitée"
                </Bouton>
            })}
            {dispensable.then(|| view! {
                <Bouton variante=Variante::Secondaire taille=Taille::Compacte
                    desactive=Signal::derive(move || ecriture.en_cours.get())
                    on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().dispenser_fiche_rentree(id).await.map(|()| "Fiche dispensée.".to_string())
                        });
                    })>
                    "Dispenser"
                </Bouton>
            })}
        </li>
    }
}

#[component]
fn DetailFiche(fiche: Uuid) -> impl IntoView {
    let d = LocalResource::new(move || async move {
        session::client().fiche_rentree_secretariat(fiche).await
    });
    view! {
        <div class="ui-carte" role="region" aria-label="Détail de la fiche">
            {move || match d.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de la fiche…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| d.refetch())/>
                }.into_any(),
                Some(Ok(f)) => {
                    let titulaire = match &f.prenom {
                        Some(p) => format!("{} {}", p, f.nom),
                        None => f.nom.clone(),
                    };
                    let enfants = libelle_enfants(&f.fiche.enfants);
                    view! {
                        <h3>{titulaire}</h3>
                        <p>{format!("Enfants : {enfants}")}</p>
                        <ul class="ui-liste">
                            {f.fiche.sections.into_iter().map(|s| {
                                let reponse = match s.etat.as_str() {
                                    "inchange" => "Rien n'a changé".to_string(),
                                    "modifie" => format!("À mettre à jour : {}", s.remarque.unwrap_or_default()),
                                    _ => "Sans réponse".to_string(),
                                };
                                view! {
                                    <li class="ui-liste__element">
                                        <div class="ui-liste__principal">
                                            <span class="ui-liste__titre">{libelle_section(&s.section)}</span>
                                            <span class="ui-liste__detail">{reponse}</span>
                                        </div>
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }}
        </div>
    }
}
