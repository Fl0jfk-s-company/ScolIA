//! Réunions (socle 19, lot AG7) : mes réunions et mes suites à faire, ordre du jour, convocation avec
//! confirmation, feuille de présence, compte rendu et suites. Aucune règle métier ici : le serveur
//! décide de ce que chacun voit et peut faire.

use chrono::NaiveDate;
use ent_types::agenda::NouvelEvenement;
use ent_types::agenda_reunion::*;
use ent_web_ui::{
    Badge, Bouton, Case, ChampTexte, Dialogue, EnTetePage, EtatVide, Selection, Squelette, Taille,
    TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::reunions_complements::{FeuilleEmargement, ReglagesDelais};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Annuaire du personnel : (compte, nom).
type Annuaire = Vec<(Uuid, String)>;

fn libelle(liste: &[(&str, &str)], code: &str) -> String {
    liste
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| l.to_string())
        .unwrap_or_else(|| code.to_string())
}

fn libelle_etat(code: &str) -> &'static str {
    match code {
        "convoquee" => "Convoquée",
        "compte_rendu" => "Compte rendu diffusé",
        "annulee" => "Annulée",
        _ => "En préparation",
    }
}

fn options(liste: &[(&str, &str)]) -> Vec<(String, String)> {
    liste
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

fn options_personnes(annuaire: &[(Uuid, String)], vide: &str) -> Vec<(String, String)> {
    let mut o = vec![(String::new(), vide.to_string())];
    o.extend(annuaire.iter().map(|(u, n)| (u.to_string(), n.clone())));
    o
}

/// Un point par ligne ; `[vote]`, `[débat]` ou `[information]` en tête donne la nature (information
/// par défaut).
fn composer_points(texte: &str, avant: &[PointVue]) -> Vec<SaisiePoint> {
    texte
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| {
            let (nature, reste) = if let Some(r) = l.strip_prefix("[vote]") {
                ("vote", r)
            } else if let Some(r) = l.strip_prefix("[débat]") {
                ("debat", r)
            } else if let Some(r) = l.strip_prefix("[information]") {
                ("information", r)
            } else {
                ("information", l)
            };
            // Rapporteur et durée ne se saisissent pas ici : un point gardé garde les siens.
            let garde = avant.iter().find(|p| p.intitule == reste.trim());
            SaisiePoint {
                intitule: reste.trim().to_string(),
                nature: nature.to_string(),
                rapporteur_user_id: garde.and_then(|p| p.rapporteur_user_id),
                duree_min: garde.and_then(|p| p.duree_min),
            }
        })
        .collect()
}

