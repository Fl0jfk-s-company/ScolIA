//! Gestes d'argent d'un voyage qui n'avaient pas d'écran (socle 42, V2a) : échéancier accordé, frais réels, annulation
//! collective des avoirs, contournement par une seconde personne, export comptable et accès nominatif. Le serveur
//! décide de tout ; chaque écriture d'argent demande une confirmation, et un second envoi n'écrit rien de plus.

use ent_web_api::{ApiError, ContournementVoyage, FraisReelVoyage, LignePaiementVoyage};
use ent_web_ui::{
    Alerte, Bouton, ChampTexte, Confirmation, Niveau, Selection, Squelette, Taille, Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use super::argent::{
    euros, lire_part, montant_renseigne, nom_de, options_parts, sans_doublon, Noms,
};
use crate::noyau::ecriture::{message_echec, Ecriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub(crate) const NATURES_FRAIS: [(&str, &str); 4] = [
    ("billet_nominatif", "Billet nominatif"),
    ("penalite_prestataire", "Pénalité d'un prestataire"),
    (
        "hebergement_non_remboursable",
        "Hébergement non remboursable",
    ),
    ("autre", "Autre"),
];

pub(crate) const ACTIONS_CONTOURNEMENT: [(&str, &str); 4] = [
    ("acompte_creer", "Prévoir un acompte"),
    ("acompte_payer", "Constater le paiement d'un acompte"),
    ("acompte_annuler", "Annuler un acompte"),
    ("annulation_collective", "Annulation collective des avoirs"),
];

fn libelle_de(table: &[(&str, &str)], code: &str) -> String {
    table
        .iter()
        .find(|x| x.0 == code)
        .map_or_else(|| "Autre".to_string(), |x| x.1.to_string())
}

fn options_de(table: &[(&str, &str)]) -> Vec<(String, String)> {
    table
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect()
}

pub(crate) fn libelle_statut_contournement(code: &str) -> &'static str {
    match code {
        "en_attente" => "En attente d'une seconde personne",
        "autorise" => "Autorisé, à utiliser",
        "refuse" => "Refusé",
        "utilise" => "Utilisé",
        "revoque" => "Révoqué",
        _ => "Expiré",
    }
}

/// L'autorisation utilisable pour ce geste (même action, même acompte, même prestataire pour une création).
pub(crate) fn autorisation(
    liste: &[ContournementVoyage],
    action: &str,
    cible: Option<Uuid>,
    prestataire: Option<Uuid>,
) -> Option<Uuid> {
    liste
        .iter()
        .find(|c| {
            c.statut == "autorise"
                && c.demande_par_moi
                && c.action == action
                && c.cible_id == cible
                && (action != "acompte_creer" || c.prestataire_id == prestataire)
        })
        .map(|c| c.id)
}

/// Échéancier accordé à un payeur.
#[component]
pub fn PanneauPlan(
    id: Uuid,
    lignes: Vec<LignePaiementVoyage>,
    ecriture: Ecriture,
) -> impl IntoView {
    let part = RwSignal::new(String::new());
    let nb = RwSignal::new("3".to_string());
    let motif = RwSignal::new(String::new());
    let confirmer = RwSignal::new(false);
    let choix = options_parts(&lignes);
    let preparer = move |_| {
        let n = nb.get_untracked().trim().parse::<i32>().unwrap_or(0);
        if lire_part(&part.get_untracked()).is_none() {
            ecriture
                .erreur
                .set(Some("Choisissez l'enfant et le payeur.".into()));
        } else if !(1..=12).contains(&n) {
            ecriture
                .erreur
                .set(Some("Indiquez un nombre d'échéances entre 1 et 12.".into()));
        } else if n > 3 && motif.get_untracked().trim().is_empty() {
            ecriture.erreur.set(Some(
                "Au-delà de trois fois, le motif est obligatoire.".into(),
            ));
        } else {
            confirmer.set(true);
        }
    };
    let accorder = move |_| {
        let Some((p, c)) = lire_part(&part.get_untracked()) else {
            return;
        };
        let Ok(n) = nb.get_untracked().trim().parse::<i32>() else {
            return;
        };
        let m = Some(motif.get_untracked().trim().to_string()).filter(|m| !m.is_empty());
        ecriture.lancer(async move {
            session::client()
                .voyage_argent_accorder_plan(id, p, c, n, m)
                .await?;
            Ok("Échéancier accordé.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Accorder un échéancier"</summary>
            <Selection id="voy-plan-part" libelle="Enfant et payeur" valeur=part options=choix requis=true/>
            <ChampTexte id="voy-plan-nb" libelle="Nombre d'échéances" valeur=nb inputmode="numeric" requis=true/>
            <ChampTexte id="voy-plan-motif" libelle="Motif (obligatoire au-delà de trois fois)" valeur=motif/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(preparer)>"Accorder"</Bouton>
            <Confirmation ouvert=confirmer id="voy-plan-confirm" titre="Accorder cet échéancier ?"
                message="Il remplace l'échéancier précédent de ce payeur, s'il y en avait un."
                libelle_confirmer="Accorder" on_confirmer=Callback::new(accorder)/>
        </details>
    }
}

/// Frais réels retenus à un participant (billet nominatif, pénalité…).
#[component]
pub fn PanneauFrais(
    id: Uuid,
    noms: StoredValue<Noms>,
    version: RwSignal<u32>,
    ecriture: Ecriture,
) -> impl IntoView {
    let liste = LocalResource::new(move || {
        version.get();
        async move { session::client().voyage_argent_frais(id).await }
    });
    // Les frais ne se retiennent qu'à un élève parti : il n'a plus de part, la liste vient des participants.
    let partis = LocalResource::new(move || {
        version.get();
        async move {
            session::client().voyage_participants(id).await.map(|v| {
                v.into_iter()
                    .filter(|p| p.etat == "desiste" || p.etat == "retire")
                    .collect::<Vec<_>>()
            })
        }
    });
    let participant = RwSignal::new(String::new());
    let nature = RwSignal::new(NATURES_FRAIS[0].0.to_string());
    let libelle = RwSignal::new(String::new());
    let montant = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let confirmer = RwSignal::new(false);
    let a_annuler = RwSignal::new(None::<Uuid>);
    let confirmer_annulation = RwSignal::new(false);
    let preparer = move |_| {
        if participant.get_untracked().is_empty()
            || libelle.get_untracked().trim().is_empty()
            || !montant_renseigne(&montant.get_untracked())
        {
            ecriture.erreur.set(Some(
                "L'élève, le libellé et le montant sont obligatoires.".into(),
            ));
        } else {
            confirmer.set(true);
        }
    };
    let saisir = move |_| {
        let Ok(p) = participant.get_untracked().parse::<Uuid>() else {
            return;
        };
        let (na, li, mt) = (
            nature.get_untracked(),
            libelle.get_untracked(),
            montant.get_untracked(),
        );
        ecriture.lancer(async move {
            sans_doublon(
                session::client()
                    .voyage_argent_saisir_frais(id, p, &na, &li, &mt)
                    .await,
                version,
            )?;
            Ok("Frais enregistrés.".to_string())
        });
    };
    let annuler = move |_| {
        let Some(f) = a_annuler.get_untracked() else {
            return;
        };
        let m = motif.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .voyage_argent_annuler_frais(id, f, &m)
                .await?;
            Ok("Frais annulés.".to_string())
        });
    };
    view! {
        <h3 class="vs-section-titre">"Frais réels retenus"</h3>
        {move || match liste.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement des frais…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_) | ApiError::Introuvable(_))) => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(v)) => {
                let annules: Vec<Uuid> = v.iter().filter_map(|f| f.annule_id).collect();
                let actifs: Vec<FraisReelVoyage> = v.into_iter().filter(|f| f.annule_id.is_none()).collect();
                if actifs.is_empty() {
                    return view! { <p class="voy-note">"Aucun frais retenu."</p> }.into_any();
                }
                view! {
                    <ChampTexte id="voy-frais-motif" libelle="Motif d'une annulation (obligatoire)" valeur=motif/>
                    <ul class="voy-liste">
                        {actifs.into_iter().map(|f| {
                            let fid = f.id;
                            let annule = annules.contains(&fid);
                            let nom = partis.get_untracked().and_then(Result::ok)
                                .and_then(|l| l.into_iter().find(|p| p.id == f.participant_id))
                                .map_or_else(|| nom_de(&noms.get_value(), f.participant_id), |p| format!("{} {}", p.prenom, p.nom));
                            let texte = format!("{} · {} · {} · {}", nom,
                                libelle_de(&NATURES_FRAIS, &f.nature), f.libelle, euros(f.montant_centimes));
                            view! {
                                <li class="voy-carte">
                                    <span>{texte}{annule.then_some(" · annulé")}</span>
                                    {(!annule).then(|| view! {
                                        <Bouton variante=Variante::Discret taille=Taille::Compacte en_cours=ecriture.en_cours
                                            libelle_accessible=format!("Annuler les frais {}", f.libelle)
                                            on_click=Callback::new(move |_| {
                                                if motif.get_untracked().trim().is_empty() {
                                                    ecriture.erreur.set(Some("Indiquez le motif de l'annulation.".into()));
                                                    return;
                                                }
                                                a_annuler.set(Some(fid));
                                                confirmer_annulation.set(true);
                                            })>"Annuler"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any()
            }
        }}
        <details>
            <summary>"Retenir des frais"</summary>
            <p class="voy-note">"Réservé à un élève désisté ou retiré du voyage."</p>
            {move || match partis.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des élèves partis…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| partis.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="voy-note">"Aucun élève désisté ou retiré pour l'instant."</p> }.into_any(),
                Some(Ok(l)) => {
                    let choix: Vec<(String, String)> = std::iter::once((String::new(), "Choisir…".to_string()))
                        .chain(l.into_iter().map(|p| (p.id.to_string(), format!("{} {}", p.prenom, p.nom))))
                        .collect();
                    view! { <Selection id="voy-frais-eleve" libelle="Élève" valeur=participant options=choix requis=true/> }.into_any()
                }
            }}
            <Selection id="voy-frais-nature" libelle="Nature" valeur=nature options=options_de(&NATURES_FRAIS)/>
            <ChampTexte id="voy-frais-libelle" libelle="Libellé" valeur=libelle requis=true/>
            <ChampTexte id="voy-frais-montant" libelle="Montant en euros" valeur=montant inputmode="decimal" requis=true/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(preparer)>"Enregistrer les frais"</Bouton>
        </details>
        <Confirmation ouvert=confirmer id="voy-frais-confirm" titre="Retenir ces frais à la famille ?"
            message="Ils modifient ce que la famille doit ou ce qui lui sera remboursé."
            libelle_confirmer="Retenir les frais" on_confirmer=Callback::new(saisir)/>
        <Confirmation ouvert=confirmer_annulation id="voy-frais-annuler" titre="Annuler ces frais ?"
            message="L'annulation est tracée avec son motif." libelle_confirmer="Annuler les frais" danger=true
            on_confirmer=Callback::new(annuler)/>
    }
}

/// Seconde personne (règle « sortie entière ») : demander, autoriser ou refuser, utiliser. Et l'annulation collective.
#[component]
pub fn PanneauContournements(
    id: Uuid,
    version: RwSignal<u32>,
    /// Rempli ici, lu par les acomptes : l'autorisation s'emploie au moment du geste.
    autorisations: RwSignal<Vec<ContournementVoyage>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let liste = LocalResource::new(move || {
        version.get();
        async move { session::client().voyage_argent_contournements(id).await }
    });
    Effect::new(move |_| {
        if let Some(Ok(v)) = liste.get() {
            autorisations.set(v);
        }
    });
    let acomptes = LocalResource::new(move || {
        version.get();
        async move { session::client().voyage_argent_acomptes(id).await }
    });
    let prestataires = LocalResource::new(|| async { session::client().prestataires().await });
    let action = RwSignal::new(ACTIONS_CONTOURNEMENT[3].0.to_string());
    let acompte = RwSignal::new(String::new());
    let presta = RwSignal::new(String::new());
    let montant = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let refus = RwSignal::new(String::new());
    let a_autoriser = RwSignal::new(None::<Uuid>);
    let confirmer = RwSignal::new(false);
    let confirmer_collective = RwSignal::new(false);
    let demander = move |_| {
        let a = action.get_untracked();
        let m = motif.get_untracked();
        if m.trim().is_empty() {
            ecriture.erreur.set(Some(
                "Indiquez pourquoi une seconde personne doit autoriser.".into(),
            ));
            return;
        }
        let (mut cible, mut prestataire, mut plafond) = (None, None, None);
        if a == "acompte_payer" || a == "acompte_annuler" {
            let choisi = acompte.get_untracked().parse::<Uuid>().ok().and_then(|i| {
                acomptes
                    .get_untracked()
                    .and_then(Result::ok)
                    .and_then(|v| v.into_iter().find(|x| x.id == i))
            });
            let Some(x) = choisi else {
                ecriture.erreur.set(Some("Choisissez l'acompte.".into()));
                return;
            };
            cible = Some(x.id);
            if a == "acompte_payer" {
                prestataire = x.prestataire_id;
                plafond = Some(format!(
                    "{},{:02}",
                    x.montant_centimes / 100,
                    x.montant_centimes % 100
                ));
            }
        }
        if a == "acompte_creer" {
            prestataire = presta.get_untracked().parse::<Uuid>().ok();
            plafond = Some(montant.get_untracked()).filter(|t| montant_renseigne(t));
            if prestataire.is_none() || plafond.is_none() {
                ecriture.erreur.set(Some(
                    "Choisissez le prestataire et le montant maximum.".into(),
                ));
                return;
            }
        }
        ecriture.lancer(async move {
            session::client()
                .voyage_argent_demander_contournement(id, &a, &m, cible, plafond, prestataire)
                .await?;
            Ok("Demande envoyée à une seconde personne.".to_string())
        });
    };
    let autoriser = move |_| {
        let Some(c) = a_autoriser.get_untracked() else {
            return;
        };
        ecriture.lancer(async move {
            session::client()
                .voyage_argent_decider_contournement(id, c, true, None)
                .await?;
            Ok("Autorisation donnée.".to_string())
        });
    };
    let collective = move |_| {
        let cid = autorisation(
            &autorisations.get_untracked(),
            "annulation_collective",
            None,
            None,
        );
        ecriture.lancer(async move {
            let r = session::client()
                .voyage_argent_avoirs_collectifs(id, cid)
                .await?;
            Ok(if r.ajoutes == 0 {
                "Aucun nouvel avoir : ils sont déjà proposés.".to_string()
            } else {
                format!("{} avoir(s) proposé(s), à décider ci-dessus.", r.ajoutes)
            })
        });
    };
    view! {
        <h3 class="vs-section-titre">"Annulation collective des avoirs"</h3>
        <p class="voy-note">"Quand le voyage est annulé : propose en une fois les avoirs de tous les versements."</p>
        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
            on_click=Callback::new(move |_| confirmer_collective.set(true))>"Proposer les avoirs de tout le voyage"</Bouton>
        <Confirmation ouvert=confirmer_collective id="voy-collectif" titre="Proposer les avoirs de tout le voyage ?"
            message="Chaque avoir reste à décider, un par un." libelle_confirmer="Proposer" on_confirmer=Callback::new(collective)/>

        <h3 class="vs-section-titre">"Seconde personne"</h3>
        <p class="voy-note">"Si vous êtes lié à un participant de ce voyage, certains gestes demandent l'accord d'une autre personne."</p>
        {move || match liste.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement des demandes…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_) | ApiError::Introuvable(_))) => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(v)) if v.is_empty() => view! { <p class="voy-note">"Aucune demande."</p> }.into_any(),
            Some(Ok(v)) => view! {
                <ChampTexte id="voy-cont-refus" libelle="Motif d'un refus (obligatoire)" valeur=refus/>
                <ul class="voy-liste">
                    {v.into_iter().map(|c| {
                        let cid = c.id;
                        let attente = c.statut == "en_attente";
                        let revocable = c.statut == "autorise" && !c.demande_par_moi;
                        view! {
                            <li class="voy-carte">
                                <span>{format!("{} · « {} » · {}{}", libelle_de(&ACTIONS_CONTOURNEMENT, &c.action), c.motif,
                                    libelle_statut_contournement(&c.statut),
                                    if c.demande_par_moi { " · votre demande" } else { "" })}
                                    {c.montant_max_centimes.map(|m| format!(" · au plus {}", euros(m)))}</span>
                                {(attente && !c.demande_par_moi).then(|| view! {
                                    <Bouton variante=Variante::Primaire taille=Taille::Compacte en_cours=ecriture.en_cours
                                        on_click=Callback::new(move |_| { a_autoriser.set(Some(cid)); confirmer.set(true); })>"Autoriser"</Bouton>
                                    <Bouton variante=Variante::Discret taille=Taille::Compacte en_cours=ecriture.en_cours
                                        on_click=Callback::new(move |_| {
                                            let m = refus.get_untracked();
                                            if m.trim().is_empty() {
                                                ecriture.erreur.set(Some("Indiquez le motif du refus.".into()));
                                                return;
                                            }
                                            ecriture.lancer(async move {
                                                session::client().voyage_argent_decider_contournement(id, cid, false, Some(m)).await?;
                                                Ok("Demande refusée.".to_string())
                                            });
                                        })>"Refuser"</Bouton>
                                })}
                                {revocable.then(|| view! {
                                    <Bouton variante=Variante::Discret taille=Taille::Compacte en_cours=ecriture.en_cours
                                        on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().voyage_argent_revoquer_contournement(id, cid).await?;
                                                Ok("Autorisation révoquée.".to_string())
                                            });
                                        })>"Révoquer mon autorisation"</Bouton>
                                })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
        <Confirmation ouvert=confirmer id="voy-cont-confirm" titre="Autoriser ce geste ?"
            message="Vous engagez votre responsabilité en seconde personne ; l'autorisation sert une fois."
            libelle_confirmer="Autoriser" on_confirmer=Callback::new(autoriser)/>
        <details>
            <summary>"Demander l'accord d'une seconde personne"</summary>
            <Selection id="voy-cont-action" libelle="Geste" valeur=action options=options_de(&ACTIONS_CONTOURNEMENT)/>
            {move || {
                let a = action.get();
                (a == "acompte_payer" || a == "acompte_annuler").then(|| {
                    let choix: Vec<(String, String)> = std::iter::once((String::new(), "Choisir…".to_string()))
                        .chain(acomptes.get().and_then(Result::ok).unwrap_or_default().into_iter()
                            .filter(|x| x.statut != "paye" && x.statut != "annule")
                            .map(|x| (x.id.to_string(), format!("{} · {}", x.libelle, euros(x.montant_centimes)))))
                        .collect();
                    view! { <Selection id="voy-cont-acompte" libelle="Acompte" valeur=acompte options=choix/> }
                })
            }}
            {move || (action.get() == "acompte_creer").then(|| {
                let choix: Vec<(String, String)> = std::iter::once((String::new(), "Choisir…".to_string()))
                    .chain(prestataires.get().and_then(Result::ok).unwrap_or_default().into_iter()
                        .filter(|x| x.actif).map(|x| (x.id.to_string(), x.raison_sociale)))
                    .collect();
                view! {
                    <Selection id="voy-cont-presta" libelle="Prestataire" valeur=presta options=choix/>
                    <ChampTexte id="voy-cont-montant" libelle="Montant maximum en euros" valeur=montant inputmode="decimal"/>
                }
            })}
            <ChampTexte id="voy-cont-motif" libelle="Pourquoi" valeur=motif requis=true/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(demander)>"Envoyer la demande"</Bouton>
        </details>
    }
}

/// Export comptable du suivi : un fichier à durée de vie courte, consultation journalisée.
#[component]
pub fn PanneauExport(id: Uuid) -> impl IntoView {
    // Pas d'`Ecriture` : elle relit le panneau entier, et le lien obtenu disparaîtrait avec lui.
    let lien = RwSignal::new(None::<(String, usize)>);
    let en_cours = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    view! {
        <h3 class="vs-section-titre">"Export comptable"</h3>
        <Bouton variante=Variante::Secondaire en_cours=en_cours on_click=Callback::new(move |_| {
            if en_cours.get_untracked() {
                return;
            }
            en_cours.set(true);
            erreur.set(None);
            spawn_local(async move {
                match session::client().voyage_argent_exporter(id).await {
                    Ok(r) => lien.set(Some((r.lien, r.nb_lignes))),
                    Err(e) => erreur.set(Some(message_echec(e))),
                }
                en_cours.set(false);
            });
        })>"Préparer le fichier (CSV)"</Bouton>
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        {move || lien.get().map(|(url, n)| view! {
            <p><a href=session::client().adresse_signee(&url) download rel="external">{format!("Télécharger le fichier ({n} ligne(s))")}</a></p>
        })}
    }
}

/// Accès de l'organisateur aux noms des familles, ouvert et fermé par qui autorise les voyages.
#[component]
pub fn PanneauNominatif(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    view! {
        <details>
            <summary>"Accès nominatif de l'organisateur"</summary>
            <p class="voy-note">"Par défaut, l'organisateur ne voit que des nombres. L'ouverture est motivée et journalisée."</p>
            <ChampTexte id="voy-nominatif-motif" libelle="Motif de l'ouverture" valeur=motif/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let m = motif.get_untracked();
                if m.trim().is_empty() {
                    ecriture.erreur.set(Some("Indiquez le motif.".into()));
                    return;
                }
                ecriture.lancer(async move {
                    session::client().voyage_argent_ouvrir_nominatif(id, &m).await?;
                    Ok("L'organisateur voit les noms.".to_string())
                });
            })>"Ouvrir l'accès"</Bouton>
            <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    session::client().voyage_argent_fermer_nominatif(id).await?;
                    Ok("Accès fermé.".to_string())
                });
            })>"Fermer l'accès"</Bouton>
        </details>
    }
}
