//! Gestes de la fiche d'un agent (socle 6, lots P0, P1, P2 et P16) : accès au compte, engagements, identité, fonctions,
//! disciplines, qualifications. L'écran propose ; le serveur juge les droits, la hiérarchie des comptes, les dates et
//! le dernier administrateur.

use chrono::NaiveDate;
use ent_types::personnels::{
    AccesAgentDto, AgentFonctionBody, EngagementBody, EngagementDto, FicheAgentDto,
    IdentifiantAgentDto, IdentiteAgentDto, ModifierIdentiteBody,
};
use ent_types::personnels_temporaires::{OuvrirSecoursBody, SecoursEtatDto};
use ent_web_api::ApiError;
use ent_web_ui::{Alerte, Badge, Bouton, Case, ChampTexte, Niveau, Selection, Variante};
use leptos::prelude::*;
use serde_json::json;
use uuid::Uuid;

use super::modele::{
    ecrire_date, gestes_possibles, libelle_acces, libelle_profil, libelle_systeme, lire_date,
    message_geste_acces, options_civilite, options_gestes, options_motifs_acces,
    options_motifs_restreinte, options_motifs_suspension, options_qualifications, options_secours,
    periode, phrase_renouvellement, phrase_retrait, saisie_identifiant, ton_acces, GesteAcces,
    SYSTEMES_IDENTIFIANT,
};
use crate::composants_metier::confirmation_detaillee::ConfirmationDetaillee;
use crate::modules::personnels_arrivee::modele::{options_employeurs, options_natures};
use crate::modules::personnels_depart::modele::options_motifs;
use crate::noyau::confirmer_passkey::ConfirmerParPasskey;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

fn sans_vide(s: RwSignal<String>) -> Option<String> {
    let v = s.get_untracked().trim().to_string();
    (!v.is_empty()).then_some(v)
}

/// Date obligatoire : message clair plutôt qu'un refus du serveur.
fn date_requise(s: RwSignal<String>, manque: &str) -> Result<NaiveDate, ApiError> {
    lire_date(&s.get_untracked()).ok_or_else(|| ApiError::Invalide(manque.into()))
}

// ---------------------------------------------------------------------------------------------
// Accès au compte
// ---------------------------------------------------------------------------------------------

