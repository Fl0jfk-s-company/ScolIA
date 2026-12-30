//! Sessions à places (socle 19, lot AG6) : inscriptions des familles et des élèves ; préparation, ouverture,
//! pointage, message de suivi et annulation pour l'organisateur. Aucune règle métier ici : le serveur décide.
//! Tout envoi aux familles passe par un aperçu du nombre de destinataires puis une confirmation.

use chrono::{NaiveDate, NaiveTime};
use ent_types::agenda::AudienceDto;
use ent_types::agenda_sessions::*;
use ent_web_ui::{
    Badge, Bouton, Case, ChampTexte, Confirmation, EnTetePage, EtatVide, Selection, Squelette,
    Taille, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::sessions_plus::{voeux_non_retenus, OutilsOrganisateur, VoeuxFamille};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_longue};

fn libelle(liste: &[(&str, &str)], code: &str) -> String {
    liste
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| l.to_string())
        .unwrap_or_else(|| code.to_string())
}

fn options(liste: &[(&str, &str)]) -> Vec<(String, String)> {
    liste
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

fn libelle_statut(code: &str) -> &'static str {
    match code {
        "ouverte" => "Inscriptions ouvertes",
        "close" => "Inscriptions closes",
        "annulee" => "Annulée",
        _ => "Brouillon",
    }
}

/// « établissement », `niveau:<id>` ou `classe:<id>`.
fn audience(valeur: &str) -> Option<AudienceDto> {
    if valeur == "etablissement" {
        return Some(AudienceDto {
            kind: valeur.to_string(),
            cible_id: None,
        });
    }
    let (kind, id) = valeur.split_once(':')?;
    Some(AudienceDto {
        kind: kind.to_string(),
        cible_id: Some(Uuid::parse_str(id).ok()?),
    })
}

/// Places restantes, jamais négatives.
/// Le planning à imprimer : un bloc par créneau maintenu, avec les inscrits par nom (puis la liste d'attente).
fn planning(d: &SessionDetail) -> Vec<(String, Vec<String>)> {
    d.creneaux
        .iter()
        .filter(|c| !c.annule)
        .map(|c| {
            let titre = format!(
                "{} · {}–{}{}",
                date_longue(c.jour),
                c.heure_debut.format("%H:%M"),
                c.heure_fin.format("%H:%M"),
                c.lieu
                    .as_ref()
                    .map(|l| format!(" · {l}"))
                    .unwrap_or_default()
            );
            let mut inscrits: Vec<&InscriptionSession> = d
                .inscriptions
                .iter()
                .filter(|i| i.creneau_id == c.id)
                .collect();
            inscrits.sort_by(|a, b| {
                (&a.statut != "inscrit", &a.eleve_nom).cmp(&(&b.statut != "inscrit", &b.eleve_nom))
            });
            let lignes = inscrits
                .into_iter()
                .map(|i| {
                    let mut l = i.eleve_nom.clone();
                    if i.accompagnants > 0 {
                        l.push_str(&format!(" (+{})", i.accompagnants));
                    }
                    if i.statut != "inscrit" {
                        l.push_str(" — en attente");
                    }
                    l
                })
                .collect();
            (titre, lignes)
        })
        .collect()
}

#[component]
fn PlanningImprimable(titre: String, jours: Vec<(String, Vec<String>)>) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let titre = StoredValue::new(titre);
    let jours = StoredValue::new(jours);
    view! {
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>
            "Planning à imprimer"
        </Bouton>
        {move || ouvert.get().then(|| view! {
            <article class="agd-affichette">
                <h2>{titre.get_value()}</h2>
                {jours.get_value().into_iter().map(|(creneau, inscrits)| view! {
                    <h3>{creneau}</h3>
                    {if inscrits.is_empty() {
                        view! { <p>"Aucune inscription."</p> }.into_any()
                    } else {
                        view! { <ol>{inscrits.into_iter().map(|x| view! { <li>{x}</li> }).collect_view()}</ol> }.into_any()
                    }}
                }).collect_view()}
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| super::imprimer())>"Imprimer ou enregistrer en PDF"</Bouton>
            </article>
        })}
    }
}