fn texte_points(points: &[PointVue]) -> String {
    points
        .iter()
        .map(|p| match p.nature.as_str() {
            "vote" => format!("[vote] {}", p.intitule),
            "debat" => format!("[débat] {}", p.intitule),
            _ => p.intitule.clone(),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[component]
pub fn PageReunions() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().reunions().await });
    let choisie = RwSignal::new(None::<Uuid>);
    let nouvelle_ouverte = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let recharger = Callback::new(move |_| liste.refetch());
    let moteur = use_droits_moteur();
    view! {
        <Title text="Réunions"/>
        <EnTetePage
            surtitre="Agenda".to_string()
            titre="Réunions".to_string()
            sous_titre="Ordre du jour, convocation, présence, compte rendu et suites.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || moteur.get().a("agenda.semaine.gerer").then(|| view! { <ReglagesDelais/> })}
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des réunions…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
            }
            .into_any(),
            Some(Ok(l)) => {
                let peut_creer = l.peut_creer;
                view! {
                    {peut_creer.then(|| view! {
                        <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| nouvelle_ouverte.set(true))>
                            "Nouvelle réunion"
                        </Bouton>
                    })}
                    {(!l.mes_suites.is_empty()).then(|| view! {
                        <section aria-labelledby="reu-mes-suites">
                            <h2 id="reu-mes-suites">"Mes suites à faire"</h2>
                            <ul>
                                {l.mes_suites
                                    .into_iter()
                                    .map(|s| view! { <LigneSuite s=s ecriture=ecriture/> })
                                    .collect_view()}
                            </ul>
                        </section>
                    })}
                    {if l.reunions.is_empty() {
                        view! { <EtatVide titre="Aucune réunion"/> }.into_any()
                    } else {
                        view! {
                            <ul class="agd-elements">
                                {l.reunions
                                    .into_iter()
                                    .map(|r| {
                                        let id = r.id;
                                        let quand = match r.heure_debut {
                                            Some(h) => format!(
                                                "{} · {}",
                                                crate::noyau::temps::date_longue(r.jour),
                                                h.format("%H:%M")
                                            ),
                                            None => crate::noyau::temps::date_longue(r.jour),
                                        };
                                        view! {
                                            <li class="agd-element">
                                                <button
                                                    type="button"
                                                    class="agd-element__ouvrir"
                                                    on:click=move |_| choisie.set(Some(id))
                                                >
                                                    <span class="agd-element__heure">{quand}</span>
                                                    <span class="agd-element__titre">{r.titre.clone()}</span>
                                                    <span class="agd-element__badges">
                                                        <Badge libelle=libelle(TYPES_REUNION, &r.type_reunion)/>
                                                        <Badge libelle=libelle_etat(&r.etat) ton=TonEtat::Info/>
                                                    </span>
                                                </button>
                                            </li>
                                        }
                                    })
                                    .collect_view()}
                            </ul>
                        }
                        .into_any()
                    }}
                }
                .into_any()
            }
        }}
        {move || choisie.get().map(|id| view! { <DetailReunion id=id recharger=recharger/> })}
        <Dialogue ouvert=nouvelle_ouverte titre="Nouvelle réunion" id="reu-nouvelle">
            <FormulaireReunion ouvert=nouvelle_ouverte choisie=choisie recharger=recharger/>
        </Dialogue>
    }
}

#[component]
fn LigneSuite(s: SuiteVue, ecriture: Ecriture) -> impl IntoView {
    let id = s.id;
    let faite = s.faite;
    let detail = [
        s.responsable_nom.clone(),
        s.echeance
            .map(|d| format!("pour le {}", d.format("%d/%m/%Y"))),
        Some(s.titre_reunion.clone()),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ");
    view! {
        <li>
            <span>{s.texte.clone()}</span>
            <span class="texte-attenue">{format!(" — {detail} ")}</span>
            {faite.then(|| view! { <Badge libelle="Faite" ton=TonEtat::Info/> })}
            {s.je_peux_cocher.then(|| view! {
                <Bouton
                    variante=Variante::Discret
                    taille=Taille::Compacte
                    en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().reunion_suite_marquer(id, !faite).await?;
                            Ok("Suite mise à jour.".to_string())
                        });
                    })
                >
                    {if faite { "Rouvrir" } else { "C'est fait" }}
                </Bouton>
            })}
        </li>
    }
}

