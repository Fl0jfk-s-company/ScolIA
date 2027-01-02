//! **Assistant IA** (socle 30) : panneau « Reformuler un texte » pour le personnel et réglages de l'établissement.
//!
//! | Écran | Adresse | Qui |
//! |---|---|---|
//! | Assistant : état, reformuler un texte | `/web/assistant` | personnel (`ia.utiliser`) |
//! | Réglages : activer, coupe-circuit, fournisseur, tâches ouvertes | `/web/assistant/reglages` | `ia.parametrer` |
//! | Journal de l'assistant et retours | `/web/assistant/journal` | `ia.journal.lire` |
//! | Absence annoncée à l'accueil : phrase lue, carte à confirmer | `/web/assistant/absence` | `absences.declarer` |
//! | Fonctions par domaine (documents, assiduité, vie scolaire, messagerie, annonces…) | `/web/assistant/metiers` | `ia.utiliser` |
//! | Panneau latéral (toutes les pages) | — (`PanneauAssistant`, monté par la coquille) | `ia.utiliser` |
//!
//! Règles d'écran : la mention « vous échangez avec un assistant automatique » est **toujours** visible (art. 50 du règlement
//! européen sur l'IA) ; le texte du modèle est rendu **en texte**, jamais en HTML ; **rien n'est gardé** dans le navigateur
//! (ni `localStorage`, ni historique) ; aucune donnée d'élève n'est jointe à une demande, et l'écran le dit ; l'ENT reste
//! complet quand l'assistant est coupé ou en panne ; aucune page n'est bloquée côté client sur un droit (le serveur répond 403,
//! `ErreurChargement` l'affiche).

pub mod absence;
pub mod brouillon;
pub mod conversations;
pub mod copilote;
pub mod demander;
pub mod documents;
pub mod exclusions;
pub mod formation;
pub mod incidents;
pub mod journal;
pub mod message;
pub mod metiers;
pub mod modele;
pub mod panneau;
pub mod plans;
mod traduction;

pub use absence::PageAbsenceIa;
pub use brouillon::PageBrouillonIa;
pub use conversations::PageConversationsIa;
pub use documents::PageDocumentsIa;
pub use incidents::PageIncidentsIa;
pub use journal::PageJournalIa;
pub use message::PageMessageIa;
pub use metiers::PageMetiersIa;
pub use panneau::PanneauAssistant;
pub use plans::{PageEnchainementIa, PageEnchainementsIa};

use ent_web_api::ia_types::{
    DemandeTacheIaBody, EtatIaDto, FournisseurIaDto, ModifReglagesIaBody, OuvrirTacheIaBody,
    ReglagesIaDto, ReglerFournisseurIaBody, ReglerObservationIaBody, ReponseTacheIaDto,
    INTENTIONS_TEXTE, TEXTE_IA_MAX,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{libelle_tache, reformulation_recevable, TACHE_REFORMULER};

/// Mention permanente, rappelée à l'écran même si le serveur n'a pas répondu.
const MESSAGE_NON_ACTIVE: &str = "L'administrateur de l'établissement peut l'activer dans les réglages de l'assistant. L'ENT fonctionne normalement sans lui.";
const MENTION: &str = "Vous échangez avec un assistant automatique. Vérifiez toujours ce qu'il vous répond avant de l'utiliser.";

// ═══════════════════════════════════ Assistant (personnel) ═══════════════════════════════════

#[component]
pub fn PageAssistant() -> impl IntoView {
    let etat = LocalResource::new(|| async { session::client().ia_etat().await });
    view! {
        <Title text="Assistant"/>
        <EnTetePage
            surtitre="Assistant".to_string()
            titre="Assistant".to_string()
            sous_titre="Posez une question chiffrée sur l'établissement, calculée par l'ENT selon vos droits, ou faites reformuler un texte : le modèle ne voit alors que ce que vous collez.".to_string()
        />
        <Alerte niveau=Niveau::Info titre=MENTION.to_string()/>
        <p><a href="/web/assistant/metiers">"Ce que l'assistant sait faire dans chaque domaine"</a></p>
        <p><a href="/web/assistant/enchainements">"Faire plusieurs actions à la suite"</a></p>
        <p><a href="/web/assistant/absence">"Enregistrer une absence annoncée (accueil, vie scolaire)"</a></p>
        <demander::Demander/>
        <copilote::QuestionEtablissement/>
        {move || match etat.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de l'assistant…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| etat.refetch())/>
            }.into_any(),
            Some(Ok(e)) if e.formation_a_suivre => view! {
                <formation::CarteFormation on_suivie=Callback::new(move |_| etat.refetch())/>
            }.into_any(),
            Some(Ok(e)) => view! { <CorpsAssistant etat=e/> }.into_any(),
        }}
    }
}