fn restantes(c: &CreneauSession) -> i64 {
    (i64::from(c.capacite) - c.prises).max(0)
}

fn libelle_places(c: &CreneauSession) -> String {
    match restantes(c) {
        0 => "Complet (liste d'attente)".to_string(),
        1 => "1 place".to_string(),
        n => format!("{n} places"),
    }
}

/// Envoi en attente de confirmation.
#[derive(Clone, Copy, PartialEq)]
enum Envoi {
    Ouvrir,
    Annuler(Option<Uuid>),
    Message,
}

#[component]
pub fn PageSessions() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().sessions_collectives().await });
    let choisie = RwSignal::new(None::<Uuid>);
    let creation = RwSignal::new(false);
    let recharger = Callback::new(move |_| liste.refetch());
    view! {
        <Title text="Inscriptions aux séances"/>
        <EnTetePage
            surtitre="Agenda".to_string()
            titre="Inscriptions aux séances".to_string()
            sous_titre="Ateliers, réunions d'information, portes ouvertes : des créneaux à places limitées.".to_string()
        />
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des séances…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
            }
            .into_any(),
            Some(Ok(l)) => {
                let niveaux = l.niveaux.clone();
                let classes = l.classes.clone();
                view! {
                    {l.peut_gerer.then(|| view! {
                        <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| creation.update(|v| *v = !*v))>
                            "Nouvelle séance à places"
                        </Bouton>
                        {move || creation.get().then(|| view! {
                            <FormulaireSession
                                niveaux=niveaux.clone()
                                classes=classes.clone()
                                choisie=choisie
                                creation=creation
                                recharger=recharger
                            />
                        })}
                    })}
                    {if l.sessions.is_empty() {
                        view! { <EtatVide titre="Aucune séance proposée"/> }.into_any()
                    } else {
                        view! {
                            <ul class="agd-elements">
                                {l.sessions
                                    .into_iter()
                                    .map(|s| {
                                        let id = s.id;
                                        let quand = s.prochain_jour.map(date_longue).unwrap_or_default();
                                        view! {
                                            <li class="agd-element">
                                                <button
                                                    type="button"
                                                    class="agd-element__ouvrir"
                                                    on:click=move |_| choisie.set(Some(id))
                                                >
                                                    <span class="agd-element__heure">{quand}</span>
                                                    <span class="agd-element__titre">{s.titre.clone()}</span>
                                                    <span class="agd-element__badges">
                                                        <Badge libelle=libelle(NATURES_SESSION, &s.nature)/>
                                                        <Badge libelle=libelle_statut(&s.statut) ton=TonEtat::Info/>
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
        {move || choisie.get().map(|id| view! { <DetailSession id=id recharger=recharger/> })}
    }
}

#[component]
fn FormulaireSession(
    niveaux: Vec<OptionLibelle>,
    classes: Vec<OptionLibelle>,
    choisie: RwSignal<Option<Uuid>>,
    creation: RwSignal<bool>,
    recharger: Callback<()>,
) -> impl IntoView {
    let titre = RwSignal::new(String::new());
    let description = RwSignal::new(String::new());
    let nature = RwSignal::new("atelier".to_string());
    let qui = RwSignal::new("familles".to_string());
    let public = RwSignal::new("etablissement".to_string());
    let limite = RwSignal::new(String::new());
    let accompagnants = RwSignal::new("0".to_string());
    let ecriture = Ecriture::nouveau(recharger);
    let mut publics = vec![(
        "etablissement".to_string(),
        "Tout l'établissement".to_string(),
    )];
    publics.extend(
        niveaux
            .into_iter()
            .map(|n| (format!("niveau:{}", n.id), format!("Niveau {}", n.libelle))),
    );
    publics.extend(
        classes
            .into_iter()
            .map(|c| (format!("classe:{}", c.id), format!("Classe {}", c.libelle))),
    );
    view! {
        <form on:submit=move |ev| {
            ev.prevent_default();
            let n = NouvelleSession {
                titre: titre.get_untracked(),
                description: Some(description.get_untracked()),
                nature: nature.get_untracked(),
                qui: qui.get_untracked(),
                limite_le: NaiveDate::parse_from_str(&limite.get_untracked(), "%Y-%m-%d").ok(),
                accompagnants_max: accompagnants.get_untracked().trim().parse().unwrap_or(0),
                audiences: audience(&public.get_untracked()).into_iter().collect(),
            };
            ecriture.lancer(async move {
                let s = session::client().session_collective_creer(&n).await?;
                choisie.set(Some(s.id));
                creation.set(false);
                Ok("Brouillon créé : ajoutez des créneaux puis ouvrez les inscriptions.".to_string())
            });
        }>
            <RetourEcriture ecriture=ecriture/>
            <ChampTexte id="ses-titre" libelle="Titre" valeur=titre requis=true/>
            <ZoneTexte id="ses-description" libelle="Description" valeur=description/>
            <Selection id="ses-nature" libelle="Nature" valeur=nature options=options(NATURES_SESSION)/>
            <Selection id="ses-qui" libelle="Qui s'inscrit" valeur=qui options=options(PUBLICS_SESSION)/>
            <Selection id="ses-public" libelle="Public" valeur=public options=publics/>
            <ChampTexte id="ses-limite" libelle="Dernier jour pour s'inscrire (facultatif)" genre="date" valeur=limite/>
            <ChampTexte id="ses-accompagnants" libelle="Accompagnants par inscription (0 à 10)" genre="number" valeur=accompagnants/>
            <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>
                "Créer le brouillon"
            </Bouton>
        </form>
    }
}

#[component]
fn DetailSession(id: Uuid, recharger: Callback<()>) -> impl IntoView {
    let detail =
        LocalResource::new(move || async move { session::client().session_collective(id).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        detail.refetch();
        recharger.run(());
    }));
    let jour = RwSignal::new(String::new());
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let lieu = RwSignal::new(String::new());
    let capacite = RwSignal::new("20".to_string());
    let eleve = RwSignal::new(String::new());
    let accompagnants = RwSignal::new("0".to_string());
    let motif = RwSignal::new(String::new());
    let message = RwSignal::new(String::new());
    let presents = RwSignal::new(false);
    // Envoi préparé : ce qui sera fait et le nombre de destinataires annoncé par le serveur.
    let attente = RwSignal::new(None::<(Envoi, usize)>);
    let erreur = RwSignal::new(None::<String>);
    // Posé une fois : les outils de l'organisateur ne sont pas reconstruits à chaque relecture.
    let organisateur = RwSignal::new(false);
    Effect::new(move |_| {
        if detail.get().is_some_and(|r| r.is_ok_and(|d| d.je_gere)) && !organisateur.get_untracked()
        {
            organisateur.set(true);
        }
    });

    let envoyer = move |envoi: Envoi, confirmer: bool, nb: Option<usize>| {
        let m = motif.get_untracked();
        let texte = message.get_untracked();
        let presents_seulement = presents.get_untracked();
        ecriture.lancer_unique(
            "Vérifiez l'état de la séance avant de recommencer.",
            async move {
                let client = session::client();
                let r = match envoi {
                    Envoi::Ouvrir => {
                        client
                            .session_ouvrir(
                                id,
                                &OuvertureSession {
                                    confirmer,
                                    nb_destinataires: nb,
                                },
                            )
                            .await?
                    }
                    Envoi::Annuler(creneau) => {
                        let a = AnnulationSession {
                            motif: m,
                            confirmer,
                            nb_destinataires: nb,
                        };
                        client.session_annuler(id, creneau, &a).await?
                    }
                    Envoi::Message => {
                        let msg = MessageSession {
                            texte,
                            presents_seulement,
                            confirmer,
                            nb_destinataires: nb,
                        };
                        client.session_message(id, &msg).await?
                    }
                };
                if r.envoye {
                    attente.set(None);
                    Ok("C'est fait, les personnes concernées sont prévenues.".to_string())
                } else if envoi == Envoi::Message && r.nb_destinataires == 0 {
                    attente.set(None);
                    Ok("Aucun destinataire : aucun message à envoyer.".to_string())
                } else {
                    attente.set(Some((envoi, r.nb_destinataires)));
                    Ok(format!(
                        "{} destinataire(s) : confirmez l'envoi.",
                        r.nb_destinataires
                    ))
                }
            },
        );
    };

    view! {
        <article class="agd-detail">
            <RetourEcriture ecriture=ecriture/>
            {move || attente.get().map(|(envoi, nb)| {
                let (titre, confirmer) = match envoi {
                    Envoi::Ouvrir => ("Ouvrir les inscriptions ?", "Ouvrir les inscriptions"),
                    Envoi::Annuler(Some(_)) => ("Annuler ce créneau ?", "Annuler le créneau"),
                    Envoi::Annuler(None) => ("Annuler toute la séance ?", "Annuler la séance"),
                    Envoi::Message => ("Envoyer ce message ?", "Envoyer le message"),
                };
                let annonce = match nb {
                    0 => "Personne à prévenir : aucun message ne partira.".to_string(),
                    n => format!("Un message partira à {n} destinataire(s)."),
                };
                view! {
                    <div role="alertdialog" aria-label=titre>
                        <h3>{titre}</h3>
                        <p>{annonce}</p>
                        <Bouton
                            variante=Variante::Primaire
                            en_cours=ecriture.en_cours
                            on_click=Callback::new(move |_| envoyer(envoi, true, Some(nb)))
                        >
                            {confirmer}
                        </Bouton>
                        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| attente.set(None))>
                            "Retour"
                        </Bouton>
                    </div>
                }
            })}
            {move || match detail.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement de la séance…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/>
                }
                .into_any(),
                Some(Ok(d)) => {
                    let gere = d.je_gere;
                    let annulee = d.statut == "annulee";
                    let inscriptions = d.inscriptions.clone();
                    let eleves = d.eleves.clone();
                    let mut choix = vec![(String::new(), "— Choisir l'élève —".to_string())];
                    choix.extend(eleves.iter().map(|e| (e.eleve_id.to_string(), e.nom.clone())));
                    let avec_accompagnants = d.accompagnants_max > 0;
                    let aide_accompagnants = format!("De 0 à {}", d.accompagnants_max);
                    let peut_inscrire = d.je_peux_inscrire;
                    // Une inscription par élève et par séance : pas de bouton voué au refus.
                    let inscrits = StoredValue::new(
                        d.inscriptions.iter().map(|i| i.eleve_id).collect::<Vec<Uuid>>(),
                    );
                    let deja_inscrit = move || {
                        Uuid::parse_str(&eleve.get())
                            .is_ok_and(|e| inscrits.with_value(|l| l.contains(&e)))
                    };
                    let voeux = (!gere && d.voeux.par_voeux && !d.voeux.repartie).then(|| d.clone());
                    let non_retenus = if !gere && d.voeux.repartie && !annulee {
                        voeux_non_retenus(&d)
                    } else {
                        vec![]
                    };
                    view! {
                        <h2>{d.titre.clone()}</h2>
                        <p><Badge libelle=libelle_statut(&d.statut) ton=TonEtat::Info/></p>
                        {d.description.clone().map(|t| view! { <p class="msg__corps">{t}</p> })}
                        {d.limite_le.map(|l| view! { <p>{format!("Inscriptions jusqu'au {}.", date_longue(l))}</p> })}
                        {d.motif_annulation.clone().map(|m| view! { <p>{format!("Annulée : {m}")}</p> })}
                        {gere.then(|| view! { <PlanningImprimable titre=d.titre.clone() jours=planning(&d)/> })}
                        {voeux.map(|d| view! { <VoeuxFamille detail=d ecriture=ecriture/> })}
                        {non_retenus.into_iter().map(|l| view! { <p>{l}</p> }).collect_view()}
                        {peut_inscrire.then(|| view! {
                            <Selection id="ses-eleve" libelle="Pour quel élève" valeur=eleve options=choix.clone()/>
                            {avec_accompagnants.then(|| view! {
                                <ChampTexte
                                    id="ses-nb"
                                    libelle="Accompagnants"
                                    genre="number"
                                    valeur=accompagnants
                                    aide=aide_accompagnants.clone()
                                />
                            })}
                        })}
                        {move || (peut_inscrire && deja_inscrit()).then(|| view! {
                            <p class="texte-attenue">"Cet élève est déjà inscrit à cette séance."</p>
                        })}
                        {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
                        <ul>
                            {d.creneaux
                                .clone()
                                .into_iter()
                                .map(|c| {
                                    let creneau = c.id;
                                    let titre = format!(
                                        "{} · {}–{}{}",
                                        date_longue(c.jour),
                                        c.heure_debut.format("%H:%M"),
                                        c.heure_fin.format("%H:%M"),
                                        c.lieu.as_ref().map(|l| format!(" · {l}")).unwrap_or_default()
                                    );
                                    let ici: Vec<InscriptionSession> = inscriptions
                                        .iter()
                                        .filter(|i| i.creneau_id == creneau)
                                        .cloned()
                                        .collect();
                                    let ouvert = !c.annule && !annulee && (gere || !c.passe);
                                    let jour_venu = c.jour <= aujourdhui();
                                    let desinscriptible = gere || !c.passe;
                                    view! {
                                        <li>
                                            <strong>{titre.clone()}</strong>
                                            <span class="texte-attenue">
                                                {if c.annule {
                                                    format!(" — annulé : {}", c.motif_annulation.clone().unwrap_or_default())
                                                } else if gere {
                                                    format!(" — {}/{} pris, {} en attente", c.prises, c.capacite, c.en_attente)
                                                } else {
                                                    format!(" — {}", libelle_places(&c))
                                                }}
                                            </span>
                                            {
                                                let libelle = titre.clone();
                                                move || {
                                                    let libelle = libelle.clone();
                                                    (peut_inscrire && ouvert && !deja_inscrit()).then(|| view! {
                                                        <Bouton
                                                            variante=Variante::Secondaire
                                                            taille=Taille::Compacte
                                                            libelle_accessible=format!("Inscrire au créneau du {libelle}")
                                                            en_cours=ecriture.en_cours
                                                            on_click=Callback::new(move |_| {
                                                                let Ok(eleve_id) = Uuid::parse_str(&eleve.get_untracked()) else {
                                                                    erreur.set(Some("Choisissez d'abord l'élève.".into()));
                                                                    return;
                                                                };
                                                                erreur.set(None);
                                                                let n = InscrireSession {
                                                                    eleve_id,
                                                                    accompagnants: accompagnants.get_untracked().trim().parse().unwrap_or(0),
                                                                };
                                                                ecriture.lancer_unique("Vérifiez vos inscriptions avant de recommencer.", async move {
                                                                    session::client().session_inscrire(creneau, &n).await?;
                                                                    Ok("Demande enregistrée : voyez ci-dessous si la place est acquise ou en attente.".to_string())
                                                                });
                                                            })
                                                        >
                                                            "Inscrire"
                                                        </Bouton>
                                                    })
                                                }
                                            }
                                            {(gere && !c.annule && !annulee).then(|| view! {
                                                <Bouton
                                                    variante=Variante::Discret
                                                    taille=Taille::Compacte
                                                    on_click=Callback::new(move |_| {
                                                        if motif.get_untracked().trim().is_empty() {
                                                            erreur.set(Some("Écrivez d'abord le motif d'annulation (en bas).".into()));
                                                        } else {
                                                            erreur.set(None);
                                                            envoyer(Envoi::Annuler(Some(creneau)), false, None);
                                                        }
                                                    })
                                                >
                                                    "Annuler ce créneau"
                                                </Bouton>
                                            })}
                                            <ul>
                                                {ici
                                                    .into_iter()
                                                    .map(|i| {
                                                        let inscription = i.id;
                                                        let etat = if i.statut == "attente" { "liste d'attente" } else { "inscrit" };
                                                        let plus = if i.accompagnants > 0 {
                                                            format!(" + {}", i.accompagnants)
                                                        } else {
                                                            String::new()
                                                        };
                                                        let presence = match i.presence.as_deref() {
                                                            Some("present") => " · présent",
                                                            Some("absent") => " · absent",
                                                            _ => "",
                                                        };
                                                        let nom = i.eleve_nom.clone();
                                                        let pointable = gere && i.statut == "inscrit" && jour_venu;
                                                        view! {
                                                            <li>
                                                                <span>{format!("{nom}{plus} — {etat}{presence}")}</span>
                                                                {pointable.then(|| {
                                                                    [(true, "Présent"), (false, "Absent")]
                                                                        .into_iter()
                                                                        .map(|(present, l)| view! {
                                                                            <Bouton
                                                                                variante=Variante::Discret
                                                                                taille=Taille::Compacte
                                                                                libelle_accessible=format!("{l} : {nom}")
                                                                                en_cours=ecriture.en_cours
                                                                                on_click=Callback::new(move |_| {
                                                                                    let p = PointagesSession {
                                                                                        pointages: vec![PointageSession { inscription_id: inscription, present }],
                                                                                    };
                                                                                    ecriture.lancer(async move {
                                                                                        session::client().session_pointer(creneau, &p).await?;
                                                                                        Ok("Pointage enregistré.".to_string())
                                                                                    });
                                                                                })
                                                                            >
                                                                                {l}
                                                                            </Bouton>
                                                                        })
                                                                        .collect_view()
                                                                })}
                                                                {desinscriptible.then(|| {
                                                                    let confirmation = RwSignal::new(false);
                                                                    view! {
                                                                        <Bouton
                                                                            variante=Variante::Discret
                                                                            taille=Taille::Compacte
                                                                            libelle_accessible=format!("Désinscrire {nom}")
                                                                            en_cours=ecriture.en_cours
                                                                            on_click=Callback::new(move |_| confirmation.set(true))
                                                                        >
                                                                            "Désinscrire"
                                                                        </Bouton>
                                                                        <Confirmation
                                                                            ouvert=confirmation
                                                                            id=format!("ses-des-{inscription}")
                                                                            titre="Désinscrire ?"
                                                                            message=format!("{nom} ne sera plus sur le créneau du {titre}.")
                                                                            libelle_confirmer="Désinscrire"
                                                                            libelle_annuler="Retour"
                                                                            danger=true
                                                                            on_confirmer=Callback::new(move |_| {
                                                                                ecriture.lancer(async move {
                                                                                    session::client().session_desinscrire(inscription).await?;
                                                                                    Ok("Désinscription enregistrée.".to_string())
                                                                                });
                                                                            })
                                                                        />
                                                                    }
                                                                })}
                                                            </li>
                                                        }
                                                    })
                                                    .collect_view()}
                                            </ul>
                                        </li>
                                    }
                                })
                                .collect_view()}
                        </ul>
                        {(gere && !annulee).then(|| view! {
                            <form on:submit=move |ev| {
                                ev.prevent_default();
                                let (Ok(j), Ok(de), Ok(a)) = (
                                    NaiveDate::parse_from_str(&jour.get_untracked(), "%Y-%m-%d"),
                                    NaiveTime::parse_from_str(&debut.get_untracked(), "%H:%M"),
                                    NaiveTime::parse_from_str(&fin.get_untracked(), "%H:%M"),
                                ) else {
                                    erreur.set(Some("Indiquez le jour, l'heure de début et l'heure de fin.".into()));
                                    return;
                                };
                                erreur.set(None);
                                let n = NouveauCreneau {
                                    jour: j,
                                    heure_debut: de,
                                    heure_fin: a,
                                    lieu: Some(lieu.get_untracked()),
                                    capacite: capacite.get_untracked().trim().parse().unwrap_or(0),
                                };
                                ecriture.lancer_unique("Vérifiez les créneaux avant de recommencer.", async move {
                                    session::client().session_creneau_ajouter(id, &n).await?;
                                    Ok("Créneau ajouté.".to_string())
                                });
                            }>
                                <h3>"Ajouter un créneau"</h3>
                                <ChampTexte id="ses-jour" libelle="Jour" genre="date" valeur=jour/>
                                <ChampTexte id="ses-debut" libelle="Début" genre="time" valeur=debut/>
                                <ChampTexte id="ses-fin" libelle="Fin" genre="time" valeur=fin/>
                                <ChampTexte id="ses-lieu" libelle="Lieu" valeur=lieu/>
                                <ChampTexte id="ses-capacite" libelle="Places" genre="number" valeur=capacite/>
                                <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>
                                    "Ajouter"
                                </Bouton>
                            </form>
                            {(d.statut == "brouillon" || d.statut == "close").then(|| view! {
                                <Bouton
                                    variante=Variante::Primaire
                                    en_cours=ecriture.en_cours
                                    on_click=Callback::new(move |_| envoyer(Envoi::Ouvrir, false, None))
                                >
                                    "Ouvrir les inscriptions"
                                </Bouton>
                            })}
                            {(d.statut == "ouverte").then(|| view! {
                                <Bouton
                                    variante=Variante::Secondaire
                                    en_cours=ecriture.en_cours
                                    on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().session_fermer(id).await?;
                                            Ok("Inscriptions closes.".to_string())
                                        });
                                    })
                                >
                                    "Clore les inscriptions"
                                </Bouton>
                            })}
                            <h3>"Écrire aux inscrits"</h3>
                            <ZoneTexte id="ses-message" libelle="Message" valeur=message/>
                            <Case id="ses-presents" libelle="Aux seuls présents (message de suivi)" coche=presents/>
                            <Bouton
                                variante=Variante::Secondaire
                                en_cours=ecriture.en_cours
                                on_click=Callback::new(move |_| envoyer(Envoi::Message, false, None))
                            >
                                "Préparer l'envoi"
                            </Bouton>
                            <h3>"Annuler"</h3>
                            <ChampTexte id="ses-motif" libelle="Motif (communiqué aux inscrits)" valeur=motif/>
                            <Bouton
                                variante=Variante::Discret
                                en_cours=ecriture.en_cours
                                on_click=Callback::new(move |_| envoyer(Envoi::Annuler(None), false, None))
                            >
                                "Annuler toute la séance"
                            </Bouton>
                        })}
                    }
                    .into_any()
                }
            }}
            {move || organisateur.get().then(|| view! { <OutilsOrganisateur id=id detail=detail/> })}
        </article>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_public_se_lit_dans_la_valeur_choisie() {
        assert_eq!(audience("etablissement").unwrap().cible_id, None);
        let id = Uuid::from_u128(7);
        let a = audience(&format!("classe:{id}")).unwrap();
        assert_eq!((a.kind.as_str(), a.cible_id), ("classe", Some(id)));
        assert!(audience("classe:x").is_none());
    }

    #[test]
    fn un_creneau_complet_le_dit() {
        let c = CreneauSession {
            id: Uuid::nil(),
            jour: NaiveDate::from_ymd_opt(2027, 1, 5).unwrap(),
            heure_debut: NaiveTime::from_hms_opt(17, 0, 0).unwrap(),
            heure_fin: NaiveTime::from_hms_opt(18, 0, 0).unwrap(),
            lieu: None,
            capacite: 2,
            prises: 3,
            en_attente: 0,
            annule: false,
            motif_annulation: None,
            passe: false,
        };
        assert_eq!(restantes(&c), 0);
        assert_eq!(libelle_places(&c), "Complet (liste d'attente)");
    }
}