#[component]
pub fn AccesCompte(acces: AccesAgentDto, nom: String, ecriture: Ecriture) -> impl IntoView {
    let user = acces.user_id;
    let geste = RwSignal::new(None::<GesteAcces>);
    let ouvert = RwSignal::new(false);
    let motif_fermeture = RwSignal::new("depart".to_string());
    let motif_suspension = RwSignal::new("conservatoire".to_string());
    let fin = RwSignal::new(ecrire_date(acces.date_fin));
    let choisir = move |g: GesteAcces| {
        Callback::new(move |_| {
            geste.set(Some(g));
            ouvert.set(true);
        })
    };
    let executer = Callback::new(move |_| {
        let Some(g) = geste.get_untracked() else {
            return;
        };
        let motif = match g {
            GesteAcces::Fermer => motif_fermeture.get_untracked(),
            _ => motif_suspension.get_untracked(),
        };
        ecriture.lancer(async move {
            let c = session::client();
            Ok(match g {
                GesteAcces::Fermer => {
                    c.acces_fermer(user, &motif).await?;
                    "Accès fermé. Ses sessions sont closes.".to_string()
                }
                GesteAcces::Suspendre => {
                    c.acces_suspendre(user, &motif).await?;
                    "Accès suspendu. Ses sessions sont closes.".to_string()
                }
                GesteAcces::Rouvrir => {
                    c.acces_rouvrir(user).await?;
                    "Accès rouvert.".to_string()
                }
                GesteAcces::RetirerPasskeys => {
                    let r = c.retirer_passkeys(user).await?;
                    phrase_retrait(r.removed, r.effectif_le)
                }
            })
        });
    });
    let enregistrer_fin = Callback::new(move |_| {
        ecriture.lancer(async move {
            let d = lire_date(&fin.get_untracked());
            session::client().acces_fin(user, d).await?;
            Ok(match d {
                Some(d) => format!("L'accès se fermera le {} au soir.", d.format("%d/%m/%Y")),
                None => "L'accès n'a plus de date de fin.".to_string(),
            })
        });
    });
    let etat = acces.etat.clone();
    let passkeys = acces.passkeys;
    view! {
        <p class="anp-ligne">
            <Badge libelle=libelle_acces(&acces.etat) ton=ton_acces(&acces.etat)/>
            <span>{format!("Profil {}", libelle_profil(&acces.profil).to_lowercase())}</span>
            <span class="texte-attenue">{match passkeys {
                0 => "Aucune passkey".to_string(),
                1 => "1 passkey".to_string(),
                n => format!("{n} passkeys"),
            }}</span>
        </p>
        {acces.gerable.then(move || view! {
            {match etat.as_str() {
                "ouvert" => view! {
                    <div class="anp-recherche">
                        <ChampTexte id="anp-acces-fin" libelle="Dernier jour d'accès" valeur=fin genre="date" aide="Vide : sans fin."/>
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=enregistrer_fin>"Enregistrer cette date"</Bouton>
                    </div>
                    <div class="anp-recherche">
                        <Selection id="anp-motif-susp" libelle="Motif de suspension" valeur=motif_suspension options=options_motifs_acces(GesteAcces::Suspendre)/>
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=choisir(GesteAcces::Suspendre)>"Suspendre l'accès"</Bouton>
                    </div>
                }.into_any(),
                _ => view! {
                    <div class="anp-actions">
                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=choisir(GesteAcces::Rouvrir)>"Rouvrir l'accès"</Bouton>
                    </div>
                }.into_any(),
            }}
            {(etat != "ferme").then(|| view! {
                <div class="anp-recherche">
                    <Selection id="anp-motif-ferm" libelle="Motif de fermeture" valeur=motif_fermeture options=options_motifs_acces(GesteAcces::Fermer)/>
                    <Bouton variante=Variante::Danger en_cours=ecriture.en_cours on_click=choisir(GesteAcces::Fermer)>"Fermer l'accès"</Bouton>
                </div>
            })}
            {(passkeys > 0).then(|| view! {
                <div class="anp-actions">
                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=choisir(GesteAcces::RetirerPasskeys)>
                        "Appareil perdu : retirer ses passkeys"
                    </Bouton>
                </div>
            })}
            <ConfirmationDetaillee
                ouvert=ouvert
                id="anp-acces-geste"
                titre="Accès au compte"
                message=Signal::derive(move || geste.get().map(|g| message_geste_acces(g, &nom)).unwrap_or_default())
                libelle_confirmer="Confirmer"
                danger=true
                on_confirmer=executer
            />
        })}
    }
}

/// Accès de secours (PRS-120) : l'agent a perdu sa passkey et attend la fin de sa récupération. La section n'apparaît
/// que s'il y a quelque chose à faire. Elle vit hors du retour d'écriture de la fiche, qui effacerait le code.
#[component]
pub fn Secours(user: Uuid, passkeys: i64, gerable: bool) -> impl IntoView {
    let moteur = use_droits_moteur();
    let utile =
        Memo::new(move |_| gerable && passkeys > 0 && moteur.get().peut_ouvrir_acces_temporaire());
    view! { {move || utile.get().then(|| view! { <SecoursAgent user=user/> })} }
}