#[component]
fn FormulaireReunion(
    ouvert: RwSignal<bool>,
    choisie: RwSignal<Option<Uuid>>,
    recharger: Callback<()>,
) -> impl IntoView {
    let type_reunion = RwSignal::new("equipe".to_string());
    let titre = RwSignal::new(String::new());
    let jour = RwSignal::new(String::new());
    let h_debut = RwSignal::new("17:00".to_string());
    let h_fin = RwSignal::new("18:00".to_string());
    let lieu = RwSignal::new(String::new());
    let secretaire = RwSignal::new(String::new());
    let invites = StoredValue::new(Vec::<(Uuid, RwSignal<bool>)>::new());
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(recharger);
    let annuaire = LocalResource::new(|| async { session::client().collegues_annuaire().await });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <form on:submit=move |ev| {
            ev.prevent_default();
            let (Ok(j), Ok(hd), Ok(hf)) = (
                NaiveDate::parse_from_str(&jour.get_untracked(), "%Y-%m-%d"),
                chrono::NaiveTime::parse_from_str(&h_debut.get_untracked(), "%H:%M"),
                chrono::NaiveTime::parse_from_str(&h_fin.get_untracked(), "%H:%M"),
            ) else {
                erreur.set(Some("Indiquez le jour et les heures.".into()));
                return;
            };
            if titre.get_untracked().trim().is_empty() {
                erreur.set(Some("Indiquez un titre.".into()));
                return;
            }
            erreur.set(None);
            let l = lieu.get_untracked();
            let t = type_reunion.get_untracked();
            let n = NouvelleReunion {
                evenement: Some(NouvelEvenement {
                    type_code: if t == "parents" { "reunion_parents" } else { "reunion" }.to_string(),
                    titre: titre.get_untracked(),
                    description: None,
                    jour: j,
                    jour_fin: None,
                    heure_debut: Some(hd),
                    heure_fin: Some(hf),
                    salle_id: None,
                    lieu_texte: (!l.trim().is_empty()).then_some(l),
                    confidentialite: None,
                    invites: invites.with_value(|v| {
                        v.iter().filter(|(_, c)| c.get_untracked()).map(|(u, _)| *u).collect()
                    }),
                    coupon: None,
                }),
                evenement_id: None,
                type_reunion: t,
                secretaire_user_id: Uuid::parse_str(&secretaire.get_untracked()).ok(),
            };
            ecriture.lancer_unique("Vérifiez la liste des réunions avant de recommencer.", async move {
                let d = session::client().reunion_creer(&n).await?;
                ouvert.set(false);
                choisie.set(Some(d.id));
                Ok("Réunion créée : préparez l'ordre du jour puis convoquez.".to_string())
            });
        }>
            <Selection id="reu-type" libelle="Type" valeur=type_reunion options=options(TYPES_REUNION)/>
            {move || (type_reunion.get() == "parents").then(|| view! {
                <p class="ui-aide">"Seuls des personnels se choisissent ici. Les familles s'ajoutent en publiant l'événement à une classe depuis l'agenda, avant de convoquer."</p>
            })}
            <ChampTexte id="reu-titre" libelle="Titre" valeur=titre requis=true/>
            <ChampTexte id="reu-jour" libelle="Jour" genre="date" valeur=jour requis=true/>
            <ChampTexte id="reu-hd" libelle="Heure de début" genre="time" valeur=h_debut requis=true/>
            <ChampTexte id="reu-hf" libelle="Heure de fin" genre="time" valeur=h_fin requis=true/>
            <ChampTexte id="reu-lieu" libelle="Lieu" valeur=lieu/>
            {move || match annuaire.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de l'annuaire…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annuaire.refetch())/>
                }
                .into_any(),
                Some(Ok(l)) => {
                    let personnes: Annuaire = l.into_iter().map(|c| (c.user_id, c.nom)).collect();
                    let cases: Vec<(Uuid, String, RwSignal<bool>)> = personnes
                        .iter()
                        .map(|(u, n)| (*u, n.clone(), RwSignal::new(false)))
                        .collect();
                    invites.set_value(cases.iter().map(|(u, _, c)| (*u, *c)).collect());
                    view! {
                        <Selection
                            id="reu-secretaire"
                            libelle="Secrétaire de séance"
                            valeur=secretaire
                            options=options_personnes(&personnes, "Moi-même")
                        />
                        <fieldset>
                            <legend>"Personnels convoqués"</legend>
                            {cases
                                .into_iter()
                                .map(|(u, nom, coche)| view! { <Case id=format!("reu-inv-{u}") libelle=nom coche=coche/> })
                                .collect_view()}
                        </fieldset>
                    }
                    .into_any()
                }
            }}
            {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
            <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>
                "Créer la réunion"
            </Bouton>
        </form>
    }
}

