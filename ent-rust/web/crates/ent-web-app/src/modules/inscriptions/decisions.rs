//! Décisions d'admission d'un dossier et places proposées (socle 3, lot I5 ; `03_INSCRIPTIONS.md` §7.1, §11.4).
//!
//! - [`PanneauDecisions`] : dans la fiche d'un dossier, l'historique des décisions, le courrier à la famille, la
//!   publication et la saisie d'une nouvelle décision (ou la révision d'une décision prise).
//! - [`PagePropositions`] (`/web/inscriptions/propositions`) : les places proposées aux familles de la liste d'attente.
//!
//! Le serveur décide de tout (droit `inscriptions.decider`, capacité, déport, plage calme, passer devant) et son refus
//! est affiché tel quel. Le motif interne ne part jamais à la famille : c'est un autre champ, avec sa propre consigne.

use ent_web_api::types_inscriptions_decisions::{
    DecisionDto, EnvoyerPropositionBody, ProlongerPropositionBody, PropositionDto, PublierBody,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    Taille, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele_decisions::{
    corps_decision, en_attente_de_publication, expiration_a_constater, libelle_origine,
    libelle_sens, libelle_statut_proposition, phrase_publication, saisie_possible, ton_proposition,
    ton_sens, SaisieDecision, MOTIF_INTERNE_MAX, SENS,
};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;
use crate::noyau::temps::{date_heure_paris, paris_vers_utc};

#[component]
pub fn PanneauDecisions(dossier_id: Uuid, etat: String, recharger: Callback<()>) -> impl IntoView {
    let moteur = use_droits_moteur();
    let etat = StoredValue::new(etat);
    let decisions = LocalResource::new(move || async move {
        session::client().inscription_decisions(dossier_id).await
    });
    let apres = Callback::new(move |_| {
        decisions.refetch();
        recharger.run(());
    });
    view! {
        <section class="pile carte" aria-labelledby="ins-decisions">
            <h4 id="ins-decisions">"Décisions"</h4>
            {move || match decisions.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des décisions…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| decisions.refetch())/>
                }.into_any(),
                Some(Ok(l)) => view! {
                    <HistoriqueDecisions lignes=l.clone() apres=apres/>
                    {
                        let deja = !l.is_empty();
                        move || {
                            (moteur.get().a("inscriptions.decider")
                                && etat.with_value(|e| saisie_possible(e, deja)))
                            .then(|| view! {
                                <FormulaireDecision dossier_id=dossier_id deja_decide=deja apres=apres/>
                            })
                        }
                    }
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn HistoriqueDecisions(lignes: Vec<DecisionDto>, apres: Callback<()>) -> impl IntoView {
    if lignes.is_empty() {
        return view! { <EtatVide titre="Aucune décision" message="Le dossier n'a pas encore reçu de décision."/> }
            .into_any();
    }
    view! {
        <ol class="liste" aria-label="Historique des décisions, de la plus récente à la plus ancienne">
            {lignes.into_iter().map(|d| view! { <LigneDecision d=d apres=apres/> }).collect_view()}
        </ol>
    }
    .into_any()
}

#[component]
fn LigneDecision(d: DecisionDto, apres: Callback<()>) -> impl IntoView {
    let id = d.id;
    let courrier = RwSignal::new(None::<(String, String)>);
    let ecriture = Ecriture::nouveau(apres);
    // Lecture seule : un rechargement de la liste effacerait le courrier affiché.
    let lecture = Ecriture::nouveau(Callback::new(|_| {}));
    let moteur = use_droits_moteur();
    let a_publier = en_attente_de_publication(&d);
    let voir_courrier = move |_| {
        lecture.lancer(async move {
            session::client().inscription_courrier(id).await.map(|c| {
                courrier.set(Some((c.objet, c.corps)));
                "Courrier prêt à relire.".to_string()
            })
        });
    };
    let telecharger = move |_| {
        lecture.lancer(async move {
            let octets = session::client().inscription_courrier_pdf(id).await?;
            Ok(
                match enregistrer_telechargement(
                    "courrier-decision.pdf",
                    "application/pdf",
                    &octets,
                ) {
                    Ok(()) => "Courrier téléchargé.".to_string(),
                    Err(e) => e,
                },
            )
        });
    };
    let publier = move |_| {
        ecriture.lancer(async move {
            session::client()
                .inscription_publier_decision(id, &PublierBody::default())
                .await
                .map(|p| {
                    if p.publiees > 0 {
                        format!(
                            "Décision publiée ; {} famille(s) prévenue(s).",
                            p.familles_prevenues
                        )
                    } else {
                        "Rien n'a été publié : la décision n'est plus à publier.".to_string()
                    }
                })
        });
    };
    view! {
        <li class="pile">
            <p>
                <Badge libelle=libelle_sens(&d.sens) ton=ton_sens(&d.sens)/>
                " "{date_heure_paris(d.decide_le)}" · "{libelle_origine(&d.origine)}
                {d.alternative.then_some(" · offre alternative")}
                {d.depassement_capacite.then_some(" · au-delà de la capacité (confirmé)")}
            </p>
            {d.reserve.clone().map(|r| view! { <p>"Réserve : "{r}</p> })}
            {d.motif_interne.clone().map(|m| view! { <p class="texte-attenue">"Motif interne (jamais communiqué) : "{m}</p> })}
            {d.motif_communique.clone().map(|m| view! { <p>"Motif communiqué à la famille : "{m}</p> })}
            <p class="texte-attenue">{phrase_publication(&d)}</p>
            <RetourEcriture ecriture=ecriture/>
            <RetourEcriture ecriture=lecture/>
            <div class="barre-actions">
                <Bouton taille=Taille::Compacte variante=Variante::Discret
                    en_cours=Signal::derive(move || lecture.en_cours.get()) on_click=Callback::new(voir_courrier)>
                    "Relire le courrier à la famille"
                </Bouton>
                <Bouton taille=Taille::Compacte variante=Variante::Discret
                    en_cours=Signal::derive(move || lecture.en_cours.get()) on_click=Callback::new(telecharger)>
                    "Télécharger le courrier (PDF)"
                </Bouton>
                {move || (a_publier && moteur.get().a("inscriptions.decider")).then(|| view! {
                    <Bouton taille=Taille::Compacte variante=Variante::Secondaire
                        en_cours=Signal::derive(move || ecriture.en_cours.get()) on_click=Callback::new(publier)>
                        "Publier maintenant"
                    </Bouton>
                })}
            </div>
            {move || courrier.get().map(|(objet, corps)| view! {
                <blockquote class="carte">
                    <p><strong>{objet}</strong></p>
                    <p>{corps}</p>
                </blockquote>
            })}
        </li>
    }
}

#[component]
fn FormulaireDecision(dossier_id: Uuid, deja_decide: bool, apres: Callback<()>) -> impl IntoView {
    let sens = RwSignal::new("admis".to_string());
    let reserve = RwSignal::new(String::new());
    let motif_interne = RwSignal::new(String::new());
    let motif_communique = RwSignal::new(String::new());
    let depassement = RwSignal::new(false);
    let ecart_fratrie = RwSignal::new(false);
    let publier_le = RwSignal::new(String::new());
    let plage_calme = RwSignal::new(false);
    let passer_devant = RwSignal::new(false);
    let motif_passer = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        motif_interne.set(String::new());
        motif_communique.set(String::new());
        reserve.set(String::new());
        motif_passer.set(String::new());
        apres.run(());
    }));
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let saisie = SaisieDecision {
            sens: sens.get_untracked(),
            reserve: reserve.get_untracked(),
            motif_interne: motif_interne.get_untracked(),
            motif_communique: motif_communique.get_untracked(),
            confirmer_depassement: depassement.get_untracked(),
            confirmer_ecart_fratrie: ecart_fratrie.get_untracked(),
            alternative: false,
            offre_id: None,
            publier_le: publier_le.get_untracked(),
            confirmer_plage_calme: plage_calme.get_untracked(),
            confirmer_passer_devant: passer_devant.get_untracked(),
            motif_passer_devant: motif_passer.get_untracked(),
        };
        let corps = match corps_decision(&saisie, paris_vers_utc) {
            Ok(c) => c,
            Err(m) => {
                ecriture.erreur.set(Some(m));
                return;
            }
        };
        ecriture.lancer(async move {
            let client = session::client();
            let r = if deja_decide {
                client.inscription_revoir_decision(dossier_id, &corps).await
            } else {
                client.inscription_decider(dossier_id, &corps).await
            };
            r.map(|d| format!("Décision « {} » enregistrée.", libelle_sens(&d.sens)))
        });
    };
    let titre = if deja_decide {
        "Revoir la décision"
    } else {
        "Prendre une décision"
    };
    view! {
        <form class="pile" on:submit=envoyer aria-label=titre>
            <h5>{titre}</h5>
            <RetourEcriture ecriture=ecriture/>
            <Selection id="ins-dec-sens".to_string() libelle="Sens de la décision".to_string() valeur=sens
                options=SENS.iter().map(|(c, l)| (c.to_string(), l.to_string())).collect()/>
            {move || (sens.get() == "admis_sous_reserve").then(|| view! {
                <ChampTexte id="ins-dec-reserve".to_string() libelle="Condition de la réserve".to_string()
                    valeur=reserve requis=true aide="Ce que la famille doit fournir ou remplir pour confirmer.".to_string()/>
            })}
            <ZoneTexte id="ins-dec-motif".to_string() libelle="Motif interne".to_string() valeur=motif_interne requis=true
                aide=format!("Obligatoire, {MOTIF_INTERNE_MAX} caractères au plus. Il ne quitte jamais le personnel.")/>
            <ZoneTexte id="ins-dec-motif-famille".to_string() libelle="Motif communiqué à la famille (selon la règle de la campagne)".to_string()
                valeur=motif_communique
                aide="Rédigé à part du motif interne : c'est ce texte, et lui seul, que la famille lira.".to_string()/>
            <ChampTexte id="ins-dec-publier".to_string() libelle="Publier à la famille le (facultatif)".to_string()
                valeur=publier_le genre="datetime-local"
                aide="Vide : la décision est visible tout de suite. Sinon, elle reste invisible jusqu'à cet instant.".to_string()/>
            {move || (!publier_le.get().trim().is_empty()).then(|| view! {
                <Case id="ins-dec-calme".to_string() libelle="Je confirme une publication entre 20 h et 8 h ou un dimanche".to_string() coche=plage_calme/>
            })}
            {move || (sens.get() == "admis").then(|| view! {
                <Case id="ins-dec-depassement".to_string() libelle="Admettre au-delà de la capacité (confirmé et tracé)".to_string() coche=depassement/>
                <Case id="ins-dec-fratrie".to_string() libelle="Décider autrement que pour un frère ou une sœur de la même demande".to_string() coche=ecart_fratrie/>
                <Case id="ins-dec-devant".to_string() libelle="Admettre avant le premier de la liste d'attente (confirmé et tracé)".to_string() coche=passer_devant/>
                {move || passer_devant.get().then(|| view! {
                    <ChampTexte id="ins-dec-devant-motif".to_string() libelle="Pourquoi passer devant ?".to_string() valeur=motif_passer requis=true/>
                })}
            })}
            {move || (sens.get() == "refuse").then(|| view! {
                <Alerte niveau=Niveau::Info titre="Un refus se motive : la famille doit pouvoir comprendre et, s'il y a lieu, contester.".to_string()/>
            })}
            <Bouton variante=Variante::Primaire soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>
                {if deja_decide { "Enregistrer la nouvelle décision" } else { "Enregistrer la décision" }}
            </Bouton>
        </form>
    }
}