#[component]
fn SecoursAgent(user: Uuid) -> impl IntoView {
    let etat =
        LocalResource::new(move || async move { session::client().secours_etat(user).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| etat.refetch()));
    let heures = RwSignal::new("24".to_string());
    let confirmation = RwSignal::new(String::new());
    let code = RwSignal::new(None::<String>);
    let ouvrir = Callback::new(move |_| {
        ecriture.lancer(async move {
            let b = OuvrirSecoursBody {
                heures: heures.get_untracked().parse().unwrap_or(24),
                current_password: confirmation.get_untracked(),
            };
            if b.current_password.is_empty() {
                return Err(ApiError::Invalide(
                    "confirmez avec votre mot de passe ou votre passkey".into(),
                ));
            }
            let r = session::client().secours_ouvrir(user, &b).await?;
            confirmation.set(String::new());
            code.set(Some(r.code));
            Ok("Accès de secours ouvert. La personne est prévenue.".to_string())
        });
    });
    let clore = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client().secours_clore(user).await?;
            code.set(None);
            Ok("Accès de secours clos. Ses sessions sont fermées.".to_string())
        });
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || code.get().map(|c| view! {
            <Alerte niveau=Niveau::Avertissement titre="Remettez ce code en main propre : il ne sera plus affiché.">
                <p><code class="vis-code">{c}</code></p>
                <p>"La personne se connecte avec son mot de passe, puis « Je n'ai pas ma passkey : utiliser un code de secours »."</p>
            </Alerte>
        })}
        {move || match etat.get() {
            Some(Ok(SecoursEtatDto { ouvert_jusqu_au: Some(fin), .. })) => view! {
                <Alerte niveau=Niveau::Info titre=format!("Accès de secours ouvert jusqu'au {}.", date_heure_paris(fin))>
                    <Bouton variante=Variante::Danger en_cours=ecriture.en_cours on_click=clore>"Le clore maintenant"</Bouton>
                </Alerte>
            }.into_any(),
            Some(Ok(SecoursEtatDto { possible: true, .. })) => view! {
                <details class="anp-gestes">
                    <summary>"Passkey perdue : ouvrir un accès de secours"</summary>
                    <p class="texte-attenue">
                        "Cette personne attend la fin de la récupération de sa passkey. Vérifiez son identité, puis donnez-lui un code. Il ne vaut que dans votre établissement et une seule fois par récupération."
                    </p>
                    <div class="anp-recherche">
                        <Selection id="anp-sec-duree" libelle="Durée" valeur=heures options=options_secours()/>
                        <ChampTexte id="anp-sec-mdp" libelle="Votre mot de passe" valeur=confirmation genre="password" requis=true autocomplete="current-password"/>
                        <ConfirmerParPasskey champ=confirmation/>
                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=ouvrir>"Créer le code"</Bouton>
                    </div>
                </details>
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}

// ---------------------------------------------------------------------------------------------
// Engagements
// ---------------------------------------------------------------------------------------------

/// Un geste à la fois sur un engagement : on choisit, le formulaire ne montre que ce qu'il faut.
#[component]
pub fn GesteEngagement(engagement: EngagementDto, ecriture: Ecriture) -> impl IntoView {
    let id = engagement.id;
    let gestes = gestes_possibles(&engagement);
    let geste = RwSignal::new(gestes.first().map(|g| g.to_string()).unwrap_or_default());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let motif_fin = RwSignal::new("fin_contrat".to_string());
    let motif_susp = RwSignal::new("conge_parental".to_string());
    let couper = RwSignal::new(true);
    let apercu = RwSignal::new(None::<String>);
    let est = move |g: &'static str| Signal::derive(move || geste.with(|v| v == g));
    let (renouveler, terminer, suspendre, reprendre) = (
        est("renouveler"),
        est("terminer"),
        est("suspendre"),
        est("reprendre"),
    );
    let voir = Callback::new(move |_| {
        ecriture.lancer(async move {
            let d = date_requise(au, "indiquez la nouvelle date de fin")?;
            let r = session::client().renouveler_engagement(id, d, true).await?;
            apercu.set(Some(phrase_renouvellement(&r)));
            Ok("Rien n'est encore enregistré.".to_string())
        });
    });
    let valider = Callback::new(move |_| {
        let g = geste.get_untracked();
        ecriture.lancer(async move {
            let c = session::client();
            match g.as_str() {
                "renouveler" => {
                    let d = date_requise(au, "indiquez la nouvelle date de fin")?;
                    let r = c.renouveler_engagement(id, d, false).await?;
                    return Ok(phrase_renouvellement(&r));
                }
                "prolonger" => {
                    c.engagement_geste(id, "prolonger", json!({ "au": null }))
                        .await?
                }
                "terminer" => {
                    let d = date_requise(au, "indiquez le dernier jour")?;
                    let corps = json!({ "au": d, "motif_fin": motif_fin.get_untracked() });
                    c.engagement_geste(id, "terminer", corps).await?
                }
                "suspendre" => {
                    let d = date_requise(du, "indiquez le premier jour")?;
                    let corps = json!({
                        "du": d,
                        "au": lire_date(&au.get_untracked()),
                        "motif_code": motif_susp.get_untracked(),
                        "acces_suspendu": couper.get_untracked(),
                    });
                    c.engagement_geste(id, "suspendre", corps).await?
                }
                "reprendre" => {
                    let d = date_requise(du, "indiquez le jour de reprise")?;
                    c.engagement_geste(id, "reprendre", json!({ "date_reprise": d }))
                        .await?
                }
                "corriger" => c.engagement_geste(id, "corriger", json!({})).await?,
                _ => return Err(ApiError::Invalide("choisissez une action".into())),
            }
            Ok("Engagement mis à jour.".to_string())
        });
    });
    view! {
        <details class="anp-gestes">
            <summary>"Modifier cet engagement"</summary>
            <div class="anp-recherche">
                <Selection id=format!("anp-g-{id}") libelle="Action" valeur=geste options=options_gestes(&gestes)/>
                <Show when=move || suspendre.get() || reprendre.get()>
                    <ChampTexte id=format!("anp-du-{id}") libelle="Premier jour" valeur=du genre="date" requis=true/>
                </Show>
                <Show when=move || renouveler.get() || terminer.get() || suspendre.get()>
                    <ChampTexte id=format!("anp-au-{id}") libelle="Dernier jour" valeur=au genre="date"/>
                </Show>
                <Show when=move || terminer.get()>
                    <Selection id=format!("anp-mf-{id}") libelle="Motif de fin" valeur=motif_fin options=options_motifs()/>
                </Show>
                <Show when=move || suspendre.get()>
                    <Selection id=format!("anp-ms-{id}") libelle="Motif" valeur=motif_susp options=options_motifs_suspension()/>
                    <Case id=format!("anp-ac-{id}") libelle="Suspendre aussi l'accès au compte" coche=couper/>
                </Show>
                <Show when=move || renouveler.get()>
                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=voir>"Voir ce qui change"</Bouton>
                </Show>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=valider>"Enregistrer"</Bouton>
            </div>
            {move || apercu.get().map(|m| view! { <Alerte niveau=Niveau::Info titre=m/> })}
        </details>
    }
}

/// Nouvel engagement d'une personne déjà connue (retour d'un ancien agent, second contrat).
#[component]
pub fn NouvelEngagement(agent: Uuid, ecriture: Ecriture) -> impl IntoView {
    let nature = RwSignal::new("contractuel".to_string());
    let employeur = RwSignal::new("etat".to_string());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let quotite = RwSignal::new(String::new());
    let creer = Callback::new(move |_| {
        ecriture.lancer(async move {
            let d = date_requise(du, "indiquez le premier jour")?;
            let quotite_pct = match sans_vide(quotite) {
                None => None,
                Some(t) => Some(t.replace(',', ".").parse::<f64>().map_err(|_| {
                    ApiError::Invalide("la quotité est un pourcentage, par exemple 80".into())
                })?),
            };
            let corps: EngagementBody = serde_json::from_value(json!({
                "du": d,
                "au": lire_date(&au.get_untracked()),
                "nature": nature.get_untracked(),
                "employeur_type": employeur.get_untracked(),
                "quotite_pct": quotite_pct,
            }))
            .map_err(|_| ApiError::Decodage("engagement illisible".into()))?;
            session::client().ajouter_engagement(agent, &corps).await?;
            Ok("Engagement ajouté.".to_string())
        });
    });
    view! {
        <details class="anp-gestes">
            <summary>"Ajouter un engagement"</summary>
            <div class="anp-recherche">
                <Selection id="anp-ne-nature" libelle="Nature" valeur=nature options=options_natures()/>
                <Selection id="anp-ne-employeur" libelle="Employeur" valeur=employeur options=options_employeurs()/>
                <ChampTexte id="anp-ne-du" libelle="Premier jour" valeur=du genre="date" requis=true/>
                <ChampTexte id="anp-ne-au" libelle="Dernier jour" valeur=au genre="date"/>
                <ChampTexte id="anp-ne-quotite" libelle="Quotité (%)" valeur=quotite/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=creer>"Ajouter"</Bouton>
            </div>
        </details>
    }
}

// ---------------------------------------------------------------------------------------------
// Identité et mentions
// ---------------------------------------------------------------------------------------------

#[component]
pub fn ModifierIdentite(
    agent: Uuid,
    identite: IdentiteAgentDto,
    mineur: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let nom = RwSignal::new(identite.nom);
    let prenom = RwSignal::new(identite.prenom.unwrap_or_default());
    let civilite = RwSignal::new(identite.civilite.unwrap_or_default());
    let email = RwSignal::new(identite.email.unwrap_or_default());
    let est_mineur = RwSignal::new(mineur);
    let enregistrer = Callback::new(move |_| {
        let b = ModifierIdentiteBody {
            nom: nom.get_untracked(),
            prenom: sans_vide(prenom),
            civilite: sans_vide(civilite),
            email: sans_vide(email),
            // La fiche ne montre ni téléphone ni adresse : ils gardent leur valeur.
            coordonnees_inchangees: true,
            ..Default::default()
        };
        let nouveau_mineur = est_mineur.get_untracked();
        ecriture.lancer(async move {
            let c = session::client();
            c.modifier_identite_agent(agent, &b).await?;
            if nouveau_mineur != mineur {
                c.fiche_agent_ecrire(
                    agent,
                    "mineur",
                    json!({ "personnel_mineur": nouveau_mineur }),
                )
                .await?;
            }
            Ok("Identité enregistrée.".to_string())
        });
    });
    view! {
        <details class="anp-gestes">
            <summary>"Corriger l'identité"</summary>
            <div class="anp-recherche">
                <Selection id="anp-id-civilite" libelle="Civilité" valeur=civilite options=options_civilite()/>
                <ChampTexte id="anp-id-nom" libelle="Nom" valeur=nom requis=true/>
                <ChampTexte id="anp-id-prenom" libelle="Prénom" valeur=prenom/>
                <ChampTexte id="anp-id-email" libelle="Adresse e-mail" valeur=email genre="email" aide="Adresse de contact, sans effet sur l'adresse de connexion."/>
                <Case id="anp-id-mineur" libelle="Cette personne est mineure" coche=est_mineur/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=enregistrer>"Enregistrer"</Bouton>
            </div>
        </details>
    }
}

/// Identité restreinte (agent menacé, PRS-11) : la direction seule.
#[component]
pub fn IdentiteRestreinte(agent: Uuid, restreinte: bool, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new("menace".to_string());
    let basculer = Callback::new(move |_| {
        let motif = (!restreinte).then(|| motif.get_untracked());
        ecriture.lancer(async move {
            session::client()
                .fiche_agent_ecrire(
                    agent,
                    "identite-restreinte",
                    json!({ "restreinte": !restreinte, "motif": motif }),
                )
                .await?;
            Ok("Affichage du nom mis à jour.".to_string())
        });
    });
    view! {
        <details class="anp-gestes">
            <summary>"Protéger le nom de cette personne"</summary>
            <p class="texte-attenue">
                "Les familles et les élèves ne voient plus que la civilité et l'initiale, partout dans l'ENT."
            </p>
            <div class="anp-recherche">
                <Show when=move || !restreinte>
                    <Selection id="anp-ir-motif" libelle="Raison" valeur=motif options=options_motifs_restreinte()/>
                </Show>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=basculer>
                    {match restreinte { true => "Afficher de nouveau le nom", false => "Protéger le nom" }}
                </Bouton>
            </div>
        </details>
    }
}

// ---------------------------------------------------------------------------------------------
// Fonctions, disciplines, qualifications
// ---------------------------------------------------------------------------------------------

#[component]
pub fn AjouterALaFiche(fiche: FicheAgentDto, ecriture: Ecriture) -> impl IntoView {
    let agent = fiche.agent_id;
    let sans_fonction = fiche.fonctions.is_empty();
    let sans_discipline = fiche.disciplines.is_empty();
    let catalogue = LocalResource::new(|| async {
        let c = session::client();
        let mut fonctions = vec![(String::new(), "Choisir une fonction".to_string())];
        fonctions.extend(
            c.fonctions_catalogue()
                .await
                .unwrap_or_default()
                .into_iter()
                .map(|f| (f.code, f.libelle)),
        );
        let mut matieres = vec![(String::new(), "Choisir une matière".to_string())];
        matieres.extend(
            c.matieres_structure(false)
                .await
                .unwrap_or_default()
                .into_iter()
                .map(|m| (m.id.to_string(), m.libelle)),
        );
        (fonctions, matieres)
    });
    let fonction = RwSignal::new(String::new());
    let matiere = RwSignal::new(String::new());
    let qualification = RwSignal::new("secourisme".to_string());
    let precision = RwSignal::new(String::new());
    let valable = RwSignal::new(String::new());
    let ajouter_fonction = Callback::new(move |_| {
        ecriture.lancer(async move {
            let fonction_code = sans_vide(fonction)
                .ok_or_else(|| ApiError::Invalide("choisissez une fonction".into()))?;
            let corps = AgentFonctionBody {
                fonction_code,
                principale: sans_fonction,
                du: None,
                au: None,
            };
            session::client()
                .ajouter_fonction_agent(agent, &corps)
                .await?;
            Ok("Fonction ajoutée.".to_string())
        });
    });
    let ajouter_discipline = Callback::new(move |_| {
        ecriture.lancer(async move {
            let m = sans_vide(matiere)
                .ok_or_else(|| ApiError::Invalide("choisissez une matière".into()))?;
            session::client()
                .fiche_agent_ecrire(
                    agent,
                    "disciplines",
                    json!({ "matiere_id": m, "principale": sans_discipline }),
                )
                .await?;
            Ok("Discipline ajoutée.".to_string())
        });
    });
    let ajouter_qualification = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client()
                .fiche_agent_ecrire(
                    agent,
                    "qualifications",
                    json!({
                        "code": qualification.get_untracked(),
                        "precision": sans_vide(precision),
                        "valable_jusqu_au": lire_date(&valable.get_untracked()),
                    }),
                )
                .await?;
            Ok("Qualification ajoutée.".to_string())
        });
    });
    view! {
        <details class="anp-gestes">
            <summary>"Ajouter une fonction, une discipline ou une qualification"</summary>
            {move || catalogue.get().map(|(fonctions, matieres)| view! {
                <div class="anp-recherche">
                    <Selection id="anp-aj-fonction" libelle="Fonction" valeur=fonction options=fonctions/>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=ajouter_fonction>"Ajouter la fonction"</Bouton>
                </div>
                <div class="anp-recherche">
                    <Selection id="anp-aj-matiere" libelle="Discipline" valeur=matiere options=matieres/>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=ajouter_discipline>"Ajouter la discipline"</Bouton>
                </div>
            })}
            <div class="anp-recherche">
                <Selection id="anp-aj-qualif" libelle="Qualification" valeur=qualification options=options_qualifications()/>
                <ChampTexte id="anp-aj-precision" libelle="Précision" valeur=precision/>
                <ChampTexte id="anp-aj-valable" libelle="Valable jusqu'au" valeur=valable genre="date"/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=ajouter_qualification>"Ajouter la qualification"</Bouton>
            </div>
        </details>
    }
}