/// Textes en cours de frappe : la page se relit après chaque geste (une présence cochée, une suite), ce qui est écrit reste.
#[derive(Clone, Copy)]
struct Brouillon {
    ordre: RwSignal<String>,
    ordre_lu: StoredValue<String>,
    compte_rendu: RwSignal<String>,
    compte_rendu_lu: StoredValue<String>,
}

/// Reprend le texte du serveur, sauf si l'utilisateur a modifié le précédent.
fn reprendre(champ: RwSignal<String>, lu: StoredValue<String>, serveur: String) {
    let intact = lu.with_value(|l| champ.with_untracked(|c| c == l));
    if intact {
        champ.set(serveur.clone());
    }
    lu.set_value(serveur);
}

#[component]
fn DetailReunion(id: Uuid, recharger: Callback<()>) -> impl IntoView {
    let detail = LocalResource::new(move || async move { session::client().reunion(id).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        detail.refetch();
        recharger.run(());
    }));
    let brouillon = Brouillon {
        ordre: RwSignal::new(String::new()),
        ordre_lu: StoredValue::new(String::new()),
        compte_rendu: RwSignal::new(String::new()),
        compte_rendu_lu: StoredValue::new(String::new()),
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match detail.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de la réunion…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/>
            }
            .into_any(),
            Some(Ok(d)) => {
                reprendre(brouillon.ordre, brouillon.ordre_lu, texte_points(&d.points));
                reprendre(
                    brouillon.compte_rendu,
                    brouillon.compte_rendu_lu,
                    d.compte_rendu.clone().unwrap_or_default(),
                );
                view! { <CorpsReunion d=d ecriture=ecriture brouillon=brouillon/> }.into_any()
            }
        }}
    }
}