#[component]
fn CorpsAssistant(etat: EtatIaDto) -> impl IntoView {
    if !etat.actif {
        return view! {
            <EtatVide
                titre="L'assistant n'est pas activé"
                message=MESSAGE_NON_ACTIVE
            />
        }
        .into_any();
    }
    let reformuler_ouvert = etat
        .taches
        .iter()
        .any(|t| t.code == TACHE_REFORMULER && t.ouverte);
    if !reformuler_ouvert {
        return view! {
            <EtatVide
                titre="La reformulation n'est pas ouverte"
                message="L'établissement n'a pas ouvert cette fonction au personnel."
            />
        }
        .into_any();
    }
    if !etat.modele_branche {
        return view! {
            <Alerte niveau=Niveau::Avertissement titre="Le modèle de langage n'est pas branché.">
                <p>"La clé du fournisseur n'est pas posée sur le serveur : demandez à l'administration de finir la mise en service."</p>
            </Alerte>
        }
        .into_any();
    }
    view! { <FormulaireReformuler/> }.into_any()
}

#[component]
fn FormulaireReformuler() -> impl IntoView {
    let texte = RwSignal::new(String::new());
    let reponse = RwSignal::new(None::<ReponseTacheIaDto>);
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let intention = RwSignal::new("reformuler".to_string());

    let envoyer = move |_| {
        if let Err(m) = reformulation_recevable(&texte.get()) {
            ecriture.erreur.set(Some(m.into()));
            return;
        }
        let b = DemandeTacheIaBody {
            texte: texte.get().trim().to_string(),
            intention: Some(intention.get()),
        };
        reponse.set(None);
        ecriture.lancer(async move {
            session::client()
                .ia_lancer_tache(TACHE_REFORMULER, &b)
                .await
                .map_err(modele::erreur_assistant)
                .map(|r| {
                    reponse.set(Some(r));
                    "Proposition prête.".to_string()
                })
        });
    };

    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="classe-section ia-section" aria-labelledby="ia-saisie">
            <h2 id="ia-saisie">"Votre texte"</h2>
            <Selection id="ia-intention" libelle="Que faire de ce texte ?" valeur=intention
                options=INTENTIONS_TEXTE.iter().map(|(c, l)| (c.to_string(), l.to_string())).collect()/>
            <ZoneTexte id="ia-texte".to_string() libelle="Collez ou tapez votre texte".to_string() valeur=texte requis=true
                aide=format!("{TEXTE_IA_MAX} caractères au plus. N'y mettez ni nom d'élève, ni adresse, ni donnée de santé : remplacez-les par « l'élève », « la famille ». Le texte n'est pas gardé ; la trace de la demande (qui, quand, quelle fonction) reste au journal de l'établissement.")/>
            <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(envoyer)>
                "Lancer"
            </Bouton>
        </section>
        {move || reponse.get().map(|r| view! {
            <section class="classe-section ia-section" aria-labelledby="ia-reponse" aria-live="polite">
                <h2 id="ia-reponse">"Proposition de l'assistant "
                    <Badge libelle="Généré automatiquement" ton=TonEtat::Info/></h2>
                // Rendu en texte seulement : jamais de HTML venu du modèle.
                <p class="ia-reponse">{r.texte.clone()}</p>
                <p class="ia-mention">{r.mention.clone()}</p>
                {r.journal_id.map(|id| view! { <copilote::Avis journal_id=id/> })}
            </section>
        })}
    }
}