/// Bouton « Terminer aujourd'hui » d'une fonction ou d'une discipline (`element` : `fonctions-agent`, `disciplines-agent`).
#[component]
pub fn TerminerLigne(
    element: &'static str,
    id: Uuid,
    libelle: String,
    ecriture: Ecriture,
) -> impl IntoView {
    view! {
        <Bouton
            variante=Variante::Discret
            libelle_accessible=format!("Terminer aujourd'hui : {libelle}")
            en_cours=ecriture.en_cours
            on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    session::client()
                        .ligne_agent_terminer(element, id, crate::noyau::temps::aujourdhui())
                        .await?;
                    Ok("Ligne terminée.".to_string())
                });
            })
        >
            "Terminer"
        </Bouton>
    }
}

/// Identifiants externes de l'agent : l'identifiant STS est celui qu'attend l'import pour rattacher ses services.
#[component]
pub fn Identifiants(
    agent: Uuid,
    identifiants: Vec<IdentifiantAgentDto>,
    gere: Memo<bool>,
    ecriture: Ecriture,
) -> impl IntoView {
    let systeme = RwSignal::new("sts".to_string());
    let valeur = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ajouter = Callback::new(move |_| {
        erreur.set(None);
        let b = match saisie_identifiant(&systeme.get_untracked(), &valeur.get_untracked()) {
            Ok(b) => b,
            Err(m) => return erreur.set(Some(m)),
        };
        ecriture.lancer(async move {
            session::client()
                .ajouter_identifiant_agent(agent, &b)
                .await?;
            valeur.set(String::new());
            Ok("Identifiant ajouté.".to_string())
        });
    });
    view! {
        <section class="anp-section" aria-labelledby="anp-identifiants">
            <h2 id="anp-identifiants" class="vs-section-titre">"Identifiants"</h2>
            <ul class="anp-liste">
                {identifiants.iter().map(|i| {
                    let (id, ouvert) = (i.id, i.au.is_none());
                    let nom = libelle_systeme(&i.systeme);
                    let lu = format!("Clore l'identifiant {nom} {}", i.valeur);
                    view! {
                        <li class="anp-ligne">
                            <strong>{nom}</strong>
                            <span>{i.valeur.clone()}</span>
                            <span class="texte-attenue">{periode(i.du, i.au)}</span>
                            {move || (gere.get() && ouvert).then(|| view! {
                                <Bouton variante=Variante::Discret libelle_accessible=lu.clone() en_cours=ecriture.en_cours
                                    on_click=Callback::new(move |_| ecriture.lancer(async move {
                                        session::client().clore_identifiant_agent(id).await?;
                                        Ok("Identifiant clos.".to_string())
                                    }))>"Clore"</Bouton>
                            })}
                        </li>
                    }
                }).collect_view()}
            </ul>
            {move || gere.get().then(|| view! {
                <details class="anp-geste">
                    <summary>"Ajouter un identifiant"</summary>
                    {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                    <div class="anp-formulaire">
                        <Selection id="anp-id-systeme" libelle="Système" valeur=systeme
                            options={SYSTEMES_IDENTIFIANT.iter().map(|c| (c.to_string(), libelle_systeme(c).to_string())).collect::<Vec<_>>()}/>
                        <ChampTexte id="anp-id-valeur" libelle="Identifiant" valeur=valeur autocomplete="off"/>
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=ajouter>"Ajouter l'identifiant"</Bouton>
                    </div>
                </details>
            })}
        </section>
    }
}