#[component]
fn CorpsReunion(d: ReunionDetail, ecriture: Ecriture, brouillon: Brouillon) -> impl IntoView {
    let id = d.id;
    let version = d.version;
    let diffuse = d.compte_rendu_diffuse_le.is_some();
    let annulee = d.statut_evenement == "annule";
    let editable = d.je_peux_rediger && !diffuse && !annulee;
    let organisateur = d.je_suis_organisateur && !diffuse && !annulee;
    let nb = d.nb_destinataires;
    let deja_convoquee = d.convoquee_le.is_some();
    let odj = brouillon.ordre;
    let cr = brouillon.compte_rendu;
    let points_lus = StoredValue::new(d.points.clone());
    let cr_modifie = move || {
        cr.with(|c| {
            brouillon
                .compte_rendu_lu
                .with_value(|l| c.trim() != l.trim())
        })
    };
    let confirmer_convocation = RwSignal::new(false);
    let confirmer_diffusion = RwSignal::new(false);
    let cr_enregistre = d.compte_rendu.clone();
    let horaire = match (d.heure_debut, d.heure_fin) {
        (Some(a), Some(b)) => format!(
            "{} · {}–{}",
            crate::noyau::temps::date_longue(d.jour),
            a.format("%H:%M"),
            b.format("%H:%M")
        ),
        _ => crate::noyau::temps::date_longue(d.jour),
    };
    let ma_presence = d.ma_presence.as_deref().map(|p| libelle(ETATS_PRESENCE, p));
    let delai_manque = d.delai.clone().filter(|x| !x.respecte);
    // Avant la première convocation, sous le délai : un motif est demandé si l'urgence est admise.
    let urgence_possible = delai_manque
        .as_ref()
        .is_some_and(|x| x.urgence_jours.is_some());
    let motif = RwSignal::new(String::new());
    let relancer = organisateur && deja_convoquee && d.sans_reponse > 0;
    let sans_reponse = d.sans_reponse;
    let detail_feuille = (d.je_peux_rediger && !annulee).then(|| d.clone());
    view! {
        <article aria-labelledby="reu-detail-titre">
            <h2 id="reu-detail-titre">{d.titre.clone()}</h2>
            <p>{horaire}</p>
            {d.lieu.clone().map(|l| view! { <p>{format!("Lieu : {l}")}</p> })}
            {d.organisateur_nom.clone().map(|n| view! { <p class="texte-attenue">{format!("Organisée par {n}")}</p> })}
            {d.secretaire_nom.clone().map(|n| view! { <p class="texte-attenue">{format!("Secrétaire de séance : {n}")}</p> })}
            {d.motif_annulation.clone().map(|m| view! { <p role="alert">{format!("Annulée : {m}")}</p> })}
            {delai_manque.map(|x| view! {
                <p role="alert">
                    {format!("Délai de convocation : {} jour(s) attendus, {} laissé(s).", x.jours, x.jours_avant)}
                    {x.urgence_motif.map(|m| format!(" Urgence : {m}"))}
                </p>
            })}
            {ma_presence.map(|p| view! { <p role="status">{format!("Ma présence : {p}")}</p> })}
            {d.je_peux_emarger.then(|| view! {
                <Bouton
                    variante=Variante::Primaire
                    en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().reunion_emarger(id).await?;
                            Ok("Présence signée.".to_string())
                        });
                    })
                >
                    "Signer ma présence"
                </Bouton>
            })}

            <h3>"Ordre du jour"</h3>
            <ol>
                {d.points
                    .iter()
                    .map(|p| {
                        let mut t = format!("{} ({})", p.intitule, libelle(NATURES_POINT, &p.nature));
                        if let Some(n) = &p.rapporteur_nom {
                            t.push_str(&format!(" — {n}"));
                        }
                        if let Some(m) = p.duree_min {
                            t.push_str(&format!(", {m} min"));
                        }
                        view! { <li>{t}</li> }
                    })
                    .collect_view()}
            </ol>
            {editable.then(|| view! {
                <form on:submit=move |ev| {
                    ev.prevent_default();
                    let o = OrdreDuJour { version, points: points_lus.with_value(|p| composer_points(&odj.get_untracked(), p)) };
                    ecriture.lancer(async move {
                        session::client().reunion_ordre_du_jour(id, &o).await?;
                        Ok("Ordre du jour enregistré.".to_string())
                    });
                }>
                    <ZoneTexte
                        id="reu-odj"
                        libelle="Modifier l'ordre du jour"
                        valeur=odj
                        aide="Un point par ligne ; commencez par [vote] ou [débat] si besoin."
                    />
                    <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>
                        "Enregistrer l'ordre du jour"
                    </Bouton>
                </form>
            })}

            {organisateur.then(|| view! {
                <p>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| confirmer_convocation.set(true))>
                        {if deja_convoquee { "Renvoyer la convocation" } else { "Convoquer" }}
                    </Bouton>
                </p>
                {move || confirmer_convocation.get().then(|| view! {
                    <div role="alertdialog" aria-label="Confirmer la convocation">
                        <p>{format!("La convocation sera envoyée à {nb} personne(s). Confirmer l'envoi ?")}</p>
                        {urgence_possible.then(|| view! {
                            <ChampTexte id="reu-urgence" libelle="Motif de l'urgence" valeur=motif/>
                        })}
                        <Bouton
                            variante=Variante::Primaire
                            en_cours=ecriture.en_cours
                            on_click=Callback::new(move |_| {
                                let urgence_motif = Some(motif.get_untracked()).filter(|m| !m.trim().is_empty());
                                ecriture.lancer_unique("Vérifiez l'état de la réunion avant de renvoyer.", async move {
                                    session::client()
                                        .reunion_convoquer(id, &DemandeConvocation { nb_destinataires: nb, urgence_motif })
                                        .await?;
                                    Ok("Convocation envoyée.".to_string())
                                });
                            })
                        >
                            "Envoyer la convocation"
                        </Bouton>
                        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| confirmer_convocation.set(false))>
                            "Ne rien envoyer"
                        </Bouton>
                    </div>
                })}
            })}

            {relancer.then(|| view! {
                <p>
                    <Bouton
                        variante=Variante::Secondaire
                        en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().reunion_relancer(id).await?;
                                Ok("Relance envoyée.".to_string())
                            });
                        })
                    >
                        {format!("Relancer les {sans_reponse} sans réponse")}
                    </Bouton>
                </p>
            })}

            <h3>"Participants et présences"</h3>
            <ul>
                {d.participants
                    .iter()
                    .map(|p| {
                        let user_id = p.user_id;
                        let nom = p.nom.clone().unwrap_or_else(|| "(sans nom)".to_string());
                        let etat = p
                            .presence
                            .as_deref()
                            .map(|e| libelle(ETATS_PRESENCE, e))
                            .unwrap_or_default();
                        let signe = p.emarge_le.is_some();
                        view! {
                            <li>
                                <span>{nom.clone()}</span>
                                <span class="texte-attenue">{format!(" {etat}")}</span>
                                {signe.then(|| view! { <Badge libelle="A signé" ton=TonEtat::Info/> })}
                                {editable.then(|| {
                                    ETATS_PRESENCE
                                        .iter()
                                        .map(|(code, l)| {
                                            let code = code.to_string();
                                            view! {
                                                <Bouton
                                                    variante=Variante::Discret
                                                    taille=Taille::Compacte
                                                    libelle_accessible=format!("{l} : {nom}")
                                                    en_cours=ecriture.en_cours
                                                    on_click=Callback::new(move |_| {
                                                        let s = SaisiePresences {
                                                            presences: vec![PresenceSaisie { user_id, etat: code.clone() }],
                                                        };
                                                        ecriture.lancer(async move {
                                                            session::client().reunion_presences(id, &s).await?;
                                                            Ok("Présence enregistrée.".to_string())
                                                        });
                                                    })
                                                >
                                                    {l.to_string()}
                                                </Bouton>
                                            }
                                        })
                                        .collect_view()
                                })}
                            </li>
                        }
                    })
                    .collect_view()}
            </ul>

            {detail_feuille.map(|d| view! { <FeuilleEmargement d=d/> })}

            <h3>"Compte rendu"</h3>
            {(!editable).then(|| view! {
                <p class="msg__corps">
                    {cr_enregistre.clone().unwrap_or_else(|| "Pas encore diffusé.".to_string())}
                </p>
            })}
            {editable.then(|| view! {
                <form on:submit=move |ev| {
                    ev.prevent_default();
                    let c = SaisieCompteRendu { version, texte: cr.get_untracked() };
                    ecriture.lancer(async move {
                        session::client().reunion_compte_rendu(id, &c).await?;
                        Ok("Compte rendu enregistré (non diffusé).".to_string())
                    });
                }>
                    <ZoneTexte id="reu-cr" libelle="Compte rendu" valeur=cr/>
                    <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>
                        "Enregistrer le brouillon"
                    </Bouton>
                </form>
            })}
            {(organisateur && d.compte_rendu.is_some()).then(|| view! {
                <p>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| confirmer_diffusion.set(true))>
                        "Diffuser le compte rendu"
                    </Bouton>
                </p>
                {move || (confirmer_diffusion.get() && cr_modifie()).then(|| view! {
                    <p role="alert">"Le texte a changé depuis le dernier enregistrement : enregistrez-le avant de le diffuser."</p>
                })}
                {move || (confirmer_diffusion.get() && !cr_modifie()).then(|| view! {
                    <div role="alertdialog" aria-label="Confirmer la diffusion">
                        <p>{format!("Le compte rendu enregistré sera envoyé à {nb} personne(s) et ne pourra plus être modifié.")}</p>
                        <Bouton
                            variante=Variante::Primaire
                            en_cours=ecriture.en_cours
                            on_click=Callback::new(move |_| {
                                ecriture.lancer_unique("Vérifiez l'état de la réunion avant de recommencer.", async move {
                                    session::client()
                                        .reunion_diffuser(id, &DiffusionCompteRendu { version, confirmer: true })
                                        .await?;
                                    Ok("Compte rendu diffusé.".to_string())
                                });
                            })
                        >
                            "Confirmer et diffuser"
                        </Bouton>
                        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| confirmer_diffusion.set(false))>
                            "Ne pas diffuser"
                        </Bouton>
                    </div>
                })}
            })}

            <h3>"Suites décidées"</h3>
            <ul>
                {d.suites
                    .clone()
                    .into_iter()
                    .map(|s| view! { <LigneSuite s=s ecriture=ecriture/> })
                    .collect_view()}
            </ul>
            {(d.je_peux_rediger && !annulee).then(|| view! { <FormulaireSuite id=id ecriture=ecriture/> })}
        </article>
    }
}