// ═══════════════════════════════════ Réglages (administration) ═══════════════════════════════════

#[component]
pub fn PageReglagesIa() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let charge = LocalResource::new(move || {
        let _ = version.get();
        async {
            let c = session::client();
            let r = c.ia_reglages().await?;
            let f = c.ia_fournisseur().await?;
            let e = c.ia_etat().await?;
            Ok::<_, ent_web_api::ApiError>((r, f, e))
        }
    });
    view! {
        <Title text="Réglages de l'assistant"/>
        <EnTetePage
            surtitre="Assistant".to_string()
            titre="Réglages de l'assistant".to_string()
            sous_titre="L'assistant est coupé par défaut. Chaque changement est tracé au journal, sans contenu. Le coupe-circuit agit tout de suite et n'efface rien.".to_string()
        />
        {move || match charge.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des réglages…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| charge.refetch())/>
            }.into_any(),
            Some(Ok((r, f, e))) => view! {
                <CorpsReglages reglages=r.clone() fournisseur=f etat=e.clone() version=version/>
                <Observations
                    taches=e.taches.iter().map(|t| t.code.clone()).collect()
                    automatique=r.observation_automatique
                />
                <exclusions::ElevesHorsIa/>
            }.into_any(),
        }}
    }
}

/// Les deux limites par personne : nombre de demandes et budget de jetons (0 : pas de limite de jetons).
#[component]
fn Limites(quota: u16, budget: u32, ecriture: Ecriture) -> impl IntoView {
    let quota_saisi = RwSignal::new(quota.to_string());
    let budget_saisi = RwSignal::new(budget.to_string());
    let erreur = RwSignal::new(None::<String>);
    let enregistrer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (Ok(q), Ok(b)) = (
            quota_saisi.get_untracked().trim().parse::<u16>(),
            budget_saisi.get_untracked().trim().parse::<u32>(),
        ) else {
            erreur.set(Some("Saisissez deux nombres entiers.".into()));
            return;
        };
        erreur.set(None);
        ecriture.lancer(async move {
            session::client()
                .ia_modifier_reglages(&ModifReglagesIaBody {
                    quota_personnel_jour: Some(q),
                    budget_jetons_personne_jour: Some(b),
                    ..Default::default()
                })
                .await
                .map(|_| "Limites enregistrées.".to_string())
        });
    };
    view! {
        <form on:submit=enregistrer class="ia-limites">
            <ChampTexte id="ia-quota" libelle="Demandes par jour et par personne (personnel)" valeur=quota_saisi genre="number"/>
            <ChampTexte id="ia-budget" libelle="Budget de jetons par jour et par personne (0 : pas de limite)" valeur=budget_saisi genre="number"/>
            {move || erreur.get().map(|m| view! { <p class="ui-erreur" role="alert">{m}</p> })}
            <Bouton variante=Variante::Secondaire soumettre=true>"Enregistrer les limites"</Bouton>
        </form>
    }
}