// ───────────────────────────── Places proposées ─────────────────────────────

#[component]
pub fn PagePropositions() -> impl IntoView {
    let liste = LocalResource::new(|| async {
        session::client().inscription_propositions(None, None).await
    });
    view! {
        <Title text="Places proposées"/>
        <EnTetePage
            surtitre="Inscriptions".to_string()
            titre="Places proposées".to_string()
            sous_titre="Quand une place se libère, la liste d'attente désigne le suivant. Vous envoyez la proposition, la famille répond avant la date limite.".to_string()
        />
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des propositions…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune proposition" message="Aucune place n'a été proposée pour l'instant."/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="pile" aria-label="Propositions de place">
                    {l.into_iter().map(|p| view! {
                        <LigneProposition p=p apres=Callback::new(move |_| liste.refetch())/>
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn LigneProposition(p: PropositionDto, apres: Callback<()>) -> impl IntoView {
    let id = p.id;
    let motif = RwSignal::new(String::new());
    let confirmer = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(apres);
    let a_envoyer = p.statut == "designee";
    let en_attente_reponse = p.statut == "envoyee";
    let constater = expiration_a_constater(&p);
    let (a_rappeler, rappel_le) = (p.a_rappeler, p.rappel_le);
    let nouvelle = RwSignal::new(String::new());
    let prolonger = move |_| {
        let Ok(jusquau) = nouvelle.get_untracked().parse::<chrono::NaiveDate>() else {
            ecriture
                .erreur
                .set(Some("Choisissez la nouvelle date limite.".into()));
            return;
        };
        ecriture.lancer(async move {
            session::client()
                .inscription_prolonger_proposition(id, &ProlongerPropositionBody { jusquau })
                .await
                .map(|_| "Délai prolongé.".to_string())
        });
    };
    let envoyer = move |_| {
        if !confirmer.get_untracked() {
            ecriture.erreur.set(Some(
                "Cochez la confirmation avant d'envoyer la proposition à la famille.".into(),
            ));
            return;
        }
        ecriture.lancer(async move {
            let b = EnvoyerPropositionBody {
                confirmer: true,
                ..Default::default()
            };
            session::client()
                .inscription_envoyer_proposition(id, &b)
                .await
                .map(|_| "Proposition envoyée à la famille.".to_string())
        });
    };
    let avec_motif = move |action: u8| {
        Callback::new(move |_| {
            let m = motif.get_untracked();
            if m.trim().chars().count() < 3 {
                ecriture.erreur.set(Some(
                    "Indiquez un motif (3 caractères au moins) : il est conservé.".into(),
                ));
                return;
            }
            ecriture.lancer(async move {
                let c = session::client();
                if action == 0 {
                    c.inscription_ecarter_proposition(id, &m)
                        .await
                        .map(|_| "Proposition écartée.".to_string())
                } else {
                    c.inscription_accepter_au_guichet(id, &m)
                        .await
                        .map(|_| "Acceptation au guichet enregistrée.".to_string())
                }
            });
        })
    };
    view! {
        <li class="carte pile">
            <p>
                <strong>{format!("{} {}", p.eleve_prenom, p.eleve_nom.to_uppercase())}</strong>
                " · dossier "{p.reference.clone()}" · "
                <Badge libelle=libelle_statut_proposition(&p.statut) ton=ton_proposition(&p.statut)/>
            </p>
            <p class="texte-attenue">
                {libelle_origine(&p.origine)}
                {p.rang_au_moment.map(|r| format!(" · rang {r} au moment de la désignation"))}
                {p.repondre_avant.map(|d| format!(" · réponse avant le {}", d.format("%d/%m/%Y")))}
            </p>
            {p.motif.clone().map(|m| view! { <p class="texte-attenue">"Motif : "{m}</p> })}
            <RetourEcriture ecriture=ecriture/>
            {rappel_le.map(|d| view! { <p class="texte-attenue">{format!("Rappel envoyé le {}.", d.format("%d/%m/%Y"))}</p> })}
            {a_rappeler.then(|| view! {
                <Alerte niveau=Niveau::Avertissement titre="La date limite approche sans réponse.".to_string()/>
                <Bouton variante=Variante::Secondaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                    on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session::client().inscription_rappeler_proposition(id).await.map(|_| "Rappel envoyé à la famille.".to_string())
                    }))>"Envoyer le rappel"</Bouton>
            })}
            {en_attente_reponse.then(|| view! {
                <ChampTexte id=format!("ins-prop-date-{id}") libelle="Nouvelle date limite".to_string() valeur=nouvelle genre="date"/>
                <Bouton variante=Variante::Discret en_cours=Signal::derive(move || ecriture.en_cours.get())
                    on_click=Callback::new(prolonger)>"Prolonger le délai"</Bouton>
            })}
            {constater.then(|| view! {
                <Alerte niveau=Niveau::Avertissement titre="La date limite est passée sans réponse : constatez l'expiration pour libérer la place.".to_string()/>
                <Bouton variante=Variante::Secondaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                    on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session::client().inscription_constater_expiration(id).await.map(|_| "Expiration constatée.".to_string())
                    }))>"Constater l'expiration"</Bouton>
            })}
            {a_envoyer.then(|| view! {
                <Case id=format!("ins-prop-conf-{id}") libelle="Je confirme l'envoi de cette proposition à la famille".to_string() coche=confirmer/>
                <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                    on_click=Callback::new(envoyer)>"Envoyer la proposition"</Bouton>
            })}
            {(a_envoyer || en_attente_reponse).then(|| view! {
                <ChampTexte id=format!("ins-prop-motif-{id}") libelle="Motif (écarter, ou acceptation recueillie au guichet)".to_string() valeur=motif/>
                <div class="barre-actions">
                    <Bouton variante=Variante::Discret en_cours=Signal::derive(move || ecriture.en_cours.get())
                        on_click=avec_motif(0)>"Écarter"</Bouton>
                    {en_attente_reponse.then(|| view! {
                        <Bouton variante=Variante::Secondaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                            on_click=avec_motif(1)>"Acceptée au guichet"</Bouton>
                    })}
                </div>
            })}
        </li>
    }
}