#[component]
fn FormulaireSuite(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let texte = RwSignal::new(String::new());
    let responsable = RwSignal::new(String::new());
    let echeance = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let annuaire = LocalResource::new(|| async { session::client().collegues_annuaire().await });
    view! {
        <form on:submit=move |ev| {
            ev.prevent_default();
            let t = texte.get_untracked();
            let Ok(qui) = Uuid::parse_str(&responsable.get_untracked()) else {
                erreur.set(Some("Choisissez un responsable.".into()));
                return;
            };
            if t.trim().is_empty() {
                erreur.set(Some("Décrivez la suite à donner.".into()));
                return;
            }
            erreur.set(None);
            let n = NouvelleSuite {
                texte: t,
                responsable_user_id: qui,
                echeance: NaiveDate::parse_from_str(&echeance.get_untracked(), "%Y-%m-%d").ok(),
            };
            ecriture.lancer(async move {
                session::client().reunion_suite_ajouter(id, &n).await?;
                Ok("Suite ajoutée.".to_string())
            });
        }>
            <ChampTexte id="reu-suite" libelle="Suite à donner" valeur=texte requis=true/>
            {move || match annuaire.get() {
                Some(Ok(l)) => {
                    let personnes: Annuaire = l.into_iter().map(|c| (c.user_id, c.nom)).collect();
                    view! {
                        <Selection
                            id="reu-suite-qui"
                            libelle="Responsable"
                            valeur=responsable
                            options=options_personnes(&personnes, "— Choisir —")
                        />
                    }
                    .into_any()
                }
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annuaire.refetch())/>
                }
                .into_any(),
                None => view! { <Squelette lignes=1 libelle="Chargement de l'annuaire…"/> }.into_any(),
            }}
            <ChampTexte id="reu-suite-echeance" libelle="Échéance (facultative)" genre="date" valeur=echeance/>
            {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
            <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>
                "Ajouter la suite"
            </Bouton>
        </form>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_point_par_ligne_avec_sa_nature() {
        let avant = PointVue {
            intitule: "Budget".into(),
            nature: "vote".into(),
            rapporteur_user_id: Some(Uuid::nil()),
            rapporteur_nom: None,
            duree_min: Some(15),
        };
        let p = composer_points("Accueil\n\n [vote] Budget\n[débat] Sorties ", &[avant]);
        assert_eq!((p[0].duree_min, p[1].duree_min), (None, Some(15)));
        assert!(p[1].rapporteur_user_id.is_some());
        let lu: Vec<(&str, &str)> = p
            .iter()
            .map(|x| (x.nature.as_str(), x.intitule.as_str()))
            .collect();
        assert_eq!(
            lu,
            vec![
                ("information", "Accueil"),
                ("vote", "Budget"),
                ("debat", "Sorties")
            ]
        );
    }
}