/// Fonctions en observation (AST-244) : fermées à tous sauf aux personnes qui règlent l'assistant.
#[component]
fn Observations(taches: Vec<String>, automatique: bool) -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().ia_observations().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let choix = RwSignal::new(String::new());
    let auto = RwSignal::new(automatique);
    let mut options = vec![(String::new(), "Choisir une fonction".to_string())];
    options.extend(taches.iter().map(|c| (c.clone(), libelle_tache(c))));
    let regler = move |tache: String, observer: bool| {
        ecriture.lancer(async move {
            session::client()
                .ia_regler_observation(&ReglerObservationIaBody { tache, observer })
                .await
                .map(|_| {
                    if observer {
                        "Fonction mise en observation.".to_string()
                    } else {
                        "Fonction rouverte.".to_string()
                    }
                })
        });
    };
    let enregistrer_auto = Callback::new(move |_| {
        let voulu = auto.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .ia_modifier_reglages(&ModifReglagesIaBody {
                    observation_automatique: Some(voulu),
                    ..Default::default()
                })
                .await
                .map(|_| "Réglage enregistré.".to_string())
        });
    });
    view! {
        <section class="classe-section ia-section" aria-labelledby="ia-observations">
            <h2 id="ia-observations">"Fonctions en observation"</h2>
            <p>"Une fonction en observation est fermée à tout le monde, sauf à vous, le temps d'examiner ce qui s'est passé."</p>
            <RetourEcriture ecriture=ecriture/>
            <Case id="ia-observation-auto" libelle="Mettre en observation dès qu'un contenu sensible est signalé" coche=auto/>
            <Bouton variante=Variante::Secondaire on_click=enregistrer_auto>"Enregistrer"</Bouton>
            {move || match liste.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p>"Aucune fonction en observation."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>
                        {l.into_iter().map(|o| {
                            let tache = o.tache_code.clone();
                            let origine = if o.origine == "signalement" { "après un signalement" } else { "à la main" };
                            view! {
                                <li>
                                    {format!("{} ({origine}, depuis le {}) ", libelle_tache(&o.tache_code), o.depuis.format("%d/%m/%Y"))}
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| regler(tache.clone(), false))>"Rouvrir"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <Selection id="ia-observation-choix" libelle="Mettre une fonction en observation" valeur=choix options=options/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                let t = choix.get_untracked();
                if !t.is_empty() {
                    regler(t, true);
                }
            })>"Mettre en observation"</Bouton>
        </section>
    }
}

#[component]
fn CorpsReglages(
    reglages: ReglagesIaDto,
    fournisseur: FournisseurIaDto,
    etat: EtatIaDto,
    version: RwSignal<u32>,
) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let actif = reglages.actif;
    let en_vigueur = fournisseur.modele_en_vigueur.clone();
    let branche = en_vigueur.is_some();
    let cle = fournisseur.cle_presente;

    let basculer_assistant = move |_| {
        ecriture.lancer(async move {
            let c = session::client();
            if actif {
                c.ia_coupe_circuit()
                    .await
                    .map(|_| "Assistant coupé.".to_string())
            } else {
                c.ia_modifier_reglages(&ModifReglagesIaBody {
                    actif: Some(true),
                    ..Default::default()
                })
                .await
                .map(|_| "Assistant activé.".to_string())
            }
        });
    };
    let basculer_fournisseur = move |_| {
        ecriture.lancer(async move {
            session::client()
                .ia_regler_fournisseur(&ReglerFournisseurIaBody {
                    actif: !branche,
                    reference_contrat: None,
                })
                .await
                .map(|f| {
                    if f.modele_en_vigueur.is_some() {
                        "Fournisseur branché.".to_string()
                    } else {
                        "Fournisseur coupé.".to_string()
                    }
                })
        });
    };

    let taches = etat.taches.clone();
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="classe-section ia-section" aria-labelledby="ia-etat">
            <h2 id="ia-etat">"Assistant "
                {if actif {
                    view! { <Badge libelle="Activé" ton=TonEtat::Ok/> }.into_any()
                } else {
                    view! { <Badge libelle="Coupé" ton=TonEtat::Neutre/> }.into_any()
                }}
            </h2>
            <p>{if actif {
                "L'assistant est disponible pour le personnel. Le coupe-circuit le coupe immédiatement ; rien n'est effacé."
            } else {
                "Tant que l'assistant est coupé, aucune demande n'est traitée et rien ne part vers un fournisseur."
            }}</p>
            <Bouton
                variante=if actif { Variante::Danger } else { Variante::Primaire }
                en_cours=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(basculer_assistant)>
                {if actif { "Couper l'assistant (coupe-circuit)" } else { "Activer l'assistant" }}
            </Bouton>
            <dl class="ia-reglages">
                <dt>"Conservation des conversations"</dt><dd>{format!("{} jour(s)", reglages.conservation_jours)}</dd>
                <dt>"Plafond mensuel"</dt><dd>{modele::euros(reglages.plafond_mensuel_centimes)}</dd>
            </dl>
            <Limites quota=reglages.quota_personnel_jour budget=reglages.budget_jetons_personne_jour ecriture=ecriture/>
        </section>
        <section class="classe-section ia-section" aria-labelledby="ia-fournisseur">
            <h2 id="ia-fournisseur">"Fournisseur de modèle "
                {if branche {
                    view! { <Badge libelle="Branché" ton=TonEtat::Ok/> }.into_any()
                } else {
                    view! { <Badge libelle="Non branché" ton=TonEtat::Avertissement/> }.into_any()
                }}
            </h2>
            <p>"Mistral, en direct par son interface. La clé est posée sur le serveur par l'exploitation : elle ne s'affiche jamais ici et n'est jamais enregistrée en base. En cas de panne, l'assistant répond « indisponible » : il n'y a aucun fournisseur de repli."</p>
            {if !cle {
                view! {
                    <Alerte niveau=Niveau::Avertissement titre="La clé du fournisseur n'est pas posée sur le serveur.">
                        <p>"Tant qu'elle manque, le fournisseur ne peut pas être branché."</p>
                    </Alerte>
                }.into_any()
            } else {
                ().into_any()
            }}
            {en_vigueur.map(|m| view! { <p>{format!("Modèle en vigueur : {m}")}</p> })}
            <Bouton
                variante=if branche { Variante::Secondaire } else { Variante::Primaire }
                en_cours=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(basculer_fournisseur)>
                {if branche { "Couper le fournisseur" } else { "Brancher le fournisseur" }}
            </Bouton>
        </section>
        <section class="classe-section ia-section" aria-labelledby="ia-taches">
            <h2 id="ia-taches">"Fonctions ouvertes au personnel"</h2>
            {if taches.is_empty() {
                view! { <EtatVide titre="Aucune fonction à afficher" message="Activez l'assistant pour voir les fonctions."/> }.into_any()
            } else {
                view! {
                    <ul class="ia-taches">
                        {taches.into_iter().map(|t| view! { <LigneTache code=t.code ouverte=t.ouverte avec_modele=t.avec_modele ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any()
            }}
        </section>
        <traduction::SectionTraduction/>
    }
}

#[component]
fn LigneTache(code: String, ouverte: bool, avec_modele: bool, ecriture: Ecriture) -> impl IntoView {
    let libelle = libelle_tache(&code);
    let code_envoi = code.clone();
    let basculer = move |_| {
        let b = OuvrirTacheIaBody {
            tache: code_envoi.clone(),
            profil: "personnel".to_string(),
            ouverte: !ouverte,
            niveau_minimal: None,
        };
        ecriture.lancer(async move {
            session::client().ia_ouvrir_tache(&b).await.map(|_| {
                if b.ouverte {
                    "Fonction ouverte.".to_string()
                } else {
                    "Fonction fermée.".to_string()
                }
            })
        });
    };
    view! {
        <li class="ia-tache">
            <span class="ia-tache-nom">{libelle}</span>
            {if avec_modele {
                view! { <Badge libelle="Avec modèle" ton=TonEtat::Info/> }.into_any()
            } else {
                view! { <Badge libelle="Sans modèle" ton=TonEtat::Neutre/> }.into_any()
            }}
            <Bouton
                variante=Variante::Secondaire
                en_cours=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(basculer)>
                {if ouverte { "Fermer" } else { "Ouvrir" }}
            </Bouton>
        </li>
    }
}
